//! Musify Conclude (`apps/web/src/features/conclude/ConcludePage.tsx`): a story of a month or a
//! year of listening, told on a deck of cards. This is the page's state and what it does:
//! which period it is of, where its plays come from, the card in front, the poster to save or
//! copy. The numbers are `report`, the server's side `data`, the motion `motion`, the periods
//! `periods`, the poster's arithmetic `poster`; the page itself is `views/conclude/`.
//!
//! The report is made on a worker (the plays of a year are a lot to sort), from the server's
//! record of a signed-in listener's plays, which covers every device, or from this device's play
//! log; an admin's preview is the server's own summary of one account's year. What the page
//! shows of a report is a deck of [`Slide`]s.

pub mod data;
pub mod motion;
pub mod periods;
pub mod poster;
pub mod report;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use rune::{ClipboardContent, ClipboardImage, Color, FileDialogOptions, Key, KeyEvent, Latest};
use rune::{Tx, Waker};

use crate::api::{Api, Track};
use crate::app::{Load, Route, State};
use crate::art::Size;
use crate::browse::now_ms;
use crate::library::play_log::Log;
use motion::Wheel;
use periods::{Period, Zone};
use report::{PERSONA_MIN_PLAYS, Report, build_report};

/// The page's address: `/conclude?p=2026-11`, or an admin's `?user=…&p=2026` preview.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct At {
    /// `None` is what the season offers (`concludeSeason`), else last month.
    pub period: Option<Period>,
    /// An admin's preview of this account's year.
    pub preview: Option<String>,
}

impl At {
    pub fn own(period: Option<Period>) -> At {
        At {
            period,
            preview: None,
        }
    }

    pub fn preview(user: String, year: i32) -> At {
        At {
            period: Some(Period::Year(year)),
            preview: Some(user),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// This device's play log.
    Device,
    /// Every play the account has, on every device.
    Server,
}

/// A page of the story.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Intro,
    Empty,
    Minutes,
    Opener,
    TopTrack,
    TopTracks,
    Artists,
    Rhythm,
    Timeline,
    Discover,
    Persona,
    Share,
}

/// The two lights behind the deck while a page is in front.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Colors {
    /// The cover's own (`--art-1`, `--art-2`).
    Art,
    Warm,
    Cool,
    Dusk,
    /// The persona's.
    Persona,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slide {
    pub kind: Kind,
    pub label: &'static str,
    pub colors: Colors,
}

/// The pages a report has, in order (`slidesFor`): a page appears only where there is something
/// to say on it.
pub fn slides_for(report: &Report) -> Vec<Slide> {
    let slide = |kind, label, colors| Slide {
        kind,
        label,
        colors,
    };
    let intro = slide(Kind::Intro, "Mở đầu", Colors::Persona);
    if report.plays == 0 {
        return vec![intro, slide(Kind::Empty, "Chưa có dữ liệu", Colors::Cool)];
    }
    let mut slides = vec![intro, slide(Kind::Minutes, "Số phút", Colors::Art)];
    if report.opener.is_some() {
        slides.push(slide(Kind::Opener, "Bài mở màn", Colors::Warm));
    }
    if !report.top_tracks.is_empty() {
        slides.push(slide(Kind::TopTrack, "Bài hát hàng đầu", Colors::Art));
    }
    if report.top_tracks.len() > 1 {
        slides.push(slide(Kind::TopTracks, "Nghe nhiều nhất", Colors::Dusk));
    }
    if !report.top_artists.is_empty() {
        slides.push(slide(Kind::Artists, "Nghệ sĩ", Colors::Cool));
    }
    slides.push(slide(Kind::Rhythm, "Nhịp nghe", Colors::Dusk));
    slides.push(slide(Kind::Timeline, "Theo thời gian", Colors::Warm));
    if report.discoveries.is_some()
        || report.longest_session.is_some()
        || report.on_repeat.is_some()
    {
        slides.push(slide(Kind::Discover, "Khám phá", Colors::Cool));
    }
    if report.plays >= PERSONA_MIN_PLAYS {
        slides.push(slide(Kind::Persona, "Bạn là", Colors::Persona));
    }
    slides.push(slide(Kind::Share, "Chia sẻ", Colors::Art));
    slides
}

/// Everything the deck is made of.
pub struct Story {
    pub report: Report,
    pub source: Source,
    /// Whose it is, in an admin's preview.
    pub owner: Option<String>,
    /// When this device's log began, for a story told from it.
    pub since: Option<i64>,
    pub slides: Vec<Slide>,
}

impl Story {
    fn new(report: Report, source: Source, owner: Option<String>, since: Option<i64>) -> Story {
        Story {
            slides: slides_for(&report),
            report,
            source,
            owner,
            since,
        }
    }

