//! Draws relax mode's sound wave on the CPU into a picture (`WaveformWidget` in
//! `apps/web/src/features/relax/MusicWidgets.tsx` draws the same on a 2D canvas): soft waves in
//! the cover's colours that add together where they cross, silk strands, a glowing orb, and
//! bars. A canvas has things Rune's vector shapes do not (additive blending, gradients along a
//! stroke), so the picture is made here and Rune shows it, as it shows the aurora: updating it
//! (`Pixels::set`) costs no rebuild of the view.
//!
//! The canvas blends in sRGB, as a browser's does, so colours land where the web's do. All
//! lengths are in pixels of the picture; the caller multiplies points by the device ratio.

use std::f32::consts::TAU;

/// A colour, sRGB, 0 to 1 each.
pub type Rgb = [f32; 3];

/// A picture of premultiplied RGBA, as `<canvas>` keeps one.
#[derive(Default)]
pub struct Canvas {
    pub w: usize,
    pub h: usize,
    px: Vec<f32>,
}

impl Canvas {
    /// Clears to transparent, at `w` × `h`.
    pub fn begin(&mut self, w: usize, h: usize) {
        let (w, h) = (w.max(1), h.max(1));
        self.w = w;
        self.h = h;
        self.px.clear();
        self.px.resize(w * h * 4, 0.0);
    }

    /// Source over: `colour` at `alpha` over what is there.
    fn over(&mut self, x: usize, y: usize, colour: Rgb, alpha: f32) {
        if x >= self.w || y >= self.h || alpha <= 0.0 {
            return;
        }
        let p = &mut self.px[(y * self.w + x) * 4..][..4];
        let keep = 1.0 - alpha;
        for k in 0..3 {
            p[k] = colour[k] * alpha + p[k] * keep;
        }
        p[3] = alpha + p[3] * keep;
    }

    /// `lighter`: the colour's light added to what is there, up to full.
    fn add(&mut self, x: usize, y: usize, colour: Rgb, alpha: f32) {
        if x >= self.w || y >= self.h || alpha <= 0.0 {
            return;
        }
        let p = &mut self.px[(y * self.w + x) * 4..][..4];
        for k in 0..3 {
            p[k] = (p[k] + colour[k] * alpha).min(1.0);
        }
        p[3] = (p[3] + alpha).min(1.0);
    }

    /// The picture as RGBA8 with straight alpha, what `Pixels` takes.
    pub fn rgba8(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.px.len());
        for p in self.px.as_chunks::<4>().0 {
            let a = p[3];
            // Most of a wave's picture is clear: no division for those.
            if a <= 0.0 {
                out.extend_from_slice(&[0; 4]);
                continue;
            }
            let un = 1.0 / a;
            for c in &p[..3] {
                out.push(((c * un).clamp(0.0, 1.0) * 255.0).round() as u8);
            }
            out.push((a.clamp(0.0, 1.0) * 255.0).round() as u8);
        }
        out
    }

    /// The straight colour and alpha at a pixel, for the tests.
    #[cfg(test)]
    fn at(&self, x: usize, y: usize) -> ([f32; 3], f32) {
        let p = &self.px[(y * self.w + x) * 4..][..4];
        let a = p[3];
        let un = if a > 0.0 { 1.0 / a } else { 0.0 };
        ([p[0] * un, p[1] * un, p[2] * un], a)
    }
}

/// The colour at `t` along stops spaced evenly from 0 to 1, as a linear gradient has it.
pub fn gradient(stops: &[Rgb], t: f32) -> Rgb {
    match stops {
        [] => [1.0; 3],
        [only] => *only,
        _ => {
            let at = t.clamp(0.0, 1.0) * (stops.len() - 1) as f32;
            let i = (at.floor() as usize).min(stops.len() - 2);
            let k = at - i as f32;
            std::array::from_fn(|c| stops[i][c] + (stops[i + 1][c] - stops[i][c]) * k)
        }
    }
}

/// How much of the pixel row `y` the span `[top, bottom]` covers.
fn row_cover(y: usize, top: f32, bottom: f32) -> f32 {
    (bottom.min(y as f32 + 1.0) - top.max(y as f32)).clamp(0.0, 1.0)
}

/// Linear interpolation of per-step samples, taken every `step` pixels from `x0`, at pixel `x`.
fn sample(values: &[f32], x0: f32, step: f32, x: f32) -> Option<f32> {
    let at = (x - x0) / step;
    if at < 0.0 || values.len() < 2 || at > (values.len() - 1) as f32 {
        return None;
    }
    let i = (at.floor() as usize).min(values.len() - 2);
    let k = at - i as f32;
    Some(values[i] + (values[i + 1] - values[i]) * k)
}

