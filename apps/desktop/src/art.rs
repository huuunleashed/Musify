//! Artwork: fetched and decoded by a few workers, kept as the centred square every cover draws
//! (`SurfaceFit::Fill`), at the size it is drawn and the window's own scale, and shared by every
//! element that shows it. A list thumbnail never holds a 544 px picture, a 16:9 video still
//! never holds the 44 % a square cover cuts away, and a 100 % display never holds the four
//! times as many pixels a 200 % one needs.
//!
//! A page asks for every picture it might show (`want`), which for the home page is hundreds;
//! fetching and decoding all of them at once took a thread each and held ~200 MB. So a list
//! picture is only noted when wanted and fetched once its cover comes on screen (`see`, from
//! `ui::cover`), large covers (the player, the aurora, a page's hero) are fetched at once, at
//! most `FETCHERS` downloads run together, newest first, and decoded pictures are dropped
//! oldest first past `BUDGET` bytes. One dropped while on screen comes back when it next
//! scrolls into view.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use rune::{Image, ImageCache, Pixels, Waker};

use crate::api::Api;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Size {
    /// Rows and the dock.
    Thumb,
    /// A quarter of a mosaic (a mix or a playlist of four covers).
    Quarter,
    /// Cards and grid tiles.
    Tile,
    /// The large cover and the aurora.
    Cover,
}

impl Size {
    /// The largest it is drawn at, in points: a row's 48 pt thumbnail with room, half the mix
    /// page's 304 pt mosaic, the widest shelf card (`ui::card_width`), the Now Playing cover
    /// (`views::now_playing`). Wider grid cells and the library's 384 pt playlist mosaic draw a
    /// little larger than these, and Rune's sampling scales them up.
    pub(crate) fn points(self) -> f32 {
        match self {
            Size::Thumb => 72.0,
            Size::Quarter => 152.0,
            Size::Tile => 240.0,
            Size::Cover => 576.0,
        }
    }

    /// Device pixels to decode at for a window drawing `scale` pixels per point.
    fn pixels(self, scale: f32) -> u32 {
        (self.points() * scale).ceil().max(1.0) as u32
    }

    /// Whether a want starts the download at once, rather than when the picture shows.
    fn eager(self) -> bool {
        self == Size::Cover
    }
}

/// What a picture decoded `px` square holds: RGBA, and a third more for its mipmaps.
fn held_bytes(px: u32) -> usize {
    let px = px as usize;
    px * px * 4 * 4 / 3
}

/// The scale assumed until the first frame reports the window's: what most Windows laptops run
/// at. A lower real scale keeps what was decoded; a higher one fetches it again.
const FIRST_SCALE: f32 = 2.0;
/// Downloads at once.
const FETCHERS: usize = 6;
/// Decoded pictures kept: about 330 tiles on a 100 % display, 80 on a 200 % one, a few screens
/// of anything.
const BUDGET: usize = 96 * 1024 * 1024;
/// Entries of any kind (most just noted), so a long session's wants do not grow without end.
const ENTRIES: usize = 4000;

enum Slot {
    /// Asked for by a page, not fetched until it shows.
    Noted,
    Loading,
    Ready(Shown),
    Failed,
}

struct Shown {
    pixels: Pixels,
    /// The side it was fetched for; a smaller source stays smaller.
    asked: u32,
    /// What its pixels hold.
    bytes: usize,
    /// Keeps a picture Rune decoded itself (a format the workers do not read) alive.
    _image: Option<Image>,
}

/// What a worker hands back.
enum Picture {
    /// The centred square, `side` pixels, straight-alpha RGBA.
    Square { side: u32, rgba: Vec<u8> },
    /// A format only Rune reads: the file, for it to decode.
    Encoded(Vec<u8>),
}

type Key = (String, Size);
/// The address, its size, the side it was fetched for, and the picture.
type Delivery = (String, Size, u32, Option<Picture>);

struct Job {
    original: String,
    size: Size,
    px: u32,
}

/// Downloads waiting, and how many workers are taking them.
#[derive(Default)]
struct Queue {
    jobs: VecDeque<Job>,
    running: usize,
}