    /// Whether the last page offers the other level's Conclude: not in a preview.
    pub fn can_pick(&self) -> bool {
        self.owner.is_none()
    }
}

/// What a story was asked for, so it is asked again only when that changes.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Asked {
    at: At,
    /// The signed-in account; its plays are the story's.
    user: Option<String>,
}

type Fetched = (Asked, Result<Story, String>);

/// What the poster's workers hand back.
enum Done {
    Png(Goal, Result<Vec<u8>, String>),
    Written(Result<(), String>),
}

/// What the poster is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goal {
    /// "Lưu ảnh": a file the listener names.
    Save,
    /// "Sao chép ảnh": the clipboard.
    Copy,
}

/// Where the poster is: drawn off to the side of the window and read back, then made a PNG.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Poster {
    #[default]
    Idle,
    /// Mounted, waiting to be read back.
    Drawing(Goal),
    /// Read back; being made a PNG on a worker.
    Encoding(Goal),
}

/// How long after a page comes to the front the page keeps being drawn: the figures counting
/// up, the bars growing, the lights turning.
const ANIMATED_FOR: f64 = (motion::SETTLES_BY + 0.1) as f64;

#[derive(Default)]
pub struct Conclude {
    asked: Option<Asked>,
    pub story: Load<Story>,
    /// The page in front.
    pub index: usize,
    /// Pages that have been in front: they show their figures whole.
    visited: Vec<bool>,
    /// When the front page came to the front, on the window's clock.
    moved_at: f64,
    /// The window's clock as of the last frame, and its scale.
    pub now: f64,
    pub scale: f32,
    /// How far a drag has carried the deck, in cards, and when it began.
    pub drag: f32,
    drag_began: f64,
    wheel: Wheel,
    /// The hour or the bar a pointer is on, for the figures beside them.
    pub picked_hour: Option<usize>,
    pub picked_bar: Option<usize>,
    /// The list of periods under the picker is open.
    pub choices_open: bool,
    lights: Lights,
    /// The cover's two colours, from the top track's picture once it is in.
    pub art: Option<[Color; 2]>,
    art_for: Option<String>,
    pub poster: Poster,
    /// Whether the page was open at the last poll.
    open: bool,
    fetch: Latest<Fetched>,
    inbox: Arc<Mutex<Vec<Done>>>,
    waker: Option<Waker>,
}

/// The lights turning from one pair of colours to another.
#[derive(Clone, Copy, Default)]
struct Lights {
    from: [[f32; 4]; 2],
    to: [[f32; 4]; 2],
    at: f64,
}

fn rgba(c: Color) -> [f32; 4] {
    [c.r, c.g, c.b, c.a]
}

fn color(c: [f32; 4]) -> Color {
    Color {
        r: c[0],
        g: c[1],
        b: c[2],
        a: c[3],
    }
}

impl Conclude {
    pub fn setup(&mut self, waker: Waker) {
        self.fetch.set_waker(waker.clone());
        self.waker = Some(waker);
    }

    pub fn story(&self) -> Option<&Story> {
        self.story.ready()
    }

    /// The pages' count, once there is a story.
    pub fn count(&self) -> usize {
        self.story().map_or(0, |s| s.slides.len())
    }

    /// Seconds since page `index` came to the front, for its motion: 0 for one not yet seen,
    /// and infinity (done) for one that was, or while motion is reduced.
    pub fn since(&self, index: usize, reduced: bool) -> f32 {
        if reduced {
            f32::INFINITY
        } else if index == self.index {
            (self.now - self.moved_at).max(0.0) as f32
        } else if self.visited.get(index) == Some(&true) {
            f32::INFINITY
        } else {
            0.0
        }
    }