/// The straight line the waves rise from, fading out towards both ends: a gradient 1.5 px tall.
pub fn baseline(c: &mut Canvas, pad: f32, mid: f32, ratio: f32, colour: Rgb) {
    let half = 0.75 * ratio;
    let (left, right) = (pad, c.w as f32 - pad);
    for y in 0..c.h {
        let cover = row_cover(y, mid - half, mid + half);
        if cover <= 0.0 {
            continue;
        }
        for x in (left.floor().max(0.0) as usize)..(right.ceil().max(0.0) as usize).min(c.w) {
            let t = ((x as f32 + 0.5 - left) / (right - left)).clamp(0.0, 1.0);
            let alpha = 0.55 * (1.0 - (2.0 * t - 1.0).abs());
            c.over(x, y, colour, alpha * cover);
        }
    }
}

/// A soft shape above and below the line at `mid`, `heights` tall (each side) at samples every
/// `step` pixels from `x0`, added into what is there so overlaps glow.
pub fn fill_wave(
    c: &mut Canvas,
    heights: &[f32],
    x0: f32,
    step: f32,
    mid: f32,
    colour: Rgb,
    alpha: f32,
) {
    let first = x0.floor().max(0.0) as usize;
    let last = ((x0 + step * heights.len().saturating_sub(1) as f32)
        .ceil()
        .max(0.0) as usize)
        .min(c.w);
    for x in first..last {
        let Some(h) = sample(heights, x0, step, x as f32 + 0.5) else {
            continue;
        };
        if h <= 0.0 {
            continue;
        }
        let (top, bottom) = (mid - h, mid + h);
        for y in (top.floor().max(0.0) as usize)..(bottom.ceil().max(0.0) as usize).min(c.h) {
            c.add(x, y, colour, alpha * row_cover(y, top, bottom));
        }
    }
}

/// A line through `ys` (samples every `step` pixels from `x0`), `width` pixels thick, in the
/// colour a gradient across the picture gives at each column, over what is there.
#[allow(clippy::too_many_arguments)]
pub fn stroke_curve(
    c: &mut Canvas,
    ys: &[f32],
    x0: f32,
    step: f32,
    width: f32,
    stops: &[Rgb],
    across: (f32, f32),
    alpha: f32,
) {
    let first = x0.floor().max(0.0) as usize;
    let last = ((x0 + step * ys.len().saturating_sub(1) as f32)
        .ceil()
        .max(0.0) as usize)
        .min(c.w);
    for x in first..last {
        let px = x as f32 + 0.5;
        let (Some(y), Some(ahead)) = (
            sample(ys, x0, step, px),
            sample(ys, x0, step, px + 1.0).or_else(|| sample(ys, x0, step, px - 1.0)),
        ) else {
            continue;
        };
        // A steep stretch is crossed by fewer columns: thicken it so the line stays even.
        let slope = (ahead - y).abs();
        let half = width * 0.5 * (1.0 + slope * slope).sqrt();
        let colour = gradient(stops, (px - across.0) / (across.1 - across.0));
        for row in
            ((y - half).floor().max(0.0) as usize)..((y + half).ceil().max(0.0) as usize).min(c.h)
        {
            c.over(x, row, colour, alpha * row_cover(row, y - half, y + half));
        }
    }
}

/// A bar with round ends, standing from `y` for `h` pixels, `w` wide, coloured by the gradient
/// across the picture.
#[allow(clippy::too_many_arguments)]
pub fn fill_capsule(
    c: &mut Canvas,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    stops: &[Rgb],
    across: (f32, f32),
    alpha: f32,
) {
    let r = (w * 0.5).min(h * 0.5);
    let cx = x + w * 0.5;
    let (spine_top, spine_bottom) = (y + r, y + h - r);
    for py in (y.floor().max(0.0) as usize)..((y + h).ceil().max(0.0) as usize).min(c.h) {
        for px in (x.floor().max(0.0) as usize)..((x + w).ceil().max(0.0) as usize).min(c.w) {
            let (fx, fy) = (px as f32 + 0.5, py as f32 + 0.5);
            let dy = (fy - fy.clamp(spine_top, spine_bottom)).abs();
            let distance = ((fx - cx).powi(2) + dy * dy).sqrt();
            let cover = (r - distance + 0.5).clamp(0.0, 1.0);
            if cover > 0.0 {
                let colour = gradient(stops, (fx - across.0) / (across.1 - across.0));
                c.over(px, py, colour, alpha * cover);
            }
        }
    }
}