#[derive(Default)]
pub struct Art {
    cache: Option<ImageCache>,
    api: Option<Api>,
    slots: HashMap<Key, Slot>,
    /// Keys oldest first, for dropping.
    order: VecDeque<Key>,
    /// Bytes held by `Ready` slots.
    held: usize,
    /// The window's device pixels per point; 0 until the first frame.
    scale: f32,
    queue: Arc<Mutex<Queue>>,
    inbox: Arc<Mutex<Vec<Delivery>>>,
    waker: Option<Waker>,
}

impl Art {
    pub fn setup(&mut self, waker: Waker, api: Api) {
        self.cache = Some(ImageCache::new(waker.clone()));
        self.waker = Some(waker);
        self.api = Some(api);
    }

    /// The window's scale, each frame. Pictures decoded for less than it (the window moved to
    /// a sharper display) are fetched again; ones decoded larger are kept.
    pub fn set_scale(&mut self, scale: f32) {
        if !(scale.is_finite() && scale > 0.0) || scale == self.scale {
            return;
        }
        self.scale = scale;
        let short: Vec<Key> = self
            .slots
            .iter()
            .filter_map(|(key, slot)| match slot {
                Slot::Ready(shown) if shown.asked < key.1.pixels(scale) => Some(key.clone()),
                _ => None,
            })
            .collect();
        for key in short {
            if let Some(Slot::Ready(shown)) = self.slots.remove(&key) {
                self.held = self.held.saturating_sub(shown.bytes);
            }
            self.fetch(key);
        }
    }

    fn scale(&self) -> f32 {
        if self.scale > 0.0 {
            self.scale
        } else {
            FIRST_SCALE
        }
    }

    /// A page may show this picture: large covers start downloading, list pictures wait until
    /// their cover comes on screen (`see`).
    pub fn want(&mut self, _api: &Api, url: Option<&str>, size: Size) {
        let Some(url) = usable(url) else { return };
        let key = (url.to_owned(), size);
        if self.slots.contains_key(&key) {
            return;
        }
        if size.eager() {
            self.fetch(key);
        } else {
            self.slots.insert(key.clone(), Slot::Noted);
            self.order.push_back(key);
            self.trim();
        }
    }

    /// A cover came on screen: fetch its picture unless it is here or on its way.
    pub fn see(&mut self, url: &str, size: Size) {
        let key = (url.to_owned(), size);
        match self.slots.get(&key) {
            Some(Slot::Loading | Slot::Ready(..) | Slot::Failed) => {}
            Some(Slot::Noted) | None => self.fetch(key),
        }
    }

    pub fn get(&self, url: Option<&str>, size: Size) -> Option<&Pixels> {
        match self.slots.get(&(url?.to_owned(), size)) {
            Some(Slot::Ready(shown)) => Some(&shown.pixels),
            _ => None,
        }
    }

    fn fetch(&mut self, key: Key) {
        let Some(api) = self.api.clone() else { return };
        self.order.retain(|k| k != &key);
        self.slots.insert(key.clone(), Slot::Loading);
        self.order.push_back(key.clone());
        self.trim();
        let (original, size) = key;
        let px = size.pixels(self.scale());
        let Ok(mut q) = self.queue.lock() else { return };
        q.jobs.push_back(Job { original, size, px });
        if q.running < FETCHERS {
            q.running += 1;
            let (queue, inbox, waker) =
                (self.queue.clone(), self.inbox.clone(), self.waker.clone());
            drop(q);
            if rune::task::spawn("musify-art", move || work(api, queue, inbox, waker)).is_err()
                && let Ok(mut q) = self.queue.lock()
            {
                q.running -= 1;
            }
        }
    }

