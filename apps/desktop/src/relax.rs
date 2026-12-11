//! Relax mode, "Chế độ thư giãn" (`apps/web/src/features/relax`, `design/relax.ts`): the page
//! and the navigation step aside and a screen of widgets takes their place, over the colours of
//! what plays. This is its state and what keeps it alive from `app::poll`; the screen is drawn
//! by `views/relax/`, its rules (the grid, the clock's words, the lunar calendar, the wave) are
//! the pure modules below, and what the listener arranged is kept per computer in
//! `%APPDATA%\Musify\relax.json` (`store.rs`).
//!
//! The page is not drawn while relax mode is on (the web hides it with CSS and keeps it
//! mounted; here the state behind it, `State`, is what stays). It opens and closes as a circle
//! growing from the control that asked (`design/reveal.ts`): while that runs, both the page and
//! the screen are drawn, one under the other.
//!
//! Idle costs matter, since this screen is made to be left on: nothing here repaints faster
//! than its widgets move, and while the window is not the one in front, what moves holds still
//! (the clocks still tell the time).

use std::collections::HashMap;
use std::time::Duration;

use rune::{TextEdit, Tx, Waker};

use crate::app::State;
use crate::art::Size;
use crate::downloads::Local;
use crate::lyrics::{self, LyricsState};
use crate::now_playing::{Backdrop as Painter, Look};

pub mod calendar;
pub mod chime;
pub mod clock;
pub mod clock_words;
pub mod geometry;
pub mod layout;
pub mod lunar;
pub mod paint;
pub mod rhythm;
pub mod store;
pub mod today;
pub mod wave;
pub mod wave_widget;

use geometry::{Geometry, Mode};
use layout::{Cells, Kind, Placement, Shape, To};
use rhythm::{FocusState, focus_lengths, fresh_focus, tick_focus};
use store::{Backdrop, Store};
use today::Today;
use wave_widget::{Style, WaveWidget, srgb};

/// How long the circle takes to open (`revealChange`: 620 ms).
pub const REVEAL_SECONDS: f64 = 0.62;
/// How long the screen stays still before the toolbar slides away and the pointer hides.
pub const IDLE_SECONDS: f64 = 3.5;
/// One grid for every picture this screen draws, 30 a second. Each frame costs the same however
/// little changed in it (the glass is drawn again whole, some 7 ms of the process's time with a
/// screen of widgets), and the window is polled far more often than it draws, so a picture is
/// made once per cell of the clock and its cells begin on the grid lines: a slow picture lands
/// in a frame a fast one is drawing anyway, instead of adding its own between them.
const GRID: f64 = 1.0 / 30.0;
/// A wake is asked for this far (of a cell) after the line, so one that fires a little early
/// still finds the cell begun.
const GRID_PHASE: f64 = 0.25;
/// Seconds between pictures of the backdrop while it only drifts: six a second. Its lights take
/// tens of seconds to cross the screen, so the steps are far below what the eye sees, and it is
/// the screen to leave on.
const DRIFT_EVERY: f64 = 5.0 * GRID;
/// And while it follows the music.
const PULSE_EVERY: f64 = GRID;

/// When to wake for something due `wait` seconds from `now`: the first frame of the grid after
/// that, so a clock never ticks before its second turns.
fn on_grid(now: f64, wait: f64) -> Duration {
    let due = now + wait.max(0.0);
    let line = (due / GRID - GRID_PHASE).ceil();
    Duration::from_secs_f64(((line + GRID_PHASE) * GRID - now).max(0.001))
}

/// When to wake for the next cell of `every` seconds: just after it begins.
fn next_cell(now: f64, every: f64) -> Duration {
    let begins = ((now / every).floor() + 1.0) * every;
    Duration::from_secs_f64((begins + GRID * GRID_PHASE - now).max(0.001))
}

/// What the toolbar has open under it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Menu {
    #[default]
    Closed,
    /// "Thêm tiện ích".
    Add,
    /// "Bố cục mẫu".
    Presets,
    /// One widget's options, by its id.
    Options(String),
}

/// The circle that opens or closes relax mode.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reveal {
    /// Opening (the screen is what is revealed) or closing (the page is).
    pub entering: bool,
    /// Where the circle grows from, in window points.
    pub origin: (f32, f32),
    /// How far it has opened, 0 to 1, eased.
    pub progress: f32,
    started: Option<f64>,
}

/// What is drawn this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scene {
    /// The page, as ever.
    App,
    /// The screen of widgets.
    Relax,
    /// Both, one revealed through a circle in the other.
    Reveal(Reveal),
}

/// A widget being moved or resized by the pointer.
#[derive(Clone, Debug, PartialEq)]
pub struct Drag {
    pub id: String,
    pub mode: Mode,
    /// Where in the widget it was taken, in cells.
    pub grab: (i32, i32),
    /// Where the pointer was when it went down, in window points.
    pub press: (f32, f32),
    /// How far it has moved since.
    pub travel: (f32, f32),
    /// The cells it would land in, and whether it may.
    pub target: Cells,
    pub fits: bool,
}

/// The breathing guide of one widget: when this round of breaths began, or that it is paused.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Breather {
    /// The frame clock when the round began.
    pub since: f64,
    pub paused: bool,
    /// Counts the rounds begun, so a resumed guide starts again from the first breath.
    pub round: u32,
    /// The word and the count the screen shows now (`BreathMoment`).
    pub moment: Option<(&'static str, u32)>,
    /// How full the circle was when it was paused.
    pub held: f32,
}