    /// The colour of a slide's two lights.
    pub fn colors_of(&self, slide: &Slide, report: &Report) -> [Color; 2] {
        let hex = |pair: [&str; 2]| pair.map(crate::browse::parse_hex_color);
        match slide.colors {
            Colors::Art => self.art.unwrap_or_else(|| {
                let [a, b, ..] = crate::theme::resting_aurora();
                [a, b]
            }),
            Colors::Warm => hex(["#f59e0b", "#fb7185"]),
            Colors::Cool => hex(["#2dd4bf", "#38bdf8"]),
            Colors::Dusk => hex(["#818cf8", "#f472b6"]),
            Colors::Persona => hex(report.persona.colors),
        }
    }

    /// The lights as they are now, part way through turning to the front page's.
    pub fn lights_now(&self, reduced: bool) -> [Color; 2] {
        let k = if reduced {
            1.0
        } else {
            motion::ease_out_soft(
                ((self.now - self.lights.at) as f32 / motion::LIGHTS_SECONDS).clamp(0.0, 1.0),
            )
        };
        [0, 1].map(|i| color(motion::mix(self.lights.from[i], self.lights.to[i], k)))
    }

    fn aim_lights(&mut self) {
        let Some(story) = self.story.ready() else {
            return;
        };
        let Some(slide) = story.slides.get(self.index) else {
            return;
        };
        let to = self.colors_of(slide, &story.report).map(rgba);
        let from = self.lights_now(false).map(rgba);
        self.lights = Lights {
            from,
            to,
            at: self.now,
        };
    }

    /// Turns to page `to` (clamped), by key, wheel, swipe, arrow or dot.
    pub fn go(&mut self, to: usize) {
        let last = self.count().saturating_sub(1);
        let to = to.min(last);
        if to == self.index {
            return;
        }
        if let Some(seen) = self.visited.get_mut(self.index) {
            *seen = true;
        }
        self.index = to;
        self.moved_at = self.now;
        self.picked_hour = None;
        self.picked_bar = None;
        self.aim_lights();
    }

    pub fn step(&mut self, by: i32) {
        self.go((self.index as i64 + i64::from(by)).max(0) as usize);
    }

    /// One wheel event: forward is next (`delta` points, positive when the content would move
    /// down).
    pub fn wheel(&mut self, delta: f32) {
        // Content moving up is the page turning forward, as scrolling down is.
        if let Some(step) = self.wheel.turn(-delta, self.now) {
            self.step(step);
        }
    }

    /// A drag begins.
    pub fn begin_drag(&mut self) {
        self.drag_began = self.now;
    }

    /// A finger or a pointer drags: the deck follows by `cards`.
    pub fn follow(&mut self, cards: f32) {
        self.drag = cards;
    }

    /// The drag ends after carrying the pointer `dx` points.
    pub fn end_drag(&mut self, dx: f32) {
        let millis = ((self.now - self.drag_began) * 1000.0) as f32;
        self.release(dx, millis);
    }

    /// When the front page came to the front, on the window's clock.
    pub fn moved_at(&self) -> f64 {
        self.moved_at
    }

    /// The drag ends: it turns the page if it went far enough or fast enough.
    pub fn release(&mut self, dx: f32, millis: f32) {
        if motion::swipes(dx, millis) {
            self.step(if dx < 0.0 { 1 } else { -1 });
        }
        self.drag = 0.0;
    }

    /// What the top of the deck wants the aurora to follow while nothing plays: the top
    /// track's picture (`usePageArt`).
    pub fn page_art(&self) -> Option<String> {
        self.story()?
            .report
            .top_tracks
            .first()
            .and_then(|t| t.track.thumbnail.clone())
    }

    /// Whether the poster is being made.
    pub fn making_poster(&self) -> bool {
        self.poster != Poster::Idle
    }

    /// Runs `work` on a worker; what it makes comes back through `poll`.
    fn run(&self, work: impl FnOnce() -> Done + Send + 'static) {
        let (inbox, waker) = (self.inbox.clone(), self.waker.clone());
        let _ = rune::task::spawn("musify-conclude", move || {
            let done = work();
            if let Ok(mut list) = inbox.lock() {
                list.push(done);
            }
            if let Some(wake) = &waker {
                wake();
            }
        });
    }
}

// ---------------------------------------------------------------- asking

/// The story of `period` from this device's log, and when the log began.
fn device_story(log: &Log, period: Period, zone: Zone) -> Story {
    let plays = log.between(None, None);
    let report = build_report(&plays, period, None, zone);
    Story::new(report, Source::Device, None, log.first_at())
}