    /// Hands decoded pictures to Rune, which builds their mipmaps off the main thread. True
    /// when something changed.
    pub fn poll(&mut self) -> bool {
        let arrived: Vec<Delivery> = self
            .inbox
            .lock()
            .map(|mut l| std::mem::take(&mut *l))
            .unwrap_or_default();
        if arrived.is_empty() {
            return false;
        }
        for (url, size, asked, picture) in arrived {
            let key = (url, size);
            if !matches!(self.slots.get(&key), Some(Slot::Loading)) {
                continue;
            }
            if picture.is_some() && asked < size.pixels(self.scale()) {
                // Asked for before the window's scale went up.
                self.fetch(key);
                continue;
            }
            let slot = match (picture, &self.cache) {
                (Some(Picture::Square { side, rgba }), Some(cache)) => {
                    let pixels = Pixels::new();
                    cache.rgba_into(&pixels, side, side, rgba);
                    Slot::Ready(Shown {
                        pixels,
                        asked,
                        bytes: held_bytes(side),
                        _image: None,
                    })
                }
                (Some(Picture::Encoded(bytes)), Some(cache)) => {
                    let image = cache.load_scaled(bytes, asked as f32, 1.0);
                    Slot::Ready(Shown {
                        pixels: image.pixels().clone(),
                        asked,
                        bytes: held_bytes(asked),
                        _image: Some(image),
                    })
                }
                _ => Slot::Failed,
            };
            if let Slot::Ready(shown) = &slot {
                self.held += shown.bytes;
            }
            self.slots.insert(key, slot);
        }
        self.trim();
        true
    }

    /// Drops the oldest pictures past the byte budget, and the oldest entries past the count.
    fn trim(&mut self) {
        while self.held > BUDGET || self.order.len() > ENTRIES {
            let Some(old) = self.order.pop_front() else {
                break;
            };
            if let Some(Slot::Ready(shown)) = self.slots.remove(&old) {
                self.held = self.held.saturating_sub(shown.bytes);
            }
        }
    }
}

fn usable(url: Option<&str>) -> Option<&str> {
    url.filter(|u| u.starts_with("https://") || u.starts_with("http://"))
}

/// One download worker: takes the newest job until none is left. Newest first, because the
/// pictures that came on screen last are the ones the listener is looking at.
fn work(
    api: Api,
    queue: Arc<Mutex<Queue>>,
    inbox: Arc<Mutex<Vec<Delivery>>>,
    waker: Option<Waker>,
) {
    loop {
        let job = {
            let Ok(mut q) = queue.lock() else { return };
            match q.jobs.pop_back() {
                Some(job) => job,
                None => {
                    q.running -= 1;
                    return;
                }
            }
        };
        let fetch = sized_url(&job.original, job.px);
        // Not every video has every still size: fall back to the address the server gave.
        let bytes = match api.image_bytes(&fetch) {
            Ok(b) => Some(b),
            Err(e) if fetch != job.original => {
                eprintln!("musify: art {} at {fetch}; trying the original", e.status);
                api.image_bytes(&job.original).ok()
            }
            Err(e) => {
                eprintln!("musify: art {} at {fetch}", e.status);
                None
            }
        };
        let picture = bytes.map(|b| match square(&b, job.px) {
            Some((side, rgba)) => Picture::Square { side, rgba },
            None => Picture::Encoded(b),
        });
        if let Ok(mut list) = inbox.lock() {
            list.push((job.original, job.size, job.px, picture));
        }
        if let Some(w) = &waker {
            w();
        }
    }
}

/// The centred square of a picture, at most `px` on a side (a smaller one is not scaled up):
/// what a cover shows of it. `None` for a format only Rune reads, or a picture past the limits
/// below, which Rune then decodes under its own.
fn square(bytes: &[u8], px: u32) -> Option<(u32, Vec<u8>)> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let picture = reader.decode().ok()?.into_rgba8();
    let (w, h) = picture.dimensions();
    let side = w.min(h);
    if side == 0 {
        return None;
    }
    let centre = image::imageops::crop_imm(&picture, (w - side) / 2, (h - side) / 2, side, side);
    let out = if side > px {
        image::imageops::thumbnail(&*centre, px, px)
    } else {
        centre.to_image()
    };
    Some((out.width(), out.into_raw()))
}

