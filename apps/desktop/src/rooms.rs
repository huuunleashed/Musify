//! Nghe chung, Listen Together (`apps/web/src/rooms/store.ts` and `features/rooms/`): the room
//! this listener is in, the socket, what the server has said about the room, and the link that
//! keeps the player and the room in step. The pages are `views/rooms/`.
//!
//! The rules of the wire are in `protocol.rs`, the arithmetic in `sync.rs`, the state
//! transitions in `state.rs`, the chat's "@" in `mentions.rs` (all pure, tested); the socket is
//! `socket.rs`. This module owns the connection, the timers, and the decisions about who leads
//! whom:
//!
//! - Members who may control the room (the host, or everyone when the host allows it) lead:
//!   what their player does is reported to the room.
//! - Everyone else follows. A follower may pause for themselves ("detached") and pressing play
//!   brings them back to where the room is now.
//! - Only the host moves the room on when a track ends, so two players never pick two
//!   different next tracks.
//!
//! The player holds no room of its own: while one is attached the room hands it a
//! [`Hold`](crate::player::Hold), the player asks it before it acts and leaves
//! [`Note`](crate::player::Note)s, and [`poll`] reads them at the start of the next frame.

pub mod api;
pub mod avatar;
pub mod mentions;
pub mod protocol;
pub mod socket;
pub mod state;
pub mod sync;

use std::cell::Cell;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rune::{TextEdit, Tx, Waker};

use crate::account::model::display_name;
use crate::api::{Api, ApiError, Track};
use crate::app::{Load, Route, State};
use crate::browse::now_ms;
use crate::player::{Action, Change, FollowStep, Hold, Note, Sharing, Snapshot};
use api::NewRoom;
use protocol::{
    ClientEvent, MAX_CHAT_LENGTH, MAX_NOTE_LENGTH, MAX_QUEUE_LENGTH, MAX_ROOM_NAME_LENGTH,
    PlaybackReport, RoomPlayback, RoomSettings, RoomSummary, ServerEvent, SettingsPatch,
    adds_directly, can_control, from_room_track, normalize_room_code, to_room_track,
};
use socket::{Event, Socket};
use state::{RoomState, from_snapshot, reduce};
use sync::{
    LOAD_TOLERANCE_SECONDS, LocalPlayback, MAX_RECONNECT_ATTEMPTS, blend_offset, live_position,
    measure_offset, plan_sync, reconnect_delay, seek_target,
};

const PING_EVERY: Duration = Duration::from_secs(25);
/// How often the host restates where the track is, so long sessions do not drift.
const HEARTBEAT_EVERY: Duration = Duration::from_secs(10);
/// Dragging the seek bar reports once it settles, not on every step.
const SEEK_SETTLE: Duration = Duration::from_millis(200);
/// The list of open rooms is refreshed this often while the lobby is on screen.
const LOBBY_EVERY: Duration = Duration::from_secs(15);
/// A follower's place in the track is checked against the room's this often.
const DRIFT_EVERY: Duration = Duration::from_secs(2);
/// The room's search waits for the typing to pause (`DEBOUNCE_MS`).
const SEARCH_DEBOUNCE: Duration = Duration::from_millis(320);
const MIN_QUERY_LENGTH: usize = 2;
/// A button for something that cannot be taken back disarms itself after this long.
const ARMED_FOR: Duration = Duration::from_secs(4);
/// The server closes with this code when the room is gone, full, or was ended.
const CLOSE_ROOM_GONE: u16 = 4004;
const OFFLINE: &str = "Đang mất kết nối tới phòng. Thử lại sau giây lát.";

/// What the player's refusals say (`REFUSAL`).
fn refusal(action: Action) -> &'static str {
    match action {
        Action::Play => "Chỉ chủ phòng đổi được bài. Mở menu của bài hát để gửi nó cho phòng.",
        Action::Seek => "Chỉ chủ phòng tua được bài.",
        Action::Skip => "Chỉ chủ phòng chuyển được bài.",
        Action::Toggle => "Phòng đang tạm dừng. Chủ phòng sẽ phát tiếp.",
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Connection {
    #[default]
    Idle,
    Connecting,
    Connected,
    Reconnecting,
}

/// The room page's tabs (`Tab`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Queue,
    Suggestions,
    Chat,
    People,
    Settings,
}

/// What a press has armed: the first press only arms a button for something that cannot be
/// taken back (`ConfirmButton`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Confirm {
    /// "Kết thúc phòng".
    End,
    /// "Trao quyền chủ phòng" to a member, by id.
    Transfer(String),
}

/// What a worker hands back.
enum Outcome {
    Rooms(Result<Vec<RoomSummary>, ApiError>),
    Invite(String, Result<RoomSummary, ApiError>),
    Created(Result<String, ApiError>),
    Ended(Result<(), ApiError>),
    Search(String, Result<Vec<Track>, ApiError>),
}

/// The lobby: the rooms that are open, and the forms for opening or entering one (`Lobby`).
pub struct Lobby {
    pub rooms: Load<Vec<RoomSummary>>,
    asked: Option<Instant>,
    in_flight: bool,
    /// "Phòng mới" is open.
    pub opening: bool,
    pub name: TextEdit,
    pub is_public: bool,
    pub allow_guest_control: bool,
    pub require_approval: bool,
    /// "Mã phòng, ví dụ AUR-123".
    pub join: TextEdit,
}

impl Default for Lobby {
    fn default() -> Self {
        Self {
            rooms: Load::Idle,
            asked: None,
            in_flight: false,
            opening: false,
            name: TextEdit::default(),
            is_public: true,
            allow_guest_control: false,
            require_approval: true,
            join: TextEdit::default(),
        }
    }
}

impl Lobby {
    /// The forms as the web's lobby has them when it mounts.
    fn reset_form(&mut self) {
        self.opening = false;
        self.name.replace_text("");
        self.is_public = true;
        self.allow_guest_control = false;
        self.require_approval = true;
        self.join.replace_text("");
    }
}

/// What the web keeps in the room page's component state.
#[derive(Default)]
pub struct RoomUi {
    pub tab: Tab,
    pub armed: Option<(Confirm, Instant)>,
    /// The name field of "Cài đặt".
    pub rename: TextEdit,
    /// The chat's message field, and the mention list under it.
    pub draft: TextEdit,
    pub picked: usize,
    /// The text the list was closed on with Escape; it stays closed until the text changes.
    pub closed_on: Option<String>,
    /// "Tìm bài để thêm vào hàng chờ", its debounced text, and what it found.
    pub search: TextEdit,
    search_due: Option<Instant>,
    pub query: String,
    pub results: Load<Vec<Track>>,
    /// "Lời nhắn kèm đề xuất".
    pub note: TextEdit,
}