#[derive(Default)]
pub struct Relax {
    /// Relax mode is on, or opening.
    pub on: bool,
    pub reveal: Option<Reveal>,
    pub editing: bool,
    pub store: Store,
    /// The layout of the window's shape, as `store` has it.
    pub layout: Vec<Placement>,
    shape: Option<Shape>,
    pub menu: Menu,
    pub drag: Option<Drag>,
    /// Nothing has moved for a while: the toolbar is away and the pointer hidden.
    pub idle: bool,
    touched: bool,
    active_at: f64,
    /// The colours of what plays behind the widgets (the player's own backdrop).
    pub painter: Painter,
    pub waves: HashMap<String, WaveWidget>,
    pub lyrics: LyricsState,
    pub lyric_active: Option<usize>,
    pub notes: HashMap<String, TextEdit>,
    pub timers: HashMap<String, FocusState>,
    pub calendars: HashMap<String, i32>,
    pub breathers: HashMap<String, Breather>,
    pub today: Today,
    today_for: (i64, u64),
    /// The wall-clock second last drawn, so the clocks move on when it does.
    second: i64,
    queue_for: (Option<String>, usize),
    /// The window's size the painter was given.
    window: (f32, f32),
    /// The frame clock of the last poll, and where the pointer was last seen (window points).
    now: f64,
    /// When the spectrum was last written to the debug log.
    logged: f64,
    pub pointer: Option<(f32, f32)>,
    /// The page that was open when the screen came up: going to another one closes it.
    route: Option<crate::app::Route>,
    /// Where the page is scrolled (its key and how far), kept by the page's own viewport, for
    /// the way back: the page is not drawn while the screen is up.
    pub page_scroll: std::sync::Arc<std::sync::Mutex<(String, f32)>>,
    /// The scroll to give back once the page is on screen again, and how many frames to wait
    /// for the page to be there.
    restore: Option<(String, f32)>,
    restore_wait: u8,
}

impl Relax {
    pub fn setup(&mut self, waker: Waker, local: Local) {
        self.store = Store::load();
        self.lyrics.setup(waker);
        self.lyrics.set_local(local);
        self.sync_layout();
    }

    /// What is drawn this frame.
    pub fn scene(&self) -> Scene {
        match (self.on, self.reveal) {
            (_, Some(r)) => Scene::Reveal(r),
            (true, None) => Scene::Relax,
            (false, None) => Scene::App,
        }
    }

    /// The screen is up, or on its way up.
    pub fn is_on(&self) -> bool {
        self.on
    }

    /// The app's own field of lights is out of sight behind the screen's backdrop (the colours of
    /// what plays), so it need not move: each of its pictures is a frame nobody sees.
    pub fn covers_field(&self) -> bool {
        self.on && self.store.backdrop == Backdrop::Player
    }

    pub fn shape(&self) -> Shape {
        self.shape.unwrap_or(Shape::Wide)
    }

    /// The layout is read again from the store (it changed, or the window's shape did).
    fn sync_layout(&mut self) {
        self.layout = self.store.layout(self.shape());
    }

    pub fn geometry(&self, window: (f32, f32)) -> Geometry {
        geometry::geometry(window, self.shape().grid())
    }

    /// A press or a key was seen: the toolbar comes back.
    pub fn touch(&mut self) {
        self.touched = true;
        self.idle = false;
    }

    // ------------------------------------------------------------ the layout's actions

    /// One widget's choice (a clock's face, a wave's style).
    pub fn set_option(&mut self, id: &str, key: &str, value: &str) {
        self.store.set_option(self.shape(), id, key, value);
        self.sync_layout();
    }

    pub fn apply_preset(&mut self, preset: &str) {
        self.store.apply_preset(self.shape(), preset);
        self.sync_layout();
        self.menu = Menu::Closed;
    }

    /// Adds a widget of `kind` where there is room. The words to say when there is none.
    pub fn add(&mut self, kind: Kind) -> Result<(), String> {
        let id = format!("{}-{}", kind.key(), unique());
        if self.store.add(self.shape(), kind, &id) {
            self.sync_layout();
            Ok(())
        } else {
            Err(format!(
                "Hết chỗ cho {}. Thu nhỏ hoặc gỡ bớt một tiện ích.",
                kind.spec().label
            ))
        }
    }

    pub fn remove(&mut self, id: &str) {
        self.store.remove(self.shape(), id);
        self.sync_layout();
        if matches!(&self.menu, Menu::Options(open) if open == id) {
            self.menu = Menu::Closed;
        }
    }

    /// Moves a widget a cell (`resize`: its far edge instead): the arrow keys.
    pub fn nudge(&mut self, id: &str, dx: i32, dy: i32, resize: bool) -> Result<(), String> {
        let Some(item) = self.layout.iter().find(|i| i.id == id) else {
            return Ok(());
        };
        let c = item.cells;
        let to = if resize {
            To {
                w: Some(c.w + dx),
                h: Some(c.h + dy),
                ..To::default()
            }
        } else {
            To {
                x: Some(c.x + dx),
                y: Some(c.y + dy),
                ..To::default()
            }
        };
        if self.store.change(self.shape(), id, to) {
            self.sync_layout();
            Ok(())
        } else {
            Err("Không có chỗ trống ở đó.".to_owned())
        }
    }

