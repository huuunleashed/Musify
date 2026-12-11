//! The Listen Together wire format (`docs/api-contract.md`, "Listen Together"; the web's
//! `apps/web/src/rooms/protocol.ts`).
//!
//! Everything that arrives from the socket goes through [`parse_server_event`] before the app
//! trusts it: a malformed or unknown message is dropped, never half-applied. Times are epoch
//! milliseconds and positions seconds, held as `f64` as the web holds its numbers.

use serde_json::{Value, json};

use crate::api::Track;

/// A track as the room holds it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RoomTrack {
    pub id: String,
    pub title: String,
    pub artist: String,
    /// Empty when unknown.
    pub thumbnail: String,
    /// Seconds; 0 when unknown.
    pub duration: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Person {
    pub id: String,
    pub name: String,
    pub avatar_url: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Member {
    pub person: Person,
    pub joined_at: f64,
    pub is_host: bool,
}

impl Member {
    pub fn id(&self) -> &str {
        &self.person.id
    }

    pub fn name(&self) -> &str {
        &self.person.name
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct QueuedTrack {
    pub track: RoomTrack,
    pub added_by: Option<Person>,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HistoryEntry {
    pub id: String,
    pub track: RoomTrack,
    pub played_by: Option<Person>,
    pub played_at: f64,
}

/// A track a guest asked for, waiting for the host.
#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    pub id: String,
    pub track: RoomTrack,
    pub note: String,
    pub by: Option<Person>,
    /// Ids of the members who voted for it.
    pub votes: Vec<String>,
    pub created_at: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Author {
    /// Written by the server ("A joined the room").
    System,
    User,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChatMessage {
    pub id: String,
    pub kind: Author,
    pub user: Option<ChatAuthor>,
    pub text: String,
    /// Ids of the members the message is addressed to.
    pub mentions: Vec<String>,
    pub created_at: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChatAuthor {
    pub person: Person,
    pub is_host: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RoomPlayback {
    pub track: Option<RoomTrack>,
    pub is_playing: bool,
    /// Where the track was at `updated_at`.
    pub position_sec: f64,
    /// Server clock, epoch ms.
    pub updated_at: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RoomSettings {
    pub name: String,
    pub is_public: bool,
    /// Everyone may play, pause, seek and skip, not only the host.
    pub allow_guest_control: bool,
    /// Guests' tracks wait for the host's approval instead of joining the queue.
    pub require_approval_for_requests: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RoomInfo {
    pub settings: RoomSettings,
    pub code: String,
    pub host_user_id: String,
    pub host_name: String,
    pub created_at: f64,
}

/// A room as the lobby lists it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RoomSummary {
    pub info: RoomInfo,
    pub member_count: u32,
    pub members_preview: Vec<Person>,
    pub track: Option<RoomTrack>,
    pub is_playing: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RoomSnapshot {
    pub info: RoomInfo,
    pub playback: RoomPlayback,
    pub queue: Vec<QueuedTrack>,
    pub history: Vec<HistoryEntry>,
    pub suggestions: Vec<Suggestion>,
    pub members: Vec<Member>,
    pub messages: Vec<ChatMessage>,
    pub server_now: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RoomSync {
    pub playback: RoomPlayback,
    pub server_now: f64,
    pub sender_id: String,
    pub force_seek: bool,
    pub is_heartbeat: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ServerEvent {
    State(Box<RoomSnapshot>),
    Sync(RoomSync),
    Queue(Vec<QueuedTrack>),
    History(Vec<HistoryEntry>),
    Recommendations(Vec<Suggestion>),
    Members {
        host_user_id: String,
        members: Vec<Member>,
    },
    Settings(RoomSettings),
    Chat(ChatMessage),
    Closed {
        reason: String,
    },
    Error {
        message: String,
        fatal: bool,
    },
    Pong {
        server_now: f64,
    },
}

/// What this listener's player is doing, as the room is told (`PlaybackReport`).
#[derive(Clone, Debug, PartialEq)]
pub struct PlaybackReport {
    pub track: Option<RoomTrack>,
    pub is_playing: bool,
    pub position_sec: f64,
    pub force_seek: bool,
}

/// Anything this client says to the room.
#[derive(Clone, Debug, PartialEq)]
pub enum ClientEvent {
    Ping,
    PlaybackUpdate(PlaybackReport),
    PlaybackHeartbeat(PlaybackReport),
    QueueAdd(RoomTrack),
    QueueAddBatch {
        tracks: Vec<RoomTrack>,
        source_name: String,
        replace: bool,
    },
    QueueRemove(String),
    RecommendAdd {
        track: RoomTrack,
        note: String,
    },
    RecommendVote(String),
    RecommendApprove(String),
    RecommendReject(String),
    ChatSend(String),
    Settings(SettingsPatch),
    HostTransfer(String),
    Close,
}

/// Any of the room's settings; what is `None` is not sent (`Partial<RoomSettings>`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SettingsPatch {
    pub name: Option<String>,
    pub is_public: Option<bool>,
    pub allow_guest_control: Option<bool>,
    pub require_approval_for_requests: Option<bool>,
}

pub const MAX_CHAT_LENGTH: usize = 300;
pub const MAX_NOTE_LENGTH: usize = 120;
pub const MAX_ROOM_NAME_LENGTH: usize = 80;
/// The shared queue holds this many tracks; a longer list is cut to fit.
pub const MAX_QUEUE_LENGTH: usize = 500;
/// The server keeps this many chat lines; so does the client.
pub const MAX_MESSAGES: usize = 80;

fn track_json(track: &RoomTrack) -> Value {
    json!({
        "id": track.id,
        "title": track.title,
        "artist": track.artist,
        "thumbnail": track.thumbnail,
        "duration": track.duration,
    })
}

fn report_json(report: &PlaybackReport) -> Value {
    json!({
        "track": report.track.as_ref().map(track_json),
        "isPlaying": report.is_playing,
        "positionSec": report.position_sec,
        "forceSeek": report.force_seek,
    })
}

impl ClientEvent {
    /// The frame to send: `{ "event": …, "data": … }`.
    pub fn frame(&self) -> String {
        let (event, data) = match self {
            ClientEvent::Ping => ("ping", None),
            ClientEvent::PlaybackUpdate(r) => ("playback:update", Some(report_json(r))),
            ClientEvent::PlaybackHeartbeat(r) => ("playback:heartbeat", Some(report_json(r))),
            ClientEvent::QueueAdd(track) => {
                ("queue:add", Some(json!({ "track": track_json(track) })))
            }
            ClientEvent::QueueAddBatch {
                tracks,
                source_name,
                replace,
            } => (
                "queue:addBatch",
                Some(json!({
                    "tracks": tracks.iter().map(track_json).collect::<Vec<_>>(),
                    "sourceName": source_name,
                    "replace": replace,
                })),
            ),
            ClientEvent::QueueRemove(id) => ("queue:remove", Some(json!({ "trackId": id }))),
            ClientEvent::RecommendAdd { track, note } => (
                "recommend:add",
                Some(json!({ "track": track_json(track), "note": note })),
            ),
            ClientEvent::RecommendVote(id) => {
                ("recommend:vote", Some(json!({ "recommendId": id })))
            }
            ClientEvent::RecommendApprove(id) => {
                ("recommend:approve", Some(json!({ "recommendId": id })))
            }
            ClientEvent::RecommendReject(id) => {
                ("recommend:reject", Some(json!({ "recommendId": id })))
            }
            ClientEvent::ChatSend(text) => ("chat:send", Some(json!({ "text": text }))),
            ClientEvent::Settings(patch) => {
                let mut data = serde_json::Map::new();
                if let Some(name) = &patch.name {
                    data.insert("name".into(), json!(name));
                }
                if let Some(v) = patch.is_public {
                    data.insert("isPublic".into(), json!(v));
                }
                if let Some(v) = patch.allow_guest_control {
                    data.insert("allowGuestControl".into(), json!(v));
                }
                if let Some(v) = patch.require_approval_for_requests {
                    data.insert("requireApprovalForRequests".into(), json!(v));
                }
                ("room:settings", Some(Value::Object(data)))
            }
            ClientEvent::HostTransfer(id) => ("host:transfer", Some(json!({ "targetUserId": id }))),
            ClientEvent::Close => ("room:close", None),
        };
        match data {
            Some(data) => json!({ "event": event, "data": data }),
            None => json!({ "event": event }),
        }
        .to_string()
    }
}

// --- Tracks ------------------------------------------------------------------

pub fn to_room_track(track: &Track) -> RoomTrack {
    RoomTrack {
        id: track.id.clone(),
        title: track.title.clone(),
        artist: track.artist.clone(),
        thumbnail: track.thumbnail.clone().unwrap_or_default(),
        duration: if track.duration.is_finite() {
            track.duration.max(0.0)
        } else {
            0.0
        },
    }
}

pub fn from_room_track(track: &RoomTrack) -> Track {
    Track {
        id: track.id.clone(),
        title: track.title.clone(),
        artist: track.artist.clone(),
        thumbnail: (!track.thumbnail.is_empty()).then(|| track.thumbnail.clone()),
        duration: track.duration.max(0.0),
        rank: None,
    }
}

// --- Room codes --------------------------------------------------------------

/// Brings what someone typed or pasted to the server's form, `AUR-123`: "aur123", "123" and
/// " AUR-123 " all name the same room. Empty when there is nothing usable.
pub fn normalize_room_code(raw: &str) -> String {
    let cleaned: String = raw
        .to_uppercase()
        .chars()
        .filter(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || *c == '-')
        .collect();
    if cleaned.is_empty() {
        return String::new();
    }
    let first_ten = |s: &str| s.chars().take(10).collect::<String>();
    if cleaned.starts_with("AUR-") {
        return first_ten(&cleaned);
    }
    if cleaned.starts_with("AUR") && cleaned.len() == 6 {
        return format!("AUR-{}", &cleaned[3..]);
    }
    if cleaned.len() == 3 && cleaned.chars().all(|c| c.is_ascii_alphanumeric()) {
        return format!("AUR-{cleaned}");
    }
    first_ten(&cleaned)
}

/// The code out of an invite link, or the text itself when it is not a link.
pub fn code_from_invite(text: &str) -> String {
    // `/\/rooms\/([A-Za-z0-9-]+)/`
    let found = text.find("/rooms/").map(|at| {
        text[at + "/rooms/".len()..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
            .collect::<String>()
    });
    match found {
        Some(code) if !code.is_empty() => normalize_room_code(&code),
        _ => normalize_room_code(text),
    }
}

// --- Who may do what ---------------------------------------------------------

/// The part of a room that decides who may do what.
pub struct Rules<'a> {
    pub host_user_id: &'a str,
    pub allow_guest_control: bool,
    pub require_approval_for_requests: bool,
}

impl RoomInfo {
    pub fn rules(&self) -> Rules<'_> {
        Rules {
            host_user_id: &self.host_user_id,
            allow_guest_control: self.settings.allow_guest_control,
            require_approval_for_requests: self.settings.require_approval_for_requests,
        }
    }
}

/// May this member play, pause, seek and skip for the whole room?
pub fn can_control(room: &Rules, user_id: Option<&str>) -> bool {
    user_id.is_some_and(|id| room.host_user_id == id || room.allow_guest_control)
}

/// Does a track this member adds go straight into the queue, or wait for approval?
pub fn adds_directly(room: &Rules, user_id: Option<&str>) -> bool {
    can_control(room, user_id) || !room.require_approval_for_requests
}

// --- Reading what the server sent --------------------------------------------

fn text(value: Option<&Value>, fallback: &str) -> String {
    value.and_then(Value::as_str).unwrap_or(fallback).to_owned()
}

fn number(value: Option<&Value>, fallback: f64) -> f64 {
    value
        .and_then(Value::as_f64)
        .filter(|n| n.is_finite())
        .unwrap_or(fallback)
}

fn flag(value: Option<&Value>) -> bool {
    value.and_then(Value::as_bool) == Some(true)
}

/// Parses each item, dropping the ones that do not hold up.
fn list<T>(value: Option<&Value>, parse: impl Fn(&Value) -> Option<T>) -> Vec<T> {
    value
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(parse).collect())
        .unwrap_or_default()
}

fn id_of(raw: &Value) -> Option<String> {
    raw.get("id")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
}

fn parse_track(raw: Option<&Value>) -> Option<RoomTrack> {
    let raw = raw.filter(|r| r.is_object())?;
    Some(RoomTrack {
        id: id_of(raw)?,
        title: text(raw.get("title"), "Không rõ tên bài hát"),
        artist: text(raw.get("artist"), "Không rõ nghệ sĩ"),
        thumbnail: text(raw.get("thumbnail"), ""),
        duration: number(raw.get("duration"), 0.0).max(0.0),
    })
}

fn parse_person(raw: Option<&Value>) -> Option<Person> {
    let raw = raw.filter(|r| r.is_object())?;
    Some(Person {
        id: id_of(raw)?,
        name: text(raw.get("name"), "Người dùng Musify"),
        avatar_url: raw
            .get("avatarUrl")
            .and_then(Value::as_str)
            .filter(|url| !url.is_empty())
            .map(str::to_owned),
    })
}

fn parse_member(raw: &Value) -> Option<Member> {
    Some(Member {
        person: parse_person(Some(raw))?,
        joined_at: number(raw.get("joinedAt"), 0.0),
        is_host: flag(raw.get("isHost")),
    })
}

fn parse_queued(raw: &Value) -> Option<QueuedTrack> {
    Some(QueuedTrack {
        track: parse_track(Some(raw))?,
        added_by: parse_person(raw.get("addedBy")),
        note: text(raw.get("note"), ""),
    })
}

fn parse_history(raw: &Value) -> Option<HistoryEntry> {
    let id = raw.get("id").and_then(Value::as_str)?.to_owned();
    Some(HistoryEntry {
        id,
        track: parse_track(raw.get("track"))?,
        played_by: parse_person(raw.get("playedBy")),
        played_at: number(raw.get("playedAt"), 0.0),
    })
}

fn parse_suggestion(raw: &Value) -> Option<Suggestion> {
    let id = raw.get("id").and_then(Value::as_str)?.to_owned();
    Some(Suggestion {
        id,
        track: parse_track(raw.get("track"))?,
        note: text(raw.get("note"), ""),
        by: parse_person(raw.get("by")),
        votes: list(raw.get("votes"), |vote| vote.as_str().map(str::to_owned)),
        created_at: number(raw.get("createdAt"), 0.0),
    })
}

fn parse_message(raw: &Value) -> Option<ChatMessage> {
    let id = raw.get("id").and_then(Value::as_str)?.to_owned();
    let body = raw.get("text").and_then(Value::as_str)?.to_owned();
    let person = parse_person(raw.get("user"));
    let user = person.map(|person| ChatAuthor {
        is_host: flag(raw.get("user").and_then(|u| u.get("isHost"))),
        person,
    });
    let kind = if raw.get("type").and_then(Value::as_str) == Some("user") && user.is_some() {
        Author::User
    } else {
        Author::System
    };
    Some(ChatMessage {
        id,
        kind,
        user,
        text: body,
        mentions: list(raw.get("mentions"), id_of),
        created_at: number(raw.get("createdAt"), 0.0),
    })
}

fn parse_playback(raw: Option<&Value>) -> Option<RoomPlayback> {
    let raw = raw.filter(|r| r.is_object())?;
    Some(RoomPlayback {
        track: parse_track(raw.get("track")),
        is_playing: flag(raw.get("isPlaying")),
        position_sec: number(raw.get("positionSec"), 0.0).max(0.0),
        updated_at: number(raw.get("updatedAt"), 0.0),
    })
}

fn parse_settings(raw: &Value) -> Option<RoomSettings> {
    Some(RoomSettings {
        name: raw.get("name").and_then(Value::as_str)?.to_owned(),
        is_public: flag(raw.get("isPublic")),
        allow_guest_control: flag(raw.get("allowGuestControl")),
        require_approval_for_requests: flag(raw.get("requireApprovalForRequests")),
    })
}

fn parse_info(raw: &Value) -> Option<RoomInfo> {
    Some(RoomInfo {
        settings: parse_settings(raw)?,
        code: raw.get("code").and_then(Value::as_str)?.to_owned(),
        host_user_id: raw.get("hostUserId").and_then(Value::as_str)?.to_owned(),
        host_name: text(raw.get("hostName"), "Người dùng Musify"),
        created_at: number(raw.get("createdAt"), 0.0),
    })
}

/// A room from `GET /rooms` or `GET /rooms/:code`.
pub fn parse_summary(raw: &Value) -> Option<RoomSummary> {
    if !raw.is_object() {
        return None;
    }
    Some(RoomSummary {
        info: parse_info(raw)?,
        member_count: number(raw.get("memberCount"), 0.0).max(0.0) as u32,
        members_preview: list(raw.get("membersPreview"), |p| parse_person(Some(p))),
        track: parse_track(raw.get("track")),
        is_playing: flag(raw.get("isPlaying")),
    })
}

pub fn parse_summaries(raw: Option<&Value>) -> Vec<RoomSummary> {
    list(raw, parse_summary)
}

fn parse_snapshot(raw: &Value) -> Option<RoomSnapshot> {
    let info = parse_info(raw)?;
    let playback = parse_playback(raw.get("playback"))?;
    Some(RoomSnapshot {
        info,
        playback,
        queue: list(raw.get("queue"), parse_queued),
        history: list(raw.get("history"), parse_history),
        suggestions: list(raw.get("recommendations"), parse_suggestion),
        members: list(raw.get("members"), parse_member),
        messages: list(raw.get("messages"), parse_message),
        server_now: number(raw.get("serverNow"), 0.0),
    })
}

/// One frame from the socket, or `None` when it is not something this client understands.
pub fn parse_server_event(frame: &str) -> Option<ServerEvent> {
    let message: Value = serde_json::from_str(frame).ok()?;
    let event = message.get("event")?.as_str()?;
    let empty = Value::Object(serde_json::Map::new());
    let data = message
        .get("data")
        .filter(|d| d.is_object())
        .unwrap_or(&empty);
    Some(match event {
        "room:state" => ServerEvent::State(Box::new(parse_snapshot(data)?)),
        "room:sync" => ServerEvent::Sync(RoomSync {
            playback: parse_playback(data.get("playback"))?,
            server_now: number(data.get("serverNow"), 0.0),
            sender_id: text(data.get("senderId"), ""),
            force_seek: flag(data.get("forceSeek")),
            is_heartbeat: flag(data.get("isHeartbeat")),
        }),
        "room:queue" => ServerEvent::Queue(list(data.get("queue"), parse_queued)),
        "room:history" => ServerEvent::History(list(data.get("history"), parse_history)),
        "room:recommendations" => {
            ServerEvent::Recommendations(list(data.get("recommendations"), parse_suggestion))
        }
        "room:members" => ServerEvent::Members {
            host_user_id: data.get("hostUserId").and_then(Value::as_str)?.to_owned(),
            members: list(data.get("members"), parse_member),
        },
        "room:settings" => ServerEvent::Settings(parse_settings(data)?),
        "chat:new" => ServerEvent::Chat(parse_message(data)?),
        "room:closed" => ServerEvent::Closed {
            reason: text(data.get("reason"), "Chủ phòng đã kết thúc phòng."),
        },
        "room:error" => ServerEvent::Error {
            message: text(data.get("message"), "Đã xảy ra lỗi trong phòng."),
            fatal: flag(data.get("fatal")),
        },
        "pong" => ServerEvent::Pong {
            server_now: number(data.get("serverNow"), 0.0),
        },
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track_json() -> Value {
        json!({ "id": "abc", "title": "Bài", "artist": "Ca sĩ", "thumbnail": "https://i/x.jpg", "duration": 200 })
    }

    fn room_track() -> RoomTrack {
        RoomTrack {
            id: "abc".into(),
            title: "Bài".into(),
            artist: "Ca sĩ".into(),
            thumbnail: "https://i/x.jpg".into(),
            duration: 200.0,
        }
    }

    fn frame(event: &str, data: Value) -> String {
        json!({ "event": event, "data": data }).to_string()
    }

    #[test]
    fn accepts_the_ways_people_type_a_code() {
        assert_eq!(normalize_room_code("AUR-839"), "AUR-839");
        assert_eq!(normalize_room_code(" aur-839 "), "AUR-839");
        assert_eq!(normalize_room_code("aur839"), "AUR-839");
        assert_eq!(normalize_room_code("839"), "AUR-839");
        assert_eq!(normalize_room_code("k7x"), "AUR-K7X");
    }

    #[test]
    fn gives_nothing_for_nothing() {
        assert_eq!(normalize_room_code(""), "");
        assert_eq!(normalize_room_code(" ?! "), "");
    }

    #[test]
    fn reads_the_code_out_of_an_invite_link() {
        assert_eq!(
            code_from_invite("http://localhost:3100/rooms/AUR-123"),
            "AUR-123"
        );
        assert_eq!(
            code_from_invite("https://example.test/rooms/aur-9k2?x=1"),
            "AUR-9K2"
        );
        assert_eq!(code_from_invite("AUR-555"), "AUR-555");
    }

    #[test]
    fn a_track_survives_the_trip_to_the_room_and_back() {
        let own = Track {
            id: "abc".into(),
            title: "Bài".into(),
            artist: "Ca sĩ".into(),
            thumbnail: Some("https://i/x.jpg".into()),
            duration: 200.0,
            rank: None,
        };
        assert_eq!(from_room_track(&to_room_track(&own)), own);
        // Unknowns are the wire's empty string and zero, and come back as they were.
        let unknown = Track {
            thumbnail: None,
            duration: 0.0,
            ..own
        };
        let wire = to_room_track(&unknown);
        assert_eq!((wire.thumbnail.as_str(), wire.duration), ("", 0.0));
        assert_eq!(from_room_track(&wire), unknown);
    }

    fn rules(host: &str, guests: bool, approval: bool) -> RoomInfo {
        RoomInfo {
            settings: RoomSettings {
                allow_guest_control: guests,
                require_approval_for_requests: approval,
                ..RoomSettings::default()
            },
            host_user_id: host.into(),
            ..RoomInfo::default()
        }
    }

    #[test]
    fn only_the_host_controls_by_default_and_everyone_when_allowed() {
        let room = rules("host", false, true);
        assert!(can_control(&room.rules(), Some("host")));
        assert!(!can_control(&room.rules(), Some("guest")));
        assert!(!can_control(&room.rules(), None));
        assert!(can_control(
            &rules("host", true, true).rules(),
            Some("guest")
        ));
    }

    #[test]
    fn a_guest_track_goes_to_the_queue_only_when_no_approval_is_needed() {
        let room = rules("host", false, true);
        assert!(!adds_directly(&room.rules(), Some("guest")));
        assert!(adds_directly(&room.rules(), Some("host")));
        assert!(adds_directly(
            &rules("host", false, false).rules(),
            Some("guest")
        ));
        assert!(adds_directly(
            &rules("host", true, true).rules(),
            Some("guest")
        ));
    }

    fn snapshot() -> Value {
        json!({
            "code": "AUR-123", "name": "Phòng thử", "isPublic": true,
            "allowGuestControl": false, "requireApprovalForRequests": true,
            "hostUserId": "host", "hostName": "Chủ", "hostAvatarUrl": null, "createdAt": 1000,
            "playback": { "track": track_json(), "isPlaying": true, "positionSec": 12.5, "updatedAt": 2000 },
            "queue": [{
                "id": "q1", "title": "Bài", "artist": "Ca sĩ", "thumbnail": "", "duration": 200,
                "addedBy": { "id": "g", "name": "Khách", "avatarUrl": null }, "addedAt": 1
            }],
            "history": [{ "id": "h1", "track": track_json(), "playedBy": { "id": "host", "name": "Chủ" }, "playedAt": 5 }],
            "recommendations": [{
                "id": "r1", "track": track_json(), "note": "nghe thử",
                "by": { "id": "g", "name": "Khách" }, "votes": ["g", 7], "voteCount": 1, "createdAt": 9
            }],
            "members": [{ "id": "host", "name": "Chủ", "avatarUrl": null, "joinedAt": 1, "isHost": true }],
            "messages": [{ "id": "m1", "type": "system", "user": null, "text": "Chủ đã tạo phòng.", "createdAt": 1 }],
            "serverNow": 3000
        })
    }

    #[test]
    fn reads_a_full_snapshot() {
        let Some(ServerEvent::State(s)) = parse_server_event(&frame("room:state", snapshot()))
        else {
            panic!("not a snapshot");
        };
        assert_eq!(s.info.code, "AUR-123");
        assert_eq!(
            s.playback,
            RoomPlayback {
                track: Some(room_track()),
                is_playing: true,
                position_sec: 12.5,
                updated_at: 2000.0
            }
        );
        assert_eq!(s.queue[0].track.id, "q1");
        assert_eq!(s.queue[0].note, "");
        assert_eq!(
            s.queue[0].added_by.as_ref().map(|p| p.id.as_str()),
            Some("g")
        );
        // A vote that is not an id is dropped.
        assert_eq!(s.suggestions[0].votes, vec!["g".to_owned()]);
        assert!(s.members[0].is_host);
        assert_eq!(s.server_now, 3000.0);
        assert_eq!(s.messages[0].kind, Author::System);
    }

    #[test]
    fn refuses_a_snapshot_without_the_essentials() {
        let mut no_code = snapshot();
        no_code.as_object_mut().unwrap().remove("code");
        assert_eq!(parse_server_event(&frame("room:state", no_code)), None);
        let mut bad_playback = snapshot();
        bad_playback["playback"] = json!("x");
        assert_eq!(parse_server_event(&frame("room:state", bad_playback)), None);
    }

    #[test]
    fn drops_list_items_that_do_not_hold_up_and_keeps_the_rest() {
        let event = parse_server_event(&frame(
            "room:queue",
            json!({ "queue": [{ "title": "no id" }, null, { "id": "ok", "title": "T" }] }),
        ));
        let Some(ServerEvent::Queue(queue)) = event else {
            panic!("not a queue");
        };
        assert_eq!(queue.len(), 1);
        assert_eq!(queue[0].track.id, "ok");
        // What the server left out reads as what the web reads it as.
        assert_eq!(queue[0].track.artist, "Không rõ nghệ sĩ");
    }

    #[test]
    fn reads_a_sync_and_defaults_its_flags() {
        let event = parse_server_event(&frame(
            "room:sync",
            json!({ "playback": { "track": null, "isPlaying": false, "positionSec": -4 }, "senderId": "host" }),
        ));
        assert_eq!(
            event,
            Some(ServerEvent::Sync(RoomSync {
                playback: RoomPlayback::default(),
                server_now: 0.0,
                sender_id: "host".into(),
                force_seek: false,
                is_heartbeat: false,
            }))
        );
    }

    #[test]
    fn keeps_who_a_chat_line_is_addressed_to() {
        let event = parse_server_event(&frame(
            "chat:new",
            json!({
                "id": "m2", "type": "user",
                "user": { "id": "g", "name": "Khách", "avatarUrl": null, "isHost": false },
                "text": "@Chủ ơi", "mentions": [{ "id": "host", "name": "Chủ" }], "createdAt": 4
            }),
        ));
        let Some(ServerEvent::Chat(line)) = event else {
            panic!("not a chat line");
        };
        assert_eq!(line.kind, Author::User);
        assert_eq!(line.mentions, vec!["host".to_owned()]);
    }

    #[test]
    fn a_user_line_with_no_author_is_a_system_line() {
        let event = parse_server_event(&frame(
            "chat:new",
            json!({ "id": "m3", "type": "user", "text": "x", "createdAt": 1 }),
        ));
        let Some(ServerEvent::Chat(line)) = event else {
            panic!("not a chat line");
        };
        assert_eq!((line.kind, line.user), (Author::System, None));
    }

    #[test]
    fn only_an_explicit_fatal_error_is_fatal() {
        assert_eq!(
            parse_server_event(&frame(
                "room:error",
                json!({ "message": "Đầy", "fatal": true })
            )),
            Some(ServerEvent::Error {
                message: "Đầy".into(),
                fatal: true
            })
        );
        assert_eq!(
            parse_server_event(&frame("room:error", json!({ "message": "Chậm lại" }))),
            Some(ServerEvent::Error {
                message: "Chậm lại".into(),
                fatal: false
            })
        );
    }

    #[test]
    fn ignores_what_it_does_not_understand() {
        assert_eq!(parse_server_event("not json"), None);
        assert_eq!(parse_server_event("42"), None);
        assert_eq!(
            parse_server_event(&frame("room:fireworks", json!({}))),
            None
        );
        assert_eq!(
            parse_server_event(&frame("room:members", json!({ "members": [] }))),
            None
        );
    }

    #[test]
    fn reads_a_lobby_row_and_refuses_what_is_not_a_room() {
        let summary = parse_summary(&json!({
            "code": "AUR-777", "name": "Tối thứ sáu", "isPublic": true,
            "allowGuestControl": true, "requireApprovalForRequests": false,
            "hostUserId": "host", "hostName": "Chủ", "memberCount": 3,
            "membersPreview": [{ "id": "host", "name": "Chủ", "avatarUrl": null }],
            "track": null, "isPlaying": false, "createdAt": 1
        }))
        .unwrap();
        assert_eq!(
            (
                summary.info.code.as_str(),
                summary.member_count,
                summary.track
            ),
            ("AUR-777", 3, None)
        );
        assert_eq!(parse_summary(&Value::Null), None);
        assert_eq!(parse_summary(&json!({ "name": "x" })), None);
    }

    #[test]
    fn what_the_client_says_is_the_frame_the_server_reads() {
        let frame: Value = serde_json::from_str(
            &ClientEvent::PlaybackUpdate(PlaybackReport {
                track: Some(room_track()),
                is_playing: true,
                position_sec: 1.5,
                force_seek: true,
            })
            .frame(),
        )
        .unwrap();
        assert_eq!(frame["event"], "playback:update");
        assert_eq!(frame["data"]["track"]["id"], "abc");
        assert_eq!(frame["data"]["forceSeek"], true);
        let silent: Value = serde_json::from_str(
            &ClientEvent::PlaybackHeartbeat(PlaybackReport {
                track: None,
                is_playing: false,
                position_sec: 0.0,
                force_seek: false,
            })
            .frame(),
        )
        .unwrap();
        assert_eq!(silent["data"]["track"], Value::Null);
        let ping: Value = serde_json::from_str(&ClientEvent::Ping.frame()).unwrap();
        assert_eq!(ping, json!({ "event": "ping" }));
        // Only the settings that changed are sent.
        let patch: Value = serde_json::from_str(
            &ClientEvent::Settings(SettingsPatch {
                is_public: Some(false),
                ..SettingsPatch::default()
            })
            .frame(),
        )
        .unwrap();
        assert_eq!(patch["data"], json!({ "isPublic": false }));
        let batch: Value = serde_json::from_str(
            &ClientEvent::QueueAddBatch {
                tracks: vec![room_track()],
                source_name: "Yêu thích".into(),
                replace: false,
            }
            .frame(),
        )
        .unwrap();
        assert_eq!(batch["data"]["sourceName"], "Yêu thích");
        assert_eq!(batch["data"]["tracks"][0]["duration"], 200.0);
    }
}