#[derive(Default)]
pub struct Rooms {
    /// Where the connection stands.
    pub connection: Connection,
    /// Why the last room ended or could not be entered; shown in the lobby.
    pub error: Option<String>,
    pub live: Option<RoomState>,
    /// The member this client is: set once a room is actually being entered, not while one is
    /// being opened.
    pub user_id: Option<String>,
    /// Server clock minus this device's clock, in ms. `None` until measured.
    clock_offset: Option<f64>,
    /// This listener paused on their own; the room carries on without them.
    pub detached: bool,
    /// Chat lines from other people that arrived while the chat was off screen.
    pub unread: u32,
    /// Whether the chat is on screen: the room page's, in the layout it has at this width.
    chat_visible: bool,
    /// The window's width, as the room page last saw it.
    width: Cell<f32>,
    /// Whether the window was in front at the last poll.
    was_active: bool,

    /// Whether this window has already been inside the current room (so a new snapshot is a
    /// reconnect).
    ever_joined: bool,
    /// Set when this client has just opened the room: its player is the room's first state.
    announce: bool,
    /// Track this client started for the room and has not yet reported as audible.
    awaiting_start: Option<String>,
    /// A track this client loaded for the room: once it is audible, the position is taken from
    /// the room again, since loading took time the room did not wait for.
    catch_up: Option<String>,
    attempts: u32,
    code: String,
    socket: Option<Socket>,
    last_link: u64,
    socket_inbox: socket::Inbox,
    ping_sent_at: f64,
    reconnect_at: Option<Instant>,
    next_ping: Option<Instant>,
    next_heartbeat: Option<Instant>,
    seek_at: Option<Instant>,
    next_drift: Option<Instant>,

    pub lobby: Lobby,
    /// The invite page's room, for the code it was asked for.
    pub invite: Load<RoomSummary>,
    invite_code: String,
    pub ui: RoomUi,
    /// The page last seen, to ask again when it is entered.
    seen_route: Option<Route>,
    /// The code of the room this window showed at its own address, to go to the lobby when it
    /// ends there.
    shown: Option<String>,

    outcomes: Arc<Mutex<Vec<Outcome>>>,
    waker: Option<Waker>,
}

impl Rooms {
    pub fn setup(&mut self, waker: Waker) {
        self.waker = Some(waker);
    }

    /// The window's width, from the page drawn (the chat is beside the room at 1024 pt and up,
    /// a tab of its own below).
    pub fn see(&self, width: f32) {
        self.width.set(width);
    }

    pub fn wide(&self) -> bool {
        self.width.get() >= WIDE
    }

    /// In a room, whatever page is open.
    pub fn in_room(&self) -> bool {
        self.live.is_some()
    }

    /// A listener who steers the room, or follows it, or neither.
    pub fn sharing(&self) -> Sharing {
        match &self.live {
            None => Sharing::Off,
            Some(live) => {
                if can_control(&live.room.rules(), self.user_id.as_deref()) {
                    Sharing::Leading
                } else {
                    Sharing::Following
                }
            }
        }
    }

    pub fn is_host(&self) -> bool {
        self.live
            .as_ref()
            .is_some_and(|l| Some(l.room.host_user_id.as_str()) == self.user_id.as_deref())
    }

    /// Whether a track this member adds goes straight into the room's queue (`addsDirectly`);
    /// `None` outside a room.
    pub fn adds_directly(&self) -> Option<bool> {
        self.live
            .as_ref()
            .map(|l| adds_directly(&l.room.rules(), self.user_id.as_deref()))
    }

    /// Entering a room: its socket is being opened.
    pub fn entering(&self) -> bool {
        self.connection == Connection::Connecting && self.user_id.is_some()
    }

    /// Runs `work` on a worker; what it makes comes back through [`poll`].
    fn run(&self, api: &Api, work: impl FnOnce(Api) -> Outcome + Send + 'static) {
        let (api, outcomes, waker) = (api.clone(), self.outcomes.clone(), self.waker.clone());
        let _ = rune::task::spawn("musify-rooms", move || {
            let outcome = work(api);
            if let Ok(mut list) = outcomes.lock() {
                list.push(outcome);
            }
            if let Some(w) = &waker {
                w();
            }
        });
    }

    /// Where the room is in its track right now.
    fn room_position(&self) -> f64 {
        self.live.as_ref().map_or(0.0, |live| {
            live_position(
                &live.playback,
                now_ms() as f64,
                self.clock_offset.unwrap_or(0.0),
            )
        })
    }

    fn send(&self, event: &ClientEvent) -> bool {
        self.connection == Connection::Connected
            && self
                .socket
                .as_ref()
                .is_some_and(|socket| socket.send(event.frame()))
    }

    /// Sends, or says why it could not.
    fn send_or_warn(&self, toast: &mut crate::toast::Toasts, event: &ClientEvent) -> bool {
        let sent = self.send(event);
        if !sent {
            toast.show(OFFLINE);
        }
        sent
    }

    fn disarm_if_stale(&mut self, now: Instant) -> bool {
        match &self.ui.armed {
            Some((_, at)) if now.duration_since(*at) >= ARMED_FOR => {
                self.ui.armed = None;
                true
            }
            _ => false,
        }
    }
}

/// `min-width: 1024px`: where the chat stands beside the room.
pub const WIDE: f32 = 1024.0;

/// A line for the debug build's console, as the player's (`musify: player …`).
fn trace(line: std::fmt::Arguments) {
    if cfg!(debug_assertions) {
        eprintln!("musify: room {line}");
    }
}

// ---------------------------------------------------------------- entering and leaving

/// Leaves whatever room this client is in and returns to the lobby.
fn teardown(s: &mut State, error: Option<String>) {
    let r = &mut s.rooms;
    if let Some(socket) = r.socket.take() {
        socket.close();
    }
    r.reconnect_at = None;
    r.next_ping = None;
    r.next_heartbeat = None;
    r.seek_at = None;
    r.next_drift = None;
    r.ever_joined = false;
    r.announce = false;
    r.awaiting_start = None;
    r.catch_up = None;
    r.connection = Connection::Idle;
    r.error = error;
    r.live = None;
    r.user_id = None;
    r.clock_offset = None;
    r.detached = false;
    r.unread = 0;
    r.ui.armed = None;
    s.playback.hold(None);
}

/// Opens a new room with this listener as host (`open`).
pub fn open(s: &mut State) {
    if s.account.user.is_none() {
        s.rooms.error = Some("Hãy đăng nhập để mở phòng.".into());
        return;
    }
    let user = s.account.user.clone().unwrap_or_default();
    let lobby = &s.rooms.lobby;
    let name = lobby.name.text.trim();
    let name = if name.is_empty() {
        format!("Phòng của {}", display_name(&user))
    } else {
        name.chars().take(MAX_ROOM_NAME_LENGTH).collect()
    };
    let new = NewRoom {
        settings: RoomSettings {
            name,
            is_public: lobby.is_public,
            allow_guest_control: lobby.allow_guest_control,
            require_approval_for_requests: lobby.require_approval,
        },
        display_name: display_name(&user),
        avatar_url: own_avatar(s),
        initial_track: s.playback.current().map(to_room_track),
    };
    s.rooms.connection = Connection::Connecting;
    s.rooms.error = None;
    let api = s.api.clone();
    s.rooms
        .run(&api, move |api| Outcome::Created(api.create_room(&new)));
}

