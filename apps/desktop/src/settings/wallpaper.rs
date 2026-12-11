//! The wallpaper: a picture behind the page in place of the aurora
//! (`apps/web/src/design/wallpaper.ts`, `wallpaperStore.ts`, `wallpapers/index.ts`). Pure rules
//! here (settings, sizing, how much to cover a picture); the pictures that ship with the app,
//! and the work of getting one ready to draw, which runs on a worker.

use image::{RgbaImage, imageops};
use serde_json::{Value, json};

use super::scheme::Tone;

/// `none` is the aurora; `custom` is the listener's own picture.
pub const NONE: &str = "none";
pub const CUSTOM: &str = "custom";

pub const MAX_BLUR: u32 = 24;
pub const MAX_DIM: f32 = 0.9;
/// Cover for a picture whose light is not known yet.
const FALLBACK_DIM: f32 = 0.45;
/// Long edge of a picture the listener adds; enough for a 1440p screen without blur.
pub const CUSTOM_MAX_EDGE: u32 = 2560;
/// Larger files are refused before decoding.
pub const CUSTOM_MAX_BYTES: u64 = 40 * 1024 * 1024;
/// What the file dialog offers: the formats this build can decode.
pub const EXTENSIONS: [&str; 5] = ["jpg", "jpeg", "jfif", "png", "webp"];

#[derive(Clone, Debug, PartialEq)]
pub struct WallpaperSettings {
    pub id: String,
    /// Blur in points.
    pub blur: u32,
    /// How strongly the canvas colour covers the picture, 0 to `MAX_DIM`, as the listener set
    /// it; `None` until they do, and then it follows the picture and the scheme
    /// (`effective_dim`), so switching between light and dark keeps text readable.
    pub dim: Option<f32>,
}

impl Default for WallpaperSettings {
    fn default() -> Self {
        Self {
            id: NONE.to_owned(),
            blur: 0,
            dim: None,
        }
    }
}

impl WallpaperSettings {
    /// `parseWallpaperSettings`: an unknown picture falls back to the aurora.
    pub fn parse(raw: &Value) -> Self {
        let d = Self::default();
        let id = raw
            .get("id")
            .and_then(Value::as_str)
            .filter(|id| *id == NONE || *id == CUSTOM || preset(id).is_some())
            .map_or(d.id, str::to_owned);
        let blur = raw
            .get("blur")
            .and_then(Value::as_f64)
            .filter(|b| b.is_finite())
            .map_or(d.blur, |b| b.clamp(0.0, f64::from(MAX_BLUR)).round() as u32);
        let dim = raw
            .get("dim")
            .and_then(Value::as_f64)
            .filter(|v| v.is_finite())
            .map(|v| v.clamp(0.0, f64::from(MAX_DIM)) as f32);
        Self { id, blur, dim }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "blur": self.blur,
            "dim": self.dim.map(|d| (f64::from(d) * 100.0).round() / 100.0),
        })
    }

    pub fn is_picture(&self) -> bool {
        self.id != NONE
    }
}

/// Brightness and busyness of a picture, from a small sample of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImageLight {
    /// Mean relative luminance, 0 (black) to 1 (white).
    pub luminance: f32,
    /// Standard deviation of luminance: how busy the picture is.
    pub spread: f32,
}

impl ImageLight {
    pub fn to_json(self) -> Value {
        json!({ "luminance": self.luminance, "spread": self.spread })
    }

    pub fn parse(raw: &Value) -> Option<Self> {
        Some(Self {
            luminance: raw.get("luminance")?.as_f64()? as f32,
            spread: raw.get("spread")?.as_f64()? as f32,
        })
    }
}

