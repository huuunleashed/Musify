//! The Now Playing sheet's state (`apps/web/src/player/NowPlaying.tsx`): whether it is up, which
//! panel shows beside the controls, the lyrics and the line being sung, the sleep timer, a drag
//! in the queue, and the backdrop lit by the artwork's colours (`PlayerBackdrop.tsx`).

use std::f32::consts::TAU;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rune::{Color, Pixels, Tx, Waker};

use crate::app::State;
use crate::art::Size;
use crate::lyrics::{self, LyricsState};
use crate::settings::motion::{MotionSettings, PlayerBackdrop};
use crate::settings::scheme::Tone;
use crate::sleep::{self, Sleep};
use crate::theme::{palette_from_rgba, resting_aurora};

/// After the listener scrolls the lyrics by hand, leave them alone for this long.
const MANUAL_SCROLL_GRACE: Duration = Duration::from_secs(4);
/// The lyrics column's scroll viewport and its lines' keys.
pub const PANEL: &str = "np-panel";
pub fn line_key(i: usize) -> String {
    format!("np-lyric-{i}")
}
/// The "Đang phát" heading the queue opens on, and where it lands (under the 2.5rem fade).
pub const NOW_SECTION: &str = "np-now";
pub const QUEUE_FADE: f32 = 40.0;
/// How often the backdrop is repainted while the sheet is up.
const BACKDROP_TICK: Duration = Duration::from_millis(33);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Panel {
    #[default]
    Lyrics,
    Queue,
}

/// A waiting track being dragged by its grip: where it started among the waiting tracks and
/// how far the pointer has moved.
#[derive(Clone, Debug, PartialEq)]
pub struct QueueDrag {
    pub id: String,
    pub from: usize,
    pub dy: f32,
}

#[derive(Default)]
pub struct NowPlaying {
    pub open: bool,
    pub panel: Panel,
    pub lyrics: LyricsState,
    /// The lit line, so the panel scrolls only when it moves on.
    pub active: Option<usize>,
    /// Centre the lit line at once on the next poll (the sheet or the panel just opened).
    follow_now: bool,
    /// When the listener last scrolled the lyrics by hand, written by the viewport's observer.
    pub manual_scroll: Arc<Mutex<Option<Instant>>>,
    pub sleep: Option<Sleep>,
    /// The sleep timer's popover, and the wheel's position in it.
    pub sleep_open: bool,
    pub sleep_index: usize,
    /// The equalizer's dialog (`views::equalizer`).
    pub equalizer_open: bool,
    /// The backdrop's settings ("Hiệu ứng nền") and the lyric typeface's, each a popover.
    pub backdrop_open: bool,
    pub font_open: bool,
    /// The countdown's second last drawn.
    sleep_shown: u64,
    pub drag: Option<QueueDrag>,
    pub backdrop: Backdrop,
}

impl NowPlaying {
    pub fn setup(&mut self, waker: Waker) {
        self.lyrics.setup(waker);
        self.sleep_index = sleep::nearest_index(sleep::DEFAULT_MINUTES);
    }
}

/// Opens the sheet (the dock's track info), on the panel the listener left it on.
pub fn open(s: &mut State, tx: &mut Tx) {
    let Some(track) = s.playback.current().cloned() else {
        return;
    };
    s.now_playing.open = true;
    s.now_playing.sleep_open = false;
    s.now_playing.backdrop_open = false;
    s.now_playing.font_open = false;
    s.account_menu = false;
    s.appearance.menu = false;
    let api = s.api.clone();
    s.now_playing.lyrics.want(&api, &track);
    let panel = s.now_playing.panel;
    show_panel(s, panel, tx);
    tx.focus_when_shown("np-close", false);
}

pub fn close(s: &mut State) {
    s.now_playing.open = false;
    s.now_playing.sleep_open = false;
    s.now_playing.backdrop_open = false;
    s.now_playing.font_open = false;
    s.now_playing.equalizer_open = false;
    s.now_playing.drag = None;
    // The lights stop where they are while the sheet is down.
    s.now_playing.backdrop.pause();
}

/// Switches the panel beside the controls and lands it where the web does: the lit lyric in
/// the middle, or the queue on what is playing.
pub fn show_panel(s: &mut State, panel: Panel, tx: &mut Tx) {
    s.now_playing.panel = panel;
    match panel {
        Panel::Lyrics => {
            s.now_playing.active = None;
            s.now_playing.follow_now = true;
            if let Ok(mut m) = s.now_playing.manual_scroll.lock() {
                *m = None;
            }
        }
        Panel::Queue => {
            want_queue_art(s);
            if s.playback.played().is_empty() {
                tx.scroll_to_instant(PANEL, 0.0, 0.0);
            } else {
                tx.scroll_key_to(NOW_SECTION, QUEUE_FADE);
            }
        }
    }
}

