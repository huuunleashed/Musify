//! The aurora field behind everything (`apps/web/src/design/aurora.css`): four radial lights on
//! the canvas, placed in `vmax` as the web app places them, plus a faint grain.
//!
//! It is drawn on the CPU into a small picture that the GPU stretches over the window: a radial
//! gradient that soft is smooth at any size, so 160 pixels across is enough, and it costs a
//! few kilobytes where three blurred layers cost tens of megabytes. A palette change
//! cross-fades over 1.4 s, as the web app's registered colour properties do.
//!
//! The lights breathe as the web's default backdrop does (`data-backdrop="breathe"`): each
//! drifts and swells on its own slow cycle. They move a few points a second, so the picture is
//! painted ten times a second rather than sixty (a step moves no pixel by more than a level).
//! They hold still where they are while nobody is looking (the window in the background, the
//! Now Playing sheet over them) and rest while motion is reduced.
//!
//! The listener's settings shape the field (`Field`): a light scheme lays the lights on with
//! multiply at lower strength, OLED lowers them, "Nhẹ, đứng yên" holds them thin and still,
//! "Tắt" draws none; and "Nền ứng dụng" picks breathing or the freer flow.

use rune::{Color, Easing, Pixels};

use crate::settings::scheme::{AuroraLevel, Scheme, Tone};

/// Pixels across the field picture.
const WIDTH: usize = 160;
const FADE: f64 = 1.4;
/// Seconds between pictures while the lights breathe.
pub const BREATH_TICK: f64 = 0.1;
/// And while they flow: they cover ten times the ground in a second.
pub const FLOW_TICK: f64 = 0.05;

/// What the lights do this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Breath {
    /// Drift and swell (`data-backdrop="breathe"`).
    Run,
    /// Wander wider and swell quicker (`data-backdrop="flow"`).
    Flow,
    /// Stay where they are, and pick up from there when they run again.
    Hold,
    /// Stand at their resting places (reduced motion: the web's `animation: none`).
    Rest,
}

impl Breath {
    /// Seconds between pictures while the lights move; `None` while they do not.
    fn tick(self) -> Option<f64> {
        match self {
            Breath::Run => Some(BREATH_TICK),
            Breath::Flow => Some(FLOW_TICK),
            Breath::Hold | Breath::Rest => None,
        }
    }
}

/// What the page's scheme and strength make of the field: the canvas, how strongly each light
/// shows, and whether they are laid on with multiply (`themes.css`, `aurora.css`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Field {
    pub canvas: Color,
    pub opacity: [f32; 4],
    /// On a light canvas the lights sit under multiply, or they wash out to grey.
    pub multiply: bool,
    /// "Tắt": no light at all, and no grain.
    pub off: bool,
}

impl Field {
    /// The dark scheme at full strength, on `canvas`.
    pub fn dark(canvas: Color) -> Self {
        Self::of(Scheme::Dark, AuroraLevel::Full, canvas)
    }

    pub fn of(scheme: Scheme, level: AuroraLevel, canvas: Color) -> Self {
        // `.aurora-light` and its nth-children, then the light tone's and OLED's own.
        let mut opacity = match scheme {
            Scheme::Light | Scheme::Paper => [0.34, 0.34, 0.22, 0.22],
            Scheme::Oled => [0.3, 0.3, 0.18, 0.18],
            _ => [
                LIGHTS[0].opacity,
                LIGHTS[1].opacity,
                LIGHTS[2].opacity,
                LIGHTS[3].opacity,
            ],
        };
        if level == AuroraLevel::Subtle {
            // `[data-aurora='subtle']` sets 0.2 on every light, but the light tone's and
            // OLED's rules for the last two are the more specific and stand.
            let keeps = scheme.tone() == Tone::Light || scheme == Scheme::Oled;
            let sparse = if keeps { 2 } else { 4 };
            opacity[..sparse].fill(0.2);
        }
        Self {
            canvas,
            opacity,
            multiply: scheme.tone() == Tone::Light,
            off: level == AuroraLevel::Off,
        }
    }

    /// The grain's strength over the field (`.aurora-grain`: 0.07 in overlay, 0.05 in
    /// multiply on a light canvas). Drawn over normally here, at half.
    pub fn grain(&self) -> f32 {
        if self.off {
            0.0
        } else if self.multiply {
            0.025
        } else {
            0.035
        }
    }
}

