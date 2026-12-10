//! The aurora field behind everything (`apps/web/src/design/aurora.css`): four radial lights on
//! the canvas, placed in `vmax` as the web app places them, plus a faint grain.
//!
//! It is drawn on the CPU into a small picture that the GPU stretches over the window: a radial
//! gradient that soft is smooth at any size, so 160 pixels across is enough, and it costs a
//! few kilobytes where three blurred layers cost tens of megabytes. A palette change
//! cross-fades over 1.4 s, as the web app's registered colour properties do.

use rune::{Color, Pixels};

/// Pixels across the field picture.
const WIDTH: usize = 160;
const FADE: f64 = 1.4;
/// Grain tile side, pixels.
pub const GRAIN: usize = 96;

/// One light: its centre and radius in `vmax` from the top-left (right and bottom anchors are
/// resolved against the window), and its opacity.
struct Light {
    x: fn(f32, f32) -> f32,
    y: fn(f32, f32) -> f32,
    opacity: f32,
}

/// `width: 70vmax` with `closest-side`: radius 35vmax. Positions from `.aurora-light:nth-child`.
const RADIUS: f32 = 35.0;
const LIGHTS: [Light; 4] = [
    Light {
        x: |_, _| -18.0 + RADIUS,
        y: |_, _| -28.0 + RADIUS,
        opacity: 0.5,
    },
    Light {
        x: |w, _| w + 22.0 - RADIUS,
        y: |_, _| -34.0 + RADIUS,
        opacity: 0.5,
    },
    Light {
        x: |_, _| 12.0 + RADIUS,
        y: |_, h| h + 40.0 - RADIUS,
        opacity: 0.34,
    },
    Light {
        x: |w, _| w + 8.0 - RADIUS,
        y: |_, h| h + 36.0 - RADIUS,
        opacity: 0.3,
    },
];

pub struct Aurora {
    pub pixels: Pixels,
    pub grain: Pixels,
    canvas: Color,
    from: [Color; 4],
    to: [Color; 4],
    started: Option<f64>,
    shown: [Color; 4],
    /// Window size in points the picture was drawn for (its aspect).
    size: (f32, f32),
}

impl Aurora {
    pub fn new(canvas: Color, lights: [Color; 4]) -> Self {
        Self {
            pixels: Pixels::new(),
            grain: grain(),
            canvas,
            from: lights,
            to: lights,
            started: None,
            shown: lights,
            size: (0.0, 0.0),
        }
    }

    /// New colours: fades to them from wherever the field is now.
    pub fn set(&mut self, lights: [Color; 4], now: f64) {
        if lights == self.to {
            return;
        }
        self.from = self.shown;
        self.to = lights;
        self.started = Some(now);
    }

    /// Steps the fade and redraws when the colours or the window's shape changed. Returns
    /// whether it is still fading (the caller asks for another frame).
    pub fn step(&mut self, now: f64, window: (f32, f32)) -> bool {
        let mut dirty = false;
        if let Some(t0) = self.started {
            let k = ((now - t0) / FADE).clamp(0.0, 1.0) as f32;
            let e = ease(k);
            if k >= 1.0 {
                // Land on the target itself: a mix at 1.0 can round a hair off it.
                self.shown = self.to;
                self.started = None;
            } else {
                for i in 0..4 {
                    self.shown[i] = self.from[i].mix(self.to[i], e);
                }
            }
            dirty = true;
        }
        let aspect_changed =
            window.0 > 0.0 && window.1 > 0.0 && (aspect(window) - aspect(self.size)).abs() > 0.01;
        if aspect_changed {
            self.size = window;
            dirty = true;
        }
        if dirty || self.pixels.size() == (0, 0) {
            let (w, h, rgba) = paint(
                self.canvas,
                &self.shown,
                if self.size.0 > 0.0 {
                    self.size
                } else {
                    (1280.0, 820.0)
                },
            );
            self.pixels.set(w, h, rgba);
        }
        self.started.is_some()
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
fn paint(canvas: Color, lights: &[Color; 4], size: (f32, f32)) -> (u32, u32, Vec<u8>) {
    let height = ((WIDTH as f32) * size.1 / size.0)
        .round()
        .clamp(16.0, 400.0) as usize;
    let vmax = size.0.max(size.1) / 100.0;
    let (w_vmax, h_vmax) = (size.0 / vmax, size.1 / vmax);
    let enc = |c: Color| [to_srgb(c.r), to_srgb(c.g), to_srgb(c.b)];
    let base = enc(canvas);
    let lit: Vec<([f32; 3], f32, f32, f32)> = LIGHTS
        .iter()
        .zip(lights)
        .map(|(l, c)| {
            (
                enc(*c),
                (l.x)(w_vmax, h_vmax),
                (l.y)(w_vmax, h_vmax),
                l.opacity,
            )
        })
        .collect();
    let mut rgba = Vec::with_capacity(WIDTH * height * 4);
    for py in 0..height {
        let y = (py as f32 + 0.5) / height as f32 * h_vmax;
        for px in 0..WIDTH {
            let x = (px as f32 + 0.5) / WIDTH as f32 * w_vmax;
            let mut out = base;
            for (c, cx, cy, opacity) in &lit {
                let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
                let a = opacity * (1.0 - d / RADIUS).max(0.0);
                for k in 0..3 {
                    out[k] = out[k] * (1.0 - a) + c[k] * a;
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

    #[test]
    fn the_field_matches_the_window_shape() {
        let (w, h, px) = paint(
            oklch(0.12, 0.012, 265.0),
            &crate::theme::resting_aurora(),
            (1600.0, 1000.0),
        );
        assert_eq!((w, h), (160, 100));
        assert_eq!(px.len(), 160 * 100 * 4);
    }

    #[test]
    fn the_top_left_is_lit_and_the_middle_is_near_the_canvas() {
        let lights = crate::theme::resting_aurora();
        let (w, _, px) = paint(oklch(0.12, 0.012, 265.0), &lights, (1600.0, 1000.0));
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
        let mut a = Aurora::new(oklch(0.12, 0.012, 265.0), crate::theme::resting_aurora());
        assert!(!a.step(0.0, (1280.0, 820.0)));
        a.set([oklch(0.6, 0.2, 20.0); 4], 1.0);
        assert!(a.step(1.5, (1280.0, 820.0)));
        assert!(!a.step(2.5, (1280.0, 820.0)));
        assert_eq!(a.shown, [oklch(0.6, 0.2, 20.0); 4]);
    }
}
