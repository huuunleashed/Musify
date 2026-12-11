//! The app in miniature (`apps/web/src/features/settings/MiniApp.tsx`, `mini-app.css`): the
//! nav, a shelf, the player dock, in a given scheme, accent and backdrop. The settings page
//! shows one on each card, drawn with that scheme's own tokens, so a card of a dark scheme on
//! a light page stays dark. Sizes are in units of a hundredth of the card's width (the web's
//! container units), so one drawing serves a narrow card and a wide one. Decorative: the card
//! around it names what it shows.

use std::f32::consts::PI;

use rune::{Color, El, Pixels, Shadow, SurfaceFit, el, oklcha, row};

use crate::settings::scheme::{Accent, Scheme, Tone, accent_color, theme_for};
use crate::theme::{Theme, hsl};

/// `aspect-ratio: 16 / 10`.
pub const ASPECT: f32 = 0.625;

/// What a miniature shows.
pub struct Spec<'a> {
    pub scheme: Scheme,
    pub accent: Accent,
    /// The aurora's lights in this scheme: the accent's, or the artwork's.
    pub aurora: &'a Pixels,
    /// A wallpaper behind the app instead of the aurora, and the scrim's strength.
    pub picture: Option<(&'a Pixels, f32)>,
    /// The artwork's hue, for "follow the artwork" (`--art-hue`).
    pub art_hue: f32,
    /// Cover art for the shelf; missing ones are drawn in the accent's colours.
    pub art: [Option<&'a Pixels>; 5],
}

/// The miniature `width` points wide.
pub fn mini_app(spec: &Spec, width: f32) -> El {
    let u = width / 100.0;
    let hue = spec.accent.hue().unwrap_or(spec.art_hue);
    let accent = accent_color(spec.scheme.tone(), spec.accent, hue);
    let t = theme_for(spec.scheme, accent);
    let mut app = el()
        .w(width)
        .h(width * ASPECT)
        .clip_rounded(0.0)
        .fill(t.bg)
        .a11y_hidden();

    app = match spec.picture {
        Some((picture, dim)) => app
            .child(
                el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                    .pixels_fit(picture, SurfaceFit::Fill),
            )
            .child(
                el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                    .fill(t.bg.alpha(dim)),
            ),
        None => app.child(
            el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .pixels_fit(spec.aurora, SurfaceFit::Fill),
        ),
    };

    // Glass at this size is all tint and rim; a blur would not be seen.
    let glass = |h: f32| {
        el().h(h * u)
            .radius(h * u / 2.0)
            .fill(t.surface.alpha(0.6))
            .border(0.25 * u, t.text.alpha(0.16))
            .box_shadow(Shadow {
                y: 1.4 * u,
                blur: 3.4 * u,
                spread: -1.2 * u,
                color: oklcha(0.0, 0.0, 0.0, 0.4),
                ..Default::default()
            })
    };

    // The nav: one pill lit, three dim.
    let mut pills = row().h_full().padding(1.3 * u).gap(1.3 * u).center_y();
    pills = pills.child(el().size(8.6 * u, 4.2 * u).radius(2.1 * u).fill(t.text));
    for _ in 0..3 {
        pills = pills.child(
            el().size(5.6 * u, 2.2 * u)
                .radius(1.1 * u)
                .fill(t.text.alpha(0.3)),
        );
    }
    app = app.child(
        row()
            .pin(Some(0.0), Some(3.5 * u), Some(0.0), None)
            .justify_center()
            .child(glass(6.6).child(pills)),
    );

    // The page's title, and a shelf of five covers each with two lines under it.
    app = app.child(
        el().pin(Some(6.0 * u), Some(13.5 * u), None, None)
            .size(30.0 * u, 4.4 * u)
            .radius(1.0 * u)
            .fill(t.text),
    );
    let tile = (100.0 - 12.0 - 4.0 * 2.4) / 5.0 * u;
    let mut shelf = row()
        .pin(Some(6.0 * u), Some(22.0 * u), None, None)
        .gap(2.4 * u)
        .items_start();
    for i in 0..5 {
        let cover = cover(&t, spec.accent, hue, i, spec.art[i], tile, 1.2 * u);
        let line = el()
            .w(tile * 0.82)
            .h(1.5 * u)
            .radius(0.75 * u)
            .mt(1.4 * u)
            .fill(if i == 0 { t.accent } else { t.text.alpha(0.8) });
        let faint = el()
            .w(tile * 0.52)
            .h(1.5 * u)
            .radius(0.75 * u)
            .mt(1.0 * u)
            .fill(t.text.alpha(0.36));
        shelf = shelf.child(el().w(tile).child(cover).child(line).child(faint));
    }
    app = app.child(shelf);

    // The dock: a cover, two lines, the play button and the progress under them.
    let play = el()
        .size(6.4 * u, 6.4 * u)
        .radius(3.2 * u)
        .center()
        .fill(t.accent)
        .child(triangle(&t, 2.1 * u, 2.6 * u));
    let text_lines = el()
        .grow(1.0)
        .min_w(0.0)
        .child(
            el().w_frac(0.62)
                .h(1.5 * u)
                .radius(0.75 * u)
                .fill(t.text.alpha(0.8)),
        )
        .child(
            el().w_frac(0.40)
                .h(1.5 * u)
                .radius(0.75 * u)
                .mt(1.0 * u)
                .fill(t.text.alpha(0.36)),
        );
    let dock = glass(9.4)
        .w(66.0 * u)
        .clip_rounded(4.7 * u)
        .child(
            row()
                .w_full()
                .h_full()
                .px(1.5 * u)
                .gap(2.0 * u)
                .center_y()
                .child(cover(
                    &t,
                    spec.accent,
                    hue,
                    0,
                    spec.art[0],
                    6.4 * u,
                    1.0 * u,
                ))
                .child(text_lines)
                .child(play),
        )
        .child(progress(&t, 66.0 * u, u));
    app.child(
        row()
            .pin(Some(0.0), None, Some(0.0), Some(3.5 * u))
            .justify_center()
            .child(dock),
    )
}

/// A cover: the art if there is one, else a stand-in in the accent's neighbourhood of hues
/// (`.mini-cover`: `linear-gradient(140deg, hsl(h + i·34 60% 60%), hsl(h + i·34 + 48 56% 32%))`,
/// grey for graphite).
fn cover(
    t: &Theme,
    accent: Accent,
    hue: f32,
    i: usize,
    art: Option<&Pixels>,
    size: f32,
    radius: f32,
) -> El {
    let frame = el().size(size, size).radius(radius).clip_rounded(radius);
    if let Some(art) = art {
        return frame.child(el().w_full().h_full().pixels_fit(art, SurfaceFit::Fill));
    }
    let (from, to) = if accent == Accent::Graphite {
        (
            rune::oklch(0.72, 0.01, 265.0),
            rune::oklch(0.36, 0.01, 265.0),
        )
    } else {
        let h = hue + i as f32 * 34.0;
        (hsl(h, 0.60, 0.60), hsl(h + 48.0, 0.56, 0.32))
    };
    let _ = t;
    frame.linear_gradient(140.0 * PI / 180.0, [(0.0, from), (1.0, to)])
}

/// The play triangle (`border-left: 2.1cqw solid on-accent`, `±1.3cqw` tall).
fn triangle(t: &Theme, width: f32, height: f32) -> El {
    use rune::{Shape, canvas};
    canvas(
        Shape::new()
            .view_box(2.0, 2.6)
            .fill_svg("M0 0L2 1.3L0 2.6Z", t.on_accent),
    )
    .size(width, height)
    .a11y_hidden()
}

/// `.mini-progress`: 42 % in the accent, the rest a faint ink, along the dock's foot.
fn progress(t: &Theme, dock_width: f32, u: f32) -> El {
    let left = 9.9 * u;
    let right = 10.5 * u;
    let width = dock_width - left - right;
    el().pin(Some(left), None, None, Some(1.3 * u))
        .size(width, 0.55 * u)
        .radius(0.28 * u)
        .fill(t.text.alpha(0.18))
        .child(
            el().w(width * 0.42)
                .h_full()
                .radius(0.28 * u)
                .fill(t.accent),
        )
}

/// The aurora of a miniature, as the web's `.mini-aurora` draws it: four elliptical lights that
/// fade out at 72 % of their radius, stacked on the canvas under the scheme's strength
/// (0.62; 0.4 on a light scheme, laid on with multiply, and on OLED).
pub fn mini_aurora(scheme: Scheme, lights: &[Color; 4]) -> (u32, u32, Vec<u8>) {
    const W: usize = 80;
    const H: usize = 50;
    let canvas = theme_for(scheme, Color::WHITE).bg;
    let (opacity, multiply) = match (scheme.tone(), scheme) {
        (Tone::Light, _) => (0.4, true),
        (_, Scheme::Oled) => (0.4, false),
        _ => (0.62, false),
    };
    // (centre x, centre y, radius x, radius y) as fractions of the box, first on top.
    const SPOTS: [(f32, f32, f32, f32); 4] = [
        (0.06, 0.0, 0.55, 0.80),
        (1.0, 0.0, 0.50, 0.75),
        (0.34, 1.18, 0.60, 0.80),
        (1.0, 1.0, 0.46, 0.66),
    ];
    let enc = |c: Color| [to_srgb(c.r), to_srgb(c.g), to_srgb(c.b)];
    let base = enc(canvas);
    let lit: Vec<[f32; 3]> = lights.iter().map(|c| enc(*c)).collect();
    let mut rgba = Vec::with_capacity(W * H * 4);
    for py in 0..H {
        let y = (py as f32 + 0.5) / H as f32;
        for px in 0..W {
            let x = (px as f32 + 0.5) / W as f32;
            // The lights stack with the last underneath; each is its colour at an alpha that
            // fades to nothing at 72 % of its radius.
            let mut layer = [0.0f32; 3];
            let mut alpha = 0.0f32;
            for (i, (cx, cy, rx, ry)) in SPOTS.iter().enumerate().rev() {
                let d = (((x - cx) / rx).powi(2) + ((y - cy) / ry).powi(2)).sqrt();
                let a = (1.0 - d / 0.72).max(0.0);
                for k in 0..3 {
                    layer[k] = lit[i][k] * a + layer[k] * (1.0 - a);
                }
                alpha = a + alpha * (1.0 - a);
            }
            let a = alpha * opacity;
            let mut out = base;
            for k in 0..3 {
                let source = if multiply {
                    base[k] * layer[k]
                } else {
                    layer[k]
                };
                out[k] = base[k] * (1.0 - a) + source * a;
            }
            rgba.extend_from_slice(&[
                (out[0] * 255.0).round() as u8,
                (out[1] * 255.0).round() as u8,
                (out[2] * 255.0).round() as u8,
                255,
            ]);
        }
    }
    (W as u32, H as u32, rgba)
}

fn to_srgb(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(px: &[u8], x: usize, y: usize) -> u32 {
        let i = (y * 80 + x) * 4;
        u32::from(px[i]) + u32::from(px[i + 1]) + u32::from(px[i + 2])
    }

    #[test]
    fn the_corners_are_lit_and_the_middle_is_the_canvas() {
        let lights = [hsl(165.0, 0.72, 0.54); 4];
        let (w, h, px) = mini_aurora(Scheme::Dark, &lights);
        assert_eq!((w, h), (80, 50));
        assert_eq!(px.len(), 80 * 50 * 4);
        // The top left light, and the middle (no light reaches it).
        assert!(at(&px, 4, 2) > at(&px, 40, 25) + 60);
        // The canvas is what is left where nothing glows.
        let canvas = theme_for(Scheme::Dark, Color::WHITE).bg;
        let enc = |v: f32| (to_srgb(v) * 255.0).round() as u32;
        assert_eq!(
            at(&px, 40, 25),
            enc(canvas.r) + enc(canvas.g) + enc(canvas.b)
        );
    }

    #[test]
    fn a_light_scheme_darkens_its_canvas_under_multiply() {
        let lights = [hsl(212.0, 0.72, 0.54); 4];
        let (_, _, lit) = mini_aurora(Scheme::Light, &lights);
        let canvas = theme_for(Scheme::Light, Color::WHITE).bg;
        let enc = |v: f32| (to_srgb(v) * 255.0).round() as u32;
        let flat = enc(canvas.r) + enc(canvas.g) + enc(canvas.b);
        assert!(at(&lit, 4, 2) < flat, "the light tints the paper darker");
        assert!(at(&lit, 4, 2) > 0);
    }

    #[test]
    fn a_dark_scheme_is_stronger_than_oled() {
        let lights = [hsl(348.0, 0.72, 0.54); 4];
        let (_, _, dark) = mini_aurora(Scheme::Dark, &lights);
        let (_, _, oled) = mini_aurora(Scheme::Oled, &lights);
        // Same light, but OLED's is laid on at 0.4 and over black.
        assert!(at(&dark, 4, 2) > at(&oled, 4, 2));
    }
}