/// Grain tile side, pixels.
pub const GRAIN: usize = 96;

/// One light: its centre and radius in `vmax` from the top-left (right and bottom anchors are
/// resolved against the window), and its opacity.
struct Light {
    x: fn(f32, f32) -> f32,
    y: fn(f32, f32) -> f32,
    opacity: f32,
    cycle: Cycle,
}

/// `width: 70vmax` with `closest-side`: radius 35vmax. Positions from `.aurora-light:nth-child`.
const RADIUS: f32 = 35.0;
const LIGHTS: [Light; 4] = [
    Light {
        x: |_, _| -18.0 + RADIUS,
        y: |_, _| -28.0 + RADIUS,
        opacity: 0.5,
        cycle: Cycle {
            drift: 38.0,
            swell: 11.0,
            drift_delay: 0.0,
            swell_delay: 0.0,
        },
    },
    Light {
        x: |w, _| w + 22.0 - RADIUS,
        y: |_, _| -34.0 + RADIUS,
        opacity: 0.5,
        cycle: Cycle {
            drift: 47.0,
            swell: 13.0,
            drift_delay: -20.0,
            swell_delay: -5.0,
        },
    },
    Light {
        x: |_, _| 12.0 + RADIUS,
        y: |_, h| h + 40.0 - RADIUS,
        opacity: 0.34,
        cycle: Cycle {
            drift: 53.0,
            swell: 9.0,
            drift_delay: -41.0,
            swell_delay: -3.0,
        },
    },
    Light {
        x: |w, _| w + 8.0 - RADIUS,
        y: |_, h| h + 36.0 - RADIUS,
        opacity: 0.3,
        cycle: Cycle {
            drift: 43.0,
            swell: 15.0,
            drift_delay: -9.0,
            swell_delay: -8.0,
        },
    },
];

/// A light's two animations (`--drift`, `--swell` and the `animation-delay` of its
/// `nth-child`), both `ease-in-out infinite alternate`.
struct Cycle {
    drift: f64,
    swell: f64,
    drift_delay: f64,
    swell_delay: f64,
}

/// `aurora-drift`: `translate` from (-4, -2) to (9, 6) vmax.
const DRIFT_FROM: (f32, f32) = (-4.0, -2.0);
const DRIFT_TO: (f32, f32) = (9.0, 6.0);
/// `aurora-breathe`: `scale` from 0.92 to 1.3.
const SWELL: (f32, f32) = (0.92, 1.3);

/// Where an `alternate` animation of `period` seconds started `delay` seconds after the clock's
/// zero stands at `t`: 0 at its `from`, 1 at its `to`, eased in and out.
fn alternate(t: f64, period: f64, delay: f64) -> f32 {
    let p = ((t - delay) / period).rem_euclid(2.0);
    let p = if p > 1.0 { 2.0 - p } else { p };
    Easing::EASE_IN_OUT.eval(p as f32)
}

/// `aurora-wander`: `translate` through (-12, -6), (14, 3) and (2, 15) vmax, each leg eased.
const WANDER: [(f32, f32); 3] = [(-12.0, -6.0), (14.0, 3.0), (2.0, 15.0)];

/// Where `aurora-wander` stands at `t`: an `alternate` animation whose three keyframes ease
/// each leg on its own.
fn wander(t: f64, period: f64, delay: f64) -> (f32, f32) {
    let p = ((t - delay) / period).rem_euclid(2.0);
    let p = if p > 1.0 { 2.0 - p } else { p } as f32;
    let (from, to, u) = if p < 0.5 {
        (WANDER[0], WANDER[1], p * 2.0)
    } else {
        (WANDER[1], WANDER[2], (p - 0.5) * 2.0)
    };
    let e = Easing::EASE_IN_OUT.eval(u);
    (from.0 + (to.0 - from.0) * e, from.1 + (to.1 - from.1) * e)
}