/// This listener's own picture, as the room is told it: a path on the server.
fn own_avatar(s: &State) -> Option<String> {
    avatar::path_of(s.api.origin(), s.account_page.avatar.as_deref())
}

/// Enters the room with this code, typed, pasted or chosen (`join`).
pub fn join(s: &mut State, code: &str) {
    enter(s, normalize_room_code(code));
}

fn enter(s: &mut State, code: String) {
    if code.is_empty() {
        s.rooms.error = Some("Nhập mã phòng hợp lệ, ví dụ AUR-123.".into());
        return;
    }
    let Some(user) = s.account.user.clone() else {
        s.rooms.error = Some("Hãy đăng nhập để vào phòng.".into());
        return;
    };
    let opening = s.rooms.announce;
    teardown(s, None);
    s.rooms.announce = opening;
    s.rooms.attempts = 0;
    // The lobby is a fresh page when the room ends: its form closed, its fields empty.
    s.rooms.lobby.reset_form();
    s.rooms.connection = Connection::Connecting;
    s.rooms.user_id = Some(user.id);
    s.rooms.code = code.clone();
    connect(s, &code);
}

fn connect(s: &mut State, code: &str) {
    let (Some(token), Some(user)) = (s.api.token().map(str::to_owned), s.account.user.as_ref())
    else {
        teardown(s, Some("Hãy đăng nhập để vào phòng.".into()));
        return;
    };
    let name = display_name(user);
    let url = socket::socket_url(s.api.origin(), code, &name, own_avatar(s).as_deref());
    let Some(url) = url else {
        teardown(
            s,
            Some("Không vào được phòng. Hãy thử đăng nhập lại.".into()),
        );
        return;
    };
    let r = &mut s.rooms;
    r.last_link += 1;
    r.socket = Some(Socket::open(
        r.last_link,
        url,
        token,
        r.socket_inbox.clone(),
        r.waker.clone(),
    ));
}

/// Leaves the room (`leave`).
pub fn leave(s: &mut State) {
    teardown(s, None);
}

/// The host closes the room for everyone (`end`).
pub fn end(s: &mut State) {
    let Some(code) = s.rooms.live.as_ref().map(|l| l.room.code.clone()) else {
        return;
    };
    // Over the socket the server confirms with `room:closed`. Without one, ask over HTTP.
    if s.rooms.send(&ClientEvent::Close) {
        return;
    }
    let api = s.api.clone();
    s.rooms
        .run(&api, move |api| Outcome::Ended(api.end_room(&code)));
}

/// Jumps to where the room is now (`resync`).
pub fn resync(s: &mut State) {
    let Some(live) = &s.rooms.live else { return };
    let has_track = live.playback.track.is_some();
    s.rooms.detached = false;
    if has_track {
        follow(s, true);
    } else {
        s.toast.show("Phòng chưa phát bài nào.");
    }
}

// ---------------------------------------------------------------- what this listener does

/// Queues the track, or suggests it when the room wants the host's approval (`addTrack`).
pub fn add_track(s: &mut State, track: &Track, note: &str) {
    let Some(direct) = s.rooms.adds_directly() else {
        return;
    };
    let item = to_room_track(track);
    let event = if direct {
        ClientEvent::QueueAdd(item)
    } else {
        ClientEvent::RecommendAdd {
            track: item,
            note: note.trim().chars().take(MAX_NOTE_LENGTH).collect(),
        }
    };
    let sent = s.rooms.send_or_warn(&mut s.toast, &event);
    // The server announces a queued track in the chat; a suggestion needs saying here.
    if sent && !direct {
        s.toast.show("Đã gửi đề xuất cho chủ phòng");
    }
}

/// Sends a whole list to the shared queue, for members whose tracks need no approval
/// (`addTracks`).
pub fn add_tracks(s: &mut State, tracks: &[Track], source_name: &str) {
    let Some(live) = &s.rooms.live else { return };
    if s.rooms.adds_directly() != Some(true) {
        return;
    }
    let mut taken: std::collections::HashSet<&str> =
        live.queue.iter().map(|q| q.track.id.as_str()).collect();
    let fresh: Vec<&Track> = tracks
        .iter()
        .filter(|track| taken.insert(track.id.as_str()))
        .collect();
    if fresh.is_empty() {
        s.toast.show("Những bài này đã có trong hàng chờ phòng");
        return;
    }
    let room = MAX_QUEUE_LENGTH.saturating_sub(live.queue.len());
    if room == 0 {
        s.toast.show("Hàng chờ phòng đã đầy");
        return;
    }
    let batch: Vec<_> = fresh.into_iter().take(room).map(to_room_track).collect();
    let count = batch.len();
    let name: String = source_name
        .trim()
        .chars()
        .take(MAX_ROOM_NAME_LENGTH)
        .collect();
    let sent = s.rooms.send_or_warn(
        &mut s.toast,
        &ClientEvent::QueueAddBatch {
            tracks: batch,
            source_name: if name.is_empty() {
                "Danh sách".into()
            } else {
                name
            },
            replace: false,
        },
    );
    if sent {
        s.toast
            .show(format!("Đã gửi {count} bài vào hàng chờ phòng"));
    }
}

pub fn remove_from_queue(s: &mut State, track_id: &str) {
    s.rooms
        .send_or_warn(&mut s.toast, &ClientEvent::QueueRemove(track_id.into()));
}

pub fn vote(s: &mut State, id: &str) {
    s.rooms
        .send_or_warn(&mut s.toast, &ClientEvent::RecommendVote(id.into()));
}

pub fn approve(s: &mut State, id: &str) {
    s.rooms
        .send_or_warn(&mut s.toast, &ClientEvent::RecommendApprove(id.into()));
}

/// The host turns a suggestion down, or its author withdraws it (`dismiss`).
pub fn dismiss(s: &mut State, id: &str) {
    s.rooms
        .send_or_warn(&mut s.toast, &ClientEvent::RecommendReject(id.into()));
}

/// Says `text` to the room. True when it went (`say`).
pub fn say(s: &mut State, text: &str) -> bool {
    let clean: String = text.trim().chars().take(MAX_CHAT_LENGTH).collect();
    !clean.is_empty()
        && s.rooms
            .send_or_warn(&mut s.toast, &ClientEvent::ChatSend(clean))
}

