//! Artwork: fetched by a few workers, decoded by Rune's image cache at the size it is drawn (a
//! list thumbnail never holds a 544 px picture), shared by every element that shows it.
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

use rune::{Image, ImageCache, Waker};

use crate::api::Api;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Size {
    /// Rows and the dock.
    Thumb,
    /// Grid tiles.
    Tile,
    /// The large cover and the aurora.
    Cover,
}

impl Size {
    fn points(self) -> f32 {
        match self {
            Size::Thumb => 72.0,
            Size::Tile => 200.0,
            Size::Cover => 420.0,
        }
    }

    fn pixels(self) -> u32 {
        (self.points() * DECODE_SCALE) as u32
    }

    /// What one decoded picture holds, at most (square, RGBA).
    fn bytes(self) -> usize {
        let px = self.pixels() as usize;
        px * px * 4
    }

    /// Whether a want starts the download at once, rather than when the picture shows.
    fn eager(self) -> bool {
        self == Size::Cover
    }
}

/// Decoded at twice the drawn size: sharp on 150–200 % displays, which most Windows laptops are.
const DECODE_SCALE: f32 = 2.0;
/// Downloads at once.
const FETCHERS: usize = 6;
/// Decoded pictures kept: about 150 tiles, or a few screens of anything.
const BUDGET: usize = 96 * 1024 * 1024;
/// Entries of any kind (most just noted), so a long session's wants do not grow without end.
const ENTRIES: usize = 4000;

enum Slot {
    /// Asked for by a page, not fetched until it shows.
    Noted,
    Loading,
    Ready(Image),
    Failed,
}

type Key = (String, Size);
type Delivery = (String, Size, Option<Vec<u8>>);

struct Job {
    original: String,
    size: Size,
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
            Some(Slot::Loading | Slot::Ready(_) | Slot::Failed) => {}
            Some(Slot::Noted) | None => self.fetch(key),
        }
    }

    pub fn get(&self, url: Option<&str>, size: Size) -> Option<&Image> {
        match self.slots.get(&(url?.to_owned(), size)) {
            Some(Slot::Ready(img)) => Some(img),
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
        let Ok(mut q) = self.queue.lock() else { return };
        q.jobs.push_back(Job { original, size });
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

    /// Hands fetched bytes to the decoder. True when something changed.
    pub fn poll(&mut self) -> bool {
        let arrived: Vec<Delivery> = self
            .inbox
            .lock()
            .map(|mut l| std::mem::take(&mut *l))
            .unwrap_or_default();
        if arrived.is_empty() {
            return false;
        }
        for (url, size, bytes) in arrived {
            let key = (url, size);
            if !matches!(self.slots.get(&key), Some(Slot::Loading)) {
                continue;
            }
            let slot = match (bytes, &self.cache) {
                (Some(b), Some(cache)) => {
                    self.held += size.bytes();
                    Slot::Ready(cache.load_scaled(b, size.points(), DECODE_SCALE))
                }
                _ => Slot::Failed,
            };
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
            if let Some(Slot::Ready(_)) = self.slots.remove(&old) {
                self.held = self.held.saturating_sub(old.1.bytes());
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
        let fetch = sized_url(&job.original, job.size.pixels());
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
        if let Ok(mut list) = inbox.lock() {
            list.push((job.original, job.size, bytes));
        }
        if let Some(w) = &waker {
            w();
        }
    }
}

/// YouTube Music artwork names its size in the address (`=w544-h544-…`); ask for the size we
/// draw. Video stills (`i.ytimg.com/vi/…`) come in fixed sizes: the 16:9 ones without bars.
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
        let still = if px <= 320 {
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
    use super::sized_url;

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