impl Cycle {
    /// The light's offset in vmax and its scale at `t` seconds; still (no offset, scale 1)
    /// for `None`, the field at rest. Flowing, it wanders at twice the pace and swells at
    /// 1.7 times it (`data-backdrop="flow"`).
    fn at(&self, t: Option<f64>, flow: bool) -> ((f32, f32), f32) {
        let Some(t) = t else {
            return ((0.0, 0.0), 1.0);
        };
        let lerp = |a: f32, b: f32, k: f32| a + (b - a) * k;
        if flow {
            let s = alternate(t, self.swell * 0.6, self.swell_delay);
            return (
                wander(t, self.drift * 0.5, self.drift_delay),
                lerp(SWELL.0, SWELL.1, s),
            );
        }
        let d = alternate(t, self.drift, self.drift_delay);
        let s = alternate(t, self.swell, self.swell_delay);
        (
            (
                lerp(DRIFT_FROM.0, DRIFT_TO.0, d),
                lerp(DRIFT_FROM.1, DRIFT_TO.1, d),
            ),
            lerp(SWELL.0, SWELL.1, s),
        )
    }
}

pub struct Aurora {
    pub pixels: Pixels,
    pub grain: Pixels,
    field: Field,
    from: [Color; 4],
    to: [Color; 4],
    started: Option<f64>,
    shown: [Color; 4],
    /// The dominant hue, which the accent takes (`--aurora-hue`): it fades with the lights, as
    /// a number, so it sweeps through the hues between as the web's registered property does.
    from_hue: f32,
    to_hue: f32,
    hue: f32,
    /// Window size in points the picture was drawn for (its aspect).
    size: (f32, f32),
    /// Seconds the lights have breathed: their place in their cycles. It stands still while
    /// they hold, so they pick up where they stopped rather than jump.
    clock: f64,
    /// When the clock last moved on, while they run.
    ticked: Option<f64>,
    /// Painted at their resting places.
    resting: bool,
    /// Painted for the flowing cycles.
    flowing: bool,
    /// The field's look changed since the last picture.
    restyled: bool,
}

impl Aurora {
    pub fn new(canvas: Color, lights: [Color; 4]) -> Self {
        Self {
            pixels: Pixels::new(),
            grain: grain(),
            field: Field::dark(canvas),
            from: lights,
            to: lights,
            started: None,
            shown: lights,
            from_hue: crate::theme::RESTING_HUE,
            to_hue: crate::theme::RESTING_HUE,
            hue: crate::theme::RESTING_HUE,
            size: (0.0, 0.0),
            clock: 0.0,
            ticked: None,
            resting: false,
            flowing: false,
            restyled: false,
        }
    }

    /// The scheme's canvas and the strength the listener chose: the next step repaints.
    pub fn set_field(&mut self, field: Field) {
        if field != self.field {
            self.field = field;
            self.restyled = true;
        }
    }

    pub fn field(&self) -> &Field {
        &self.field
    }

    /// New colours and hue: fades to them from wherever the field is now.
    pub fn set(&mut self, lights: [Color; 4], hue: f32, now: f64) {
        if lights == self.to && hue == self.to_hue {
            return;
        }
        self.from = self.shown;
        self.to = lights;
        self.from_hue = self.hue;
        self.to_hue = hue;
        self.started = Some(now);
    }

    /// The hue the field shows now, for the accent.
    pub fn hue(&self) -> f32 {
        self.hue
    }

