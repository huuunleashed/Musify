//! Colours, type and motion, taken from the web app's dark tone (`apps/web/src/design/
//! themes.css`, `aurora.css`) so the two read as one product. The aurora's lights follow the
//! artwork that plays, as the web app's do.

use rune::{Color, Spring, TextStyle, oklch, oklcha};

#[derive(Clone, Copy, Debug)]
pub struct Theme {
    /// `--canvas`
    pub bg: Color,
    /// `--ink`, `--ink-2`, `--ink-3`
    pub text: Color,
    pub text2: Color,
    pub text3: Color,
    /// `--line`
    pub line: Color,
    /// `--wash`: hover and quiet fills.
    pub hover: Color,
    /// `--wash-strong`: pressed, current, tracks.
    pub press: Color,
    pub field: Color,
    pub accent: Color,
    /// `--on-ink`: text on an ink-filled button.
    pub on_accent: Color,
    pub warn: Color,
    pub danger: Color,
    pub shadow: Color,
}

pub fn theme() -> Theme {
    Theme {
        bg: oklch(0.12, 0.012, 265.0),
        text: oklch(0.97, 0.004, 265.0),
        text2: oklcha(0.97, 0.004, 265.0, 0.68),
        text3: oklcha(0.97, 0.004, 265.0, 0.52),
        line: oklcha(1.0, 0.0, 0.0, 0.10),
        hover: oklcha(1.0, 0.0, 0.0, 0.06),
        press: oklcha(1.0, 0.0, 0.0, 0.12),
        field: oklcha(1.0, 0.0, 0.0, 0.06),
        // hsl(165 82% 76%), the web app's accent before any artwork has played.
        accent: oklch(0.86, 0.11, 172.0),
        on_accent: oklch(0.16, 0.01, 265.0),
        warn: oklch(0.86, 0.14, 85.0),
        danger: oklch(0.80, 0.13, 20.0),
        shadow: oklcha(0.0, 0.0, 0.0, 0.45),
    }
}

/// Type scale, in the web app's sizes (Tailwind's rem steps at 16 px). Inter (bundled by
/// Rune) has every Vietnamese glyph.
pub mod font {
    use super::TextStyle;

    /// Page titles (`text-3xl font-bold`).
    pub fn display() -> TextStyle {
        TextStyle::new(30.0, 700.0)
    }
    /// Section titles (`text-xl font-semibold`).
    pub fn title() -> TextStyle {
        TextStyle::new(20.0, 600.0)
    }
    /// `text-lg font-bold`: the name in the nav bar.
    pub fn brand() -> TextStyle {
        TextStyle::new(18.0, 700.0)
    }
    pub fn body() -> TextStyle {
        TextStyle::new(14.0, 400.0)
    }
    /// `text-sm font-semibold`
    pub fn strong() -> TextStyle {
        TextStyle::new(14.0, 600.0)
    }
    /// `text-sm font-medium`: nav items.
    pub fn medium() -> TextStyle {
        TextStyle::new(14.0, 500.0)
    }
    /// `text-xs`
    pub fn small() -> TextStyle {
        TextStyle::new(12.0, 400.0)
    }
    /// `text-xs font-semibold tracking-wide`: a small label, set in capitals by its caller.
    pub fn tiny() -> TextStyle {
        TextStyle::new(12.0, 600.0).tracking(0.3)
    }
}

/// Motion, in the web app's springs (`stiffness` / `damping` from motion/react).
pub mod motion {
    use super::Spring;

    /// Buttons, the nav highlight (`stiffness 420, damping 34`).
    pub fn snappy() -> Spring {
        Spring::new(0.3, 0.1)
    }
    /// The dock rising (`stiffness 320, damping 32`).
    pub fn rise() -> Spring {
        Spring::new(0.38, 0.06)
    }
    /// A slow settle for light that drifts on hover (`600ms var(--ease-out-soft)`).
    pub fn soft() -> rune::Curve {
        rune::Curve::tween(0.6, rune::Easing::cubic(0.22, 1.0, 0.36, 1.0))
    }
}

/// The aurora's four lights before any artwork has played (`aurora.css` initial values).
pub fn resting_aurora() -> [Color; 4] {
    [
        oklch(0.70, 0.17, 165.0),
        oklch(0.60, 0.20, 285.0),
        oklch(0.66, 0.15, 215.0),
        oklch(0.58, 0.20, 340.0),
    ]
}

/// Four lights from a cover's pixels (RGBA8, straight alpha): the average of its four
/// quadrants, moved into the web palette's lightness and chroma band.
pub fn aurora_from_rgba(width: u32, height: u32, rgba: &[u8]) -> Option<[Color; 4]> {
    let (w, h) = (width as usize, height as usize);
    if w < 2 || h < 2 || rgba.len() < w * h * 4 {
        return None;
    }
    let region = |x0: usize, y0: usize, x1: usize, y1: usize| -> Color {
        let (mut r, mut g, mut b, mut n) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
        let step = ((x1 - x0) * (y1 - y0) / 4096).max(1);
        let mut i = 0usize;
        for y in y0..y1 {
            for x in x0..x1 {
                i += 1;
                if !i.is_multiple_of(step) {
                    continue;
                }
                let p = (y * w + x) * 4;
                r += srgb_to_linear(rgba[p]);
                g += srgb_to_linear(rgba[p + 1]);
                b += srgb_to_linear(rgba[p + 2]);
                n += 1.0;
            }
        }
        let n = n.max(1.0);
        glow(Color {
            r: (r / n) as f32,
            g: (g / n) as f32,
            b: (b / n) as f32,
            a: 1.0,
        })
    };
    let (mx, my) = (w / 2, h / 2);
    Some([
        region(0, 0, mx, my),
        region(mx, 0, w, my),
        region(0, my, mx, h),
        region(mx, my, w, h),
    ])
}

fn srgb_to_linear(v: u8) -> f64 {
    let c = f64::from(v) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// A colour moved into the aurora's band (lightness 0.58–0.70, chroma 0.12–0.20, as the
/// resting lights are), keeping its hue.
fn glow(c: Color) -> Color {
    let [l, a, b, _] = c.to_oklab();
    let chroma = (a * a + b * b).sqrt();
    let hue = b.atan2(a);
    let chroma = (chroma * 1.8).clamp(0.12, 0.20);
    let l = (0.58 + l * 0.15).clamp(0.58, 0.70);
    Color::from_oklab_mapped([l, chroma * hue.cos(), chroma * hue.sin(), 1.0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_or_short_picture_gives_no_aurora() {
        assert!(aurora_from_rgba(0, 0, &[]).is_none());
        assert!(aurora_from_rgba(2, 2, &[0; 8]).is_none());
    }

    #[test]
    fn a_red_cover_glows_red_in_the_aurora_band() {
        let px: Vec<u8> = (0..64 * 64).flat_map(|_| [220u8, 20, 30, 255]).collect();
        for c in aurora_from_rgba(64, 64, &px).unwrap() {
            let [l, a, _, _] = c.to_oklab();
            assert!((0.57..=0.71).contains(&l), "lightness {l}");
            assert!(a > 0.08, "still red: a = {a}");
        }
    }

    #[test]
    fn a_grey_cover_keeps_a_trace_of_colour() {
        let px: Vec<u8> = (0..32 * 32).flat_map(|_| [128u8, 128, 128, 255]).collect();
        let [_, a, b, _] = aurora_from_rgba(32, 32, &px).unwrap()[0].to_oklab();
        assert!((a * a + b * b).sqrt() >= 0.10);
    }
}
