//! One sound-wave widget at work: what it remembers of the music (`wave.rs`), the picture it
//! draws (`paint.rs`) and when it draws it. The web draws on every animation frame
//! (`WaveformWidget` in `MusicWidgets.tsx`); here a picture is made thirty times a second while
//! there is music and not at all once the wave has settled to its still line.

use rune::{Color, Pixels};

use super::paint::{self, Canvas, Orb, Rgb};
use super::wave::{self, Heard, Memory, Rng, STRAND_FREQUENCY, STRANDS};

/// Seconds between pictures while the wave moves.
const TICK: f64 = 1.0 / 30.0;
/// And with motion reduced: the web draws every 125 ms.
const TICK_REDUCED: f64 = 0.125;
/// The orb's light drifts and swells slowly, and is the costliest picture to paint: half as
/// many a second.
const TICK_ORB: f64 = 2.0 / 30.0;

/// Seconds between this style's pictures while it moves.
pub fn tick(style: Style, reduced: bool) -> f64 {
    match (reduced, style) {
        (true, _) => TICK_REDUCED,
        (false, Style::Orb) => TICK_ORB,
        (false, _) => TICK,
    }
}
/// The longest step the wave's own clock takes, as the web's.
const LONGEST_STEP: f64 = 0.1;
/// The wave and the silk settle below this much motion; bars below this.
const STILL_WAVE: f32 = 0.003;
const STILL_BARS: f32 = 0.01;

/// The widget's picture was made for this, so a change remakes it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Made {
    width: u32,
    height: u32,
    ratio: f32,
    style: Style,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Wave,
    Silk,
    Orb,
    Bars,
    Mirror,
}

impl Style {
    pub fn from_key(key: &str) -> Style {
        match key {
            "silk" => Style::Silk,
            "orb" => Style::Orb,
            "bars" => Style::Bars,
            "mirror" => Style::Mirror,
            _ => Style::Wave,
        }
    }

    fn spectral(self) -> bool {
        matches!(self, Style::Bars | Style::Mirror)
    }
}

/// A colour of the page as the canvas blends it: sRGB, 0 to 1.
pub fn srgb(c: Color) -> Rgb {
    let enc = |v: f32| {
        let v = v.clamp(0.0, 1.0);
        if v <= 0.003_130_8 {
            v * 12.92
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        }
    };
    [enc(c.r), enc(c.g), enc(c.b)]
}

pub struct WaveWidget {
    memory: Memory,
    rng: Rng,
    pub pixels: Pixels,
    canvas: Canvas,
    made: Option<Made>,
    /// The frame clock of the last step.
    last: Option<f64>,
    /// Nothing is left to move: the still line is on screen.
    pub settled: bool,
    /// The colours drawn with, easing towards the cover's.
    colours: Option<[Rgb; 3]>,
}

impl WaveWidget {
    pub fn new(seed: u64) -> Self {
        let mut rng = Rng::new(seed);
        let memory = Memory::fresh(&mut || rng.next());
        Self {
            memory,
            rng,
            pixels: Pixels::new(),
            canvas: Canvas::default(),
            made: None,
            last: None,
            settled: false,
            colours: None,
        }
    }

    /// Whether the picture is due: it is not made yet, its shape changed, or the wave moves and
    /// the next picture's time has come.
    pub fn due(&self, now: f64, size: (f32, f32), ratio: f32, style: Style, reduced: bool) -> bool {
        let want = made_for(size, density(ratio, style), style);
        if self.made != Some(want) {
            return true;
        }
        if self.settled {
            return false;
        }
        let tick = tick(style, reduced);
        // Once per cell of the clock, not a tick after the last picture: the backdrop's cells begin
        // on the same lines, so the two are drawn in one frame.
        self.last
            .is_none_or(|at| (now / tick).floor() > (at / tick).floor())
    }

