//! Profile pictures (`apps/web/src/account/avatar.ts`). The chosen image is cropped to its
//! centred square, scaled to 256 px and encoded here; the server only stores what it is given
//! (WebP, JPEG or PNG, at most 350 KB). See "Profile pictures" in docs/api-contract.md.

use std::io::Cursor;
use std::path::Path;

use image::{DynamicImage, ImageDecoder, ImageReader, imageops::FilterType};

/// Side of the stored picture, in px: large enough for the profile page at 2×.
pub const AVATAR_SIZE: u32 = 256;
const MAX_SOURCE_BYTES: u64 = 15 * 1024 * 1024;
/// What the server keeps at most, decoded.
const MAX_UPLOAD_BYTES: usize = 350 * 1024;
/// The extensions the file dialog offers: what this build can decode.
pub const EXTENSIONS: [&str; 5] = ["jpg", "jpeg", "jfif", "png", "webp"];

/// Why a chosen file cannot be used, or `None` if it can be tried (`sourceProblem`).
pub fn source_problem(name: &str, size: u64) -> Option<&'static str> {
    let lower = name.to_lowercase();
    let image = EXTENSIONS
        .iter()
        .any(|ext| lower.ends_with(&format!(".{ext}")));
    if !image {
        return Some("Hãy chọn một tệp ảnh (JPG, PNG, WebP…).");
    }
    if size > MAX_SOURCE_BYTES {
        return Some("Ảnh quá lớn (tối đa 15 MB).");
    }
    None
}

/// The largest centred square of a `width` × `height` image: `(x, y, side)`.
pub fn centred_square(width: u32, height: u32) -> (u32, u32, u32) {
    let side = width.min(height);
    ((width - side) / 2, (height - side) / 2, side)
}

/// Reads the file at `path` and makes the data URL the server takes. Errors are messages to
/// show. Runs on a worker: a large photo takes a moment to decode.
pub fn prepare_file(path: &Path) -> Result<String, String> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let size = std::fs::metadata(path)
        .map(|m| m.len())
        .map_err(|_| "Không mở được tệp này.".to_owned())?;
    if let Some(problem) = source_problem(&name, size) {
        return Err(problem.to_owned());
    }
    let bytes = std::fs::read(path).map_err(|_| "Không mở được tệp này.".to_owned())?;
    prepare(&bytes)
}

/// Crops, scales and encodes a picture (`compressAvatar`): JPEG at quality 85, or PNG when it
/// has see-through parts JPEG would fill with black.
pub fn prepare(bytes: &[u8]) -> Result<String, String> {
    let unreadable = || "Musify không đọc được ảnh này.".to_owned();
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| unreadable())?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16_384);
    limits.max_image_height = Some(16_384);
    limits.max_alloc = Some(512 * 1024 * 1024);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|_| unreadable())?;
    // A phone camera records how it was held instead of turning the pixels.
    let orientation = decoder.orientation().ok();
    let mut picture = DynamicImage::from_decoder(decoder).map_err(|_| unreadable())?;
    if let Some(o) = orientation {
        picture.apply_orientation(o);
    }
    let (x, y, side) = centred_square(picture.width(), picture.height());
    if side == 0 {
        return Err(unreadable());
    }
    let square = picture.crop_imm(x, y, side, side).resize_exact(
        AVATAR_SIZE.min(side),
        AVATAR_SIZE.min(side),
        FilterType::Lanczos3,
    );
    let see_through = square.has_alpha() && square.to_rgba8().pixels().any(|p| p.0[3] < 255);
    let mut out = Vec::new();
    let mime = if see_through {
        square
            .to_rgba8()
            .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
            .map_err(|_| "Không xử lý được ảnh này.".to_owned())?;
        "image/png"
    } else {
        let rgb = square.to_rgb8();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85)
            .encode_image(&rgb)
            .map_err(|_| "Không xử lý được ảnh này.".to_owned())?;
        "image/jpeg"
    };
    if out.len() > MAX_UPLOAD_BYTES {
        return Err("Ảnh quá lớn (tối đa 350 KB sau khi nén).".into());
    }
    Ok(format!("data:{mime};base64,{}", base64(&out)))
}