/// The listener's own: from the server when signed in (every device), else this device. A
/// server that cannot answer leaves the device's own, as the web's page does.
fn own_story(api: &Api, log: &Log, period: Period, signed_in: bool, zone: Zone) -> Story {
    if signed_in {
        let (from, _) = periods::range(periods::previous(period), zone);
        let (_, to) = periods::range(period, zone);
        match api.me_plays(from, to) {
            Ok(server) => {
                let report = build_report(&server.plays, period, Some(&server.earlier), zone);
                return Story::new(report, Source::Server, None, None);
            }
            Err(e) => eprintln!("musify: conclude: no plays from the server: {}", e.message),
        }
    }
    device_story(log, period, zone)
}

/// An admin's preview of one account's year, the server's own summary.
fn preview_story(api: &Api, user: &str, year: i32) -> Result<Story, String> {
    let raw = api
        .admin_conclude_preview(year, user)
        .map_err(|e| e.message)?;
    let report = data::from_server_report(&raw)
        .ok_or_else(|| "Máy chủ trả lời không đọc được.".to_owned())?;
    let name = raw
        .get("user")
        .and_then(|u| u.get("fullName"))
        .and_then(|n| n.as_str())
        .filter(|n| !n.is_empty())
        .unwrap_or("Người dùng")
        .to_owned();
    Ok(Story::new(report, Source::Server, Some(name), None))
}

fn ask(s: &mut State, asked: Asked) {
    let api = s.api.clone();
    let now = now_ms();
    let c = &mut s.conclude;
    // The period on show stays while the same one is read again (the page was opened again),
    // as a cached query does; another period shows a placeholder until it is in.
    let kept = match (&c.story, &c.asked) {
        (Load::Ready(_), Some(before)) => before.at == asked.at && before.user == asked.user,
        _ => false,
    };
    if !kept {
        c.story = Load::Loading;
    }
    c.asked = Some(asked.clone());
    let admin = crate::admin::is_admin(s);
    let log = s.library.play_log.snapshot();
    let signed_in = s.account.user.is_some();
    let zone = Zone::Local;
    let previewing = asked.at.preview.clone().filter(|_| admin);
    let period = asked
        .at
        .period
        .unwrap_or_else(|| periods::default_period(now, zone));
    s.conclude.fetch.request(
        (api, log, asked, previewing, period, signed_in),
        move |(api, log, asked, previewing, period, signed_in)| {
            let story = match previewing {
                Some(user) => preview_story(&api, &user, periods::year_of(period)),
                None => Ok(own_story(&api, &log, period, signed_in, zone)),
            };
            (asked, story)
        },
    );
}

/// The period the page is of: the address's, else the season's (`concludeSeason`) or last
/// month's.
pub fn current_period(s: &State) -> Period {
    match &s.route {
        Route::Conclude(at) => at.period,
        _ => None,
    }
    .unwrap_or_else(|| periods::default_period(now_ms(), Zone::Local))
}

/// "Thử lại": asks again.
pub fn retry(s: &mut State) {
    s.conclude.asked = None;
    s.conclude.story = Load::Idle;
}

/// The story arrived: the deck starts again from its first page, and its pictures are asked for.
fn arrived(s: &mut State, asked: Asked, result: Result<Story, String>) {
    // Not what the page is asking for now (another period was chosen meanwhile).
    if s.conclude.asked.as_ref() != Some(&asked) {
        return;
    }
    let api = s.api.clone();
    match result {
        Err(message) => s.conclude.story = Load::Failed(message),
        Ok(story) => {
            let report = &story.report;
            let big = report
                .opener
                .iter()
                .map(|p| p.track.thumbnail.clone())
                .chain(report.top_tracks.first().map(|t| t.track.thumbnail.clone()))
                .chain(report.top_artists.first().map(|a| a.thumbnail.clone()));
            let big: Vec<Option<String>> = big.collect();
            let small: Vec<Option<String>> = report
                .closer
                .iter()
                .map(|p| p.track.thumbnail.clone())
                .chain(report.on_repeat.iter().map(|r| r.track.thumbnail.clone()))
                .chain(report.top_tracks.iter().map(|t| t.track.thumbnail.clone()))
                .chain(report.top_artists.iter().map(|a| a.thumbnail.clone()))
                .collect();
            for url in big {
                s.art.want(&api, url.as_deref(), Size::Cover);
            }
            for url in small {
                s.art.want(&api, url.as_deref(), Size::Thumb);
            }
            let c = &mut s.conclude;
            c.visited = vec![false; story.slides.len()];
            c.index = 0;
            c.moved_at = c.now;
            c.picked_hour = None;
            c.picked_bar = None;
            c.art = None;
            c.art_for = None;
            c.story = Load::Ready(story);
            c.lights = Lights::default();
            c.aim_lights();
            // The first page's lights are there at once, not turning from nothing.
            c.lights.from = c.lights.to;
        }
    }
}

