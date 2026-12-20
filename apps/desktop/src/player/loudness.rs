//! Per-song volume corrections. The first stream can start before its measurement
//! exists. Retry in the background and keep the result for later, including offline.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use rune::{Latest, Tx, Waker};

use crate::api::{Api, ApiError};
use crate::library::disk::Disk;

const FILE: &str = "loudness.json";
const LIMIT: usize = 2048;
const DELAYS: [u64; 3] = [6, 10, 19];

struct Request {
    id: String,
    download: bool,
    due: Instant,
    retries: usize,
}

impl Request {
    fn retry(&mut self, now: Instant) -> bool {
        let Some(&seconds) = DELAYS.get(self.retries) else {
            return false;
        };
        self.due = now + Duration::from_secs(seconds);
        self.retries += 1;
        true
    }
}

fn valid(db: f64) -> bool {
    (-24.0..=0.0).contains(&db)
}

#[derive(Default)]
pub(super) struct Levels {
    disk: Disk,
    saved: VecDeque<(String, f64)>,
    waiting: VecDeque<Request>,
    pending: Option<Request>,
    loader: Latest<Result<Option<f64>, ApiError>>,
}

impl Levels {
    pub fn setup(&mut self, waker: Waker) {
        self.loader.set_waker(waker);
        self.disk = Disk::open();
        if let Some(raw) = self.disk.read(FILE)
            && let Ok(saved) = serde_json::from_value::<VecDeque<(String, f64)>>(raw)
        {
            self.saved = saved;
            self.saved.retain(|(_, db)| valid(*db));
            self.saved.truncate(LIMIT);
        }
    }

    pub fn get(&self, id: &str) -> Option<f64> {
        self.saved
            .iter()
            .find(|(key, _)| key == id)
            .map(|(_, db)| *db)
    }

    fn remember(&mut self, id: String, db: f64) {
        if !valid(db) {
            return;
        }
        self.saved.retain(|(key, _)| *key != id);
        self.saved.push_front((id, db));
        self.saved.truncate(LIMIT);
        if let Ok(text) = serde_json::to_string(&self.saved) {
            self.disk.write(FILE, text);
        }
    }

    /// A new song supersedes earlier playback requests, but completed
    /// downloads should still get a measurement for offline listening.
    pub fn playing(&mut self, id: Option<&str>) {
        self.waiting.retain(|r| r.download);
        if self.pending.as_ref().is_some_and(|r| !r.download) {
            self.loader.cancel();
            self.pending = None;
        }
        if let Some(id) = id {
            self.enqueue(id, false);
        }
    }

    pub fn downloaded(&mut self, id: &str) {
        self.enqueue(id, true);
    }

    fn enqueue(&mut self, id: &str, download: bool) {
        if self.get(id).is_some() {
            return;
        }
        if let Some(request) = self
            .pending
            .iter_mut()
            .chain(&mut self.waiting)
            .find(|r| r.id == id)
        {
            request.download |= download;
            return;
        }
        let request = Request {
            id: id.into(),
            download,
            due: Instant::now(),
            retries: 0,
        };
        if download {
            self.waiting.push_back(request);
        } else {
            self.waiting.push_front(request);
        }
    }

    /// One worker at a time even when a whole playlist finishes downloading.
    pub fn poll(&mut self, api: &Api, tx: &mut Tx) -> Option<String> {
        let now = Instant::now();
        let mut measured = None;
        if let Some(answer) = self.loader.take()
            && let Some(mut request) = self.pending.take()
        {
            match answer {
                Ok(Some(db)) if valid(db) => {
                    measured = Some(request.id.clone());
                    self.remember(request.id, db);
                }
                Ok(None) if request.retry(now) => self.waiting.push_back(request),
                _ => {}
            }
        }
        if self.pending.is_none() {
            if let Some(i) = self.waiting.iter().position(|r| r.due <= now) {
                if let Some(request) = self.waiting.remove(i) {
                    self.loader
                        .request((api.clone(), request.id.clone()), |(api, id)| {
                            api.loudness(&id)
                        });
                    self.pending = Some(request);
                }
            } else if let Some(due) = self.waiting.iter().map(|r| r.due).min() {
                tx.wake_after(due.saturating_duration_since(now));
            }
        }
        measured
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_results_are_keyed_by_song_and_invalid_gains_are_ignored() {
        let mut levels = Levels::default();
        levels.remember("a".into(), -4.0);
        levels.remember("a".into(), 2.0);
        levels.remember("b".into(), f64::NAN);
        levels.remember("c".into(), -100.0);
        assert_eq!(levels.get("a"), Some(-4.0));
        assert_eq!(levels.saved.len(), 1);
        levels.playing(Some("a"));
        assert!(levels.waiting.is_empty());
    }

    #[test]
    fn only_downloads_survive_a_track_change_and_a_cached_zero_is_a_hit() {
        let mut levels = Levels::default();
        levels.playing(Some("a"));
        levels.downloaded("a");
        levels.playing(Some("b"));
        levels.playing(Some("c"));
        assert_eq!(levels.waiting.len(), 2);
        assert_eq!(levels.waiting[0].id, "c");
        levels.remember("d".into(), 0.0);
        levels.playing(Some("d"));
        assert_eq!(levels.waiting.len(), 1);
        assert_eq!(levels.waiting[0].id, "a");
    }

    #[test]
    fn a_pending_measurement_has_a_finite_retry_schedule() {
        let now = Instant::now();
        let mut request = Request {
            id: "a".into(),
            download: false,
            due: now,
            retries: 0,
        };
        for seconds in [6, 16, 35] {
            assert!(request.retry(request.due));
            assert_eq!(request.due - now, Duration::from_secs(seconds));
        }
        assert!(!request.retry(request.due));
    }
}