/// Standard base64 with padding (RFC 4648).
pub fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16)
            | (u32::from(chunk.get(1).copied().unwrap_or(0)) << 8)
            | u32::from(chunk.get(2).copied().unwrap_or(0));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ALPHABET[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32, alpha: u8) -> Vec<u8> {
        let img = image::RgbaImage::from_fn(w, h, |x, _| {
            if x < w / 2 {
                image::Rgba([200, 30, 40, alpha])
            } else {
                image::Rgba([20, 40, 200, alpha])
            }
        });
        let mut out = Vec::new();
        img.write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
            .unwrap();
        out
    }

    fn decode(data_url: &str) -> (String, DynamicImage) {
        let (head, body) = data_url.split_once(";base64,").unwrap();
        let bytes = decode_base64(body);
        let picture = image::load_from_memory(&bytes).unwrap();
        (head.trim_start_matches("data:").to_owned(), picture)
    }

    fn decode_base64(text: &str) -> Vec<u8> {
        let value = |c: u8| -> u32 {
            match c {
                b'A'..=b'Z' => u32::from(c - b'A'),
                b'a'..=b'z' => u32::from(c - b'a') + 26,
                b'0'..=b'9' => u32::from(c - b'0') + 52,
                b'+' => 62,
                _ => 63,
            }
        };
        let mut out = Vec::new();
        for quad in text.as_bytes().chunks(4) {
            let pad = quad.iter().filter(|c| **c == b'=').count();
            let n = quad
                .iter()
                .map(|c| if *c == b'=' { 0 } else { value(*c) })
                .fold(0u32, |n, v| (n << 6) | v);
            let three = [(n >> 16) as u8, (n >> 8) as u8, n as u8];
            out.extend_from_slice(&three[..3 - pad]);
        }
        out
    }

    #[test]
    fn base64_matches_rfc_4648() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(decode_base64(&base64(&[0, 255, 128, 7])), [0, 255, 128, 7]);
    }

    #[test]
    fn only_pictures_of_a_sane_size_are_tried() {
        assert_eq!(source_problem("me.JPG", 1000), None);
        assert_eq!(source_problem("me.webp", 1000), None);
        assert_eq!(
            source_problem("notes.txt", 10),
            Some("Hãy chọn một tệp ảnh (JPG, PNG, WebP…).")
        );
        assert_eq!(
            source_problem("huge.png", 16 * 1024 * 1024),
            Some("Ảnh quá lớn (tối đa 15 MB).")
        );
    }

    #[test]
    fn the_centred_square_is_kept() {
        assert_eq!(centred_square(400, 300), (50, 0, 300));
        assert_eq!(centred_square(300, 500), (0, 100, 300));
        assert_eq!(centred_square(0, 10), (0, 5, 0));
    }

    #[test]
    fn a_wide_photo_becomes_a_256_px_jpeg_of_its_middle() {
        let (mime, picture) = decode(&prepare(&png(1000, 500, 255)).unwrap());
        assert_eq!(mime, "image/jpeg");
        assert_eq!((picture.width(), picture.height()), (256, 256));
        // The middle of a red-then-blue picture: red on the left, blue on the right.
        let rgb = picture.to_rgb8();
        assert!(rgb.get_pixel(10, 128).0[0] > 150);
        assert!(rgb.get_pixel(245, 128).0[2] > 150);
    }

    #[test]
    fn see_through_pictures_stay_png_and_small_ones_are_not_enlarged() {
        let (mime, picture) = decode(&prepare(&png(100, 120, 128)).unwrap());
        assert_eq!(mime, "image/png");
        assert_eq!((picture.width(), picture.height()), (100, 100));
        assert_eq!(
            prepare(b"not a picture"),
            Err("Musify không đọc được ảnh này.".into())
        );
    }
}