/// YouTube Music artwork names its size in the address (`=w544-h544-…`); ask for the size we
/// draw. Video stills (`i.ytimg.com/vi/…`) come in fixed sizes: the 16:9 ones without bars,
/// the smaller while its height (what a square cover keeps) is enough.
pub fn sized_url(url: &str, px: u32) -> String {
    if let Some(at) = url.rfind("=w") {
        let tail = &url[at + 2..];
        let digits = tail.chars().take_while(char::is_ascii_digit).count();
        if digits > 0 && tail[digits..].starts_with("-h") {
            let rest = &tail[digits + 2..];
            let hd = rest.chars().take_while(char::is_ascii_digit).count();
            return format!("{}=w{px}-h{px}{}", &url[..at], &rest[hd..]);
        }
    }
    if url.contains("i.ytimg.com/vi/") {
        let still = if px <= 180 {
            "mqdefault.jpg"
        } else {
            "hq720.jpg"
        };
        if let Some(slash) = url.rfind('/') {
            return format!("{}/{still}", &url[..slash]);
        }
    }
    url.to_owned()
}

#[cfg(test)]
mod tests {
    use super::{Size, held_bytes, sized_url, square};

    /// A `w`×`h` PNG whose left half is red and right half blue.
    fn png(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbaImage::from_fn(w, h, |x, _| {
            if x < w / 2 {
                image::Rgba([255, 0, 0, 255])
            } else {
                image::Rgba([0, 0, 255, 255])
            }
        });
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn a_still_keeps_its_centred_square_at_the_drawn_size() {
        let (side, rgba) = square(&png(320, 180), 120).unwrap();
        assert_eq!(side, 120);
        assert_eq!(rgba.len(), 120 * 120 * 4);
        // The square straddles the middle: red on the left edge, blue on the right.
        assert_eq!(&rgba[..4], &[255, 0, 0, 255]);
        assert_eq!(&rgba[(119 * 4)..(120 * 4)], &[0, 0, 255, 255]);
    }

    #[test]
    fn a_small_picture_is_not_scaled_up_and_an_unknown_or_huge_one_goes_to_rune() {
        let (side, _) = square(&png(64, 100), 240).unwrap();
        assert_eq!(side, 64);
        assert!(square(b"not a picture", 240).is_none());
        assert!(square(&png(5000, 8), 240).is_none());
    }

    #[test]
    fn pictures_decode_at_the_window_scale() {
        assert_eq!(Size::Tile.pixels(1.0), 240);
        assert_eq!(Size::Tile.pixels(1.25), 300);
        assert_eq!(Size::Tile.pixels(2.0), 480);
        assert_eq!(Size::Quarter.pixels(1.5), 228);
        assert_eq!(held_bytes(240), 240 * 240 * 4 * 4 / 3);
    }

    #[test]
    fn each_size_covers_what_it_is_drawn_at() {
        let widest_card = crate::ui::card_width(f32::MAX);
        assert!(Size::Tile.points() >= widest_card);
        assert!(Size::Quarter.points() >= widest_card / 2.0);
    }

    #[test]
    fn music_artwork_is_asked_for_at_the_drawn_size() {
        assert_eq!(
            sized_url(
                "https://lh3.googleusercontent.com/abc=w544-h544-l90-rj",
                144
            ),
            "https://lh3.googleusercontent.com/abc=w144-h144-l90-rj"
        );
        assert_eq!(
            sized_url("https://lh3.googleusercontent.com/abc=w60-h60", 840),
            "https://lh3.googleusercontent.com/abc=w840-h840"
        );
    }

    #[test]
    fn video_stills_use_the_barless_sizes() {
        assert_eq!(
            sized_url("https://i.ytimg.com/vi/hGu7BVQy5G0/sddefault.jpg", 144),
            "https://i.ytimg.com/vi/hGu7BVQy5G0/mqdefault.jpg"
        );
        assert_eq!(
            sized_url("https://i.ytimg.com/vi/hGu7BVQy5G0/sddefault.jpg", 240),
            "https://i.ytimg.com/vi/hGu7BVQy5G0/hq720.jpg"
        );
        assert_eq!(
            sized_url("https://i.ytimg.com/vi/hGu7BVQy5G0/sddefault.jpg", 840),
            "https://i.ytimg.com/vi/hGu7BVQy5G0/hq720.jpg"
        );
    }

    #[test]
    fn other_addresses_are_left_alone() {
        assert_eq!(
            sized_url("https://example.com/a.png", 100),
            "https://example.com/a.png"
        );
    }
}