/// Thumbnails for the rows the queue shows (tiles were fetched at another size).
fn want_queue_art(s: &mut State) {
    let api = s.api.clone();
    let p = &s.playback;
    let played = p.played();
    let shown = played[played.len().saturating_sub(50)..]
        .iter()
        .chain(p.current())
        .chain(p.upcoming().iter().take(50));
    for t in shown {
        s.art.want(&api, t.thumbnail.as_deref(), Size::Thumb);
    }
}

pub fn set_sleep(s: &mut State, choice: Option<Sleep>) {
    s.now_playing.sleep = choice;
    s.playback.stop_at_end = choice == Some(Sleep::EndOfTrack);
}

/// Runs every frame from `app::poll`: lyrics arriving, the lit line, the sleep timer, the
/// backdrop. Returns whether anything the view shows changed.
pub fn poll(s: &mut State, now: f64, tx: &mut Tx) -> bool {
    let mut changed = false;
    let np = &mut s.now_playing;

    // The sleep timer runs whether or not the sheet is up.
    if s.playback.take_slept() {
        np.sleep = None;
        s.toast.show("Đã dừng phát theo hẹn giờ");
        changed = true;
    }
    if let Some(sl) = np.sleep {
        let at = Instant::now();
        if sl.due(at) {
            s.playback.pause();
            np.sleep = None;
            s.toast.show("Đã dừng phát theo hẹn giờ");
            changed = true;
        } else if let Some(left) = sl.left(at) {
            // Wake for the deadline, and every second while the countdown is on screen.
            let tick = if np.open && np.sleep_open {
                left.min(Duration::from_secs(1))
            } else {
                left
            };
            tx.wake_after(tick);
            // The countdown shows whole seconds: redraw when the second changes.
            let second = left.as_secs();
            if np.open && np.sleep_open && second != np.sleep_shown {
                np.sleep_shown = second;
                changed = true;
            }
        }
    }

    let Some(track) = s.playback.current().cloned() else {
        if np.open {
            np.open = false;
            changed = true;
        }
        return changed;
    };
    if !np.open {
        return changed;
    }

    // A new track: its lyrics, from the top.
    if np.lyrics.for_id.as_deref() != Some(track.id.as_str()) {
        let api = s.api.clone();
        np.lyrics.want(&api, &track);
        np.active = None;
        np.follow_now = true;
        changed = true;
        if np.panel == Panel::Queue {
            want_queue_art(s);
        }
    }
    let np = &mut s.now_playing;
    if np.lyrics.poll() {
        np.follow_now = true;
        changed = true;
    }

    if np.panel == Panel::Lyrics {
        let lines = np.lyrics.lines();
        let active = lyrics::active_line(lines, s.playback.time() + lyrics::LEAD_SECONDS);
        if active != np.active || (np.follow_now && !lines.is_empty()) {
            let manual = np
                .manual_scroll
                .lock()
                .ok()
                .and_then(|m| *m)
                .is_some_and(|at| at.elapsed() < MANUAL_SCROLL_GRACE);
            if let Some(i) = active.or(np.follow_now.then_some(0)) {
                if np.follow_now {
                    tx.scroll_center_in_instant(PANEL, line_key(i));
                } else if !manual {
                    tx.scroll_center_in(PANEL, line_key(i));
                }
            }
            if cfg!(debug_assertions)
                && let Some(i) = active
            {
                eprintln!(
                    "musify: lyric line {i} at {:.1} s: {}",
                    s.playback.time(),
                    lines[i].text
                );
            }
            np.follow_now = false;
            np.active = active;
            changed = true;
        }
    }

    // The backdrop follows the cover once it has been decoded, and drifts while the sheet is up.
    let cover = track.thumbnail.clone();
    if cover != np.backdrop.cover
        && let Some(pixels) = s.art.get(cover.as_deref(), Size::Cover)
        && let Some((w, h, rgba)) = pixels.to_rgba()
    {
        // The `art` layer: the cover's lights, or the resting ones for a grey cover.
        let lights = palette_from_rgba(w, h, &rgba).map_or_else(resting_aurora, |p| p.lights);
        np.backdrop.set(lights, now);
        np.backdrop.cover = cover;
    }
    let look = Look::of(&s.settings.motion, s.appearance.reduced, s.theme.tone);
    if look.kind == Kind::Pulse {
        // "Theo nhịp": the blobs swell with what is playing, and settle when it stops.
        let reading = s.playback.is_playing().then(|| s.playback.spectrum(now));
        let heard = reading.as_ref().map(|r| (r.bytes, r.bin_hz));
        np.backdrop.listen(now, heard, look.strength);
    }
    if np.backdrop.step(now, s.theme.bg, look) {
        tx.wake_after(BACKDROP_TICK);
    }
    changed
}

// ---------------------------------------------------------------- the backdrop

/// Pixels across the backdrop picture: soft radial light is smooth at any size.
const WIDTH: usize = 200;
/// A palette change cross-fades as the web's registered colour properties do.
const FADE: f64 = 1.4;
/// What the listener's choice makes of the backdrop (`PlayerBackdrop.tsx`, the `np-*` rules in
/// `tokens.css`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub kind: Kind,
    /// `--np-speed`: the periods are divided by it.
    pub speed: f32,
    /// `--np-strength`.
    pub strength: f32,
    /// The swirl is fainter on a light page.
    pub light: bool,
}