// ---------------------------------------------------------------- moving between pages of it

/// The Conclude of `period` for the page already open: no new place in the history, as the web
/// replaces its address (`setParams(…, { replace: true })`).
pub fn pick(s: &mut State, period: Period) {
    let preview = match &s.route {
        Route::Conclude(at) => at.preview.clone(),
        _ => None,
    };
    s.route = Route::Conclude(At {
        period: Some(period),
        preview,
    });
    s.conclude.choices_open = false;
}

/// Opens the page: for a notice's year, a link, or an admin's preview.
pub fn open(s: &mut State, at: At) {
    s.visit(Route::Conclude(at));
}

/// Plays tracks the story names; asks to sign in first where listening needs an account.
pub fn play(s: &mut State, tracks: Vec<Track>) {
    s.play_tracks(tracks, 0);
}

// ---------------------------------------------------------------- the poster

/// "Lưu ảnh" and "Sao chép ảnh": the poster is mounted off to the side for a frame, read back by
/// Rune, made a PNG, then saved where the listener says or put on the clipboard.
pub fn make_poster(s: &mut State, goal: Goal, tx: &mut Tx) {
    if s.conclude.making_poster() || s.conclude.story().is_none() {
        return;
    }
    s.conclude.poster = Poster::Drawing(goal);
    s.conclude.scale = tx.scale();
    tx.capture_subtree(
        poster::KEY,
        move |s: &mut State, result: Result<rune::Pixels, String>, _: &mut Tx| match result {
            Ok(pixels) => {
                s.conclude.poster = Poster::Encoding(goal);
                s.conclude.run(move || {
                    let made = pixels
                        .to_rgba()
                        .ok_or_else(|| "Không tạo được ảnh.".to_owned())
                        .and_then(|(w, h, rgba)| poster::encode(w, h, rgba));
                    Done::Png(goal, made)
                });
            }
            Err(e) => {
                eprintln!("musify: conclude: no poster: {e}");
                s.conclude.poster = Poster::Idle;
                s.toast.show("Không tạo được ảnh.");
            }
        },
    );
}

fn save_dialog(s: &mut State, png: Vec<u8>, tx: &mut Tx) {
    let Some(period) = s.conclude.story().map(|st| st.report.period) else {
        return;
    };
    let options = FileDialogOptions {
        title: "Lưu ảnh Conclude".into(),
        file_name: Some(poster::file_name(period)),
        ..FileDialogOptions::default()
    }
    .filter("Ảnh PNG", &["png"]);
    tx.save_file(
        options,
        move |s: &mut State, result, _: &mut Tx| match result {
            Ok(Some(path)) => s.conclude.run(move || {
                Done::Written(
                    std::fs::write(&path, &png).map_err(|e| format!("Không lưu được ảnh: {e}")),
                )
            }),
            Ok(None) => {}
            Err(e) => {
                eprintln!("musify: no file dialog: {e}");
                s.toast.show("Không mở được hộp lưu tệp.");
            }
        },
    );
}

fn copy_png(png: &[u8], tx: &mut Tx) {
    let Some(image) = ClipboardImage::from_png(png.to_vec()) else {
        return;
    };
    tx.copy_rich_then(
        ClipboardContent::new("").with_image(image),
        |s: &mut State, result, _: &mut Tx| {
            s.toast.show(match result {
                Ok(()) => "Đã sao chép ảnh Conclude",
                Err(_) => "Không sao chép được ảnh.",
            });
        },
    );
}

// ---------------------------------------------------------------- keys