/// What the orb draws with.
pub struct Orb {
    pub centre: (f32, f32),
    /// The ball's radius, and how far the halo reaches.
    pub radius: f32,
    pub reach: f32,
    pub halo: f32,
    /// The colours in the ball: the first lights the halo and the rim of the body, the second
    /// its middle; each of the three drifts as a light.
    pub colours: [Rgb; 3],
    /// How big each colour's light is (0 to 1) and where it has turned to.
    pub levels: [f32; 3],
    pub turn: f32,
}

/// A glowing ball: the colours drift round inside it, each swelling with its band.
pub fn draw_orb(c: &mut Canvas, orb: &Orb) {
    let (x, y) = orb.centre;
    let radius = orb.radius;
    let [first, _, second] = orb.colours;
    // The halo: first colour, fading out from 70 % of the ball to the widget's reach.
    let (halo_in, halo_out) = (radius * 0.7, orb.reach);
    let first_alpha = orb.halo;
    // Only the square the halo reaches into is looked at.
    let (hx0, hx1) = (
        (x - halo_out).floor().max(0.0) as usize,
        ((x + halo_out).ceil().max(0.0) as usize).min(c.w),
    );
    let (hy0, hy1) = (
        (y - halo_out).floor().max(0.0) as usize,
        ((y + halo_out).ceil().max(0.0) as usize).min(c.h),
    );
    for py in hy0..hy1 {
        for px in hx0..hx1 {
            let d = ((px as f32 + 0.5 - x).powi(2) + (py as f32 + 0.5 - y).powi(2)).sqrt();
            if d >= halo_out {
                continue;
            }
            let t = ((d - halo_in) / (halo_out - halo_in)).clamp(0.0, 1.0);
            c.over(px, py, first, first_alpha * (1.0 - t));
        }
    }
    // Everything else is inside the ball.
    let lights: Vec<(Rgb, f32, f32, f32)> = orb
        .colours
        .iter()
        .enumerate()
        .map(|(index, colour)| {
            let level = orb.levels[index];
            let angle = orb.turn * (1.0 + index as f32 * 0.37) + index as f32 * TAU / 3.0;
            let orbit = radius * (0.32 + 0.18 * level);
            let bx = x + angle.cos() * orbit;
            let by = y + (angle * 1.2).sin() * orbit * 0.85;
            (*colour, bx, by, radius * (0.5 + 0.45 * level))
        })
        .collect();
    let (x0, x1) = (
        (x - radius - 1.0).floor().max(0.0) as usize,
        ((x + radius + 1.0).ceil().max(0.0) as usize).min(c.w),
    );
    let (y0, y1) = (
        (y - radius - 1.0).floor().max(0.0) as usize,
        ((y + radius + 1.0).ceil().max(0.0) as usize).min(c.h),
    );
    for py in y0..y1 {
        for px in x0..x1 {
            let (fx, fy) = (px as f32 + 0.5, py as f32 + 0.5);
            let (dx, dy) = (fx - x, fy - y);
            let reach = radius + 0.5;
            if dx * dx + dy * dy >= reach * reach {
                continue;
            }
            let inside = (radius - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
            // The body: a two-circle gradient from a point up and to the left to the rim,
            // `second` at 30 % opacity in the middle to `first` at 85 % at the edge.
            // Between stops the canvas mixes premultiplied: the more opaque end weighs more.
            let t = body_t((fx - x) / radius, (fy - y) / radius);
            let (near, far) = ((1.0 - t) * 0.3, t * 0.85);
            let alpha = near + far;
            let mix = |k: usize| (second[k] * near + first[k] * far) / alpha;
            c.over(px, py, [mix(0), mix(1), mix(2)], alpha * inside);
            // The three lights, added in.
            for (colour, bx, by, blob) in &lights {
                let d2 = (fx - bx).powi(2) + (fy - by).powi(2);
                if d2 < blob * blob {
                    c.add(px, py, *colour, 0.55 * (1.0 - d2.sqrt() / blob) * inside);
                }
            }
            // A soft highlight up and to the left, as on glass.
            let gloss_d2 = (fx - (x - radius * 0.35)).powi(2) + (fy - (y - radius * 0.45)).powi(2);
            let gloss = radius * 0.7;
            if gloss_d2 < gloss * gloss {
                c.over(
                    px,
                    py,
                    [1.0; 3],
                    0.35 * (1.0 - gloss_d2.sqrt() / gloss) * inside,
                );
            }
        }
    }
    // The rim, a hairline of white.
    // Only the ring a pixel or so wide has any cover: the squares tell the rest apart cheaply.
    let (inner, outer) = ((radius - 1.5).max(0.0).powi(2), (radius + 1.5).powi(2));
    for py in y0..y1 {
        for px in x0..x1 {
            let d2 = (px as f32 + 0.5 - x).powi(2) + (py as f32 + 0.5 - y).powi(2);
            if d2 < inner || d2 > outer {
                continue;
            }
            let cover = (0.5 - (d2.sqrt() - (radius - 0.5)).abs() + 0.5).clamp(0.0, 1.0);
            c.over(px, py, [1.0; 3], 0.22 * cover);
        }
    }
}

/// Where a point (in radii from the ball's middle) stands in the body's gradient: 0 at the
/// focus, a little above the middle, and 1 at the rim: `createRadialGradient(x, y − 0.3r, 0, x,
/// y, r)`. The circle that has the point on its edge has its centre at (0, −0.3u) and radius
/// 1 − u, for the u that solves (a·u² + b·u + c = 0) below.
pub fn body_t(px: f32, py: f32) -> f32 {
    let a = 0.09 - 1.0;
    let b = 2.0 + 0.6 * py;
    let c = px * px + py * py - 1.0;
    let root = (b * b - 4.0 * a * c).max(0.0).sqrt();
    // Of the circles that fit, the largest one still ahead of the focus: the smaller root, as `a`
    // is negative, and the other one only when that is out of range.
    let fits = |u: f32| (-1e-4..=1.0 + 1e-4).contains(&u);
    let (near, far) = ((-b + root) / (2.0 * a), (-b - root) / (2.0 * a));
    if fits(near) {
        (1.0 - near.min(if fits(far) { far } else { near })).clamp(0.0, 1.0)
    } else if fits(far) {
        (1.0 - far).clamp(0.0, 1.0)
    } else {
        1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Rgb = [1.0, 0.0, 0.0];
    const GREEN: Rgb = [0.0, 1.0, 0.0];

    fn canvas(w: usize, h: usize) -> Canvas {
        let mut c = Canvas::default();
        c.begin(w, h);
        c
    }

    #[test]
    fn a_wave_fills_a_band_round_the_line_and_overlaps_add_up() {
        let mut c = canvas(40, 20);
        let heights = vec![4.0; 21];
        fill_wave(&mut c, &heights, 0.0, 2.0, 10.0, RED, 0.5);
        // Four rows each side of the line at the middle, none beyond.
        assert!((c.at(20, 10).1 - 0.5).abs() < 1e-6);
        assert!((c.at(20, 7).1 - 0.5).abs() < 1e-6);
        assert_eq!(c.at(20, 5).1, 0.0);
        assert_eq!(c.at(20, 15).1, 0.0);
        // Another colour over it: light adds, so half red and half green make an even yellow,
        // not a green with a little red behind it.
        fill_wave(&mut c, &heights, 0.0, 2.0, 10.0, GREEN, 0.5);
        let (colour, alpha) = c.at(20, 10);
        assert!((alpha - 1.0).abs() < 1e-6);
        assert!(
            (colour[0] - 0.5).abs() < 1e-5 && (colour[1] - 0.5).abs() < 1e-5,
            "{colour:?}"
        );
        assert!(colour[2] < 1e-6);
    }

    #[test]
    fn a_wave_ends_where_its_samples_end_and_keeps_its_soft_edge() {
        let mut c = canvas(40, 20);
        fill_wave(&mut c, &[2.5; 11], 10.0, 2.0, 10.0, RED, 1.0);
        assert_eq!(c.at(5, 10).1, 0.0);
        assert_eq!(c.at(35, 10).1, 0.0);
        // 2.5 px each side: the row at the edge is half covered.
        assert!((c.at(20, 7).1 - 0.5).abs() < 1e-6);
        assert!((c.at(20, 8).1 - 1.0).abs() < 1e-6);
    }

    #[test]
    fn a_taller_wave_in_the_middle_makes_a_bell() {
        let mut c = canvas(41, 41);
        let heights: Vec<f32> = (0..=20)
            .map(|i| 18.0 * (1.0 - ((i as f32 - 10.0) / 10.0).powi(2)))
            .collect();
        fill_wave(&mut c, &heights, 0.0, 2.0, 20.0, RED, 1.0);
        assert!(c.at(20, 4).1 > 0.9, "tall in the middle");
        assert_eq!(c.at(2, 4).1, 0.0, "nothing up there at the end");
        assert!(c.at(2, 20).1 > 0.0, "the line goes on");
    }

    #[test]
    fn the_baseline_fades_towards_both_ends() {
        let mut c = canvas(100, 20);
        baseline(&mut c, 10.0, 10.0, 1.0, [1.0; 3]);
        let middle = c.at(50, 9).1.max(c.at(50, 10).1);
        let near_end = c.at(14, 9).1.max(c.at(14, 10).1);
        assert!(middle > 0.4 && middle <= 0.55, "{middle}");
        assert!(near_end < middle / 2.0);
        assert_eq!(c.at(5, 10).1, 0.0, "nothing past the padding");
        assert_eq!(c.at(50, 3).1, 0.0, "only the line");
    }

    #[test]
    fn a_stroke_follows_its_samples_in_the_gradients_colour() {
        let mut c = canvas(60, 30);
        let ys = vec![15.0; 31];
        stroke_curve(&mut c, &ys, 0.0, 2.0, 2.0, &[RED, GREEN], (0.0, 60.0), 1.0);
        // Two pixels thick, centred on 15: rows 14 and 15 are full.
        let (left, a) = c.at(3, 14);
        assert!((a - 1.0).abs() < 1e-5 && left[0] > 0.9, "{left:?}");
        assert_eq!(c.at(3, 12).1, 0.0);
        // Green at the right end.
        let (right, _) = c.at(56, 15);
        assert!(right[1] > 0.9 && right[0] < 0.1, "{right:?}");
    }

    #[test]
    fn a_bar_is_a_capsule_with_round_ends() {
        let mut c = canvas(20, 40);
        fill_capsule(&mut c, 6.0, 5.0, 8.0, 30.0, &[RED], (0.0, 20.0), 1.0);
        assert!(c.at(10, 20).1 > 0.99);
        assert!(c.at(10, 6).1 > 0.9, "the cap is round but its middle is in");
        // The corner of the box is outside the cap.
        assert!(c.at(6, 5).1 < 0.2);
        assert_eq!(c.at(3, 20).1, 0.0);
        // A bar no taller than it is wide is a dot.
        let mut d = canvas(20, 20);
        fill_capsule(&mut d, 6.0, 6.0, 8.0, 8.0, &[RED], (0.0, 20.0), 1.0);
        assert!(d.at(10, 10).1 > 0.99 && d.at(6, 6).1 < 0.2);
    }

    #[test]
    fn the_body_gradient_runs_from_its_focus_to_the_rim() {
        // The focus is 0.3 above the middle; the rim is 1; the middle is in between.
        assert!(body_t(0.0, -0.3) < 0.02);
        assert!((body_t(0.0, 1.0) - 1.0).abs() < 1e-3);
        assert!((body_t(1.0, 0.0) - 1.0).abs() < 1e-3);
        let middle = body_t(0.0, 0.0);
        assert!((0.1..0.6).contains(&middle), "{middle}");
        // Further from the focus is further along.
        assert!(body_t(0.0, 0.6) > body_t(0.0, 0.2));
    }

    #[test]
    fn an_orb_is_bright_inside_ringed_at_its_edge_and_clear_outside() {
        let mut c = canvas(80, 80);
        draw_orb(
            &mut c,
            &Orb {
                centre: (40.0, 40.0),
                radius: 20.0,
                reach: 38.0,
                halo: 0.3,
                colours: [RED, GREEN, [0.0, 0.0, 1.0]],
                levels: [0.5, 0.5, 0.5],
                turn: 0.0,
            },
        );
        assert!(c.at(40, 40).1 > 0.5, "the body");
        assert!(c.at(40, 40).1 > c.at(40, 65).1, "brighter than its halo");
        assert!(c.at(40, 65).1 > 0.0, "a halo past the edge");
        assert_eq!(c.at(2, 2).1, 0.0, "nothing in the far corner");
    }

    #[test]
    fn the_picture_is_handed_over_with_straight_alpha() {
        let mut c = canvas(2, 1);
        c.over(0, 0, [1.0, 0.5, 0.0], 0.5);
        let bytes = c.rgba8();
        assert_eq!(&bytes[..4], &[255, 128, 0, 128]);
        assert_eq!(&bytes[4..], &[0, 0, 0, 0]);
    }

    #[test]
    fn gradients_run_through_their_stops() {
        assert_eq!(gradient(&[RED, GREEN], 0.0), RED);
        assert_eq!(gradient(&[RED, GREEN], 1.0), GREEN);
        let mid = gradient(&[RED, GREEN, [0.0, 0.0, 1.0]], 0.5);
        assert_eq!(mid, GREEN);
        assert_eq!(gradient(&[RED], 0.7), RED);
        assert_eq!(gradient(&[RED, GREEN], 3.0), GREEN);
    }
}