    // ------------------------------------------------------------ dragging

    /// A widget taken by its body (`Move`) or its corner (`Resize`) at `press`.
    pub fn begin_drag(&mut self, id: &str, mode: Mode, press: (f32, f32), window: (f32, f32)) {
        let Some(item) = self.layout.iter().find(|i| i.id == id) else {
            return;
        };
        let g = self.geometry(window);
        let (col, row) = g.cell_at(press.0, press.1);
        self.drag = Some(Drag {
            id: id.to_owned(),
            mode,
            grab: (col - item.cells.x, row - item.cells.y),
            press,
            travel: (0.0, 0.0),
            target: item.cells,
            fits: true,
        });
    }

    /// The pointer has moved `travel` since it went down.
    pub fn drag_to(&mut self, travel: (f32, f32), window: (f32, f32)) {
        let g = self.geometry(window);
        let Some(drag) = self.drag.as_mut() else {
            return;
        };
        let Some(item) = self.layout.iter().find(|i| i.id == drag.id) else {
            return;
        };
        drag.travel = travel;
        let pointer = (drag.press.0 + travel.0, drag.press.1 + travel.1);
        drag.target = geometry::drag_target(&g, item, drag.mode, drag.grab, pointer);
        drag.fits = layout::fits(&self.layout, drag.target, g.grid, Some(&drag.id));
    }

    /// The pointer came up: the widget lands where it fits, or stays.
    pub fn end_drag(&mut self, cancelled: bool) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        if cancelled || !drag.fits || drag.target == self.cell_of(&drag.id) {
            return;
        }
        let c = drag.target;
        let to = To {
            x: Some(c.x),
            y: Some(c.y),
            w: Some(c.w),
            h: Some(c.h),
        };
        self.store.change(self.shape(), &drag.id, to);
        self.sync_layout();
    }

    fn cell_of(&self, id: &str) -> Cells {
        self.layout.iter().find(|i| i.id == id).map_or(
            Cells {
                x: 0,
                y: 0,
                w: 1,
                h: 1,
            },
            |i| i.cells,
        )
    }

    // ------------------------------------------------------------ the widgets' own state

    /// A notes widget's text.
    pub fn note(&mut self, id: &str) -> &mut TextEdit {
        self.notes.entry(id.to_owned()).or_default()
    }

    /// A focus widget's timer, fresh until it is started.
    pub fn timer(&self, id: &str, choice: &str) -> FocusState {
        self.timers
            .get(id)
            .copied()
            .unwrap_or_else(|| fresh_focus(focus_lengths(choice)))
    }

    pub fn set_timer(&mut self, id: &str, state: FocusState) {
        self.timers.insert(id.to_owned(), state);
    }

    /// The month a calendar widget shows, in months from this one.
    pub fn calendar_shift(&self, id: &str) -> i32 {
        self.calendars.get(id).copied().unwrap_or(0)
    }

    pub fn shift_calendar(&mut self, id: &str, by: Option<i32>) {
        let at = by.map_or(0, |by| self.calendar_shift(id) + by);
        self.calendars.insert(id.to_owned(), at);
    }

    /// The breathing guide, begun now if it has not been.
    pub fn breather(&self, id: &str) -> Option<Breather> {
        self.breathers.get(id).copied()
    }

    pub fn toggle_breather(&mut self, id: &str, pattern: rhythm::BreathPattern, now: f64) {
        let b = self.breathers.entry(id.to_owned()).or_insert(Breather {
            since: now,
            paused: false,
            round: 0,
            moment: None,
            held: 0.0,
        });
        b.paused = !b.paused;
        if b.paused {
            b.held = rhythm::breath_at(pattern, (now - b.since) * 1000.0).fill as f32;
        } else {
            // Resumed: a new round, from the first breath.
            b.since = now;
            b.round += 1;
        }
    }

    /// Where a circle should grow from: the pointer, else the middle.
    pub fn origin(&self) -> Option<(f32, f32)> {
        self.pointer
    }

    /// The frame clock as the last poll saw it.
    pub fn frame_clock(&self) -> f64 {
        self.now
    }
}

/// A short string that differs from one call to the next (`Date.now().toString(36)`).
fn unique() -> String {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);
    let mut out = String::new();
    let mut n = ms;
    while n > 0 {
        let digit = (n % 36) as u32;
        out.insert(0, char::from_digit(digit, 36).unwrap_or('0'));
        n /= 36;
    }
    out
}

// ---------------------------------------------------------------- opening and closing

/// Opens relax mode as a circle growing from `origin` (window points), or at once when motion
/// is reduced; without an origin, from the middle (the key).
pub fn enter(s: &mut State, origin: Option<(f32, f32)>) {
    if s.relax.on {
        return;
    }
    s.relax.on = true;
    s.relax.editing = false;
    s.relax.menu = Menu::Closed;
    s.relax.idle = false;
    s.relax.touched = true;
    s.relax.breathers.clear();
    s.relax.route = Some(s.route.clone());
    // What the page had open does not carry over: the popovers belong to it.
    s.appearance.menu = false;
    s.account_menu = false;
    s.library.menu = None;
    start_reveal(s, true, origin);
}