pub fn update_settings(s: &mut State, patch: SettingsPatch) {
    s.rooms
        .send_or_warn(&mut s.toast, &ClientEvent::Settings(patch));
}

pub fn transfer_host(s: &mut State, user_id: &str) {
    s.rooms
        .send_or_warn(&mut s.toast, &ClientEvent::HostTransfer(user_id.into()));
}

/// A button for something that cannot be taken back: the first press arms it, the second does
/// it (`ConfirmButton`). True when this press was the second.
pub fn confirm(s: &mut State, what: Confirm) -> bool {
    s.rooms.ui.confirm(what, Instant::now())
}

impl RoomUi {
    fn confirm(&mut self, what: Confirm, now: Instant) -> bool {
        if self.armed.as_ref().map(|(c, _)| c) == Some(&what) {
            self.armed = None;
            return true;
        }
        self.armed = Some((what, now));
        false
    }
}

/// What the player is told about this listener's place in the room.
fn hold_for(rooms: &Rooms) -> Option<Hold> {
    let live = rooms.live.as_ref()?;
    let user = rooms.user_id.as_deref();
    let leads = can_control(&live.room.rules(), user);
    Some(Hold {
        leads,
        host: user == Some(live.room.host_user_id.as_str()),
        room_plays: live.playback.track.is_some() && live.playback.is_playing,
        next: live.queue.first().map(|q| from_room_track(&q.track)),
    })
}

/// Control rights can change while in the room (settings, a new host), and the queue's head
/// and what the room is doing with it: the player holds a copy (`relink`).
fn relink(s: &mut State) {
    let hold = hold_for(&s.rooms);
    let host = hold.as_ref().is_some_and(|h| h.host);
    s.playback.hold(hold);
    // A new host whose track already ended was waiting for the old host to move on.
    if host {
        let api = s.api.clone();
        s.playback.carry_on(&api);
    }
}

// ---------------------------------------------------------------- the room and the player

/// Tells the room what this client's player is doing, and records it locally at once
/// (`report`).
fn report(s: &mut State, heartbeat: bool, now: &Snapshot, force_seek: bool) {
    if s.rooms.live.is_none() {
        return;
    }
    let track = now.track.as_ref().map(to_room_track);
    let position_sec = now.position.max(0.0);
    let body = PlaybackReport {
        track: track.clone(),
        is_playing: now.playing,
        position_sec,
        force_seek,
    };
    let event = if heartbeat {
        ClientEvent::PlaybackHeartbeat(body)
    } else {
        ClientEvent::PlaybackUpdate(body)
    };
    if !s.rooms.send(&event) {
        return;
    }
    trace(format_args!(
        "tells {} {} at {position_sec:.1} s{}",
        now.track.as_ref().map_or("nothing", |t| t.id.as_str()),
        if now.playing { "playing" } else { "paused" },
        if heartbeat {
            " (heartbeat)"
        } else if force_seek {
            " (forced)"
        } else {
            ""
        }
    ));
    let offset = s.rooms.clock_offset.unwrap_or(0.0);
    if let Some(live) = s.rooms.live.as_mut() {
        live.playback = RoomPlayback {
            track,
            is_playing: now.playing,
            position_sec,
            updated_at: now_ms() as f64 + offset,
        };
    }
}

/// Brings this client's player to where the room is, if it is not there already (`follow`).
fn follow(s: &mut State, force: bool) {
    if s.rooms.detached {
        return;
    }
    let Some(live) = &s.rooms.live else { return };
    let playback = live.playback.clone();
    let local = s.playback.snapshot();
    let position = s.rooms.room_position();
    let local_playback = LocalPlayback {
        track_id: local.track.as_ref().map(|t| t.id.as_str()),
        position: local.position,
        playing: local.playing,
    };
    let Some(step) = plan_sync(&local_playback, &playback, position, force) else {
        return;
    };
    let track = playback.track.as_ref().map(from_room_track);
    let at = if step.load {
        Some(seek_target(&playback, position))
    } else {
        step.seek_to
    };
    trace(format_args!(
        "follows: {} {} {} (room at {position:.1} s, here {:.1} s)",
        if step.load { "loads" } else { "keeps" },
        track.as_ref().map_or("nothing", |t| t.id.as_str()),
        if step.playing { "playing" } else { "paused" },
        local.position
    ));
    if step.load {
        s.rooms.catch_up = track.as_ref().map(|t| t.id.clone());
    }
    if let Some(t) = &track {
        s.want_cover(t);
    }
    let api = s.api.clone();
    s.playback.follow(
        &api,
        FollowStep {
            track,
            position: at,
            playing: step.playing,
        },
    );
}

/// A track this client loaded for the room is audible: the room did not wait for it to load, so
/// ask again where it is.
fn catch_up(s: &mut State, now: &Snapshot) {
    let Some(id) = &s.rooms.catch_up else { return };
    let Some(track) = &now.track else { return };
    if &track.id != id {
        return;
    }
    s.rooms.catch_up = None;
    let Some(live) = &s.rooms.live else { return };
    if live.playback.track.as_ref().map(|t| &t.id) != Some(&track.id) || !live.playback.is_playing {
        return;
    }
    let target = seek_target(&live.playback, s.rooms.room_position());
    if (now.position - target).abs() > LOAD_TOLERANCE_SECONDS {
        trace(format_args!(
            "catches up: heard at {:.1} s, the room is at {target:.1} s",
            now.position
        ));
        let api = s.api.clone();
        s.playback.follow(
            &api,
            FollowStep {
                track: Some(track.clone()),
                position: Some(target),
                playing: true,
            },
        );
    }
}

/// The player changed for a reason of the listener's own (`link.changed`).
fn changed(s: &mut State, change: Change, now: Snapshot) {
    let Some(live) = &s.rooms.live else { return };
    let leads = can_control(&live.room.rules(), s.rooms.user_id.as_deref());
    if now.playing && s.rooms.detached {
        s.rooms.detached = false;
    }
    if !leads {
        if change == Change::State && !now.playing {
            s.rooms.detached = true;
        }
        if change == Change::Started {
            catch_up(s, &now);
        }
        return;
    }
    let id = now.track.as_ref().map(|t| t.id.clone());
    match change {
        Change::Started => {
            // The track was announced when it was chosen; now say exactly where it is.
            if s.rooms.awaiting_start.is_some() && s.rooms.awaiting_start == id {
                s.rooms.awaiting_start = None;
                report(s, false, &now, false);
            }
        }
        Change::Seek => s.rooms.seek_at = Some(Instant::now() + SEEK_SETTLE),
        Change::Track => {
            s.rooms.awaiting_start = id;
            report(s, false, &now, true);
        }
        Change::State => report(s, false, &now, false),
    }
}

// ---------------------------------------------------------------- what the server says