/// `measureLight`: brightness and busyness of a small RGBA sample.
pub fn measure_light(rgba: &[u8]) -> ImageLight {
    let (mut sum, mut squares, mut count) = (0.0f64, 0.0f64, 0usize);
    for px in rgba.as_chunks::<4>().0 {
        let v = (0.2126 * f64::from(px[0]) + 0.7152 * f64::from(px[1]) + 0.0722 * f64::from(px[2]))
            / 255.0;
        sum += v;
        squares += v * v;
        count += 1;
    }
    if count == 0 {
        return ImageLight {
            luminance: 0.5,
            spread: 0.0,
        };
    }
    let mean = sum / count as f64;
    ImageLight {
        luminance: mean as f32,
        spread: (squares / count as f64 - mean * mean).max(0.0).sqrt() as f32,
    }
}

/// How much to cover a picture when the listener has not said. Text on a dark scheme is light,
/// so a bright picture needs more darkening; on a light scheme it is the other way round. A busy
/// picture gets a little more either way (`suggestedDim`).
pub fn suggested_dim(light: ImageLight, tone: Tone) -> f32 {
    let against = match tone {
        Tone::Dark => light.luminance,
        Tone::Light => 1.0 - light.luminance,
    };
    let dim = 0.3 + 0.5 * against + 0.4 * light.spread;
    (dim.clamp(0.2, 0.8) * 20.0).round() / 20.0
}

/// The cover actually drawn: the listener's, or the suggestion for this picture and scheme
/// (`effectiveDim`).
pub fn effective_dim(dim: Option<f32>, light: Option<ImageLight>, tone: Tone) -> f32 {
    match (dim, light) {
        (Some(d), _) => d,
        (None, Some(l)) => suggested_dim(l, tone),
        (None, None) => FALLBACK_DIM,
    }
}

/// Why a file cannot be a wallpaper, in words for the listener (`refuseFile`).
pub fn refuse_file(name: &str, bytes: u64) -> Option<&'static str> {
    let lower = name.to_lowercase();
    if !EXTENSIONS
        .iter()
        .any(|ext| lower.ends_with(&format!(".{ext}")))
    {
        return Some("Chỉ dùng được ảnh JPG, PNG hoặc WebP.");
    }
    if bytes > CUSTOM_MAX_BYTES {
        return Some("Ảnh này lớn quá (tối đa 40 MB).");
    }
    None
}

/// The size to draw a picture at so its long edge is at most `max_edge`; never enlarged
/// (`fitWithin`).
pub fn fit_within(width: u32, height: u32, max_edge: u32) -> (u32, u32) {
    let scale = (f64::from(max_edge) / f64::from(width.max(height).max(1))).min(1.0);
    (
        ((f64::from(width) * scale).round() as u32).max(1),
        ((f64::from(height) * scale).round() as u32).max(1),
    )
}

/// A picture that ships with the app: the full-size file for the backdrop and a small one for
/// the previews. `light` was measured once from the picture, so choosing one needs no decoding
/// to suggest a cover. `focus` is where to keep the subject when a window's shape crops the
/// picture's sides (CSS `object-position`, as fractions).
pub struct Preset {
    pub id: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
    pub full: &'static [u8],
    pub thumb: &'static [u8],
    pub light: ImageLight,
    pub focus: (f32, f32),
}

pub const PRESETS: [Preset; 4] = [
    Preset {
        id: "capybara-onsen",
        label: "Capybara Onsen",
        hint: "Hoàng hôn bên suối nước nóng",
        full: include_bytes!("../../assets/wallpapers/capybara-onsen.webp"),
        thumb: include_bytes!("../../assets/wallpapers/capybara-onsen-thumb.webp"),
        light: ImageLight {
            luminance: 0.555,
            spread: 0.199,
        },
        focus: (0.62, 0.5),
    },
    Preset {
        id: "shiba-matcha",
        label: "Shiba Matcha",
        hint: "Ngủ trưa bên khung cửa nắng",
        full: include_bytes!("../../assets/wallpapers/shiba-matcha.webp"),
        thumb: include_bytes!("../../assets/wallpapers/shiba-matcha-thumb.webp"),
        light: ImageLight {
            luminance: 0.589,
            spread: 0.178,
        },
        focus: (0.52, 0.5),
    },
    Preset {
        id: "cat-stargazing",
        label: "Mèo ngắm sao",
        hint: "Đêm trăng trên ban công",
        full: include_bytes!("../../assets/wallpapers/cat-stargazing.webp"),
        thumb: include_bytes!("../../assets/wallpapers/cat-stargazing-thumb.webp"),
        light: ImageLight {
            luminance: 0.239,
            spread: 0.115,
        },
        focus: (0.32, 0.5),
    },
    Preset {
        id: "red-panda-autumn",
        label: "Gấu trúc đỏ",
        hint: "Rừng thu lúc chạng vạng",
        full: include_bytes!("../../assets/wallpapers/red-panda-autumn.webp"),
        thumb: include_bytes!("../../assets/wallpapers/red-panda-autumn-thumb.webp"),
        light: ImageLight {
            luminance: 0.302,
            spread: 0.138,
        },
        focus: (0.38, 0.5),
    },
];

