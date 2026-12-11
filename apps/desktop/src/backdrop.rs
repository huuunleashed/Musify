//! The wallpaper at work (`apps/web/src/design/wallpaperStore.ts`, `shell/AuroraField.tsx`):
//! the picture behind the page made ready for the window on a worker, the listener's own
//! picture added and removed, and the small pictures the settings page previews them with.
//!
//! The rules are in `settings::wallpaper`. A picture is decoded once and kept; each new window
//! shape, blur or scale prepares it again (cropped to the window, blurred, at the size the
//! screen needs) while the one before stays up. The listener's own picture is resized to 2560
//! pixels on its long edge and kept as `wallpaper.jpg` beside the other settings, on this
//! computer only.

use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use image::{DynamicImage, ImageDecoder, ImageReader, RgbaImage, imageops::FilterType};
use rune::{Latest, Pixels, Waker};

use crate::settings::wallpaper::{
    self, CUSTOM, CUSTOM_MAX_EDGE, ImageLight, NONE, PRESETS, Prepared, fit_within, light_of,
    preset, refuse_file,
};

/// The listener's own picture, beside `settings.json`.
const CUSTOM_FILE: &str = "wallpaper.jpg";
/// A preview card's picture: 16:10, wide enough for the widest card at 2×.
const THUMB_WIDTH: u32 = 512;

/// What a prepared picture was made for.
#[derive(Clone, Debug, PartialEq)]
struct Key {
    id: String,
    blur: u32,
    /// The window in whole points, and the screen's scale in hundredths.
    window: (u32, u32),
    scale: u32,
}

struct Done {
    key: Key,
    /// What was decoded, for the next preparation to start from. `None`: the picture could not
    /// be read.
    source: Option<Arc<RgbaImage>>,
    picture: Option<Prepared>,
}

/// What came of adding the listener's picture.
enum Added {
    Ok(ImageLight, Arc<RgbaImage>),
    Refused(String),
}

struct Thumb {
    id: String,
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

/// What `poll` found.
#[derive(Default)]
pub struct Event {
    /// The picture on screen changed.
    pub changed: bool,
    /// The listener's picture was added: how light it is.
    pub added: Option<ImageLight>,
    /// A message for the listener (a refused file).
    pub toast: Option<String>,
    /// The chosen picture could not be read: fall back to the aurora.
    pub unreadable: bool,
}

#[derive(Default)]
pub struct Backdrop {
    /// The prepared picture, for the id in `shown`.
    pub pixels: Pixels,
    shown: Option<String>,
    source: Option<(String, Arc<RgbaImage>)>,
    asked: Option<Key>,
    /// The listener's picture is being read and kept.
    pub preparing: bool,
    dir: Option<PathBuf>,
    prepare: Latest<Done>,
    add: Latest<Added>,
    previews: Latest<Vec<Thumb>>,
    previews_asked: Option<bool>,
    thumbs: HashMap<String, Pixels>,
}

impl Backdrop {
    pub fn setup(&mut self, waker: Waker, dir: Option<&Path>) {
        self.dir = dir.map(Path::to_path_buf);
        // A window being dragged out asks for a picture per pixel of width: wait for it to stop.
        self.prepare = Latest::default().debounce(Duration::from_millis(150));
        self.prepare.set_waker(waker.clone());
        self.add.set_waker(waker.clone());
        self.previews.set_waker(waker);
    }

    /// The picture on screen, if a wallpaper is: its id.
    pub fn shown(&self) -> Option<&str> {
        self.shown.as_deref()
    }

    fn custom_path(&self) -> Option<PathBuf> {
        self.dir.as_ref().map(|d| d.join(CUSTOM_FILE))
    }