/// The styles this client draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The colours of the cover, not moving.
    Still,
    /// Blobs that drift and swell.
    Aurora,
    /// A slow swirl of the four colours under blobs that only drift.
    Flow,
    /// Blobs that drift and swell with the music's bass and voice ("Theo nhịp").
    Pulse,
}

impl Default for Look {
    /// The web's defaults: "Hào quang" at tempo 1 and strength 0.8.
    fn default() -> Self {
        Self {
            kind: Kind::Aurora,
            speed: 1.0,
            strength: 0.8,
            light: false,
        }
    }
}

impl Look {
    pub fn of(motion: &MotionSettings, reduced: bool, tone: Tone) -> Self {
        Self {
            kind: match motion.player_backdrop(reduced) {
                PlayerBackdrop::Still => Kind::Still,
                PlayerBackdrop::Flow => Kind::Flow,
                PlayerBackdrop::Aurora => Kind::Aurora,
                PlayerBackdrop::Pulse => Kind::Pulse,
            },
            speed: motion.speed,
            strength: motion.strength,
            light: tone == Tone::Light,
        }
    }
}

/// The artwork's colours behind the sheet, in the listener's style (default: five soft blobs
/// that drift and swell, "Hào quang"), drawn on the CPU into a small picture the GPU stretches
/// over the sheet, as the aurora is.
pub struct Backdrop {
    pub pixels: Pixels,
    cover: Option<String>,
    from: [Color; 4],
    to: [Color; 4],
    started: Option<f64>,
    shown: [Color; 4],
    /// The window's shape in points; the picture is drawn for it.
    pub size: (f32, f32),
    painted: f64,
    look: Look,
    /// Seconds the lights have moved, at the listener's tempo: their place in their cycles. It
    /// does not run while the sheet is down, nor jump when the tempo changes.
    clock: f64,
    last: Option<f64>,
    painted_size: (f32, f32),
    /// Seconds between pictures while the lights move.
    pub tick: f64,
    /// Paint once per `tick`-long cell of the clock (a new cell begins), rather than once a
    /// `tick` after the last picture: a screen that draws several pictures puts them in the same
    /// frames this way.
    pub cells: bool,
    /// What the music is doing to the blobs ("Theo nhịp").
    pulse: Pulse,
}

/// How hard the bass and the voice are playing, eased, and the scale each blob stands at
/// (`usePulse` in `PlayerBackdrop.tsx`).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pulse {
    bass: f32,
    mid: f32,
    at: Option<f64>,
    scales: [f32; 5],
}

impl Default for Pulse {
    fn default() -> Self {
        Self {
            bass: 0.0,
            mid: 0.0,
            at: None,
            scales: [REST_SCALE; 5],
        }
    }
}

/// A blob's size with nothing playing: the web's `0.9 + energy × …` at energy 0.
const REST_SCALE: f32 = 0.9;

/// The bass and the middle of the spectrum, 0 to 1: the average level up to 160 Hz and from
/// there to 2 kHz, skipping the first bin (the web's `average(1, bassEnd)` and
/// `average(bassEnd, midEnd)`).
pub fn pulse_levels(bytes: &[u8], bin_hz: f32) -> (f32, f32) {
    let bass_end = ((160.0 / bin_hz).round() as usize).max(2);
    let mid_end = ((2000.0 / bin_hz).round() as usize).max(bass_end + 2);
    let average = |from: usize, to: usize| {
        let to = to.min(bytes.len());
        if to <= from {
            return 0.0;
        }
        let sum: f32 = bytes[from..to].iter().map(|b| f32::from(*b)).sum();
        sum / ((to - from) as f32 * 255.0)
    };
    (average(1, bass_end), average(bass_end, mid_end))
}

/// Toward `next`: `rise` is how much of the old level stays when it goes up, `fall` when it
/// goes down, each per read at 60 a second; `reads` is how many such reads have gone by.
fn follow(prev: f32, next: f32, (rise, fall): (f32, f32), reads: f32) -> f32 {
    let keep = if next > prev { rise } else { fall }.powf(reads);
    next * (1.0 - keep) + prev * keep
}

impl Default for Backdrop {
    fn default() -> Self {
        let lights = resting_aurora();
        Self {
            pixels: Pixels::new(),
            cover: None,
            from: lights,
            to: lights,
            started: None,
            shown: lights,
            size: (1280.0, 820.0),
            painted: f64::NEG_INFINITY,
            look: Look::default(),
            clock: 0.0,
            last: None,
            painted_size: (0.0, 0.0),
            tick: BACKDROP_TICK.as_secs_f64(),
            cells: false,
            pulse: Pulse::default(),
        }
    }
}