pub fn preset(id: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.id == id)
}

// ---------------------------------------------------------------- getting a picture ready

/// The part of a `width` × `height` picture a `box_w` × `box_h` box shows when the picture
/// covers it and is held at `focus` (CSS `object-fit: cover` with `object-position`): the
/// source rectangle `(x, y, w, h)` in the picture's pixels.
pub fn cover_rect(
    width: u32,
    height: u32,
    box_w: f32,
    box_h: f32,
    focus: (f32, f32),
) -> (f32, f32, f32, f32) {
    let (iw, ih) = (width.max(1) as f32, height.max(1) as f32);
    let (bw, bh) = (box_w.max(1.0), box_h.max(1.0));
    // The part of the picture the box takes, at the box's own shape.
    let (w, h) = if iw / ih > bw / bh {
        (ih * bw / bh, ih)
    } else {
        (iw, iw * bh / bw)
    };
    let x = (iw - w) * focus.0.clamp(0.0, 1.0);
    let y = (ih - h) * focus.1.clamp(0.0, 1.0);
    (x, y, w, h)
}

/// A picture made ready for a window: covered to its shape, blurred, as RGBA8.
pub struct Prepared {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// What the backdrop shows for a window of `window` points at `scale` device pixels a point,
/// with `blur` points of blur. The web's picture box is pushed past the window by twice the
/// blur on every side, so the soft edge blurring makes falls outside; the window shows its
/// middle.
pub fn prepare(
    source: &RgbaImage,
    focus: (f32, f32),
    window: (f32, f32),
    scale: f32,
    blur: u32,
) -> Prepared {
    let (ww, wh) = (window.0.max(1.0), window.1.max(1.0));
    let b = blur as f32;
    let (box_w, box_h) = (ww + 4.0 * b, wh + 4.0 * b);
    // A blurred picture holds no detail finer than its blur: draw it smaller, and let the GPU
    // stretch it.
    let cap = match blur {
        0 => 1920.0,
        1..=2 => 1600.0,
        3..=7 => 1200.0,
        _ => 800.0,
    };
    let k = (scale.max(0.5) * ww).min(cap) / ww;
    let (x, y, w, h) = cover_rect(source.width(), source.height(), box_w, box_h, focus);
    let (out_w, out_h) = (
        ((box_w * k).round() as u32).max(1),
        ((box_h * k).round() as u32).max(1),
    );
    let part = crop_clamped(source, x, y, w, h);
    let mut fitted = imageops::resize(&part, out_w, out_h, imageops::FilterType::Triangle);
    if blur > 0 {
        gaussian(&mut fitted, b * k);
    }
    let (cx, cy) = (
        ((2.0 * b * k).round() as u32).min(out_w.saturating_sub(1)),
        ((2.0 * b * k).round() as u32).min(out_h.saturating_sub(1)),
    );
    let (cw, ch) = (
        ((ww * k).round() as u32).clamp(1, out_w - cx),
        ((wh * k).round() as u32).clamp(1, out_h - cy),
    );
    let inner = imageops::crop_imm(&fitted, cx, cy, cw, ch).to_image();
    Prepared {
        width: inner.width(),
        height: inner.height(),
        rgba: inner.into_raw(),
    }
}

/// A Gaussian blur of standard deviation `sigma` pixels, as three box blurs each way (what a
/// browser's `blur()` does for large radii), clamping at the edges.
pub fn gaussian(image: &mut RgbaImage, sigma: f32) {
    if sigma < 0.5 {
        return;
    }
    let (w, h) = (image.width() as usize, image.height() as usize);
    let sizes = box_sizes(sigma);
    let mut a = std::mem::take(image).into_raw();
    let mut b = vec![0u8; a.len()];
    for r in sizes {
        box_pass(&a, &mut b, w, h, r, true);
        box_pass(&b, &mut a, w, h, r, false);
    }
    *image = RgbaImage::from_raw(w as u32, h as u32, a).unwrap_or_default();
}

/// Three box radii whose blurs add up to a Gaussian of `sigma` (the standard "boxes for
/// gauss" with n = 3).
fn box_sizes(sigma: f32) -> [usize; 3] {
    let n = 3.0f32;
    let ideal = (12.0 * sigma * sigma / n + 1.0).sqrt();
    let mut lower = ideal.floor() as i32;
    if lower % 2 == 0 {
        lower -= 1;
    }
    let lower = lower.max(1);
    let upper = lower + 2;
    let l = lower as f32;
    let m = ((12.0 * sigma * sigma - n * l * l - 4.0 * n * l - 3.0 * n) / (-4.0 * l - 4.0)).round();
    let size = |i: f32| if i < m { lower } else { upper };
    [0.0, 1.0, 2.0].map(|i| ((size(i) - 1) / 2).max(0) as usize)
}

/// One box blur of radius `r` along rows (`horizontal`) or columns, with the edge pixel held
/// beyond the edge. Running sums: the cost does not grow with the radius.
fn box_pass(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize, horizontal: bool) {
    let (lines, len, line_step, step) = if horizontal {
        (h, w, w * 4, 4)
    } else {
        (w, h, 4, w * 4)
    };
    let window = (2 * r + 1) as u32;
    for line in 0..lines {
        let base = line * line_step;
        for c in 0..4 {
            let at = |i: isize| base + (i.clamp(0, len as isize - 1) as usize) * step + c;
            let mut sum: u32 = 0;
            for i in -(r as isize)..=(r as isize) {
                sum += u32::from(src[at(i)]);
            }
            for i in 0..len {
                dst[base + i * step + c] = ((sum + window / 2) / window) as u8;
                sum += u32::from(src[at(i as isize + r as isize + 1)]);
                sum -= u32::from(src[at(i as isize - r as isize)]);
            }
        }
    }
}

/// Decodes a picture the app ships, or one the listener added.
pub fn decode(bytes: &[u8]) -> Option<RgbaImage> {
    image::load_from_memory(bytes).ok().map(|i| i.to_rgba8())
}

/// A preset's small picture for the previews, cropped to the miniature's 16:10 at the
/// preset's focus.
pub fn thumb(preset: &Preset) -> Option<(u32, u32, Vec<u8>)> {
    let source = decode(preset.thumb)?;
    crop_to(&source, 1.6, preset.focus)
}

/// The part of `source` at `aspect` (width over height) held at `focus`, as RGBA8.
pub fn crop_to(source: &RgbaImage, aspect: f32, focus: (f32, f32)) -> Option<(u32, u32, Vec<u8>)> {
    let (x, y, w, h) = cover_rect(
        source.width(),
        source.height(),
        aspect * 100.0,
        100.0,
        focus,
    );
    let part = crop_clamped(source, x, y, w, h);
    Some((part.width(), part.height(), part.into_raw()))
}

/// The rectangle of `source`, rounded to pixels and kept inside it.
fn crop_clamped(source: &RgbaImage, x: f32, y: f32, w: f32, h: f32) -> RgbaImage {
    let (iw, ih) = (source.width(), source.height());
    let (w, h) = (
        (w.round() as u32).clamp(1, iw),
        (h.round() as u32).clamp(1, ih),
    );
    let (x, y) = (
        (x.round() as u32).min(iw - w),
        (y.round() as u32).min(ih - h),
    );
    imageops::crop_imm(source, x, y, w, h).to_image()
}

/// A sample of a picture 24 pixels square, for its light (`LIGHT_SAMPLE`).
pub fn light_of(source: &RgbaImage) -> ImageLight {
    let sample = imageops::resize(source, 24, 24, imageops::FilterType::Triangle);
    measure_light(sample.as_raw())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_read_back_and_unknown_pictures_fall_back_to_the_aurora() {
        let w = WallpaperSettings {
            id: "cat-stargazing".into(),
            blur: 9,
            dim: Some(0.55),
        };
        assert_eq!(WallpaperSettings::parse(&w.to_json()), w);
        let gone = WallpaperSettings::parse(&json!({ "id": "unicorns", "blur": 4 }));
        assert_eq!(gone.id, NONE);
        assert_eq!(gone.blur, 4);
        assert_eq!(
            WallpaperSettings::parse(&Value::Null),
            WallpaperSettings::default()
        );
        // Blur and cover are held to their ranges.
        let wild = WallpaperSettings::parse(&json!({ "id": "custom", "blur": 99, "dim": 5 }));
        assert_eq!((wild.blur, wild.dim), (MAX_BLUR, Some(MAX_DIM)));
    }

    #[test]
    fn the_suggested_cover_follows_the_picture_and_the_tone() {
        let bright = ImageLight {
            luminance: 0.9,
            spread: 0.1,
        };
        let dark = ImageLight {
            luminance: 0.1,
            spread: 0.1,
        };
        // Light text on a dark scheme needs a bright picture covered more, and the other way
        // round on a light one.
        assert!(suggested_dim(bright, Tone::Dark) > suggested_dim(dark, Tone::Dark));
        assert!(suggested_dim(bright, Tone::Light) < suggested_dim(dark, Tone::Light));
        // In steps of 5 %, held between 20 and 80.
        for l in [bright, dark] {
            for t in [Tone::Dark, Tone::Light] {
                let d = suggested_dim(l, t);
                assert!((0.2..=0.8).contains(&d));
                assert!(((d * 20.0).round() - d * 20.0).abs() < 1e-4, "{d}");
            }
        }
        // The shipped picture of the capybara at dusk on the dark scheme: 0.3 + 0.5·0.555 + 0.4·0.199.
        assert_eq!(suggested_dim(PRESETS[0].light, Tone::Dark), 0.65);
    }

    #[test]
    fn the_listeners_cover_stands_and_the_rest_follows() {
        let l = ImageLight {
            luminance: 0.5,
            spread: 0.0,
        };
        assert_eq!(effective_dim(Some(0.1), Some(l), Tone::Dark), 0.1);
        assert_eq!(
            effective_dim(None, Some(l), Tone::Dark),
            suggested_dim(l, Tone::Dark)
        );
        assert_eq!(effective_dim(None, None, Tone::Dark), 0.45);
    }

    #[test]
    fn files_that_cannot_be_wallpapers_say_why() {
        assert!(refuse_file("photo.JPG", 1_000_000).is_none());
        assert!(refuse_file("photo.webp", 1_000_000).is_none());
        assert_eq!(
            refuse_file("notes.txt", 10),
            Some("Chỉ dùng được ảnh JPG, PNG hoặc WebP.")
        );
        assert_eq!(
            refuse_file("big.png", CUSTOM_MAX_BYTES + 1),
            Some("Ảnh này lớn quá (tối đa 40 MB).")
        );
    }

    #[test]
    fn pictures_shrink_to_a_long_edge_and_never_grow() {
        assert_eq!(fit_within(5120, 2880, 2560), (2560, 1440));
        assert_eq!(fit_within(1000, 4000, 2000), (500, 2000));
        assert_eq!(fit_within(800, 600, 2560), (800, 600));
        assert_eq!(fit_within(0, 0, 100), (1, 1));
    }

    #[test]
    fn a_covered_box_shows_the_part_of_the_picture_at_the_focus() {
        // A 16:9 picture in a square box: the full height, the middle ninth... held at 50 %.
        let (x, y, w, h) = cover_rect(1600, 900, 100.0, 100.0, (0.5, 0.5));
        assert_eq!((x, y, w, h), (350.0, 0.0, 900.0, 900.0));
        // Held at the left or the right edge.
        assert_eq!(cover_rect(1600, 900, 100.0, 100.0, (0.0, 0.5)).0, 0.0);
        assert_eq!(cover_rect(1600, 900, 100.0, 100.0, (1.0, 0.5)).0, 700.0);
        // A taller picture in a wide box crops top and bottom.
        let (x, y, w, h) = cover_rect(900, 1600, 160.0, 100.0, (0.5, 0.5));
        assert_eq!((x, w), (0.0, 900.0));
        assert!((h - 562.5).abs() < 0.01 && (y - 518.75).abs() < 0.01);
    }

    #[test]
    fn the_shipped_pictures_decode_at_the_size_the_web_has() {
        for p in PRESETS.iter() {
            let full = decode(p.full).expect(p.id);
            assert_eq!((full.width(), full.height()), (1376, 768), "{}", p.id);
            let (w, h, rgba) = thumb(p).expect(p.id);
            assert_eq!(rgba.len(), (w * h * 4) as usize);
            // 16:10, from a 512 × 286 picture.
            assert!(
                ((w as f32 / h as f32) - 1.6).abs() < 0.02,
                "{} {w}×{h}",
                p.id
            );
        }
    }

    #[test]
    fn the_light_measured_from_a_picture_matches_the_stored_one() {
        // The constants in `PRESETS` were measured once; a fresh measure of the full picture
        // lands near them (a 24 × 24 sample is coarse).
        for p in PRESETS.iter() {
            let light = light_of(&decode(p.full).unwrap());
            assert!(
                (light.luminance - p.light.luminance).abs() < 0.04,
                "{}",
                p.id
            );
            assert!((light.spread - p.light.spread).abs() < 0.05, "{}", p.id);
        }
    }

    #[test]
    fn a_blur_keeps_a_flat_picture_flat_and_spreads_a_point() {
        let mut flat = RgbaImage::from_pixel(40, 30, image::Rgba([90, 120, 200, 255]));
        gaussian(&mut flat, 6.0);
        assert!(flat.pixels().all(|p| p.0 == [90, 120, 200, 255]));

        let mut dot = RgbaImage::from_pixel(61, 61, image::Rgba([0, 0, 0, 255]));
        dot.put_pixel(30, 30, image::Rgba([255, 255, 255, 255]));
        gaussian(&mut dot, 4.0);
        // The point is dimmer and its neighbours are lit.
        assert!(dot.get_pixel(30, 30).0[0] < 60);
        assert!(dot.get_pixel(34, 30).0[0] > 0);
        // Light is not made or lost (to rounding) away from the edges.
        let total: u32 = dot.pixels().map(|p| u32::from(p.0[0])).sum();
        assert!(total.abs_diff(255) < 120, "{total}");
    }

    #[test]
    fn a_prepared_picture_is_the_windows_shape() {
        let source = RgbaImage::from_pixel(1376, 768, image::Rgba([10, 20, 30, 255]));
        let plain = prepare(&source, (0.5, 0.5), (1280.0, 820.0), 1.0, 0);
        assert_eq!((plain.width, plain.height), (1280, 820));
        assert_eq!(plain.rgba.len(), 1280 * 820 * 4);
        // Blurred pictures are drawn smaller but keep the window's shape.
        let soft = prepare(&source, (0.5, 0.5), (1280.0, 820.0), 1.0, 12);
        let shape = |p: &Prepared| p.width as f32 / p.height as f32;
        assert!(soft.width < plain.width);
        assert!((shape(&soft) - shape(&plain)).abs() < 0.02);
    }
}
