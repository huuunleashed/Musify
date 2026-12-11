//! The Now Playing sheet's state (`apps/web/src/player/NowPlaying.tsx`): whether it is up, which
//! panel shows beside the controls, the lyrics and the line being sung, the sleep timer, a drag
//! in the queue, and the backdrop lit by the artwork's colours (`PlayerBackdrop.tsx`).

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rune::{Color, Pixels, Tx, Waker};

use crate::app::State;
use crate::art::Size;
use crate::lyrics::{self, LyricsState};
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
    s.account_menu = false;
    let api = s.api.clone();
    s.now_playing.lyrics.want(&api, &track);
    let panel = s.now_playing.panel;
    show_panel(s, panel, tx);
    tx.focus_when_shown("np-close", false);
}

pub fn close(s: &mut State) {
    s.now_playing.open = false;
    s.now_playing.sleep_open = false;
    s.now_playing.equalizer_open = false;
    s.now_playing.drag = None;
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
    np.backdrop.step(now, s.theme.bg);
    tx.wake_after(BACKDROP_TICK);
    changed
}

// ---------------------------------------------------------------- the backdrop

/// Pixels across the backdrop picture: soft radial light is smooth at any size.
const WIDTH: usize = 200;
/// A palette change cross-fades as the web's registered colour properties do.
const FADE: f64 = 1.4;
/// `--np-strength` at the web's default.
const STRENGTH: f32 = 0.8;

/// The artwork's colours behind the sheet: five soft blobs that drift and swell (the web's
/// default "Hào quang" style), drawn on the CPU into a small picture the GPU stretches over the
/// sheet, as the aurora is.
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
        }
    }
}

impl Backdrop {
    fn set(&mut self, colors: [Color; 4], now: f64) {
        if colors == self.to {
            return;
        }
        self.from = self.shown;
        self.to = colors;
        self.started = Some(now);
    }

    /// Repaints for `now`, at most every `BACKDROP_TICK`: each new picture wakes a frame.
    fn step(&mut self, now: f64, canvas: Color) {
        if now - self.painted < BACKDROP_TICK.as_secs_f64() * 0.9 && self.pixels.size() != (0, 0) {
            return;
        }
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
        let (w, h, rgba) = paint(canvas, &self.shown, now, self.size);
        self.pixels.set(w, h, rgba);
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

/// The backdrop at `t` seconds for a window of `size` points, as RGBA8. Browsers composite in
/// gamma (sRGB-encoded) space, so this does too, to land on the same colours.
pub fn paint(canvas: Color, colors: &[Color; 4], t: f64, size: (f32, f32)) -> (u32, u32, Vec<u8>) {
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
        .map(|b| {
            let (left, top) = (b.place)(w, h, b.size);
            let d = alternate(t, b.drift, b.drift_delay);
            // `np-drift`: translate from (-6, -4) to (10, 8) vmax.
            let (dx, dy) = (-6.0 + 16.0 * d, -4.0 + 12.0 * d);
            // `np-swell`: scale from 0.85 to 1.35, about the blob's centre.
            let scale = 0.85 + 0.5 * alternate(t, b.swell, b.swell_delay);
            let r = b.size / 2.0;
            (
                enc(colors[b.color]),
                left + r + dx,
                top + r + dy,
                r * scale,
                STRENGTH * b.weight,
            )
        })
        .collect();
    let mut rgba = Vec::with_capacity(WIDTH * height * 4);
    for py in 0..height {
        let y = (py as f32 + 0.5) / height as f32 * h;
        for px in 0..WIDTH {
            let x = (px as f32 + 0.5) / WIDTH as f32 * w;
            let mut out = base;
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
        let (w, h, px) = paint(oklch(0.12, 0.012, 265.0), &red, 0.0, (1600.0, 1000.0));
        assert_eq!((w, h), (200, 125));
        assert_eq!(px.len(), 200 * 125 * 4);
        let at = |x: usize, y: usize| {
            let i = (y * w as usize + x) * 4;
            (px[i], px[i + 1], px[i + 2])
        };
        let (r, g, b) = at(10, 10);
        assert!(r > g && r > b, "the top left glows red: {r} {g} {b}");
    }
}