    /// Steps the fade and the breathing and repaints when anything moved or the window's shape
    /// changed. Returns whether it repainted, and in how many seconds it wants to be stepped
    /// again (`None` when still: no breath and no fade running).
    pub fn step(&mut self, now: f64, window: (f32, f32), breath: Breath) -> (bool, Option<f64>) {
        let mut dirty = std::mem::take(&mut self.restyled);
        match breath {
            Breath::Run | Breath::Flow => {
                let tick = breath.tick().unwrap_or(BREATH_TICK);
                if let Some(at) = self.ticked {
                    // A wake can land a hair early; waiting a whole tick more would halve the
                    // rate. A late one moves on by a tick or two at most, never a jump.
                    if now - at >= tick * 0.8 {
                        self.clock += (now - at).min(tick * 2.0);
                        self.ticked = Some(now);
                        dirty = true;
                    }
                } else {
                    // Starting, or after a hold: the clock moves on from the next tick.
                    self.ticked = Some(now);
                }
                if self.resting || self.flowing != (breath == Breath::Flow) {
                    self.resting = false;
                    self.flowing = breath == Breath::Flow;
                    dirty = true;
                }
            }
            Breath::Hold => self.ticked = None,
            Breath::Rest => {
                self.ticked = None;
                if !self.resting {
                    self.resting = true;
                    dirty = true;
                }
            }
        }
        if let Some(t0) = self.started {
            let k = ((now - t0) / FADE).clamp(0.0, 1.0) as f32;
            let e = ease(k);
            if k >= 1.0 {
                // Land on the target itself: a mix at 1.0 can round a hair off it.
                self.shown = self.to;
                self.hue = self.to_hue;
                self.started = None;
            } else {
                for i in 0..4 {
                    self.shown[i] = self.from[i].mix(self.to[i], e);
                }
                self.hue = self.from_hue + (self.to_hue - self.from_hue) * e;
            }
            dirty = true;
        }
        let aspect_changed =
            window.0 > 0.0 && window.1 > 0.0 && (aspect(window) - aspect(self.size)).abs() > 0.01;
        if aspect_changed {
            self.size = window;
            dirty = true;
        }
        let repaint = dirty || self.pixels.size() == (0, 0);
        if repaint {
            let (w, h, rgba) = paint(
                &self.field,
                &self.shown,
                if self.size.0 > 0.0 {
                    self.size
                } else {
                    (1280.0, 820.0)
                },
                (!self.resting).then_some(self.clock),
                self.flowing,
            );
            self.pixels.set(w, h, rgba);
        }
        let next = if self.started.is_some() {
            Some(0.0)
        } else {
            breath.tick()
        };
        (repaint, next)
    }
}

fn aspect(s: (f32, f32)) -> f32 {
    if s.1 > 0.0 { s.0 / s.1 } else { 0.0 }
}