    /// Asks for `id` made ready for a window of `window` points at `scale`, with `blur` points of
    /// blur. The picture on screen stays until the new one is ready; no wallpaper ends it at
    /// once.
    pub fn want(&mut self, id: &str, blur: u32, window: (f32, f32), scale: f32) {
        if id == NONE {
            self.shown = None;
            self.asked = None;
            self.prepare.cancel();
            return;
        }
        let key = Key {
            id: id.to_owned(),
            blur,
            window: (
                window.0.round().max(1.0) as u32,
                window.1.round().max(1.0) as u32,
            ),
            scale: (scale * 100.0).round().max(50.0) as u32,
        };
        if self.asked.as_ref() == Some(&key) {
            return;
        }
        self.asked = Some(key.clone());
        let source = self
            .source
            .as_ref()
            .filter(|(sid, _)| sid == id)
            .map(|(_, s)| s.clone());
        let path = self.custom_path();
        self.prepare
            .request((key, source, path), |(key, source, path)| {
                work(key, source, path)
            });
    }

    /// Takes what workers finished.
    pub fn poll(&mut self) -> Event {
        let mut event = Event::default();
        if let Some(done) = self.prepare.take() {
            // The answer to a request the settings have moved on from is not shown.
            if self.asked.as_ref() == Some(&done.key) {
                match (done.source, done.picture) {
                    (Some(source), Some(p)) => {
                        self.source = Some((done.key.id.clone(), source));
                        self.pixels.set(p.width, p.height, p.rgba);
                        self.shown = Some(done.key.id);
                        event.changed = true;
                    }
                    _ => {
                        self.asked = None;
                        event.unreadable = true;
                    }
                }
            }
        }
        if let Some(added) = self.add.take() {
            self.preparing = false;
            match added {
                Added::Ok(light, source) => {
                    self.source = Some((CUSTOM.to_owned(), source));
                    // The old thumbnail is of the old picture.
                    self.thumbs.remove(CUSTOM);
                    self.previews_asked = None;
                    event.added = Some(light);
                    // Whatever was asked for before is of another picture.
                    self.asked = None;
                }
                Added::Refused(message) => event.toast = Some(message),
            }
            event.changed = true;
        }
        if let Some(thumbs) = self.previews.take() {
            for t in thumbs {
                self.thumbs
                    .insert(t.id, Pixels::from_rgba(t.width, t.height, t.rgba));
            }
            event.changed = true;
        }
        event
    }

    /// Reads a picture the listener chose with the file dialog, keeps it and, when it works,
    /// reports it through `poll`.
    pub fn add_custom(&mut self, path: PathBuf) {
        if self.preparing {
            return;
        }
        let Some(dir) = self.dir.clone() else {
            return;
        };
        self.preparing = true;
        self.add
            .request((path, dir), |(path, dir)| add_work(&path, &dir));
    }

    /// Takes the listener's picture off this computer.
    pub fn remove_custom(&mut self) {
        if let Some(path) = self.custom_path() {
            let _ = std::fs::remove_file(path);
        }
        if self.source.as_ref().is_some_and(|(id, _)| id == CUSTOM) {
            self.source = None;
        }
        self.thumbs.remove(CUSTOM);
        self.previews_asked = None;
        if self.asked.as_ref().is_some_and(|k| k.id == CUSTOM) {
            self.asked = None;
            self.shown = None;
        }
    }

    /// The small pictures the settings page previews with, made once it is opened. `custom`:
    /// the listener has a picture of their own to preview.
    pub fn want_previews(&mut self, custom: bool) {
        if self.previews_asked == Some(custom) {
            return;
        }
        self.previews_asked = Some(custom);
        let path = custom.then(|| self.custom_path()).flatten();
        let have: Vec<String> = self.thumbs.keys().cloned().collect();
        self.previews.request((path, have), |(path, have)| {
            previews(path.as_deref(), &have)
        });
    }