fn handle(s: &mut State, event: ServerEvent) {
    match event {
        ServerEvent::Pong { server_now } => {
            let r = &mut s.rooms;
            let measured = measure_offset(r.ping_sent_at, now_ms() as f64, server_now);
            r.clock_offset = Some(blend_offset(r.clock_offset, measured));
        }

        ServerEvent::State(snapshot) => {
            let server_now = snapshot.server_now;
            let live = from_snapshot(*snapshot);
            let r = &mut s.rooms;
            let rejoining = r.ever_joined;
            r.ever_joined = true;
            // A rough clock until the first ping comes back.
            r.clock_offset = r.clock_offset.or(Some(server_now - now_ms() as f64));
            let host_is_me = Some(live.room.host_user_id.as_str()) == r.user_id.as_deref();
            trace(format_args!(
                "joined {} ({} members, {})",
                live.room.code,
                live.members.len(),
                if host_is_me { "as host" } else { "as a member" }
            ));
            r.live = Some(live);
            let leads = host_is_me && (r.announce || rejoining);
            r.announce = false;
            relink(s);
            // A host opening the room, or back after a dropped connection, is what the room is
            // listening to: say so instead of jumping to the room's stale reading.
            if leads && s.playback.current().is_some() {
                let now = s.playback.snapshot();
                report(s, false, &now, false);
            } else {
                follow(s, true);
            }
        }

        ServerEvent::Sync(sync) => {
            let force = sync.force_seek;
            if let Some(live) = s.rooms.live.as_mut() {
                reduce(live, ServerEvent::Sync(sync));
                follow(s, force);
            }
        }

        ServerEvent::Closed { reason } => {
            teardown(s, None);
            s.toast.show(reason);
        }

        ServerEvent::Error { message, fatal } => {
            if fatal {
                teardown(s, Some(message));
            } else {
                s.toast.show(message);
            }
        }

        ServerEvent::Chat(line) => {
            let Some(live) = s.rooms.live.as_mut() else {
                return;
            };
            let user = s.rooms.user_id.clone();
            let from_other = line.kind == protocol::Author::User
                && line.user.as_ref().map(|u| u.person.id.as_str()) != user.as_deref();
            let mentioned = from_other
                && user
                    .as_deref()
                    .is_some_and(|id| line.mentions.iter().any(|m| m == id));
            let who = line.user.as_ref().map(|u| u.person.name.clone());
            let added = reduce(live, ServerEvent::Chat(line));
            if added && from_other && !s.rooms.chat_visible {
                s.rooms.unread += 1;
            }
            if mentioned {
                s.toast.show(format!(
                    "{} nhắc đến bạn trong phòng",
                    who.as_deref().unwrap_or("Ai đó")
                ));
            }
        }

        other @ (ServerEvent::Members { .. }
        | ServerEvent::Settings(_)
        | ServerEvent::Queue(_)
        | ServerEvent::History(_)
        | ServerEvent::Recommendations(_)) => {
            if let Some(live) = s.rooms.live.as_mut() {
                reduce(live, other);
                relink(s);
            }
        }
    }
}

/// What the socket's worker said.
fn on_socket(s: &mut State, event: Event) {
    let now = Instant::now();
    match event {
        Event::Open => {
            trace(format_args!("socket open"));
            let r = &mut s.rooms;
            r.attempts = 0;
            r.connection = Connection::Connected;
            r.error = None;
            r.ping_sent_at = now_ms() as f64;
            r.send(&ClientEvent::Ping);
            r.next_ping = Some(now + PING_EVERY);
            r.next_heartbeat = Some(now + HEARTBEAT_EVERY);
        }
        Event::Frame(text) => {
            if let Some(event) = protocol::parse_server_event(&text) {
                handle(s, event);
            }
        }
        Event::Closed { code, opened } => {
            trace(format_args!(
                "socket closed (code {code:?}, opened {opened})"
            ));
            let r = &mut s.rooms;
            r.socket = None;
            r.next_ping = None;
            r.next_heartbeat = None;
            r.seek_at = None;
            if code == Some(CLOSE_ROOM_GONE) {
                teardown(s, Some("Phòng đã đóng.".into()));
                return;
            }
            // Refused before it ever opened: the session or the code is not accepted.
            if !opened && !r.ever_joined {
                teardown(
                    s,
                    Some("Không vào được phòng. Hãy thử đăng nhập lại.".into()),
                );
                return;
            }
            r.attempts += 1;
            if r.attempts > MAX_RECONNECT_ATTEMPTS {
                trace(format_args!("connection lost: gives up"));
                teardown(s, Some("Mất kết nối tới phòng. Hãy vào lại.".into()));
                return;
            }
            trace(format_args!(
                "connection lost: attempt {} to come back in {:.1} s",
                r.attempts,
                reconnect_delay(r.attempts).as_secs_f32()
            ));
            r.connection = Connection::Reconnecting;
            r.reconnect_at = Some(now + reconnect_delay(r.attempts));
        }
    }
}

// ---------------------------------------------------------------- what workers made

fn on_outcome(s: &mut State, outcome: Outcome) {
    match outcome {
        Outcome::Rooms(result) => {
            let lobby = &mut s.rooms.lobby;
            lobby.in_flight = false;
            lobby.rooms = match (result, std::mem::take(&mut lobby.rooms)) {
                (Ok(rooms), _) => Load::Ready(rooms),
                // A refresh that fails leaves the list as it was.
                (Err(_), kept @ Load::Ready(_)) => kept,
                (Err(e), _) => Load::Failed(e.message),
            };
        }
        Outcome::Invite(code, result) => {
            if code == s.rooms.invite_code {
                s.rooms.invite = match result {
                    Ok(room) => Load::Ready(room),
                    Err(e) if e.status == 404 => Load::Failed(String::new()),
                    Err(e) => Load::Failed(e.message),
                };
            }
        }
        Outcome::Created(result) => match result {
            Ok(code) => {
                s.rooms.announce = true;
                enter(s, code);
            }
            Err(e) => {
                // One room per host: the server names the room that is already open.
                if let Some(existing) = e.code.as_deref().filter(|_| e.status == 409) {
                    s.toast
                        .show("Bạn đang có một phòng mở — đã đưa bạn về phòng đó.");
                    enter(s, existing.to_owned());
                } else {
                    s.rooms.connection = Connection::Idle;
                    s.rooms.error = Some(e.message);
                }
            }
        },
        Outcome::Ended(result) => match result {
            Ok(()) => {
                teardown(s, None);
                s.toast.show("Đã kết thúc phòng.");
            }
            Err(_) => s.toast.show("Không kết thúc được phòng lúc này."),
        },
        Outcome::Search(query, result) => {
            if query == s.rooms.ui.query {
                s.rooms.ui.results = match result {
                    Ok(tracks) => Load::Ready(tracks),
                    Err(e) => Load::Failed(e.message),
                };
            }
        }
    }
}