impl Backdrop {
    /// Reads the music: `heard` is the spectrum and a bin's width, or `None` while nothing
    /// plays. Quick to rise and slower to fall, as a meter is, and each blob's size follows with
    /// the 180 ms ease the web gives its `scale`.
    pub(crate) fn listen(&mut self, now: f64, heard: Option<(&[u8], f32)>, strength: f32) {
        let dt = self.pulse.at.map_or(0.0, |at| (now - at).clamp(0.0, 0.25)) as f32;
        self.pulse.at = Some(now);
        let (bass, mid) = heard.map_or((0.0, 0.0), |(bytes, hz)| pulse_levels(bytes, hz));
        let reads = dt * 60.0;
        self.pulse.bass = follow(self.pulse.bass, bass, (0.4, 0.9), reads);
        self.pulse.mid = follow(self.pulse.mid, mid, (0.5, 0.92), reads);
        let ease = 1.0 - (-dt / 0.07).exp();
        for (i, scale) in self.pulse.scales.iter_mut().enumerate() {
            let energy = if i % 2 == 0 {
                self.pulse.bass
            } else {
                self.pulse.mid
            };
            let target = REST_SCALE + energy * (0.55 + strength * 0.45);
            *scale += (target - *scale) * ease;
        }
    }

    /// Whether the music still moves the blobs.
    #[cfg(test)]
    fn pulsing(&self) -> bool {
        self.pulse
            .scales
            .iter()
            .any(|s| (s - REST_SCALE).abs() > 0.004)
    }

    pub(crate) fn set(&mut self, colors: [Color; 4], now: f64) {
        if colors == self.to {
            return;
        }
        self.from = self.shown;
        self.to = colors;
        self.started = Some(now);
    }

    /// The sheet went down: the lights stop where they are.
    pub(crate) fn pause(&mut self) {
        self.last = None;
        self.pulse.at = None;
    }

    /// Repaints for `now`, at most every `BACKDROP_TICK`: each new picture wakes a frame. Returns
    /// whether it needs stepping again: the lights move, or a fade is running. A still backdrop
    /// is painted when something changes and not otherwise.
    pub(crate) fn step(&mut self, now: f64, canvas: Color, look: Look) -> bool {
        // The music moves the blobs even while the lights are held still.
        let moving = look.kind != Kind::Still;
        let dt = self.last.map_or(0.0, |at| (now - at).clamp(0.0, 0.25));
        self.last = Some(now);
        if moving {
            self.clock += dt * f64::from(look.speed);
        }
        let restyled = look != self.look || self.size != self.painted_size;
        let animating = moving || self.started.is_some();
        let due = if self.cells {
            (now / self.tick).floor() > (self.painted / self.tick).floor()
        } else {
            now - self.painted >= self.tick * 0.9
        };
        if !restyled && self.pixels.size() != (0, 0) && (!due || !animating) {
            return animating;
        }
        self.look = look;
        self.painted_size = self.size;
        self.painted = now;
        if let Some(t0) = self.started {
            let k = ((now - t0) / FADE).clamp(0.0, 1.0) as f32;
            if k >= 1.0 {
                self.shown = self.to;
                self.started = None;
            } else {
                let e = k * k * (3.0 - 2.0 * k);
                for i in 0..4 {
                    self.shown[i] = self.from[i].mix(self.to[i], e);
                }
            }
        }
        let (w, h, rgba) = paint(
            canvas,
            &self.shown,
            self.clock,
            self.size,
            &look,
            &self.pulse.scales,
        );
        self.pixels.set(w, h, rgba);
        moving || self.started.is_some()
    }
}

/// One blob (`.np-blob:nth-child(n)`): its colour, weight, size and anchors in `vmax` (or `vw`
/// / `vh` for the fifth), and its drift and swell periods and (negative) delays in seconds.
struct Blob {
    color: usize,
    weight: f32,
    size: f32,
    place: fn(w: f32, h: f32, size: f32) -> (f32, f32),
    drift: f64,
    swell: f64,
    drift_delay: f64,
    swell_delay: f64,
}

/// Left and top of each blob's box, in vmax, for a window `w` × `h` vmax.
const BLOBS: [Blob; 5] = [
    Blob {
        color: 0,
        weight: 0.85,
        size: 72.0,
        place: |_, _, _| (-24.0, -30.0),
        drift: 22.0,
        swell: 7.0,
        drift_delay: 0.0,
        swell_delay: 0.0,
    },
    Blob {
        color: 1,
        weight: 0.7,
        size: 72.0,
        place: |w, _, size| (w + 28.0 - size, -26.0),
        drift: 27.0,
        swell: 9.0,
        drift_delay: -11.0,
        swell_delay: -3.0,
    },
    Blob {
        color: 2,
        weight: 0.6,
        size: 72.0,
        place: |_, h, size| (-6.0, h + 38.0 - size),
        drift: 31.0,
        swell: 6.0,
        drift_delay: -19.0,
        swell_delay: -2.0,
    },
    Blob {
        color: 3,
        weight: 0.55,
        size: 72.0,
        place: |w, h, size| (w + 18.0 - size, h + 34.0 - size),
        drift: 25.0,
        swell: 8.0,
        drift_delay: -6.0,
        swell_delay: -5.0,
    },
    Blob {
        color: 1,
        weight: 0.4,
        size: 50.0,
        // `top: 20vh; left: 25vw`.
        place: |w, h, _| (w * 0.25, h * 0.20),
        drift: 35.0,
        swell: 10.0,
        drift_delay: -14.0,
        swell_delay: -7.0,
    },
];