    /// Makes the picture for `now`. `heard` is the spectrum while the music plays, and `colours`
    /// the cover's first light, the accent and the cover's second light.
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        now: f64,
        size: (f32, f32),
        ratio: f32,
        style: Style,
        heard: Heard,
        colours: [Rgb; 3],
    ) {
        let ratio = density(ratio, style);
        let made = made_for(size, ratio, style);
        let seconds =
            self.last
                .map_or(1.0 / 60.0, |at| (now - at).clamp(0.001, LONGEST_STEP)) as f32;
        self.last = Some(now);
        // Colours ease in as the cover's change (the web's custom properties take 1.4 s).
        let ease = 1.0 - (-seconds / 0.5).exp();
        let shown = match self.colours {
            Some(mut current) => {
                for (c, t) in current.iter_mut().zip(colours) {
                    for k in 0..3 {
                        c[k] += (t[k] - c[k]) * ease;
                    }
                }
                current
            }
            None => colours,
        };
        self.colours = Some(shown);
        self.canvas.begin(made.width as usize, made.height as usize);

        let (w, h) = (made.width as f32, made.height as f32);
        let pad = 16.0 * ratio;
        let reach = (h / 2.0 - pad).max(0.0);
        let span = (w - 2.0 * pad).max(1.0);
        let motion = if style.spectral() {
            let bars = ((size.0 / if style == Style::Mirror { 9.0 } else { 11.0 }).floor()
                as usize)
                .clamp(12, 96);
            let edges = wave::band_edges(bars);
            let energy = self.memory.meter(&edges, heard);
            draw_bars(
                &mut self.canvas,
                &self.memory,
                style == Style::Mirror,
                (pad, span, ratio),
                shown,
            );
            energy
        } else {
            let level = self.memory.listen(seconds, heard);
            match style {
                Style::Silk => draw_silk(
                    &mut self.canvas,
                    &self.memory,
                    level,
                    (pad, span, reach, ratio),
                    shown,
                ),
                Style::Orb => draw_orb(&mut self.canvas, &self.memory, (w, h, pad, ratio), shown),
                _ => draw_waves(
                    &mut self.canvas,
                    &mut self.memory,
                    &mut || self.rng.next(),
                    seconds,
                    (pad, span, reach, ratio),
                    shown,
                ),
            }
            level
        };
        self.pixels
            .set(made.width, made.height, self.canvas.rgba8());
        self.made = Some(made);
        // Without music, the wave is done once it has fallen to its still line.
        let still = if style.spectral() {
            STILL_BARS
        } else {
            STILL_WAVE
        };
        self.settled = heard.is_none() && motion < still;
    }

    /// The music is back: the wave moves again.
    pub fn wake(&mut self) {
        self.settled = false;
    }
}

/// Pixels of the picture to a point of the widget. The orb is all soft light, and the most costly
/// to paint, so it is made at one to a point and the display scales it up.
fn density(ratio: f32, style: Style) -> f32 {
    if style == Style::Orb {
        ratio.min(1.0)
    } else {
        ratio
    }
}

fn made_for(size: (f32, f32), ratio: f32, style: Style) -> Made {
    Made {
        width: (size.0 * ratio).round().max(1.0) as u32,
        height: (size.1 * ratio).round().max(1.0) as u32,
        ratio,
        style,
    }
}

fn draw_waves(
    c: &mut Canvas,
    memory: &mut Memory,
    random: wave::Random,
    seconds: f32,
    (pad, span, reach, ratio): (f32, f32, f32, f32),
    colours: [Rgb; 3],
) {
    let mid = c.h as f32 / 2.0;
    paint::baseline(c, pad, mid, ratio, colours[1]);
    // Points every two points of width: smooth to the eye, cheap to fill.
    let steps = ((span / ratio / 2.0).round() as usize).max(24);
    let step_px = span / steps as f32;
    let mut heights = vec![0.0f32; steps + 1];
    for index in 0..3 {
        let level = memory.levels[index];
        wave::advance(
            &mut memory.layers[index],
            seconds,
            3.0 + 4.0 * level,
            &mut *random,
        );
        if level < 0.004 {
            continue;
        }
        for (step, height) in heights.iter_mut().enumerate() {
            let u = step as f32 / steps as f32 * 2.0 - 1.0;
            *height = wave::height_at(&memory.layers[index], u) * level * reach;
        }
        paint::fill_wave(c, &heights, pad, step_px, mid, colours[index], 0.72);
    }
}