// ---------------------------------------------------------------- the lobby, the invite

/// Asks for the open rooms, or the invite's room, when its page is entered; and the lobby again
/// every [`LOBBY_EVERY`] while it is in front.
fn ask_pages(s: &mut State, now: Instant, tx: &mut Tx) {
    let route = s.route.clone();
    let entered = s.rooms.seen_route.as_ref() != Some(&route);
    s.rooms.seen_route = Some(route.clone());
    let api = s.api.clone();
    let live = s.rooms.live.is_some();
    match &route {
        Route::Rooms | Route::Room(_) if entered => {
            // `staleTime: 0`: a page entered asks again.
            s.rooms.lobby.asked = None;
            if let Route::Room(code) = &route {
                let wanted = normalize_room_code(code);
                if !live && !wanted.is_empty() {
                    s.rooms.invite = Load::Loading;
                    s.rooms.invite_code = wanted.clone();
                    s.rooms.run(&api, move |api| {
                        Outcome::Invite(wanted.clone(), api.room(&wanted))
                    });
                }
            }
        }
        _ => {}
    }
    let lobby_shown = matches!(route, Route::Rooms) && !live;
    if lobby_shown && s.window_active {
        let l = &mut s.rooms.lobby;
        let due = match l.asked {
            Some(at) if now.duration_since(at) < LOBBY_EVERY => {
                tx.wake_after(LOBBY_EVERY - now.duration_since(at));
                false
            }
            _ => !l.in_flight,
        };
        if due {
            l.asked = Some(now);
            l.in_flight = true;
            if matches!(l.rooms, Load::Idle) {
                l.rooms = Load::Loading;
            }
            s.rooms.run(&api, |api| Outcome::Rooms(api.rooms()));
        }
    }
}

/// The lobby asks again at once ("Thử lại").
pub fn retry_lobby(s: &mut State) {
    s.rooms.lobby.rooms = Load::Idle;
    s.rooms.lobby.asked = None;
}

// ---------------------------------------------------------------- the room's search

/// The search field was typed in: ask once the typing pauses.
pub fn search_typed(s: &mut State) {
    s.rooms.ui.search_due = Some(Instant::now() + SEARCH_DEBOUNCE);
}

fn ask_search(s: &mut State, now: Instant, tx: &mut Tx) -> bool {
    let Some(due) = s.rooms.ui.search_due else {
        return false;
    };
    if now < due {
        tx.wake_after(due - now);
        return false;
    }
    let ui = &mut s.rooms.ui;
    ui.search_due = None;
    let query = ui.search.text.trim().to_owned();
    if query == ui.query {
        return false;
    }
    ui.query = query.clone();
    if query.chars().count() < MIN_QUERY_LENGTH {
        ui.results = Load::Idle;
        return true;
    }
    ui.results = Load::Loading;
    let api = s.api.clone();
    s.rooms.run(&api, move |api| {
        let result = api.search(&query, 0).map(|page| page.results);
        Outcome::Search(query, result)
    });
    true
}

// ---------------------------------------------------------------- the chat's field

/// The people the message being typed could mean: its "@" under the caret, and who matches it.
pub struct MentionList<'a> {
    pub draft: mentions::MentionDraft,
    pub candidates: Vec<&'a protocol::Member>,
    pub active: usize,
}

/// The list under the message field, while there is one to show (`Composer`): an "@" being
/// typed, someone to offer, and the list not put away with Escape on this very text.
pub fn mention_list(s: &State) -> Option<MentionList<'_>> {
    let live = s.rooms.live.as_ref()?;
    mention_list_of(&s.rooms.ui, &live.members, s.rooms.user_id.as_deref())
}

fn mention_list_of<'a>(
    ui: &RoomUi,
    members: &'a [protocol::Member],
    user: Option<&str>,
) -> Option<MentionList<'a>> {
    if ui.closed_on.as_deref() == Some(ui.draft.text.as_str()) {
        return None;
    }
    let draft = mentions::mention_at(&ui.draft.text, ui.draft.focus)?;
    let candidates = mentions::mention_candidates(members, &draft.query, user, 5);
    if candidates.is_empty() {
        return None;
    }
    let active = ui.picked.min(candidates.len() - 1);
    Some(MentionList {
        draft,
        candidates,
        active,
    })
}

/// Moves the choice in the list by `step`, round the ends.
pub fn move_mention(s: &mut State, step: i32) {
    let Some(list) = mention_list(s) else { return };
    let count = list.candidates.len() as i32;
    let at = (list.active as i32 + step).rem_euclid(count) as usize;
    s.rooms.ui.picked = at;
}

/// Writes the chosen name into the message.
pub fn pick_mention(s: &mut State) {
    let Some(list) = mention_list(s) else { return };
    let name = list.candidates[list.active].name().to_owned();
    pick_mention_named(s, &name);
}

pub fn pick_mention_named(s: &mut State, name: &str) {
    let Some(list) = mention_list(s) else { return };
    let draft = list.draft;
    let ui = &mut s.rooms.ui;
    let (text, caret) = mentions::complete_mention(&ui.draft.text, &draft, ui.draft.focus, name);
    let text: String = text.chars().take(MAX_CHAT_LENGTH).collect();
    let caret = caret.min(text.len());
    ui.draft.replace_text(text);
    ui.draft.set_caret(caret);
    ui.picked = 0;
}

/// Puts the list away until the text changes.
pub fn close_mention(s: &mut State) {
    s.rooms.ui.closed_on = Some(s.rooms.ui.draft.text.clone());
}

/// Sends the message in the field, and empties it (`submit`).
pub fn send_chat(s: &mut State) {
    let text = s.rooms.ui.draft.text.clone();
    if say(s, &text) {
        s.rooms.ui.draft.replace_text("");
        s.rooms.ui.picked = 0;
    }
}

// ---------------------------------------------------------------- poll