/// CSS `ease-in-out` (`cubic-bezier(0.42, 0, 0.58, 1)`) at progress `x`.
fn ease_in_out(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    let (x1, x2) = (0.42, 0.58);
    let bez = |t: f64, a: f64, b: f64| {
        3.0 * (1.0 - t).powi(2) * t * a + 3.0 * (1.0 - t) * t * t * b + t * t * t
    };
    // Solve x(t) = x by bisection: monotonic, and plenty precise for a backdrop.
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if bez(mid, x1, x2) < x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let t = (lo + hi) / 2.0;
    bez(t, 0.0, 1.0)
}

/// An `ease-in-out infinite alternate` animation's progress, 0..1, at `t` seconds.
fn alternate(t: f64, period: f64, delay: f64) -> f32 {
    let p = (t - delay).rem_euclid(2.0 * period) / period;
    let forward = if p <= 1.0 { p } else { 2.0 - p };
    ease_in_out(forward) as f32
}

fn to_srgb(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// `.np-swirl`: a conic gradient through the four colours and back, turning once in 48 s (at the
/// listener's tempo), blurred by 80 px and a little more saturated, under the blobs. The blur
/// softens its point; it is drawn as a blend into the average colour near the middle.
struct Swirl {
    /// The four colours and the first again, sRGB-encoded.
    stops: [[f32; 3]; 5],
    average: [f32; 3],
    /// How far the clockwise turn has gone, radians.
    turn: f32,
    centre: (f32, f32),
    /// How far from the middle the blur reaches, in vmax.
    soft: f32,
    alpha: f32,
}

impl Swirl {
    fn new(colors: &[Color; 4], t: f64, (w, h): (f32, f32), vmax: f32, look: &Look) -> Self {
        // `saturate(1.25)`.
        let boost = |c: [f32; 3]| {
            let s = 1.25;
            [
                ((0.213 + 0.787 * s) * c[0]
                    + (0.715 - 0.715 * s) * c[1]
                    + (0.072 - 0.072 * s) * c[2])
                    .clamp(0.0, 1.0),
                ((0.213 - 0.213 * s) * c[0]
                    + (0.715 + 0.285 * s) * c[1]
                    + (0.072 - 0.072 * s) * c[2])
                    .clamp(0.0, 1.0),
                ((0.213 - 0.213 * s) * c[0]
                    + (0.715 - 0.715 * s) * c[1]
                    + (0.072 + 0.928 * s) * c[2])
                    .clamp(0.0, 1.0),
            ]
        };
        let lit = colors.map(|c| boost([to_srgb(c.r), to_srgb(c.g), to_srgb(c.b)]));
        let average = [0, 1, 2].map(|k| lit.iter().map(|c| c[k]).sum::<f32>() / 4.0);
        Self {
            stops: [lit[0], lit[1], lit[2], lit[3], lit[0]],
            average,
            turn: (t / 48.0 * f64::from(TAU)) as f32,
            centre: (w / 2.0, h / 2.0),
            soft: 160.0 / vmax.max(0.01),
            alpha: look.strength * if look.light { 0.42 } else { 0.55 },
        }
    }

    /// The swirl over `out` at (`x`, `y`) in vmax.
    fn over(&self, out: &mut [f32; 3], x: f32, y: f32) {
        let (dx, dy) = (x - self.centre.0, y - self.centre.1);
        // Clockwise from twelve o'clock, less the turn the swirl has made.
        let angle = (dx.atan2(-dy) - self.turn).rem_euclid(TAU) / TAU;
        let at = angle * 4.0;
        let (i, k) = ((at.floor() as usize).min(3), at - at.floor());
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let near = (dx * dx + dy * dy).sqrt() / self.soft;
        let sharp = near.clamp(0.0, 1.0);
        let sharp = sharp * sharp * (3.0 - 2.0 * sharp);
        for c in 0..3 {
            let swirl = mix(self.stops[i][c], self.stops[i + 1][c], k);
            let colour = mix(self.average[c], swirl, sharp);
            out[c] = out[c] * (1.0 - self.alpha) + colour * self.alpha;
        }
    }
}

/// The backdrop at `t` seconds for a window of `size` points, as RGBA8. Browsers composite in
/// gamma (sRGB-encoded) space, so this does too, to land on the same colours.
/// `t` is the lights' own clock, in seconds at the listener's tempo.
pub fn paint(
    canvas: Color,
    colors: &[Color; 4],
    t: f64,
    size: (f32, f32),
    look: &Look,
    pulse: &[f32; 5],
) -> (u32, u32, Vec<u8>) {
    let size = if size.0 > 0.0 && size.1 > 0.0 {
        size
    } else {
        (1280.0, 820.0)
    };
    let height = ((WIDTH as f32) * size.1 / size.0)
        .round()
        .clamp(16.0, 480.0) as usize;
    let vmax = size.0.max(size.1) / 100.0;
    let (w, h) = (size.0 / vmax, size.1 / vmax);
    let enc = |c: Color| [to_srgb(c.r), to_srgb(c.g), to_srgb(c.b)];
    let base = enc(canvas);
    // Each blob's centre, radius (all in vmax) and colour now.
    let blobs: Vec<([f32; 3], f32, f32, f32, f32)> = BLOBS
        .iter()
        .enumerate()
        .map(|(i, b)| {
            let (left, top) = (b.place)(w, h, b.size);
            // Still: `animation: none`, so no drift and no swell. Flow: drift only.
            let (dx, dy) = if look.kind == Kind::Still {
                (0.0, 0.0)
            } else {
                // `np-drift`: translate from (-6, -4) to (10, 8) vmax.
                let d = alternate(t, b.drift, b.drift_delay);
                (-6.0 + 16.0 * d, -4.0 + 12.0 * d)
            };
            // `np-swell`: scale from 0.85 to 1.35, about the blob's centre. The pulse sets its
            // own from the music in place of the swell.
            let scale = match look.kind {
                Kind::Aurora => 0.85 + 0.5 * alternate(t, b.swell, b.swell_delay),
                Kind::Pulse => pulse[i],
                Kind::Still | Kind::Flow => 1.0,
            };
            // The swirl does the lighting in "Lưu chuyển": its blobs are fainter.
            let weight = if look.kind == Kind::Flow {
                0.35
            } else {
                b.weight
            };
            let r = b.size / 2.0;
            (
                enc(colors[b.color]),
                left + r + dx,
                top + r + dy,
                r * scale,
                look.strength * weight,
            )
        })
        .collect();
    let swirl = (look.kind == Kind::Flow).then(|| Swirl::new(colors, t, (w, h), vmax, look));
    let mut rgba = Vec::with_capacity(WIDTH * height * 4);
    for py in 0..height {
        let y = (py as f32 + 0.5) / height as f32 * h;
        for px in 0..WIDTH {
            let x = (px as f32 + 0.5) / WIDTH as f32 * w;
            let mut out = base;
            if let Some(swirl) = &swirl {
                swirl.over(&mut out, x, y);
            }
            for (c, cx, cy, r, opacity) in &blobs {
                let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
                // `radial-gradient(closest-side, colour, transparent)`, then the layer's opacity.
                let a = opacity * (1.0 - d / r).max(0.0);
                if a > 0.0 {
                    for k in 0..3 {
                        out[k] = out[k] * (1.0 - a) + c[k] * a;
                    }
                }
            }
            rgba.extend_from_slice(&[
                (out[0] * 255.0).round() as u8,
                (out[1] * 255.0).round() as u8,
                (out[2] * 255.0).round() as u8,
                255,
            ]);
        }
    }
    (WIDTH as u32, height as u32, rgba)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::oklch;

    #[test]
    fn ease_in_out_matches_css_at_the_ends_and_the_middle() {
        assert!(ease_in_out(0.0).abs() < 1e-6);
        assert!((ease_in_out(1.0) - 1.0).abs() < 1e-6);
        assert!((ease_in_out(0.5) - 0.5).abs() < 1e-4);
        assert!(ease_in_out(0.25) < 0.25, "slow at the start");
    }

    #[test]
    fn an_alternating_animation_goes_there_and_back() {
        assert!(alternate(0.0, 10.0, 0.0).abs() < 1e-6);
        assert!((alternate(10.0, 10.0, 0.0) - 1.0).abs() < 1e-5);
        assert!(alternate(20.0, 10.0, 0.0).abs() < 1e-5);
        // A negative delay starts it part of the way in, as CSS does.
        assert!((alternate(0.0, 10.0, -5.0) - 0.5).abs() < 1e-3);
    }

    #[test]
    fn the_backdrop_is_lit_in_the_corners_and_matches_the_window() {
        let red = [oklch(0.62, 0.2, 25.0); 4];
        let (w, h, px) = paint(
            oklch(0.12, 0.012, 265.0),
            &red,
            0.0,
            (1600.0, 1000.0),
            &Look::default(),
            &[REST_SCALE; 5],
        );
        assert_eq!((w, h), (200, 125));
        assert_eq!(px.len(), 200 * 125 * 4);
        let at = |x: usize, y: usize| {
            let i = (y * w as usize + x) * 4;
            (px[i], px[i + 1], px[i + 2])
        };
        let (r, g, b) = at(10, 10);
        assert!(r > g && r > b, "the top left glows red: {r} {g} {b}");
    }

    fn painted(kind: Kind, t: f64, strength: f32) -> Vec<u8> {
        painted_with(kind, t, strength, &[REST_SCALE; 5])
    }

    fn painted_with(kind: Kind, t: f64, strength: f32, pulse: &[f32; 5]) -> Vec<u8> {
        let colours = [
            oklch(0.62, 0.2, 25.0),
            oklch(0.62, 0.2, 145.0),
            oklch(0.62, 0.2, 265.0),
            oklch(0.62, 0.2, 85.0),
        ];
        let look = Look {
            kind,
            strength,
            ..Look::default()
        };
        paint(
            oklch(0.12, 0.012, 265.0),
            &colours,
            t,
            (1600.0, 1000.0),
            &look,
            pulse,
        )
        .2
    }

    #[test]
    fn a_still_backdrop_does_not_change_with_time_and_a_moving_one_does() {
        assert_eq!(
            painted(Kind::Still, 0.0, 0.8),
            painted(Kind::Still, 37.0, 0.8)
        );
        assert_ne!(
            painted(Kind::Aurora, 0.0, 0.8),
            painted(Kind::Aurora, 5.0, 0.8)
        );
        assert_ne!(painted(Kind::Flow, 0.0, 0.8), painted(Kind::Flow, 5.0, 0.8));
        // The styles are different pictures.
        assert_ne!(
            painted(Kind::Aurora, 3.0, 0.8),
            painted(Kind::Flow, 3.0, 0.8)
        );
    }

    #[test]
    fn a_stronger_backdrop_is_brighter_and_a_weaker_one_is_nearer_the_canvas() {
        let sum = |px: &[u8]| {
            px.as_chunks::<4>()
                .0
                .iter()
                .map(|p| u64::from(p[0]) + u64::from(p[1]) + u64::from(p[2]))
                .sum::<u64>()
        };
        for kind in [Kind::Still, Kind::Aurora, Kind::Flow, Kind::Pulse] {
            assert!(
                sum(&painted(kind, 2.0, 1.0)) > sum(&painted(kind, 2.0, 0.3)),
                "{kind:?}"
            );
        }
    }

    #[test]
    fn the_swirl_turns_and_lights_the_middle_less_sharply() {
        let colours = [
            oklch(0.62, 0.2, 25.0),
            oklch(0.62, 0.2, 145.0),
            oklch(0.62, 0.2, 265.0),
            oklch(0.62, 0.2, 85.0),
        ];
        let look = Look {
            kind: Kind::Flow,
            ..Look::default()
        };
        let a = Swirl::new(&colours, 0.0, (100.0, 62.5), 16.0, &look);
        let b = Swirl::new(&colours, 12.0, (100.0, 62.5), 16.0, &look);
        // A quarter turn (12 of 48 s): what was at twelve o'clock is now at three.
        let (mut top, mut right) = ([0.1; 3], [0.1; 3]);
        a.over(&mut top, 50.0, 5.0);
        b.over(&mut right, 90.0, 31.25);
        for k in 0..3 {
            assert!((top[k] - right[k]).abs() < 0.02, "{top:?} {right:?}");
        }
        // At the centre the blur has mixed every colour: the same whichever way it turns.
        let (mut c0, mut c1) = ([0.1; 3], [0.1; 3]);
        a.over(&mut c0, 50.0, 31.25);
        b.over(&mut c1, 50.0, 31.25);
        for k in 0..3 {
            assert!((c0[k] - c1[k]).abs() < 0.02);
        }
    }

    #[test]
    fn the_listeners_choice_makes_the_look() {
        let mut motion = MotionSettings::default();
        assert_eq!(Look::of(&motion, false, Tone::Dark), Look::default());
        motion.player = PlayerBackdrop::Flow;
        motion.speed = 1.5;
        let look = Look::of(&motion, false, Tone::Light);
        assert_eq!((look.kind, look.speed, look.light), (Kind::Flow, 1.5, true));
        // Reduced motion holds it still, "Theo nhịp" too.
        assert_eq!(Look::of(&motion, true, Tone::Dark).kind, Kind::Still);
        motion.player = PlayerBackdrop::Pulse;
        assert_eq!(Look::of(&motion, false, Tone::Dark).kind, Kind::Pulse);
        assert_eq!(Look::of(&motion, true, Tone::Dark).kind, Kind::Still);
    }

    /// A spectrum of a flat `level` across `bins` bins.
    fn flat(level: u8) -> Vec<u8> {
        vec![level; 1024]
    }

    #[test]
    fn reads_the_bass_and_the_middle_as_the_web_slices_them() {
        // 23.4 Hz a bin: the bass is bins 1 to 7 (160 Hz), the middle 7 to 85 (2 kHz).
        let mut bytes = vec![0u8; 1024];
        bytes[1..7].fill(255);
        let (bass, mid) = pulse_levels(&bytes, 23.4375);
        assert!((bass - 1.0).abs() < 1e-6, "{bass}");
        assert_eq!(mid, 0.0);
        bytes.fill(0);
        bytes[7..85].fill(255);
        let (bass, mid) = pulse_levels(&bytes, 23.4375);
        assert_eq!(bass, 0.0);
        assert!((mid - 1.0).abs() < 1e-6, "{mid}");
        // A short spectrum does not panic.
        assert_eq!(pulse_levels(&[], 23.4375), (0.0, 0.0));
    }

    #[test]
    fn the_blobs_swell_with_the_music_and_settle_when_it_stops() {
        let mut b = Backdrop::default();
        assert!(!b.pulsing());
        let loud = flat(255);
        for step in 0..30 {
            b.listen(f64::from(step) / 30.0, Some((&loud, 23.4375)), 0.8);
        }
        // `0.9 + 1 × (0.55 + 0.8 × 0.45)` = 1.81.
        assert!(
            (b.pulse.scales[0] - 1.81).abs() < 0.03,
            "{:?}",
            b.pulse.scales
        );
        assert!(b.pulsing());
        for step in 30..120 {
            b.listen(f64::from(step) / 30.0, None, 0.8);
        }
        assert!(!b.pulsing(), "{:?}", b.pulse.scales);
    }

    #[test]
    fn the_bass_blobs_follow_the_bass_and_the_others_the_voice() {
        let mut b = Backdrop::default();
        let mut bytes = vec![0u8; 1024];
        bytes[1..7].fill(255);
        for step in 0..30 {
            b.listen(f64::from(step) / 30.0, Some((&bytes, 23.4375)), 0.8);
        }
        let s = b.pulse.scales;
        assert!(s[0] > 1.5 && s[2] > 1.5 && s[4] > 1.5, "{s:?}");
        assert!(s[1] < 1.0 && s[3] < 1.0, "{s:?}");
    }

    #[test]
    fn the_music_reads_the_same_at_any_frame_rate() {
        let loud = flat(255);
        let mut slow = Backdrop::default();
        let mut quick = Backdrop::default();
        // A second of music, read thirty or sixty times, then a tenth of a second of silence.
        for step in 0..=30 {
            slow.listen(f64::from(step) / 30.0, Some((&loud, 23.4375)), 0.8);
        }
        for step in 0..=60 {
            quick.listen(f64::from(step) / 60.0, Some((&loud, 23.4375)), 0.8);
        }
        for step in 1..=3 {
            slow.listen(1.0 + f64::from(step) / 30.0, None, 0.8);
        }
        for step in 1..=6 {
            quick.listen(1.0 + f64::from(step) / 60.0, None, 0.8);
        }
        // The fall is 0.9 a read at sixty a second: six reads in, 53 % is left.
        assert!(
            (slow.pulse.bass - 0.53).abs() < 0.03 && (quick.pulse.bass - 0.53).abs() < 0.03,
            "{} and {}",
            slow.pulse.bass,
            quick.pulse.bass
        );
    }

    #[test]
    fn a_pulsing_backdrop_is_drawn_with_the_blobs_the_music_has_made_bigger() {
        let rest = painted_with(Kind::Pulse, 3.0, 0.8, &[REST_SCALE; 5]);
        let big = painted_with(Kind::Pulse, 3.0, 0.8, &[1.8; 5]);
        assert_ne!(rest, big);
        let sum = |px: &[u8]| {
            px.as_chunks::<4>()
                .0
                .iter()
                .map(|p| u64::from(p[0]) + u64::from(p[1]) + u64::from(p[2]))
                .sum::<u64>()
        };
        assert!(
            sum(&big) > sum(&rest),
            "bigger blobs light more of the picture"
        );
        // The other styles do not read the pulse.
        assert_eq!(
            painted_with(Kind::Aurora, 3.0, 0.8, &[1.8; 5]),
            painted_with(Kind::Aurora, 3.0, 0.8, &[REST_SCALE; 5])
        );
    }

    #[test]
    fn the_clock_runs_at_the_tempo_and_stops_with_the_sheet() {
        let mut b = Backdrop::default();
        let canvas = oklch(0.12, 0.012, 265.0);
        let fast = Look {
            speed: 2.0,
            ..Look::default()
        };
        for tick in 0..=10 {
            b.step(10.0 + f64::from(tick) * 0.1, canvas, fast);
        }
        // A second at twice the tempo: two seconds of the cycle.
        assert!((b.clock - 2.0).abs() < 1e-9, "{}", b.clock);
        // The sheet goes down for a minute and comes back: the lights go on from there.
        b.pause();
        b.step(71.0, canvas, fast);
        assert!((b.clock - 2.0).abs() < 1e-9, "{}", b.clock);
        // A still backdrop is painted once and then left alone.
        let still = Look {
            kind: Kind::Still,
            ..Look::default()
        };
        assert!(!b.step(72.0, canvas, still));
        let before = b.painted;
        assert!(!b.step(73.0, canvas, still));
        assert_eq!(b.painted, before);
    }
}