/// Brings the page back, as a circle growing from `origin` when asked to.
pub fn leave(s: &mut State, origin: Option<(f32, f32)>) {
    if !s.relax.on {
        return;
    }
    s.relax.on = false;
    s.relax.editing = false;
    s.relax.menu = Menu::Closed;
    s.relax.drag = None;
    s.relax.idle = false;
    // The page comes back where it was left.
    if let Ok(saved) = s.relax.page_scroll.lock() {
        s.relax.restore = Some(saved.clone());
        s.relax.restore_wait = 1;
    }
    start_reveal(s, false, origin);
}

/// Leaves without the circle: a change the listener did not make (going to another page).
pub fn leave_now(s: &mut State) {
    s.relax.restore = None;
    if s.relax.on {
        s.relax.on = false;
        s.relax.editing = false;
        s.relax.menu = Menu::Closed;
        s.relax.drag = None;
        s.relax.idle = false;
    }
    s.relax.reveal = None;
}

fn start_reveal(s: &mut State, entering: bool, origin: Option<(f32, f32)>) {
    if s.appearance.reduced {
        s.relax.reveal = None;
        return;
    }
    let (w, h) = s.appearance.window();
    s.relax.reveal = Some(Reveal {
        entering,
        origin: origin.unwrap_or((w / 2.0, h / 2.0)),
        progress: 0.0,
        started: None,
    });
}

/// The radius that covers the whole window from a point (`coveringRadius`).
pub fn covering_radius(origin: (f32, f32), window: (f32, f32)) -> f32 {
    let dx = origin.0.max(window.0 - origin.0);
    let dy = origin.1.max(window.1 - origin.1);
    dx.hypot(dy)
}