    /// A preset's, or the listener's own picture's, preview, 16:10.
    pub fn thumb(&self, id: &str) -> Option<&Pixels> {
        self.thumbs.get(id)
    }
}

fn load(id: &str, custom: Option<&Path>) -> Option<RgbaImage> {
    if id == CUSTOM {
        let bytes = std::fs::read(custom?).ok()?;
        wallpaper::decode(&bytes)
    } else {
        wallpaper::decode(preset(id)?.full)
    }
}

fn work(key: Key, source: Option<Arc<RgbaImage>>, custom: Option<PathBuf>) -> Done {
    let source = source.or_else(|| load(&key.id, custom.as_deref()).map(Arc::new));
    let focus = preset(&key.id).map_or((0.5, 0.5), |p| p.focus);
    let picture = source.as_ref().map(|s| {
        wallpaper::prepare(
            s,
            focus,
            (key.window.0 as f32, key.window.1 as f32),
            key.scale as f32 / 100.0,
            key.blur,
        )
    });
    Done {
        key,
        source,
        picture,
    }
}

fn unreadable() -> String {
    "Không đọc được ảnh này. Thử một ảnh khác.".to_owned()
}

/// `prepare` in `wallpaperStore.ts`: decodes the file (which drops whatever else it carries;
/// a camera's orientation is applied), fits it to 2560 pixels, measures its light and keeps it.
fn add_work(path: &Path, dir: &Path) -> Added {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let Ok(meta) = std::fs::metadata(path) else {
        return Added::Refused(unreadable());
    };
    if let Some(problem) = refuse_file(&name, meta.len()) {
        return Added::Refused(problem.to_owned());
    }
    match prepare_file(path, dir) {
        Some((light, picture)) => Added::Ok(light, Arc::new(picture)),
        None => Added::Refused(unreadable()),
    }
}

fn prepare_file(path: &Path, dir: &Path) -> Option<(ImageLight, RgbaImage)> {
    let bytes = std::fs::read(path).ok()?;
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16_384);
    limits.max_image_height = Some(16_384);
    limits.max_alloc = Some(768 * 1024 * 1024);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok()?;
    let orientation = decoder.orientation().ok();
    let mut picture = DynamicImage::from_decoder(decoder).ok()?;
    if let Some(o) = orientation {
        picture.apply_orientation(o);
    }
    let (w, h) = fit_within(picture.width(), picture.height(), CUSTOM_MAX_EDGE);
    let picture = if (w, h) == (picture.width(), picture.height()) {
        picture.to_rgba8()
    } else {
        picture.resize_exact(w, h, FilterType::Lanczos3).to_rgba8()
    };
    let light = light_of(&picture);
    std::fs::create_dir_all(dir).ok()?;
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 88)
        .encode_image(&DynamicImage::ImageRgba8(picture.clone()).to_rgb8())
        .ok()?;
    std::fs::write(dir.join(CUSTOM_FILE), out).ok()?;
    Some((light, picture))
}

