//! Colours, type and motion, taken from the web app (`apps/web/src/design/themes.css`,
//! `aurora.css`) so the two read as one product. The tokens of each colour scheme are in
//! `settings::scheme`; this is the set a view reads. The aurora's lights follow the artwork
//! that plays, as the web app's do.

use rune::{Color, Spring, TextStyle, oklch};

use crate::settings::scheme::{self, Scheme, Tone};

#[derive(Clone, Copy, Debug)]
pub struct Theme {
    /// Which way the text goes: a view that must differ between a dark and a light page asks
    /// this, never which scheme it is.
    pub tone: Tone,
    /// `--surface`: opaque, for glass when transparency is off.
    pub surface: Color,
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

/// The dark scheme, with the web app's accent before any artwork has played (it follows the
/// artwork after).
pub fn theme() -> Theme {
    scheme::theme_for(Scheme::Dark, accent(RESTING_HUE))
}

/// The fonts the app carries, the web's own (`--font-sans`, `--font-display` in `tokens.css`):
/// Be Vietnam Pro for text, Bricolage Grotesque (variable: weight, width, optical size) for
/// display; and the three faces the listener can set lyrics in (`settings::lyric_font`): Lora,
/// Nunito and Dancing Script (variable: weight). Subset to Latin and Vietnamese; other scripts
/// fall back to the system's fonts. All are under the SIL Open Font License
/// (`assets/fonts/OFL-*.txt`).
pub const FONTS: &[&[u8]] = &[
    include_bytes!("../assets/fonts/BeVietnamPro-Regular.ttf"),
    include_bytes!("../assets/fonts/BeVietnamPro-Medium.ttf"),
    include_bytes!("../assets/fonts/BeVietnamPro-SemiBold.ttf"),
    include_bytes!("../assets/fonts/BeVietnamPro-Bold.ttf"),
    include_bytes!("../assets/fonts/BricolageGrotesque.ttf"),
    include_bytes!("../assets/fonts/Lora.ttf"),
    include_bytes!("../assets/fonts/Nunito.ttf"),
    include_bytes!("../assets/fonts/DancingScript.ttf"),
];
/// The sans family (every `TextStyle` that names none) and the mono one, for `AppSpec`.
pub const FAMILIES: (&str, &str) = ("Be Vietnam Pro", "ui-monospace");

/// Type scale, in the web app's sizes (Tailwind's rem steps at 16 px).
pub mod font {
    use rune::Family;

    use super::TextStyle;

    const DISPLAY: Family = Family::Named("Bricolage Grotesque");