/// `cubic-bezier(0.22, 1, 0.36, 1)` at `t`: the reveal's ease.
pub fn reveal_ease(t: f32) -> f32 {
    let (x1, y1, x2, y2) = (0.22f32, 1.0f32, 0.36f32, 1.0f32);
    let bez = |u: f32, a: f32, b: f32| {
        let v = 1.0 - u;
        3.0 * v * v * u * a + 3.0 * v * u * u * b + u * u * u
    };
    let t = t.clamp(0.0, 1.0);
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if bez(mid, x1, x2) < t {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    bez((lo + hi) / 2.0, y1, y2)
}

// ---------------------------------------------------------------- keys

/// "T" opens relax mode from anywhere a key is not being typed, and Escape closes it, or ends
/// the arranging of it (`useRelaxKeys`, the Escape handler of `RelaxMode`).
pub fn on_key(s: &mut State, ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
    use rune::Key;
    if s.relax.on {
        s.relax.touch();
    }
    let m = ev.mods;
    let plain = !(m.ctrl || m.cmd || m.alt || m.logo);
    // A dialog or the open player takes its own keys.
    let covered = s.now_playing.open
        || s.now_playing.equalizer_open
        || s.sign_in.is_some()
        || s.appearance.menu
        || s.account_menu;
    match &ev.key {
        Key::Text(k) if k.eq_ignore_ascii_case("t") && plain && !s.relax.on => {
            if covered || tx.text_focused() {
                return false;
            }
            enter(s, None);
            true
        }
        Key::Escape if s.relax.on && !covered => {
            if s.relax.editing {
                s.relax.editing = false;
                s.relax.menu = Menu::Closed;
            } else {
                leave(s, None);
            }
            true
        }
        _ => false,
    }
}

// ---------------------------------------------------------------- polling

/// Runs every frame from `app::poll`. Returns whether anything shown changed.
pub fn poll(s: &mut State, now: f64, tx: &mut Tx) -> bool {
    let mut changed = false;
    s.relax.now = now;
    if let Some(r) = s.relax.reveal.as_mut() {
        let started = *r.started.get_or_insert(now);
        let t = ((now - started) / REVEAL_SECONDS).clamp(0.0, 1.0) as f32;
        r.progress = reveal_ease(t);
        if t >= 1.0 {
            s.relax.reveal = None;
        } else {
            tx.wake_after(Duration::ZERO);
        }
        changed = true;
    }
    if !s.relax.on {
        restore_page_scroll(s, tx);
        return changed;
    }
    // Going to another page (a search, say) ends it, as the web's route change does.
    if s.relax.route.as_ref().is_some_and(|r| *r != s.route) {
        leave_now(s);
        return true;
    }
    changed |= keep_shape(s);
    keep_notes(s);
    changed |= keep_idle(s, now, tx);
    changed |= keep_time(s, now, tx);
    changed |= keep_breath(s, now, tx);
    changed |= keep_today(s);
    changed |= keep_music(s, now, tx);
    changed |= keep_backdrop(s, now, tx);
    changed |= keep_waves(s, now, tx);
    changed |= keep_lyrics(s, now, tx);
    changed |= keep_timers(s, now);
    changed
}

/// The page is on screen again: back to where it was scrolled (`window.scrollTo(0, saved.scroll)`).
/// It waits a frame for the page to be mounted.
fn restore_page_scroll(s: &mut State, tx: &mut Tx) {
    let r = &mut s.relax;
    if r.restore.is_none() {
        return;
    }
    if r.restore_wait > 0 {
        r.restore_wait -= 1;
        tx.wake_after(Duration::ZERO);
        return;
    }
    if let Some((key, at)) = r.restore.take()
        && at > 0.0
    {
        tx.instant();
        tx.scroll_to_instant(key, 0.0, at);
    }
}

/// The window's shape picks the layout.
fn keep_shape(s: &mut State) -> bool {
    let (w, h) = s.appearance.window();
    if w < 1.0 || h < 1.0 {
        return false;
    }
    let shape = layout::shape_of(w, h);
    if s.relax.shape == Some(shape) {
        return false;
    }
    s.relax.shape = Some(shape);
    s.relax.sync_layout();
    s.relax.drag = None;
    s.relax.menu = Menu::Closed;
    true
}

/// Each notes widget has its text.
fn keep_notes(s: &mut State) {
    let ids: Vec<String> = s
        .relax
        .layout
        .iter()
        .filter(|i| i.kind == Kind::Notes)
        .map(|i| i.id.clone())
        .collect();
    for id in ids {
        s.relax.notes.entry(id).or_default();
    }
}

/// The toolbar and the pointer go away while nothing moves, and the screen is not being
/// arranged or covered by the player.
fn keep_idle(s: &mut State, now: f64, tx: &mut Tx) -> bool {
    let r = &mut s.relax;
    if r.touched {
        r.touched = false;
        r.active_at = now;
        r.idle = false;
    }
    if r.editing || s.now_playing.open || r.menu != Menu::Closed || r.drag.is_some() {
        r.active_at = now;
        let was = r.idle;
        r.idle = false;
        return was;
    }
    let still = now - r.active_at;
    if still >= IDLE_SECONDS {
        let was = r.idle;
        r.idle = true;
        return !was;
    }
    tx.wake_after(Duration::from_secs_f64(IDLE_SECONDS - still + 0.01));
    false
}

/// The seconds the clocks show: asked again each second, or each minute when nothing on the
/// screen shows seconds.
fn keep_time(s: &mut State, now: f64, tx: &mut Tx) -> bool {
    let wide = s.relax.layout.iter().any(needs_seconds);
    let unit = if wide { 1 } else { 60 };
    let utc = clock::unix_now();
    let tick = utc.div_euclid(unit);
    let changed = tick != s.relax.second;
    s.relax.second = tick;
    let into = utc.rem_euclid(unit) as f64;
    let sub = (clock::unix_millis() % 1000) as f64 / 1000.0;
    let next = (unit as f64 - into - sub).max(0.0) + 0.02;
    // On a frame the animations draw anyway, but never before the second turns.
    tx.wake_after(on_grid(now, next));
    changed
}

/// Whether a widget shows seconds (or counts them down), so the screen is made again each one.
pub fn needs_seconds(item: &Placement) -> bool {
    match item.kind {
        Kind::Clock => !matches!(item.option("face"), "thin" | "stacked" | "words"),
        // The timer counts down while it runs.
        Kind::Focus => true,
        _ => false,
    }
}

/// The breathing guides: each says a word and a count, and the screen is made again when either
/// changes (on a clock of its own, from when its round began).
fn keep_breath(s: &mut State, now: f64, tx: &mut Tx) -> bool {
    let guides: Vec<(String, rhythm::BreathPattern)> = s
        .relax
        .layout
        .iter()
        .filter(|i| i.kind == Kind::Breathe)
        .map(|i| {
            (
                i.id.clone(),
                rhythm::BreathPattern::from_key(i.option("pattern")),
            )
        })
        .collect();
    s.relax
        .breathers
        .retain(|id, _| guides.iter().any(|(g, _)| g == id));
    let mut changed = false;
    for (id, pattern) in guides {
        let b = s.relax.breathers.entry(id).or_insert(Breather {
            since: now,
            paused: false,
            round: 0,
            moment: None,
            held: 0.0,
        });
        if b.paused {
            continue;
        }
        let elapsed = (now - b.since) * 1000.0;
        let moment = rhythm::breath_at(pattern, elapsed);
        let shown = Some((moment.label, moment.left));
        if b.moment != shown {
            b.moment = shown;
            changed = true;
        }
        // A hair after the turn, so the next look finds the new count.
        let wait = rhythm::until_next_second(pattern, elapsed) + 8.0;
        tx.wake_after(Duration::from_secs_f64(wait / 1000.0));
    }
    changed
}

/// Today's tally, from the play log: asked again when a play is logged and each minute.
fn keep_today(s: &mut State) -> bool {
    if !s.relax.layout.iter().any(|i| i.kind == Kind::Today) {
        return false;
    }
    let minute = clock::unix_now() / 60;
    let key = (minute, s.library.play_log.revision());
    if s.relax.today_for == key {
        return false;
    }
    s.relax.today_for = key;
    let here = clock::wall_here();
    let offset = clock::local_offset_seconds();
    let since_midnight = i64::from(here.hour * 3600 + here.minute * 60 + here.second);
    let end = clock::unix_now() * 1000 + 999;
    let start = (clock::unix_now() - since_midnight) * 1000;
    let plays = s.library.play_log.between(start, end);
    let today = today::summarise(&plays, |at| today::hour_at(at, offset));
    let changed = today != s.relax.today;
    s.relax.today = today;
    changed
}

/// What the player and the queue widgets show: their covers, asked for as the track changes.
fn keep_music(s: &mut State, _now: f64, _tx: &mut Tx) -> bool {
    let wants_queue = s.relax.layout.iter().any(|i| i.kind == Kind::Queue);
    if !wants_queue {
        return false;
    }
    let key = (
        s.playback.current().map(|t| t.id.clone()),
        s.playback.upcoming().len(),
    );
    if s.relax.queue_for == key {
        return false;
    }
    s.relax.queue_for = key;
    let api = s.api.clone();
    for track in s.playback.upcoming().iter().take(60) {
        s.art.want(&api, track.thumbnail.as_deref(), Size::Thumb);
    }
    true
}

/// The colours of what plays, drifting or following the music.
fn keep_backdrop(s: &mut State, now: f64, tx: &mut Tx) -> bool {
    if s.relax.store.backdrop != Backdrop::Player {
        return false;
    }
    let (w, h) = s.appearance.window();
    s.relax.painter.size = (w, h);
    s.relax.window = (w, h);
    // The colours of the cover: the sheet's own, whether or not it is open.
    s.relax.painter.set(s.appearance.art_lights(), now);
    let look = Look::of(&s.settings.motion, s.appearance.reduced, s.theme.tone);
    let pulse = look.kind == crate::now_playing::Kind::Pulse;
    if !s.window_active {
        // Behind another window: hold where it is, and pick up from there.
        s.relax.painter.pause();
        return false;
    }
    if pulse {
        let playing = s.playback.is_playing();
        let strength = look.strength;
        let reading = playing.then(|| s.playback.spectrum(now));
        let heard = reading.as_ref().map(|r| (r.bytes, r.bin_hz));
        s.relax.painter.listen(now, heard, strength);
    }
    let every = if pulse { PULSE_EVERY } else { DRIFT_EVERY };
    s.relax.painter.tick = every;
    s.relax.painter.cells = true;
    let canvas = s.theme.bg;
    if s.relax.painter.step(now, canvas, look) {
        tx.wake_after(next_cell(now, every));
    }
    false
}

/// What the analyser hears, once a second in a debug build, as the player's own lines go
/// (`musify: player …`): the three voices the wave follows, and the loudest bin.
fn log_spectrum(s: &mut State, now: f64) {
    if !cfg!(debug_assertions) || now - s.relax.logged < 1.0 {
        return;
    }
    s.relax.logged = now;
    let reading = s.playback.spectrum(now);
    let [bass, voice, highs] =
        wave::BANDS.map(|(from, to)| wave::band_level(reading.bytes, reading.bin_hz, from, to));
    let (bin, level) = reading
        .bytes
        .iter()
        .enumerate()
        .max_by_key(|(_, b)| **b)
        .map_or((0, 0), |(i, b)| (i, *b));
    eprintln!(
        "musify: spectrum at {now:.1} s: bass {bass:.2}, voice {voice:.2}, highs {highs:.2}, loudest bin {bin} ({:.0} Hz) at {level}",
        bin as f32 * reading.bin_hz
    );
}

/// The sound-wave widgets: kept for the ones on the screen, drawn as they come due.
fn keep_waves(s: &mut State, now: f64, tx: &mut Tx) -> bool {
    if s.relax.layout.iter().any(|i| i.kind == Kind::Waveform) {
        log_spectrum(s, now);
    }
    let window = s.appearance.window();
    let geometry = s.relax.geometry(window);
    let ratio = tx.scale().clamp(1.0, 2.0);
    let reduced = s.appearance.reduced;
    let playing = s.playback.is_playing();
    let ids: Vec<(String, Cells, Style)> = s
        .relax
        .layout
        .iter()
        .filter(|i| i.kind == Kind::Waveform)
        .map(|i| (i.id.clone(), i.cells, Style::from_key(i.option("style"))))
        .collect();
    s.relax
        .waves
        .retain(|id, _| ids.iter().any(|(i, _, _)| i == id));
    if ids.is_empty() {
        return false;
    }
    let [art_a, art_b, ..] = s.appearance.art_lights();
    let colours = [srgb(art_a), srgb(s.theme.accent), srgb(art_b)];
    // The quickest of the moving widgets sets when the next frame is asked for.
    let mut next = f64::INFINITY;
    for (n, (id, cells, style)) in ids.iter().enumerate() {
        let r = geometry.rect(*cells);
        let size = (r[2], r[3]);
        let widget =
            s.relax.waves.entry(id.clone()).or_insert_with(|| {
                WaveWidget::new(0x9E37_79B9_7F4A_7C15 ^ ((n as u64 + 1) * 7919))
            });
        if playing {
            widget.wake();
        }
        // While the window is behind another, the picture stays as it is; one is made when
        // there is none or its shape changed.
        let due = widget.due(now, size, ratio, *style, reduced);
        if !due || (!s.window_active && widget.pixels.size() != (0, 0)) {
            if due || !widget.settled {
                next = next.min(wave_widget::tick(*style, reduced));
            }
            continue;
        }
        let reading = (playing && s.window_active).then(|| s.playback.spectrum(now));
        let heard = reading.as_ref().map(|r| (r.bytes, r.bin_hz));
        widget.step(now, size, ratio, *style, heard, colours);
        if !widget.settled {
            next = next.min(wave_widget::tick(*style, reduced));
        }
    }
    if next.is_finite() && s.window_active {
        tx.wake_after(next_cell(now, next));
    }
    false
}

/// Lyrics for the lyrics widgets: asked for with the track, scrolled to the line being sung.
fn keep_lyrics(s: &mut State, _now: f64, tx: &mut Tx) -> bool {
    let wanted: Vec<String> = s
        .relax
        .layout
        .iter()
        .filter(|i| i.kind == Kind::Lyrics)
        .map(|i| lyrics_key(&i.id))
        .collect();
    if wanted.is_empty() {
        return false;
    }
    let Some(track) = s.playback.current().cloned() else {
        return false;
    };
    let mut changed = false;
    if s.relax.lyrics.for_id.as_deref() != Some(track.id.as_str()) {
        let api = s.api.clone();
        s.relax.lyrics.want(&api, &track);
        s.relax.lyric_active = None;
        changed = true;
    }
    changed |= s.relax.lyrics.poll();
    let lines = s.relax.lyrics.lines();
    let active = lyrics::active_line(lines, s.playback.time() + lyrics::LEAD_SECONDS);
    if active != s.relax.lyric_active {
        if let Some(i) = active {
            for key in &wanted {
                tx.scroll_center_in(key.clone(), line_key(key, i));
            }
        }
        s.relax.lyric_active = active;
        changed = true;
    }
    changed
}

/// The scroll viewport of a lyrics widget, and its lines'.
pub fn lyrics_key(id: &str) -> String {
    format!("rx-{id}-lyrics")
}

pub fn line_key(scroll: &str, line: usize) -> String {
    format!("{scroll}-{line}")
}

/// A focus timer whose phase ended moves on, with a chime.
fn keep_timers(s: &mut State, _now: f64) -> bool {
    let utc_ms = clock::unix_millis();
    let mut changed = false;
    let mut chime = false;
    for item in s.relax.layout.iter().filter(|i| i.kind == Kind::Focus) {
        let Some(state) = s.relax.timers.get(&item.id).copied() else {
            continue;
        };
        let lengths = focus_lengths(item.option("length"));
        let next = tick_focus(state, lengths, utc_ms);
        if next != state {
            s.relax.timers.insert(item.id.clone(), next);
            chime = true;
            changed = true;
        }
    }
    if chime {
        chime::play();
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_circle_opens_fast_then_settles() {
        assert!(reveal_ease(0.0) < 1e-5);
        assert!((reveal_ease(1.0) - 1.0).abs() < 1e-4);
        // `cubic-bezier(0.22, 1, 0.36, 1)` is most of the way there in a third of the time.
        assert!(reveal_ease(0.33) > 0.8, "{}", reveal_ease(0.33));
        assert!(reveal_ease(0.1) > reveal_ease(0.05));
    }

    #[test]
    fn the_circle_covers_the_far_corner() {
        // From the top left of a 300 × 400 window, the far corner is 500 away.
        assert!((covering_radius((0.0, 0.0), (300.0, 400.0)) - 500.0).abs() < 1e-3);
        // From the middle, half the diagonal.
        assert!((covering_radius((150.0, 200.0), (300.0, 400.0)) - 250.0).abs() < 1e-3);
    }

    #[test]
    fn what_is_drawn_follows_what_is_on_and_what_is_opening() {
        let mut r = Relax::default();
        assert_eq!(r.scene(), Scene::App);
        r.on = true;
        assert_eq!(r.scene(), Scene::Relax);
        r.reveal = Some(Reveal {
            entering: true,
            origin: (1.0, 2.0),
            progress: 0.5,
            started: None,
        });
        assert!(matches!(r.scene(), Scene::Reveal(x) if x.entering));
        r.on = false;
        assert!(matches!(r.scene(), Scene::Reveal(_)));
        r.reveal = None;
        assert_eq!(r.scene(), Scene::App);
    }

    #[test]
    fn a_widgets_made_in_the_arrangement_it_asks_for() {
        let mut r = Relax::default();
        r.sync_layout();
        assert_eq!(r.layout.len(), 8, "the desk preset");
        // A crowded screen says so in the web's words.
        let kinds = [Kind::Queue, Kind::Queue, Kind::Queue, Kind::Queue];
        let mut said = None;
        for kind in kinds {
            if let Err(e) = r.add(kind) {
                said = Some(e);
            }
        }
        let said = said.expect("the desk has no room for four more queues");
        assert!(said.starts_with("Hết chỗ cho Hàng chờ."), "{said}");
        assert!(said.ends_with("Thu nhỏ hoặc gỡ bớt một tiện ích."));
    }

    #[test]
    fn nudges_a_widget_only_where_it_fits() {
        let mut r = Relax::default();
        r.sync_layout();
        let clock = r.layout[0].id.clone();
        // At the left edge of the grid it cannot go further left.
        assert_eq!(
            r.nudge(&clock, -1, 0, false),
            Err("Không có chỗ trống ở đó.".to_owned())
        );
        // Under it is the calendar, and the clock is two high: no room to go down.
        assert!(r.nudge(&clock, 0, 1, false).is_err());
        // But it can be made a cell narrower (still at its least width of two).
        assert!(r.nudge(&clock, -1, 0, true).is_ok());
        assert_eq!(r.layout[0].cells.w, 2);
    }

    #[test]
    fn a_drag_lands_where_it_fits_and_a_cancelled_one_does_not() {
        let mut r = Relax::default();
        r.sync_layout();
        let window = (1280.0, 820.0);
        let id = r.layout[0].id.clone();
        let before = r.layout[0].cells;
        let g = r.geometry(window);
        // Pick the clock up by its first cell and carry it onto the calendar below: refused.
        let at = g.rect(before);
        r.begin_drag(&id, Mode::Move, (at[0] + 5.0, at[1] + 5.0), window);
        r.drag_to((0.0, 160.0), window);
        assert!(!r.drag.as_ref().unwrap().fits);
        r.end_drag(false);
        assert_eq!(r.layout[0].cells, before);
        // Carry it to a free cell at the far right below the queue: not free either; take it
        // to the empty row of the player's column instead? Nothing is free in the desk, so
        // a resize smaller is the one move: its corner back a cell.
        let corner = (at[0] + at[2] - 4.0, at[1] + at[3] - 4.0);
        r.begin_drag(&id, Mode::Resize, corner, window);
        r.drag_to((-100.0, 0.0), window);
        let target = r.drag.as_ref().unwrap().target;
        assert_eq!((target.w, target.h), (2, 2));
        r.end_drag(true);
        assert_eq!(r.layout[0].cells, before, "cancelled");
        r.begin_drag(&id, Mode::Resize, corner, window);
        r.drag_to((-100.0, 0.0), window);
        r.end_drag(false);
        assert_eq!(r.layout[0].cells.w, 2);
    }

    #[test]
    fn a_resumed_breathing_guide_begins_again() {
        let mut r = Relax::default();
        r.toggle_breather("b", rhythm::BreathPattern::Calm, 5.0);
        assert!(r.breather("b").unwrap().paused);
        r.toggle_breather("b", rhythm::BreathPattern::Calm, 9.0);
        let b = r.breather("b").unwrap();
        assert!(!b.paused);
        assert_eq!((b.since, b.round), (9.0, 1));
        assert_eq!(b.moment, None);
    }

    #[test]
    fn counts_the_seconds_only_where_a_widget_shows_them() {
        let layout = layout::preset_layout("desk", Shape::Wide);
        let clock = layout.iter().find(|i| i.kind == Kind::Clock).unwrap();
        assert!(needs_seconds(clock), "the digital face has seconds");
        let mut thin = clock.clone();
        thin.options.insert("face".into(), "thin".into());
        assert!(!needs_seconds(&thin));
        let calendar = layout.iter().find(|i| i.kind == Kind::Calendar).unwrap();
        assert!(!needs_seconds(calendar));
        let breathe = layout::preset_layout("calm", Shape::Wide);
        assert!(!needs_seconds(
            breathe.iter().find(|i| i.kind == Kind::Breathe).unwrap()
        ));
    }

    #[test]
    fn a_clock_wakes_on_the_grid_and_never_before_its_time() {
        for now in [0.0, 1.234, 3.1, 77.7, 1234.5678] {
            for wait in [0.001, GRID, 0.05, 0.37, 1.0] {
                let at = on_grid(now, wait).as_secs_f64();
                assert!(at >= wait - 1e-9, "{now} {wait}: {at}");
                assert!(at <= wait + GRID + 1e-3, "{now} {wait}: {at}");
                let line = ((now + at) / GRID - GRID_PHASE).rem_euclid(1.0);
                assert!(line < 1e-6 || line > 1.0 - 1e-6, "off the grid: {line}");
            }
        }
    }

    #[test]
    fn the_next_cell_is_woken_for_just_after_it_begins() {
        for every in [GRID, DRIFT_EVERY, 0.125] {
            for now in [0.0, 0.004, 1.234, 77.7, 1234.5678] {
                let at = now + next_cell(now, every).as_secs_f64();
                let cell = (at / every).floor();
                assert_eq!(cell, (now / every).floor() + 1.0, "{every} {now}");
                let into = at - cell * every;
                assert!(
                    (GRID * GRID_PHASE - 1e-6..GRID * GRID_PHASE + 1e-6).contains(&into),
                    "{into}"
                );
            }
        }
    }

    #[test]
    fn a_slow_picture_is_made_in_a_poll_a_fast_one_is_made_in() {
        // The window is polled about every 8 ms, whatever is drawn. The wave takes a new cell of a
        // 30th of a second and the backdrop one of a sixth, as each `due` decides: every new
        // backdrop cell begins in a poll that begins a wave cell too, so the two share a frame.
        let cell = |t: f64, every: f64| (t / every).floor();
        let (mut wave_at, mut drift_at) = (0.0_f64, 0.0_f64);
        let (mut shared, mut alone, mut waves) = (0, 0, 0);
        let mut t = 20.0;
        for step in 0..4000 {
            t += 0.0083 + 0.0004 * f64::from(step % 3);
            let wave = cell(t, GRID) > cell(wave_at, GRID);
            let drift = cell(t, DRIFT_EVERY) > cell(drift_at, DRIFT_EVERY);
            if wave {
                wave_at = t;
                waves += 1;
            }
            if drift {
                drift_at = t;
                if wave {
                    shared += 1;
                } else {
                    alone += 1;
                }
            }
        }
        assert!(shared > 0);
        assert_eq!(
            alone, 0,
            "{alone} backdrop pictures had no wave frame to share"
        );
        // A picture every cell: 30 a second over the 33 seconds simulated.
        let seconds = t - 20.0;
        assert!((f64::from(waves) / seconds - 30.0).abs() < 1.0, "{waves}");
    }

    #[test]
    fn ids_for_new_widgets_are_base_36_and_change() {
        let a = unique();
        assert!(!a.is_empty() && a.chars().all(|c| c.is_ascii_alphanumeric()));
    }
}