/// The previews not yet made: the shipped pictures' thumbnails, and the listener's own picture
/// cropped to 16:10 and shrunk.
fn previews(custom: Option<&Path>, have: &[String]) -> Vec<Thumb> {
    let mut out = Vec::new();
    for p in PRESETS.iter().filter(|p| !have.iter().any(|h| h == p.id)) {
        if let Some((width, height, rgba)) = wallpaper::thumb(p) {
            out.push(Thumb {
                id: p.id.to_owned(),
                width,
                height,
                rgba,
            });
        }
    }
    if !have.iter().any(|h| h == CUSTOM)
        && let Some(source) = custom.and_then(|c| load(CUSTOM, Some(c)))
        && let Some((w, h, rgba)) = wallpaper::crop_to(&source, 1.6, (0.5, 0.5))
        && let Some(cropped) = RgbaImage::from_raw(w, h, rgba)
    {
        let small = image::imageops::resize(
            &cropped,
            THUMB_WIDTH.min(w),
            (THUMB_WIDTH.min(w) as f32 / 1.6).round().max(1.0) as u32,
            FilterType::Triangle,
        );
        out.push(Thumb {
            id: CUSTOM.to_owned(),
            width: small.width(),
            height: small.height(),
            rgba: small.into_raw(),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "musify-backdrop-test-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn picture(w: u32, h: u32) -> RgbaImage {
        RgbaImage::from_fn(w, h, |x, y| {
            image::Rgba([(x * 255 / w) as u8, (y * 255 / h) as u8, 90, 255])
        })
    }

    #[test]
    fn a_picture_the_listener_adds_is_fitted_measured_and_kept() {
        let dir = scratch();
        let src = dir.join("big.png");
        picture(4000, 1000).save(&src).unwrap();
        let (light, kept) = prepare_file(&src, &dir).expect("a readable picture");
        // Its long edge is brought to 2560, and its shape kept.
        assert_eq!((kept.width(), kept.height()), (2560, 640));
        assert!(light.luminance > 0.0 && light.luminance < 1.0);
        // What is stored reads back at that size.
        let stored = wallpaper::decode(&std::fs::read(dir.join(CUSTOM_FILE)).unwrap()).unwrap();
        assert_eq!((stored.width(), stored.height()), (2560, 640));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_small_picture_is_not_enlarged() {
        let dir = scratch();
        let src = dir.join("small.png");
        picture(800, 600).save(&src).unwrap();
        let (_, kept) = prepare_file(&src, &dir).unwrap();
        assert_eq!((kept.width(), kept.height()), (800, 600));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_is_not_a_picture_says_so() {
        let dir = scratch();
        let text = dir.join("notes.txt");
        std::fs::write(&text, "hello").unwrap();
        assert!(matches!(
            add_work(&text, &dir),
            Added::Refused(m) if m == "Chỉ dùng được ảnh JPG, PNG hoặc WebP."
        ));
        // A picture's name with something else inside it cannot be read.
        let fake = dir.join("fake.png");
        std::fs::write(&fake, "not a png").unwrap();
        assert!(
            matches!(add_work(&fake, &dir), Added::Refused(m) if m.starts_with("Không đọc được"))
        );
        assert!(matches!(
            add_work(&dir.join("gone.png"), &dir),
            Added::Refused(_)
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_shipped_picture_is_made_ready_for_a_window() {
        let key = Key {
            id: "cat-stargazing".into(),
            blur: 0,
            window: (1280, 820),
            scale: 100,
        };
        let done = work(key, None, None);
        let p = done.picture.expect("the picture decodes");
        assert_eq!((p.width, p.height), (1280, 820));
        // The second time starts from what was decoded.
        let again = work(
            Key {
                blur: 8,
                ..done.key.clone()
            },
            done.source,
            None,
        );
        assert!(
            again.picture.unwrap().width < 1280,
            "blurred pictures are drawn smaller"
        );
    }

    #[test]
    fn a_missing_picture_of_the_listeners_is_unreadable_not_a_crash() {
        let key = Key {
            id: CUSTOM.into(),
            blur: 0,
            window: (800, 600),
            scale: 100,
        };
        let done = work(key, None, Some(PathBuf::from("Z:/nowhere/wallpaper.jpg")));
        assert!(done.source.is_none() && done.picture.is_none());
    }

    #[test]
    fn previews_are_made_once_for_each_picture() {
        let dir = scratch();
        let src = dir.join("mine.png");
        picture(1920, 1080).save(&src).unwrap();
        let (_, _) = prepare_file(&src, &dir).unwrap();
        let made = previews(Some(&dir.join(CUSTOM_FILE)), &[]);
        let ids: Vec<&str> = made.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids.len(), 5);
        assert!(ids.contains(&"capybara-onsen") && ids.contains(&CUSTOM));
        let mine = made.iter().find(|t| t.id == CUSTOM).unwrap();
        assert!((mine.width as f32 / mine.height as f32 - 1.6).abs() < 0.02);
        // Nothing is made twice.
        let have: Vec<String> = made.iter().map(|t| t.id.clone()).collect();
        assert!(previews(Some(&dir.join(CUSTOM_FILE)), &have).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