/// The deck's keys, from anywhere on the page: the arrows, Page Up and Down, Home and End
/// (the player's shortcuts would take the arrows to seek).
pub fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if !matches!(s.route, Route::Conclude(_)) || s.conclude.story().is_none() {
        return false;
    }
    // A dialog or a menu walks its own items with the arrows; a field takes its own keys.
    if tx.text_focused()
        || ev.mods.alt
        || ev.mods.ctrl
        || ev.mods.logo
        || s.sign_in.is_some()
        || s.account_menu
        || s.conclude.choices_open
        || crate::notices::covers_page(s)
    {
        return false;
    }
    let c = &mut s.conclude;
    match ev.key {
        Key::Right | Key::Down | Key::PageDown => c.step(1),
        Key::Left | Key::Up | Key::PageUp => c.step(-1),
        Key::Home => c.go(0),
        Key::End => c.go(usize::MAX),
        _ => return false,
    }
    true
}

// ---------------------------------------------------------------- polling

/// Runs at the start of a frame: asks for what the page needs, takes what workers made, and
/// keeps the frames coming while a page's motion plays.
pub fn poll(s: &mut State, now: f64, tx: &mut Tx) -> bool {
    let mut changed = false;
    s.conclude.now = now;
    s.conclude.scale = tx.scale();

    let at = match &s.route {
        Route::Conclude(at) => Some(at.clone()),
        _ => None,
    };
    let on_page = at.is_some();
    if on_page != s.conclude.open {
        s.conclude.open = on_page;
        if !on_page {
            // Read again on the next visit, which starts from the first page.
            s.conclude.asked = None;
            s.conclude.choices_open = false;
            s.conclude.drag = 0.0;
        }
        changed = true;
    }
    if let Some(at) = at
        && !s.account.restoring
    {
        let asked = Asked {
            at,
            user: s.account.user.as_ref().map(|u| u.id.clone()),
        };
        if s.conclude.asked.as_ref() != Some(&asked) {
            ask(s, asked);
            changed = true;
        }
    }

    if let Some((asked, result)) = s.conclude.fetch.take() {
        arrived(s, asked, result);
        changed = true;
    }

    // The cover's colours, once its picture is in.
    if on_page
        && let Some(url) = s.conclude.page_art()
        && s.conclude.art_for.as_ref() != Some(&url)
        && let Some(pixels) = s.art.get(Some(&url), Size::Cover)
        && let Some((w, h, rgba)) = pixels.to_rgba()
    {
        let lights = crate::theme::palette_from_rgba(w, h, &rgba)
            .map_or_else(crate::theme::resting_aurora, |p| p.lights);
        s.conclude.art = Some([lights[0], lights[1]]);
        s.conclude.art_for = Some(url);
        s.conclude.aim_lights();
        changed = true;
    }

    let arrived: Vec<Done> = s
        .conclude
        .inbox
        .lock()
        .map(|mut l| std::mem::take(&mut *l))
        .unwrap_or_default();
    for done in arrived {
        changed = true;
        match done {
            Done::Png(goal, Ok(png)) => {
                s.conclude.poster = Poster::Idle;
                match goal {
                    Goal::Save => save_dialog(s, png, tx),
                    Goal::Copy => copy_png(&png, tx),
                }
            }
            Done::Png(_, Err(message)) => {
                s.conclude.poster = Poster::Idle;
                s.toast.show(message);
            }
            Done::Written(Ok(())) => s.toast.show("Đã lưu ảnh Conclude"),
            Done::Written(Err(message)) => s.toast.show(message),
        }
    }

    // Motion: the figures count, the bars grow and the lights turn for a moment after a page
    // comes to the front; each frame builds the page again until they are done.
    if on_page
        && !s.motion_reduced.get()
        && s.conclude.story().is_some()
        && now - s.conclude.moved_at < ANIMATED_FOR
    {
        changed = true;
        tx.wake_after(Duration::from_millis(16));
    }
    changed
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)] // a test sets one field of a default deck
mod tests {
    use super::report::tests::{at, play, track};
    use super::*;

    fn report_of(plays: &[report::Play], period: Period) -> Report {
        build_report(plays, period, None, Zone::Fixed(7 * 3600))
    }

    #[test]
    fn an_empty_period_has_two_pages() {
        let report = report_of(&[], Period::Year(2026));
        let kinds: Vec<Kind> = slides_for(&report).iter().map(|s| s.kind).collect();
        assert_eq!(kinds, [Kind::Intro, Kind::Empty]);
    }