fn draw_silk(
    c: &mut Canvas,
    memory: &Memory,
    level: f32,
    (pad, span, reach, ratio): (f32, f32, f32, f32),
    colours: [Rgb; 3],
) {
    let mid = c.h as f32 / 2.0;
    paint::baseline(c, pad, mid, ratio, colours[1]);
    let steps = ((span / ratio / 2.0).round() as usize).max(24);
    let step_px = span / steps as f32;
    let width = c.w as f32;
    let mut ys = vec![0.0f32; steps + 1];
    for strand in STRANDS {
        for (step, y) in ys.iter_mut().enumerate() {
            let u = step as f32 / steps as f32 * 2.0 - 1.0;
            *y = mid
                - wave::strand_at(u, memory.phase, STRAND_FREQUENCY)
                    * strand.scale
                    * level
                    * reach
                    * 0.95;
        }
        paint::stroke_curve(
            c,
            &ys,
            pad,
            step_px,
            strand.width * ratio,
            &colours,
            (pad, width - pad),
            strand.alpha,
        );
    }
}

fn draw_orb(
    c: &mut Canvas,
    memory: &Memory,
    (w, h, pad, _ratio): (f32, f32, f32, f32),
    colours: [Rgb; 3],
) {
    let size = (w.min(h) / 2.0 - pad).max(1.0);
    let level = memory.overall();
    paint::draw_orb(
        c,
        &Orb {
            centre: (w / 2.0, h / 2.0),
            radius: size * (0.8 + 0.2 * level),
            reach: size + pad,
            halo: 0.12 + 0.3 * level,
            colours,
            levels: memory.levels,
            turn: memory.turn,
        },
    );
}