/// CSS `ease`, near enough: a smoothstep.
fn ease(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

fn to_srgb(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// The field for a window of `size` points, as RGBA8. Browsers blend gradients in gamma
/// (sRGB-encoded) space, so this does too, to land on the same colours.
/// `t` places breathing lights where their cycles have them; `None` paints them at rest.
/// `flow` runs the flowing cycles. On a light canvas the lights multiply into it.
pub fn paint(
    field: &Field,
    lights: &[Color; 4],
    size: (f32, f32),
    t: Option<f64>,
    flow: bool,
) -> (u32, u32, Vec<u8>) {
    let height = ((WIDTH as f32) * size.1 / size.0)
        .round()
        .clamp(16.0, 400.0) as usize;
    let vmax = size.0.max(size.1) / 100.0;
    let (w_vmax, h_vmax) = (size.0 / vmax, size.1 / vmax);
    let enc = |c: Color| [to_srgb(c.r), to_srgb(c.g), to_srgb(c.b)];
    let base = enc(field.canvas);
    let lit: Vec<([f32; 3], f32, f32, f32, f32)> = if field.off {
        Vec::new()
    } else {
        LIGHTS
            .iter()
            .zip(lights)
            .zip(field.opacity)
            .map(|((l, c), opacity)| {
                let ((dx, dy), scale) = l.cycle.at(t, flow);
                (
                    enc(*c),
                    (l.x)(w_vmax, h_vmax) + dx,
                    (l.y)(w_vmax, h_vmax) + dy,
                    opacity,
                    RADIUS * scale,
                )
            })
            .collect()
    };
    let mut rgba = Vec::with_capacity(WIDTH * height * 4);
    for py in 0..height {
        let y = (py as f32 + 0.5) / height as f32 * h_vmax;
        for px in 0..WIDTH {
            let x = (px as f32 + 0.5) / WIDTH as f32 * w_vmax;
            let mut out = base;
            for (c, cx, cy, opacity, radius) in &lit {
                let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
                let a = opacity * (1.0 - d / radius).max(0.0);
                for k in 0..3 {
                    // Normal: the light over the field. Multiply: the field times the light.
                    let source = if field.multiply { out[k] * c[k] } else { c[k] };
                    out[k] = out[k] * (1.0 - a) + source * a;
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

/// A tile of grey value noise, the web app's `feTurbulence` grain in spirit.
fn grain() -> Pixels {
    let mut seed: u32 = 0x9E37_79B9;
    let mut rgba = Vec::with_capacity(GRAIN * GRAIN * 4);
    for _ in 0..GRAIN * GRAIN {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let v = (seed >> 24) as u8;
        rgba.extend_from_slice(&[v, v, v, 255]);
    }
    Pixels::from_rgba(GRAIN as u32, GRAIN as u32, rgba)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::oklch;

    fn canvas() -> Color {
        oklch(0.12, 0.012, 265.0)
    }

    fn dark() -> Field {
        Field::dark(canvas())
    }

    #[test]
    fn the_field_matches_the_window_shape() {
        let (w, h, px) = paint(
            &dark(),
            &crate::theme::resting_aurora(),
            (1600.0, 1000.0),
            None,
            false,
        );
        assert_eq!((w, h), (160, 100));
        assert_eq!(px.len(), 160 * 100 * 4);
    }

    #[test]
    fn the_top_left_is_lit_and_the_middle_is_near_the_canvas() {
        let lights = crate::theme::resting_aurora();
        let (w, _, px) = paint(&dark(), &lights, (1600.0, 1000.0), None, false);
        let at = |x: usize, y: usize| {
            let i = (y * w as usize + x) * 4;
            px[i] as u32 + px[i + 1] as u32 + px[i + 2] as u32
        };
        assert!(
            at(25, 10) > at(80, 55),
            "the first light glows at the top left"
        );
    }

    #[test]
    fn a_fade_runs_for_its_length_and_stops() {
        let mut a = Aurora::new(canvas(), crate::theme::resting_aurora());
        assert_eq!(a.step(0.0, (1280.0, 820.0), Breath::Hold), (true, None));
        a.set([oklch(0.6, 0.2, 20.0); 4], 20.0, 1.0);
        assert_eq!(
            a.step(1.5, (1280.0, 820.0), Breath::Hold),
            (true, Some(0.0))
        );
        // Half way through the hue's sweep, eased: between the two, not at either.
        assert!(a.hue() < 165.0 && a.hue() > 20.0, "{}", a.hue());
        assert_eq!(a.step(2.5, (1280.0, 820.0), Breath::Hold), (true, None));
        assert_eq!(a.step(3.0, (1280.0, 820.0), Breath::Hold), (false, None));
        assert_eq!(a.shown, [oklch(0.6, 0.2, 20.0); 4]);
        assert_eq!(a.hue(), 20.0);
    }

    #[test]
    fn breathing_repaints_ten_times_a_second_and_rests_when_asked() {
        let mut a = Aurora::new(canvas(), crate::theme::resting_aurora());
        let shape = (1280.0, 820.0);
        // The first picture, then one each tick.
        assert_eq!(a.step(10.0, shape, Breath::Run), (true, Some(BREATH_TICK)));
        // Too soon for the next picture, but it still wants stepping.
        assert_eq!(
            a.step(10.05, shape, Breath::Run),
            (false, Some(BREATH_TICK))
        );
        assert_eq!(a.step(10.1, shape, Breath::Run), (true, Some(BREATH_TICK)));
        // Motion reduced: one last picture at rest, then nothing.
        assert_eq!(a.step(10.2, shape, Breath::Rest), (true, None));
        assert_eq!(a.step(10.3, shape, Breath::Rest), (false, None));
    }

    #[test]
    fn flowing_repaints_twenty_times_a_second() {
        let mut a = Aurora::new(canvas(), crate::theme::resting_aurora());
        let shape = (1280.0, 820.0);
        assert_eq!(a.step(10.0, shape, Breath::Flow), (true, Some(FLOW_TICK)));
        assert_eq!(a.step(10.02, shape, Breath::Flow), (false, Some(FLOW_TICK)));
        assert_eq!(a.step(10.05, shape, Breath::Flow), (true, Some(FLOW_TICK)));
        // Going from breathing to flowing repaints at once: the cycles are other ones.
        let mut b = Aurora::new(canvas(), crate::theme::resting_aurora());
        b.step(5.0, shape, Breath::Run);
        assert!(b.step(5.01, shape, Breath::Flow).0);
    }

    #[test]
    fn held_lights_stay_put_and_pick_up_where_they_stopped() {
        let mut a = Aurora::new(canvas(), crate::theme::resting_aurora());
        let shape = (1280.0, 820.0);
        a.step(0.0, shape, Breath::Run);
        a.step(0.1, shape, Breath::Run);
        a.step(0.2, shape, Breath::Run);
        assert!((a.clock - 0.2).abs() < 1e-9);
        // In the background for half a minute: no pictures, no wakes.
        assert_eq!(a.step(0.3, shape, Breath::Hold), (false, None));
        assert_eq!(a.step(30.0, shape, Breath::Hold), (false, None));
        // Back: the same picture until the next tick, then on from 0.2 s, not from 30.
        assert_eq!(a.step(30.0, shape, Breath::Run), (false, Some(BREATH_TICK)));
        assert_eq!(a.step(30.1, shape, Breath::Run), (true, Some(BREATH_TICK)));
        assert!((a.clock - 0.3).abs() < 1e-9, "{}", a.clock);
    }

    #[test]
    fn a_new_field_repaints_once() {
        let mut a = Aurora::new(canvas(), crate::theme::resting_aurora());
        let shape = (1280.0, 820.0);
        assert_eq!(a.step(0.0, shape, Breath::Hold), (true, None));
        assert_eq!(a.step(0.1, shape, Breath::Hold), (false, None));
        a.set_field(Field::of(
            Scheme::Paper,
            AuroraLevel::Full,
            oklch(0.955, 0.014, 80.0),
        ));
        assert_eq!(a.step(0.2, shape, Breath::Hold), (true, None));
        assert_eq!(a.step(0.3, shape, Breath::Hold), (false, None));
        // The same field again is no change.
        a.set_field(Field::of(
            Scheme::Paper,
            AuroraLevel::Full,
            oklch(0.955, 0.014, 80.0),
        ));
        assert_eq!(a.step(0.4, shape, Breath::Hold), (false, None));
    }

    #[test]
    fn a_breath_moves_no_pixel_by_more_than_a_level() {
        let lights = crate::theme::resting_aurora();
        let mut worst = 0u8;
        let mut t = 0.0;
        let field = dark();
        let (_, _, mut last) = paint(&field, &lights, (1440.0, 900.0), Some(t), false);
        while t < 120.0 {
            t += BREATH_TICK;
            let (_, _, next) = paint(&field, &lights, (1440.0, 900.0), Some(t), false);
            for (a, b) in last.iter().zip(&next) {
                worst = worst.max(a.abs_diff(*b));
            }
            last = next;
        }
        eprintln!("worst step: {worst}");
        assert!(
            worst <= 1,
            "a step of {worst} levels would show as stepping"
        );
    }

    #[test]
    fn a_flow_step_stays_within_a_couple_of_levels() {
        let lights = crate::theme::resting_aurora();
        let field = dark();
        let mut worst = 0u8;
        let mut t = 0.0;
        let (_, _, mut last) = paint(&field, &lights, (1440.0, 900.0), Some(t), true);
        while t < 90.0 {
            t += FLOW_TICK;
            let (_, _, next) = paint(&field, &lights, (1440.0, 900.0), Some(t), true);
            for (a, b) in last.iter().zip(&next) {
                worst = worst.max(a.abs_diff(*b));
            }
            last = next;
        }
        eprintln!("worst flow step: {worst}");
        assert!(
            worst <= 2,
            "a step of {worst} levels would show as stepping"
        );
    }

    #[test]
    fn the_lights_follow_the_webs_cycles() {
        let first = &LIGHTS[0].cycle;
        // At rest: in place, at full size.
        assert_eq!(first.at(None, false), ((0.0, 0.0), 1.0));
        // At the start of its cycle the drift is at `from`; one period later at `to`; two
        // periods later back at `from` (alternate).
        let ((x0, y0), s0) = first.at(Some(0.0), false);
        assert!((x0 - DRIFT_FROM.0).abs() < 1e-4 && (y0 - DRIFT_FROM.1).abs() < 1e-4);
        assert!((s0 - SWELL.0).abs() < 1e-4);
        let ((x1, y1), _) = first.at(Some(38.0), false);
        assert!((x1 - DRIFT_TO.0).abs() < 1e-3 && (y1 - DRIFT_TO.1).abs() < 1e-3);
        let ((x2, _), _) = first.at(Some(76.0), false);
        assert!((x2 - DRIFT_FROM.0).abs() < 1e-3);
        // The swell peaks at its own period (11 s), on its own clock.
        let (_, s1) = first.at(Some(11.0), false);
        assert!((s1 - SWELL.1).abs() < 1e-3, "{s1}");
        // A negative delay starts a light part-way through its cycle.
        assert_ne!(
            LIGHTS[1].cycle.at(Some(0.0), false),
            LIGHTS[0].cycle.at(Some(0.0), false)
        );
    }

    #[test]
    fn flowing_wanders_through_three_places_on_half_the_drift() {
        let first = &LIGHTS[0].cycle;
        // `aurora-wander` over half the drift (19 s): from the first place, through the
        // second at the middle of a pass, to the third at its end.
        let ((x0, y0), _) = first.at(Some(0.0), true);
        assert!((x0 - WANDER[0].0).abs() < 1e-3 && (y0 - WANDER[0].1).abs() < 1e-3);
        let ((x1, y1), _) = first.at(Some(9.5), true);
        assert!((x1 - WANDER[1].0).abs() < 1e-3 && (y1 - WANDER[1].1).abs() < 1e-3);
        let ((x2, y2), _) = first.at(Some(19.0), true);
        assert!((x2 - WANDER[2].0).abs() < 1e-3 && (y2 - WANDER[2].1).abs() < 1e-3);
        // And it swells in 60 % of the time: the peak is at 6.6 s, not 11.
        let (_, s) = first.at(Some(6.6), true);
        assert!((s - SWELL.1).abs() < 1e-3, "{s}");
    }

    #[test]
    fn the_scheme_and_strength_set_how_strongly_each_light_shows() {
        let c = canvas();
        assert_eq!(
            Field::of(Scheme::Dark, AuroraLevel::Full, c).opacity,
            [0.5, 0.5, 0.34, 0.3]
        );
        let light = Field::of(Scheme::Light, AuroraLevel::Full, c);
        assert_eq!(light.opacity, [0.34, 0.34, 0.22, 0.22]);
        assert!(light.multiply);
        assert_eq!(
            Field::of(Scheme::Oled, AuroraLevel::Full, c).opacity,
            [0.3, 0.3, 0.18, 0.18]
        );
        // "Nhẹ": 0.2 on every light, but the light tone's and OLED's own last two stand.
        assert_eq!(
            Field::of(Scheme::Dusk, AuroraLevel::Subtle, c).opacity,
            [0.2; 4]
        );
        assert_eq!(
            Field::of(Scheme::Paper, AuroraLevel::Subtle, c).opacity,
            [0.2, 0.2, 0.22, 0.22]
        );
        assert_eq!(
            Field::of(Scheme::Oled, AuroraLevel::Subtle, c).opacity,
            [0.2, 0.2, 0.18, 0.18]
        );
        let off = Field::of(Scheme::Dark, AuroraLevel::Off, c);
        assert!(off.off && off.grain() == 0.0);
    }

    #[test]
    fn a_light_canvas_is_darkened_by_the_lights_and_an_off_field_is_flat() {
        let lights = crate::theme::resting_aurora();
        let paper = oklch(0.955, 0.014, 80.0);
        let full = Field::of(Scheme::Paper, AuroraLevel::Full, paper);
        let (w, _, lit) = paint(&full, &lights, (1600.0, 1000.0), None, false);
        let (_, _, flat) = paint(
            &Field::of(Scheme::Paper, AuroraLevel::Off, paper),
            &lights,
            (1600.0, 1000.0),
            None,
            false,
        );
        let sum = |px: &[u8], x: usize, y: usize| {
            let i = (y * w as usize + x) * 4;
            px[i] as u32 + px[i + 1] as u32 + px[i + 2] as u32
        };
        // Multiplied in, a light only ever darkens the paper.
        assert!(sum(&lit, 25, 10) < sum(&flat, 25, 10));
        assert!(lit.iter().zip(&flat).all(|(a, b)| a <= b));
        // Nothing is drawn where the field is off: every pixel is the canvas.
        assert!(flat.as_chunks::<4>().0.iter().all(|p| p == &flat[..4]));
    }
}