    /// The web's `font-display`: Bricolage Grotesque at 84 % width (`font-stretch: 84%`),
    /// tracked in by 2 % of its size (`letter-spacing: -0.02em`).
    pub fn display_face(size: f32, weight: f32) -> TextStyle {
        TextStyle::new(size, weight)
            .family(DISPLAY)
            .variations("'wdth' 84")
            .tracking(-0.02 * size)
    }
    /// `PageTitle`: `font-display text-[clamp(2.5rem,7vw,5rem)] font-extrabold
    /// leading-[0.95]`, sized by the window as the web is by the viewport.
    pub fn page_title(window_w: f32) -> TextStyle {
        let size = (window_w * 0.07).clamp(40.0, 80.0).round();
        display_face(size, 800.0).lh((size * 0.95).round())
    }
    /// `font-display text-2xl font-bold sm:text-3xl`: a section's title (shelves, the home
    /// page's sections, the charts' parts).
    pub fn display() -> TextStyle {
        display_face(30.0, 700.0)
    }
    /// `font-display text-2xl font-bold`: a dialog's or an empty state's title.
    pub fn title() -> TextStyle {
        display_face(24.0, 700.0)
    }
    /// `font-display text-lg font-bold`: the name in the nav bar, a mix's name on its tile.
    pub fn brand() -> TextStyle {
        display_face(18.0, 700.0)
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
    /// A cover growing under the pointer (`duration-300 ease-(--ease-out-soft)`).
    pub fn grow() -> rune::Curve {
        rune::Curve::tween(0.3, rune::Easing::cubic(0.22, 1.0, 0.36, 1.0))
    }
    /// A badge showing on hover (`transition-opacity duration-200`, CSS `ease`).
    pub fn reveal() -> rune::Curve {
        rune::Curve::tween(0.2, rune::Easing::cubic(0.25, 0.1, 0.25, 1.0))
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

/// The hue of the accent and the aurora before any artwork has played (`--aurora-hue`).
pub const RESTING_HUE: f32 = 165.0;

/// The accent for a hue, in the dark tone: `hsl(var(--accent-h) 82% 76%)` (`themes.css`).
pub fn accent(hue: f32) -> Color {
    hsl(hue, 0.82, 0.76)
}

/// What a cover lights (`Palette` in `lib/palette.ts`): four aurora lights, most dominant
/// first, and the dominant hue, which the accent takes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub lights: [Color; 4],
    pub hue: f32,
}

/// The web's `paletteFromPixels`, from a cover's pixels (RGBA8, straight alpha) scaled to the
/// 32 × 32 the web samples: colourful pixels vote for one of twelve hue bins, weighted by
/// their chroma; the strongest bin is the dominant hue, up to three more at least 40° from the
/// others join it, and neighbours of the dominant hue fill the rest. `None` for a picture
/// that is essentially grey, so the caller keeps the resting colours rather than inventing
/// some that are not in the art.
pub fn palette_from_rgba(width: u32, height: u32, rgba: &[u8]) -> Option<Palette> {
    const SAMPLE: usize = 32;
    const BINS: usize = 12;
    let (w, h) = (width as usize, height as usize);
    if w == 0 || h == 0 || rgba.len() < w * h * 4 {
        return None;
    }
    let mut weight = [0.0f64; BINS];
    let mut sum_x = [0.0f64; BINS];
    let mut sum_y = [0.0f64; BINS];
    let mut colourful = 0usize;
    // Cell `i` of 32 along a side `len` long: at least one pixel, even on a tiny picture.
    let cell = |i: usize, len: usize| {
        let start = i * len / SAMPLE;
        (start, ((i + 1) * len / SAMPLE).max(start + 1).min(len))
    };
    for sy in 0..SAMPLE {
        let (y0, y1) = cell(sy, h);
        for sx in 0..SAMPLE {
            let (x0, x1) = cell(sx, w);
            // The cell's average, as a canvas scaled down to 32 × 32 gives it.
            let (mut r, mut g, mut b, mut n) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
            for y in y0..y1 {
                for x in x0..x1 {
                    let p = (y * w + x) * 4;
                    r += f64::from(rgba[p]);
                    g += f64::from(rgba[p + 1]);
                    b += f64::from(rgba[p + 2]);
                    n += 1.0;
                }
            }
            if n == 0.0 {
                continue;
            }
            let (r, g, b) = (r / n / 255.0, g / n / 255.0, b / n / 255.0);
            let max = r.max(g).max(b);
            let min = r.min(g).min(b);
            let delta = max - min;
            let lightness = (max + min) / 2.0;
            // Skip letterbox bars, blown highlights and near-greys.
            if !(0.1..=0.94).contains(&lightness) || delta < 0.14 {
                continue;
            }
            let hue = hue_of(r, g, b, max, delta);
            let bin = ((hue / (360.0 / BINS as f64)) as usize).min(BINS - 1);
            let radians = hue.to_radians();
            weight[bin] += delta;
            sum_x[bin] += radians.cos() * delta;
            sum_y[bin] += radians.sin() * delta;
            colourful += 1;
        }
    }
    if (colourful as f64) / ((SAMPLE * SAMPLE) as f64) < 0.04 {
        return None;
    }
    let mut ranked: Vec<(f64, f64)> = (0..BINS)
        .filter(|&bin| weight[bin] > 0.0)
        .map(|bin| {
            (
                weight[bin],
                (sum_y[bin].atan2(sum_x[bin]).to_degrees() + 360.0) % 360.0,
            )
        })
        .collect();
    // Stable, as the web's sort is: equal weights keep the bins' order.
    ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
    let &(primary_weight, primary) = ranked.first()?;
    let mut hues = vec![primary];
    for &(weight, hue) in &ranked[1..] {
        if hues.len() == 4 || weight < primary_weight * 0.08 {
            break;
        }
        if hues.iter().all(|&h| circular_gap(h, hue) >= 40.0) {
            hues.push(hue);
        }
    }
    // Art with one or two hues: neighbours of the dominant one keep the field in its family.
    for shift in [32.0, -38.0, 64.0] {
        if hues.len() == 4 {
            break;
        }
        hues.push((primary + shift + 360.0) % 360.0);
    }
    let light = |hue: f64, lightness: f32| hsl(hue.round() as f32, 0.72, lightness);
    Some(Palette {
        lights: [
            light(hues[0], 0.54),
            light(hues[1], 0.50),
            light(hues[2], 0.52),
            light(hues[3], 0.48),
        ],
        hue: (primary.round() % 360.0) as f32,
    })
}

fn hue_of(r: f64, g: f64, b: f64, max: f64, delta: f64) -> f64 {
    let hue = if max == r {
        ((g - b) / delta) % 6.0
    } else if max == g {
        (b - r) / delta + 2.0
    } else {
        (r - g) / delta + 4.0
    };
    (hue * 60.0 + 360.0) % 360.0
}

fn circular_gap(a: f64, b: f64) -> f64 {
    let gap = (a - b).abs() % 360.0;
    if gap > 180.0 { 360.0 - gap } else { gap }
}

/// CSS `hsl()` (sRGB) to a linear colour.
pub fn hsl(hue: f32, saturation: f32, lightness: f32) -> Color {
    let h = hue.rem_euclid(360.0);
    let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    let k = |n: f32| (n + h / 30.0) % 12.0;
    let f = |n: f32| lightness - chroma / 2.0 * (k(n) - 3.0).min(9.0 - k(n)).clamp(-1.0, 1.0);
    let decode = |c: f32| {
        let c = c.clamp(0.0, 1.0);
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    Color {
        r: decode(f(0.0)),
        g: decode(f(8.0)),
        b: decode(f(4.0)),
        a: 1.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fill(rgb: [u8; 3], n: usize) -> Vec<u8> {
        (0..n * n)
            .flat_map(|_| [rgb[0], rgb[1], rgb[2], 255])
            .collect()
    }

    fn srgb8(c: Color) -> [u8; 3] {
        let enc = |v: f32| {
            let v = if v <= 0.003_130_8 {
                v * 12.92
            } else {
                1.055 * v.powf(1.0 / 2.4) - 0.055
            };
            (v * 255.0).round() as u8
        };
        [enc(c.r), enc(c.g), enc(c.b)]
    }

    #[test]
    fn hsl_matches_css() {
        // `hsl(165 82% 76%)`, the resting accent, is #90f4db in a browser.
        assert_eq!(srgb8(accent(RESTING_HUE)), [0x90, 0xf4, 0xdb]);
        assert_eq!(srgb8(hsl(0.0, 1.0, 0.5)), [255, 0, 0]);
        assert_eq!(srgb8(hsl(120.0, 1.0, 0.25)), [0, 128, 0]);
        assert_eq!(srgb8(hsl(240.0, 0.72, 0.54)), [53, 53, 222]);
    }

    #[test]
    fn an_empty_or_grey_picture_gives_no_palette() {
        assert!(palette_from_rgba(0, 0, &[]).is_none());
        assert!(palette_from_rgba(4, 4, &[0; 8]).is_none());
        assert!(palette_from_rgba(64, 64, &fill([128, 128, 128], 64)).is_none());
        // Black bars and blown whites are not colour either.
        assert!(palette_from_rgba(64, 64, &fill([8, 0, 20], 64)).is_none());
    }

    #[test]
    fn a_red_cover_gives_a_red_accent_and_its_neighbours() {
        let p = palette_from_rgba(64, 64, &fill([220, 20, 30], 64)).unwrap();
        // hsl(357 83% 47%): the dominant hue, rounded as the web rounds it.
        assert_eq!(p.hue, 357.0);
        // One hue in the art: the other lights are its neighbours (+32°, -38°, +64°).
        assert_eq!(srgb8(p.lights[0]), srgb8(hsl(357.0, 0.72, 0.54)));
        assert_eq!(srgb8(p.lights[1]), srgb8(hsl(29.0, 0.72, 0.50)));
        assert_eq!(srgb8(p.lights[2]), srgb8(hsl(319.0, 0.72, 0.52)));
        assert_eq!(srgb8(p.lights[3]), srgb8(hsl(61.0, 0.72, 0.48)));
    }

    #[test]
    fn a_two_colour_cover_lights_both_and_the_larger_leads() {
        // Left two thirds blue, right third yellow.
        let n = 96;
        let px: Vec<u8> = (0..n * n)
            .flat_map(|i| {
                if i % n < 64 {
                    [30u8, 60, 220, 255]
                } else {
                    [240, 200, 20, 255]
                }
            })
            .collect();
        let p = palette_from_rgba(n as u32, n as u32, &px).unwrap();
        assert!((p.hue - 231.0).abs() <= 1.0, "blue leads: {}", p.hue);
        let [r, g, b] = srgb8(p.lights[1]);
        assert!(
            r > b && g > b,
            "the second light is the yellow: {r} {g} {b}"
        );
    }
}