/// Runs at the start of a frame: takes what the socket and the workers brought and what the
/// player wrote down, and keeps the timers. Returns whether anything shown changed.
pub fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let mut changed_any = false;
    let now = Instant::now();

    // Signing out ends the session the room knows this member by.
    if s.account.user.is_none() && s.rooms.connection != Connection::Idle {
        teardown(s, None);
        changed_any = true;
    }

    let arrived: Vec<socket::Delivery> = s
        .rooms
        .socket_inbox
        .lock()
        .map(|mut l| std::mem::take(&mut *l))
        .unwrap_or_default();
    for delivery in arrived {
        // What a replaced connection said is not news.
        if s.rooms.socket.as_ref().map(Socket::id) == Some(delivery.link) {
            on_socket(s, delivery.event);
            changed_any = true;
        }
    }

    let outcomes: Vec<Outcome> = s
        .rooms
        .outcomes
        .lock()
        .map(|mut l| std::mem::take(&mut *l))
        .unwrap_or_default();
    for outcome in outcomes {
        on_outcome(s, outcome);
        changed_any = true;
    }

    // What the player did, and what it refused.
    for note in s.playback.take_notes() {
        changed_any = true;
        if s.rooms.live.is_none() {
            continue;
        }
        match note {
            Note::Changed(change, snapshot) => changed(s, change, snapshot),
            Note::Refused(action) => {
                trace(format_args!("says no to {action:?}"));
                s.toast.show(refusal(action));
            }
            Note::Rejoin => resync(s),
        }
    }

    // Back in front after a while behind: timers may have been late, so measure the clock again
    // and catch up (`visibilitychange`).
    if s.window_active && !s.rooms.was_active && s.rooms.connection == Connection::Connected {
        s.rooms.ping_sent_at = now_ms() as f64;
        s.rooms.send(&ClientEvent::Ping);
        follow(s, false);
    }
    s.rooms.was_active = s.window_active;

    changed_any |= timers(s, now, tx);
    ask_pages(s, now, tx);
    changed_any |= ask_search(s, now, tx);
    changed_any |= s.rooms.disarm_if_stale(now);
    if let Some((_, at)) = &s.rooms.ui.armed {
        tx.wake_after(ARMED_FOR.saturating_sub(now.duration_since(*at)));
    }

    // The room's own address, once the room is over, is the lobby (`<Navigate to="/rooms"
    // replace />`).
    changed_any |= leave_address(s);

    // Whether the chat is on screen, for the unread count.
    let showing_chat = s.rooms.live.is_some()
        && matches!(s.route, Route::Rooms | Route::Room(_))
        && (s.rooms.wide() || s.rooms.ui.tab == Tab::Chat);
    if showing_chat != s.rooms.chat_visible {
        s.rooms.chat_visible = showing_chat;
    }
    if showing_chat && s.rooms.unread > 0 {
        s.rooms.unread = 0;
        changed_any = true;
    }

    // The player holds a copy of what the room says about its place in it.
    if s.rooms.live.is_some() {
        let hold = hold_for(&s.rooms);
        if hold.as_ref() != s.playback.held() {
            relink(s);
        }
    }
    changed_any
}

/// Timers: reconnecting, the ping, the host's heartbeat, a settled seek, a follower's drift.
fn timers(s: &mut State, now: Instant, tx: &mut Tx) -> bool {
    let mut changed_any = false;
    let due = |at: &mut Option<Instant>, tx: &mut Tx| -> bool {
        match *at {
            Some(when) if now >= when => {
                *at = None;
                true
            }
            Some(when) => {
                tx.wake_after(when - now);
                false
            }
            None => false,
        }
    };

    if due(&mut s.rooms.reconnect_at, tx) {
        let code = s.rooms.code.clone();
        connect(s, &code);
        changed_any = true;
    }
    if due(&mut s.rooms.next_ping, tx) {
        s.rooms.ping_sent_at = now_ms() as f64;
        s.rooms.send(&ClientEvent::Ping);
        s.rooms.next_ping = Some(now + PING_EVERY);
    }
    if due(&mut s.rooms.next_heartbeat, tx) {
        s.rooms.next_heartbeat = Some(now + HEARTBEAT_EVERY);
        if s.rooms.is_host() {
            let snapshot = s.playback.snapshot();
            if snapshot.track.is_some() {
                report(s, true, &snapshot, false);
            }
        }
    }
    if due(&mut s.rooms.seek_at, tx) {
        let snapshot = s.playback.snapshot();
        report(s, false, &snapshot, true);
    }
    // A follower is looked at now and then, not only when the room speaks: the music may have
    // stalled, or the room moved on while this track was loading.
    if s.rooms.connection == Connection::Connected
        && s.rooms.live.is_some()
        && !s.rooms.detached
        && s.rooms.sharing() == Sharing::Following
    {
        match s.rooms.next_drift {
            Some(when) if now < when => tx.wake_after(when - now),
            _ => {
                s.rooms.next_drift = Some(now + DRIFT_EVERY);
                tx.wake_after(DRIFT_EVERY);
                drift(s);
            }
        }
    } else {
        s.rooms.next_drift = None;
    }
    changed_any
}

/// Brings a follower back when they have drifted from the room, without reloading anything: the
/// same track, playing, past the tolerance (`follow` does the rest when the room speaks).
fn drift(s: &mut State) {
    let Some(live) = &s.rooms.live else { return };
    let (Some(room_track), local) = (&live.playback.track, s.playback.snapshot()) else {
        return;
    };
    let steady = live.playback.is_playing
        && local.playing
        && local.track.as_ref().map(|t| &t.id) == Some(&room_track.id)
        && s.playback.is_playing()
        && !s.playback.is_loading();
    if steady {
        follow(s, false);
    }
}

/// The room's own address, once the room is over, is the lobby.
fn leave_address(s: &mut State) -> bool {
    let live = s.rooms.live.as_ref().map(|l| l.room.code.clone());
    if live.is_some() {
        s.rooms.shown = live;
        return false;
    }
    let Some(shown) = s.rooms.shown.take() else {
        return false;
    };
    if let Route::Room(code) = &s.route
        && normalize_room_code(code) == shown
    {
        s.route = Route::Rooms;
        return true;
    }
    false
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)] // a test sets a field or two of a default form
mod tests {
    use super::protocol::{Member, Person, QueuedTrack, RoomInfo, RoomTrack};
    use super::*;

    fn track(id: &str) -> RoomTrack {
        RoomTrack {
            id: id.into(),
            title: id.into(),
            artist: "A".into(),
            thumbnail: String::new(),
            duration: 200.0,
        }
    }

    fn member(id: &str, name: &str, is_host: bool) -> Member {
        Member {
            person: Person {
                id: id.into(),
                name: name.into(),
                avatar_url: None,
            },
            joined_at: 0.0,
            is_host,
        }
    }

    /// A room hosted by "host", with a guest "g" and one queued track.
    fn rooms_as(user: &str, guests_lead: bool, approval: bool, playing: bool) -> Rooms {
        let room = RoomInfo {
            settings: RoomSettings {
                name: "Phòng".into(),
                is_public: true,
                allow_guest_control: guests_lead,
                require_approval_for_requests: approval,
            },
            code: "AUR-123".into(),
            host_user_id: "host".into(),
            host_name: "Chủ".into(),
            created_at: 0.0,
        };
        Rooms {
            live: Some(RoomState {
                room,
                playback: RoomPlayback {
                    track: Some(track("a")),
                    is_playing: playing,
                    position_sec: 0.0,
                    updated_at: 0.0,
                },
                queue: vec![QueuedTrack {
                    track: track("q"),
                    added_by: None,
                    note: String::new(),
                }],
                history: Vec::new(),
                suggestions: Vec::new(),
                members: vec![
                    member("host", "Chủ", true),
                    member("g", "Khách Thử", false),
                    member("n", "Nga", false),
                ],
                messages: Vec::new(),
            }),
            user_id: Some(user.into()),
            ..Rooms::default()
        }
    }