fn draw_bars(
    c: &mut Canvas,
    memory: &Memory,
    mirror: bool,
    (pad, span, _ratio): (f32, f32, f32),
    colours: [Rgb; 3],
) {
    let bars = memory.meters.len().max(1);
    let (w, h) = (c.w as f32, c.h as f32);
    let step = span / bars as f32;
    let thick = (step * 0.62).max(2.0);
    let room = if mirror {
        (h - pad * 2.0) / 2.0
    } else {
        h - pad * 2.0
    };
    for (index, level) in memory.meters.iter().enumerate() {
        let x = pad + step * index as f32 + (step - thick) / 2.0;
        let shown = (level / memory.loudest).min(1.0);
        let size = (shown * room).max(thick);
        let y = if mirror {
            h / 2.0 - size / 2.0
        } else {
            h - pad - size
        };
        paint::fill_capsule(
            c,
            x,
            y,
            thick,
            size,
            &colours,
            (pad, w - pad),
            0.45 + shown * 0.55,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const COLOURS: [Rgb; 3] = [[1.0, 0.2, 0.2], [0.2, 1.0, 0.6], [0.3, 0.3, 1.0]];

    fn loud() -> Vec<u8> {
        vec![180; 1024]
    }

    fn lit(w: &WaveWidget) -> usize {
        w.canvas
            .rgba8()
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[3] > 8)
            .count()
    }

    #[test]
    fn makes_a_picture_the_size_of_its_widget_at_the_displays_scale() {
        let mut w = WaveWidget::new(1);
        assert!(w.due(0.0, (400.0, 120.0), 2.0, Style::Wave, false));
        w.step(0.0, (400.0, 120.0), 2.0, Style::Wave, None, COLOURS);
        assert_eq!(w.pixels.size(), (800, 240));
        assert!(!w.due(0.0, (400.0, 120.0), 2.0, Style::Wave, false) || w.settled);
        // Another size or another style is another picture.
        assert!(w.due(0.0, (401.0, 120.0), 2.0, Style::Wave, false));
        assert!(w.due(0.0, (400.0, 120.0), 2.0, Style::Silk, false));
    }

    #[test]
    fn paints_thirty_times_a_second_and_eight_with_motion_reduced() {
        let mut w = WaveWidget::new(2);
        w.step(
            0.0,
            (300.0, 100.0),
            1.0,
            Style::Wave,
            Some((&loud(), 23.4)),
            COLOURS,
        );
        assert!(!w.due(0.01, (300.0, 100.0), 1.0, Style::Wave, false));
        assert!(w.due(0.034, (300.0, 100.0), 1.0, Style::Wave, false));
        assert!(!w.due(0.05, (300.0, 100.0), 1.0, Style::Wave, true));
        assert!(w.due(0.13, (300.0, 100.0), 1.0, Style::Wave, true));
    }

    #[test]
    fn the_orb_is_made_at_half_the_rate_and_one_pixel_to_a_point() {
        assert!((tick(Style::Orb, false) - 2.0 * tick(Style::Wave, false)).abs() < 1e-9);
        assert!((tick(Style::Orb, true) - tick(Style::Wave, true)).abs() < 1e-9);
        let mut orb = WaveWidget::new(4);
        orb.step(
            0.0,
            (300.0, 300.0),
            2.0,
            Style::Orb,
            Some((&loud(), 23.4)),
            COLOURS,
        );
        assert_eq!(orb.pixels.size(), (300, 300));
        assert!(!orb.due(0.04, (300.0, 300.0), 2.0, Style::Orb, false));
        assert!(orb.due(0.07, (300.0, 300.0), 2.0, Style::Orb, false));
        let mut wave = WaveWidget::new(5);
        wave.step(0.0, (300.0, 300.0), 2.0, Style::Wave, None, COLOURS);
        assert_eq!(wave.pixels.size(), (600, 600));
    }

    #[test]
    fn each_style_draws_something_while_there_is_music() {
        for style in [
            Style::Wave,
            Style::Silk,
            Style::Orb,
            Style::Bars,
            Style::Mirror,
        ] {
            let mut w = WaveWidget::new(3);
            for k in 0..60 {
                w.step(
                    f64::from(k) / 30.0,
                    (360.0, 120.0),
                    1.0,
                    style,
                    Some((&loud(), 23.4)),
                    COLOURS,
                );
            }
            assert!(lit(&w) > 400, "{style:?} drew {} pixels", lit(&w));
            assert!(!w.settled, "{style:?}");
        }
    }

    #[test]
    fn settles_to_a_still_line_once_the_music_has_stopped_and_stays_until_it_returns() {
        let mut w = WaveWidget::new(4);
        for k in 0..60 {
            w.step(
                f64::from(k) / 30.0,
                (360.0, 120.0),
                1.0,
                Style::Wave,
                Some((&loud(), 23.4)),
                COLOURS,
            );
        }
        let busy = lit(&w);
        let mut t = 2.0;
        while !w.settled {
            t += 1.0 / 30.0;
            w.step(t, (360.0, 120.0), 1.0, Style::Wave, None, COLOURS);
            assert!(t < 30.0, "never settled");
        }
        // Down to the baseline, nothing taller.
        assert!(lit(&w) < busy / 4, "{} against {busy}", lit(&w));
        assert!(!w.due(t + 1.0, (360.0, 120.0), 1.0, Style::Wave, false));
        w.wake();
        assert!(w.due(t + 1.0, (360.0, 120.0), 1.0, Style::Wave, false));
    }

    #[test]
    fn the_colours_ease_towards_the_covers() {
        let mut w = WaveWidget::new(5);
        w.step(0.0, (200.0, 80.0), 1.0, Style::Wave, None, [[0.0; 3]; 3]);
        w.step(0.03, (200.0, 80.0), 1.0, Style::Wave, None, [[1.0; 3]; 3]);
        let after = w.colours.unwrap()[0][0];
        assert!(after > 0.0 && after < 0.2, "{after}");
    }

    #[test]
    fn a_style_the_web_does_not_know_is_the_wave() {
        assert_eq!(Style::from_key("silk"), Style::Silk);
        assert_eq!(Style::from_key("nonsense"), Style::Wave);
    }

    #[test]
    fn the_page_colours_are_encoded_as_a_browser_blends_them() {
        let white = srgb(Color::WHITE);
        assert!(white.iter().all(|c| (c - 1.0).abs() < 1e-4));
        // Linear 0.2 is sRGB 0.484.
        let grey = srgb(Color {
            r: 0.2,
            g: 0.2,
            b: 0.2,
            a: 1.0,
        });
        assert!((grey[0] - 0.484).abs() < 0.002);
    }
}