    #[test]
    fn a_few_plays_tell_a_short_story_without_a_persona() {
        let t = track("aaaaaaaaaaa", "MIN", 200.0);
        let plays = [play(&t, at(2026, 1, 3, 9))];
        let kinds: Vec<Kind> = slides_for(&report_of(&plays, Period::Year(2026)))
            .iter()
            .map(|s| s.kind)
            .collect();
        // One track: no list of tracks; nine plays short of a persona.
        assert_eq!(
            kinds,
            [
                Kind::Intro,
                Kind::Minutes,
                Kind::Opener,
                Kind::TopTrack,
                Kind::Artists,
                Kind::Rhythm,
                Kind::Timeline,
                Kind::Discover,
                Kind::Share
            ]
        );
    }

    #[test]
    fn ten_plays_earn_a_persona_and_two_tracks_a_list() {
        let a = track("aaaaaaaaaaa", "MIN", 200.0);
        let b = track("bbbbbbbbbbb", "Đen", 200.0);
        let plays: Vec<report::Play> = (0..10)
            .map(|i| play(if i % 2 == 0 { &a } else { &b }, at(2026, 1, 3 + i % 3, 9)))
            .collect();
        let kinds: Vec<Kind> = slides_for(&report_of(&plays, Period::Year(2026)))
            .iter()
            .map(|s| s.kind)
            .collect();
        assert!(kinds.contains(&Kind::TopTracks));
        assert_eq!(kinds[kinds.len() - 2..], [Kind::Persona, Kind::Share]);
    }

    fn deck(pages: usize) -> Conclude {
        let t = track("aaaaaaaaaaa", "MIN", 200.0);
        let plays = [play(&t, at(2026, 1, 3, 9))];
        let story = Story::new(
            report_of(&plays, Period::Year(2026)),
            Source::Device,
            None,
            None,
        );
        assert!(story.slides.len() >= pages);
        let mut c = Conclude::default();
        c.visited = vec![false; story.slides.len()];
        c.story = Load::Ready(story);
        c
    }

    #[test]
    fn the_deck_turns_within_its_pages() {
        let mut c = deck(3);
        let last = c.count() - 1;
        c.step(-1);
        assert_eq!(c.index, 0);
        c.step(1);
        c.go(2);
        assert_eq!(c.index, 2);
        c.go(usize::MAX);
        assert_eq!(c.index, last);
        c.step(1);
        assert_eq!(c.index, last);
        c.go(0);
        assert_eq!(c.index, 0);
    }

    #[test]
    fn a_page_counts_from_when_it_came_to_the_front_and_keeps_its_figures_after() {
        let mut c = deck(3);
        c.now = 10.0;
        c.go(1);
        c.now = 10.5;
        assert!((c.since(1, false) - 0.5).abs() < 1e-6);
        // Page 0 was in front before: whole. Page 2 was not: still empty.
        assert_eq!(c.since(0, false), f32::INFINITY);
        assert_eq!(c.since(2, false), 0.0);
        assert_eq!(c.since(1, true), f32::INFINITY);
    }

    #[test]
    fn a_drag_turns_the_page_only_when_far_or_fast_enough() {
        let mut c = deck(3);
        c.follow(0.3);
        assert_eq!(c.drag, 0.3);
        c.release(-20.0, 500.0);
        assert_eq!((c.index, c.drag), (0, 0.0));
        c.release(-100.0, 500.0);
        assert_eq!(c.index, 1);
        c.release(100.0, 500.0);
        assert_eq!(c.index, 0);
    }

    #[test]
    fn the_wheel_turns_forward_when_the_content_moves_up() {
        let mut c = deck(3);
        c.wheel(-70.0);
        assert_eq!(c.index, 1);
    }

    #[test]
    fn the_cover_gives_the_lights_and_the_season_does_not_need_a_picture() {
        let c = deck(3);
        let story = c.story().unwrap();
        let first = c.colors_of(&story.slides[0], &story.report);
        let again = c.colors_of(&story.slides[0], &story.report);
        assert_eq!(first, again);
        // The persona's colours are real colours, not the resting ones.
        assert_ne!(first[0], first[1]);
    }

    #[test]
    fn what_an_address_names_is_its_period_and_whose() {
        let at = At::preview("u1".into(), 2026);
        assert_eq!(at.period, Some(Period::Year(2026)));
        assert_eq!(at.preview.as_deref(), Some("u1"));
        assert_eq!(At::own(None), At::default());
    }
}