    #[test]
    fn the_player_is_told_who_leads_who_moves_the_room_on_and_what_comes_next() {
        let host = hold_for(&rooms_as("host", false, true, true)).unwrap();
        assert_eq!((host.leads, host.host, host.room_plays), (true, true, true));
        assert_eq!(host.next.as_ref().map(|t| t.id.as_str()), Some("q"));
        let guest = hold_for(&rooms_as("g", false, true, false)).unwrap();
        assert_eq!(
            (guest.leads, guest.host, guest.room_plays),
            (false, false, false)
        );
        // When the host lets everyone steer, a guest leads, but only the host moves it on.
        let steering = hold_for(&rooms_as("g", true, true, true)).unwrap();
        assert_eq!((steering.leads, steering.host), (true, false));
        // Outside a room there is nothing to hold the player with.
        assert_eq!(hold_for(&Rooms::default()), None);
    }

    #[test]
    fn who_may_send_music_straight_to_the_queue() {
        assert_eq!(
            rooms_as("host", false, true, true).adds_directly(),
            Some(true)
        );
        assert_eq!(
            rooms_as("g", false, true, true).adds_directly(),
            Some(false)
        );
        assert_eq!(
            rooms_as("g", false, false, true).adds_directly(),
            Some(true)
        );
        assert_eq!(rooms_as("g", true, true, true).adds_directly(), Some(true));
        assert_eq!(Rooms::default().adds_directly(), None);
        assert!(rooms_as("host", false, true, true).is_host());
        assert!(!rooms_as("g", false, true, true).is_host());
        assert_eq!(
            rooms_as("g", false, true, true).sharing(),
            Sharing::Following
        );
        assert_eq!(
            rooms_as("host", false, true, true).sharing(),
            Sharing::Leading
        );
        assert_eq!(Rooms::default().sharing(), Sharing::Off);
    }

    #[test]
    fn a_button_for_something_final_is_armed_by_the_first_press_and_does_it_on_the_second() {
        let mut ui = RoomUi::default();
        let now = Instant::now();
        assert!(!ui.confirm(Confirm::End, now));
        assert!(ui.confirm(Confirm::End, now));
        assert!(ui.armed.is_none());
        // Arming another one moves the arming; it is the same press twice that counts.
        assert!(!ui.confirm(Confirm::Transfer("g".into()), now));
        assert!(!ui.confirm(Confirm::End, now));
        assert!(!ui.confirm(Confirm::Transfer("g".into()), now));
        assert!(ui.confirm(Confirm::Transfer("g".into()), now));
    }

    #[test]
    fn an_armed_button_lets_go_after_four_seconds() {
        let mut rooms = Rooms::default();
        let now = Instant::now();
        rooms.ui.armed = Some((Confirm::End, now));
        assert!(!rooms.disarm_if_stale(now + Duration::from_secs(3)));
        assert!(rooms.ui.armed.is_some());
        assert!(rooms.disarm_if_stale(now + ARMED_FOR));
        assert!(rooms.ui.armed.is_none());
    }

    fn typing(text: &str) -> RoomUi {
        let mut ui = RoomUi::default();
        ui.draft = TextEdit::new(text);
        ui.draft.set_caret(text.len());
        ui
    }

    #[test]
    fn typing_an_at_offers_the_people_in_the_room_but_never_oneself() {
        let rooms = rooms_as("g", false, true, true);
        let members = &rooms.live.as_ref().unwrap().members;
        let ui = typing("xin chào @");
        let list = mention_list_of(&ui, members, Some("g")).unwrap();
        let names: Vec<&str> = list.candidates.iter().map(|m| m.name()).collect();
        assert_eq!(names, ["Chủ", "Nga"]);
        let ui = typing("xin chào @ng");
        let list = mention_list_of(&ui, members, Some("g")).unwrap();
        assert_eq!(list.candidates.len(), 1);
        assert_eq!(list.candidates[0].name(), "Nga");
        assert_eq!(list.draft.start, "xin chào ".len());
        // Nothing to offer, or nothing being typed.
        assert!(mention_list_of(&typing("@zzz"), members, Some("g")).is_none());
        assert!(mention_list_of(&typing("chào"), members, Some("g")).is_none());
    }

    #[test]
    fn escape_puts_the_list_away_until_the_text_changes() {
        let rooms = rooms_as("g", false, true, true);
        let members = &rooms.live.as_ref().unwrap().members;
        let mut ui = typing("@n");
        assert!(mention_list_of(&ui, members, Some("g")).is_some());
        ui.closed_on = Some(ui.draft.text.clone());
        assert!(mention_list_of(&ui, members, Some("g")).is_none());
        ui.draft = TextEdit::new("@ng");
        ui.draft.set_caret(3);
        assert!(mention_list_of(&ui, members, Some("g")).is_some());
    }

    #[test]
    fn the_choice_in_the_list_stays_within_it() {
        let rooms = rooms_as("host", false, true, true);
        let members = &rooms.live.as_ref().unwrap().members;
        let mut ui = typing("@");
        ui.picked = 9;
        let list = mention_list_of(&ui, members, Some("host")).unwrap();
        assert_eq!(list.active, list.candidates.len() - 1);
    }

    #[test]
    fn the_lobby_starts_over_when_a_room_is_entered() {
        let mut lobby = Lobby::default();
        lobby.opening = true;
        lobby.name.replace_text("Tối thứ bảy");
        lobby.is_public = false;
        lobby.allow_guest_control = true;
        lobby.require_approval = false;
        lobby.join.replace_text("AUR-123");
        lobby.reset_form();
        assert!(!lobby.opening);
        assert!(lobby.name.text.is_empty() && lobby.join.text.is_empty());
        assert_eq!(
            (
                lobby.is_public,
                lobby.allow_guest_control,
                lobby.require_approval
            ),
            (true, false, true)
        );
    }

    #[test]
    fn what_the_player_refuses_is_said_as_the_web_says_it() {
        assert_eq!(
            refusal(Action::Play),
            "Chỉ chủ phòng đổi được bài. Mở menu của bài hát để gửi nó cho phòng."
        );
        assert_eq!(refusal(Action::Seek), "Chỉ chủ phòng tua được bài.");
        assert_eq!(refusal(Action::Skip), "Chỉ chủ phòng chuyển được bài.");
        assert_eq!(
            refusal(Action::Toggle),
            "Phòng đang tạm dừng. Chủ phòng sẽ phát tiếp."
        );
    }
}
