//! Artwork: fetched on Rune's worker pool, decoded by its image cache at the size it is drawn
//! (a list thumbnail never holds a 544 px picture), shared by every element that shows it, and
//! dropped oldest first past a bound.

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
}

/// Decoded at twice the drawn size: sharp on 150–200 % displays, which most Windows laptops are.
const DECODE_SCALE: f32 = 2.0;
const KEEP: usize = 500;

enum Slot {
    Loading,
    Ready(Image),
    Failed,
}

type Delivery = (String, Size, Option<Vec<u8>>);

#[derive(Default)]
pub struct Art {
    cache: Option<ImageCache>,
    slots: HashMap<(String, Size), Slot>,
    order: VecDeque<(String, Size)>,
    inbox: Arc<Mutex<Vec<Delivery>>>,
    waker: Option<Waker>,
}

impl Art {
    pub fn setup(&mut self, waker: Waker) {
        self.cache = Some(ImageCache::new(waker.clone()));
        self.waker = Some(waker);
    }

    /// Starts fetching a picture unless it is already here or on its way.
    pub fn want(&mut self, api: &Api, url: Option<&str>, size: Size) {
        let Some(url) = url.filter(|u| u.starts_with("https://") || u.starts_with("http://"))
        else {
            return;
        };
        let key = (url.to_owned(), size);
        if self.slots.contains_key(&key) {
            return;
        }
        self.slots.insert(key.clone(), Slot::Loading);
        self.order.push_back(key);
        self.trim();
        let (api, inbox, waker) = (api.clone(), self.inbox.clone(), self.waker.clone());
        let (original, fetch) = (url.to_owned(), sized_url(url, size.pixels()));
        let spawned = rune::task::spawn("musify-art", move || {
            // Not every video has every still size: fall back to the address the server gave.
            let bytes = match api.image_bytes(&fetch) {
                Ok(b) => Some(b),
                Err(e) if fetch != original => {
                    eprintln!("musify: art {} at {fetch}; trying the original", e.status);
                    api.image_bytes(&original).ok()
                }
                Err(e) => {
                    eprintln!("musify: art {} at {fetch}", e.status);
                    None
                }
            };
            if let Ok(mut list) = inbox.lock() {
                list.push((original, size, bytes));
            }
            if let Some(w) = waker {
                w();
            }
        });
        if spawned.is_err() {
            self.slots.insert((url.to_owned(), size), Slot::Failed);
        }
    }

    pub fn get(&self, url: Option<&str>, size: Size) -> Option<&Image> {
        match self.slots.get(&(url?.to_owned(), size)) {
            Some(Slot::Ready(img)) => Some(img),
            _ => None,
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
            if !self.slots.contains_key(&key) {
                continue;
            }
            let slot = match (bytes, &self.cache) {
                (Some(b), Some(cache)) => {
                    Slot::Ready(cache.load_scaled(b, size.points(), DECODE_SCALE))
                }
                _ => Slot::Failed,
            };
            self.slots.insert(key, slot);
        }
        true
    }

    fn trim(&mut self) {
        while self.order.len() > KEEP {
            if let Some(old) = self.order.pop_front() {
                self.slots.remove(&old);
            }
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
