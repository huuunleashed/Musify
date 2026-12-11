//! Every counted play on this device, with its time (`apps/web/src/library/playLog.ts`).
//!
//! The statistics in `stats.rs` keep one row per track: enough for "most played", not for
//! "when". The home page's week strip and its Conclude shelf need the when, so each play is
//! also written here. The web keeps two IndexedDB stores, `plays` (`{ id, at }` rows) and
//! `tracks` (the latest name and picture of each track, so the log does not repeat them
//! thousands of times). Here both live in one file of JSON lines, appended to as plays come:
//! each line is a `{ id, at }` row, and a line also carries `track` when that track is new to
//! the log or its name or picture changed. Reading the lines in order gives back both stores.

use std::collections::{HashMap, VecDeque};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use rune::{Latest, Waker};
use serde::Serialize;
use serde_json::Value;

use super::model::{Saved, saved_from};
use crate::api::Track;

/// About thirty plays a day for nine years; beyond it the oldest go.
pub const PLAY_LOG_LIMIT: usize = 100_000;
/// The web prunes on its first write and every 500th after it: counting on every write would
/// cost more than the check is worth.
const PRUNE_EVERY: u64 = 500;
/// `musify-plays` on the web.
const FILE: &str = "play-log.jsonl";

#[derive(Clone, Debug, PartialEq)]
pub struct PlayRow {
    pub id: String,
    /// Milliseconds since the epoch.
    pub at: i64,
}

/// A play with its track, as `readPlays` gives it.
#[derive(Clone, Debug, PartialEq)]
pub struct LoggedPlay {
    pub track: Track,
    pub at: i64,
}

/// The log as held in memory: rows oldest first (the web's `at` index), and each track once.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Log {
    rows: Vec<PlayRow>,
    tracks: HashMap<String, Saved>,
}

impl Log {
    /// Adds a play, after any of the same moment. True when the track is new to the log, or
    /// its name or picture changed, so its line should carry it.
    pub fn add(&mut self, track: &Saved, at: i64) -> bool {
        let place = self.rows.partition_point(|r| r.at <= at);
        self.rows.insert(
            place,
            PlayRow {
                id: track.id.clone(),
                at,
            },
        );
        let changed = self.tracks.get(&track.id) != Some(track);
        if changed {
            self.tracks.insert(track.id.clone(), track.clone());
        }
        changed
    }

    /// Drops the oldest plays beyond the limit, and the tracks no play is left for. True when
    /// anything went.
    pub fn prune(&mut self, limit: usize) -> bool {
        let excess = self.rows.len().saturating_sub(limit);
        if excess == 0 {
            return false;
        }
        self.rows.drain(..excess);
        let kept: std::collections::HashSet<&str> =
            self.rows.iter().map(|r| r.id.as_str()).collect();
        self.tracks.retain(|id, _| kept.contains(id.as_str()));
        true
    }

    /// Plays between `from` and `to` (inclusive, ms), oldest first; all of them without bounds.
    pub fn between(&self, from: Option<i64>, to: Option<i64>) -> Vec<LoggedPlay> {
        let start = from.map_or(0, |f| self.rows.partition_point(|r| r.at < f));
        let end = to.map_or(self.rows.len(), |t| {
            self.rows.partition_point(|r| r.at <= t)
        });
        self.rows[start..end.max(start)]
            .iter()
            .filter_map(|row| {
                Some(LoggedPlay {
                    track: self.tracks.get(&row.id)?.to_track(),
                    at: row.at,
                })
            })
            .collect()
    }

    /// When the first play still in the log was heard (`firstLoggedAt`).
    pub fn first_at(&self) -> Option<i64> {
        self.rows.first().map(|r| r.at)
    }

    /// Whether this exact play is in the log already.
    fn has(&self, id: &str, at: i64) -> bool {
        let from = self.rows.partition_point(|r| r.at < at);
        self.rows[from..]
            .iter()
            .take_while(|r| r.at == at)
            .any(|r| r.id == id)
    }

    /// The whole file again: each track rides on its first line.
    fn render(&self) -> String {
        let mut seen = std::collections::HashSet::new();
        let mut out = String::new();
        for row in &self.rows {
            let track = seen
                .insert(row.id.as_str())
                .then(|| self.tracks.get(&row.id))
                .flatten();
            out.push_str(&line(row, track));
        }
        out
    }
}

#[derive(Serialize)]
struct Line<'a> {
    id: &'a str,
    at: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    track: Option<&'a Saved>,
}

/// One play as a line of the file.
pub fn line(row: &PlayRow, track: Option<&Saved>) -> String {
    let mut text = serde_json::to_string(&Line {
        id: &row.id,
        at: row.at,
        track,
    })
    .unwrap_or_default();
    text.push('\n');
    text
}

/// The log as read, with the plays logged before the read finished that it did not see.
fn merge(mut read: Log, early: Vec<(Saved, i64)>) -> Log {
    for (track, at) in early {
        if !read.has(&track.id, at) {
            read.add(&track, at);
        }
    }
    read
}

/// Reads the file back. A line that does not hold up (a crash mid-write, an edit) is skipped,
/// as the web skips rows that are not `{ id, at }` and tracks without an id and a title.
pub fn parse(text: &str) -> Log {
    let mut log = Log::default();
    for raw in text.lines() {
        let Ok(value) = serde_json::from_str::<Value>(raw) else {
            continue;
        };
        if let Some(track) = value.get("track").and_then(saved_from) {
            log.tracks.insert(track.id.clone(), track);
        }
        let id = value.get("id").and_then(Value::as_str);
        let at = value
            .get("at")
            .and_then(Value::as_f64)
            .filter(|at| at.is_finite());
        if let (Some(id), Some(at)) = (id, at) {
            log.rows.push(PlayRow {
                id: id.to_owned(),
                at: at as i64,
            });
        }
    }
    // Appends are in time order, but a clock set back is not.
    log.rows.sort_by_key(|r| r.at);
    log
}

enum Op {
    Append(String),
    Replace(String),
}

/// Writes the file on workers, in the order the changes were made: each task takes every
/// change waiting, oldest first, while it holds the lock.
#[derive(Clone, Default)]
struct File {
    path: Option<PathBuf>,
    waiting: Arc<Mutex<VecDeque<Op>>>,
    lock: Arc<Mutex<()>>,
}

impl File {
    fn push(&self, op: Op) {
        let Some(path) = self.path.clone() else {
            return;
        };
        if let Ok(mut w) = self.waiting.lock() {
            w.push_back(op);
        }
        let (waiting, lock) = (self.waiting.clone(), self.lock.clone());
        let _ = rune::task::spawn("musify-play-log", move || {
            let Ok(_held) = lock.lock() else { return };
            while let Some(op) = waiting.lock().ok().and_then(|mut w| w.pop_front()) {
                if let Err(e) = apply(&path, op) {
                    // Failing to is not worth bothering the listener about: the play is still
                    // counted, it is only missing from the week and Conclude.
                    eprintln!("musify: could not write the play log: {e}");
                }
            }
        });
    }
}

fn apply(path: &Path, op: Op) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    match op {
        Op::Append(text) => std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?
            .write_all(text.as_bytes()),
        Op::Replace(text) => {
            // Beside the file, then over it, so a crash mid-write leaves the old log whole.
            let part = path.with_extension("jsonl.part");
            std::fs::write(&part, text)?;
            std::fs::rename(&part, path)
        }
    }
}

/// The log of this device: read once at launch on a worker, then kept in memory and appended to.
#[derive(Default)]
pub struct PlayLog {
    log: Log,
    loaded: bool,
    /// Plays logged before the file was read, to put back if the read missed them.
    early: Vec<(Saved, i64)>,
    writes: u64,
    /// Counts changes, for views that are made from the log.
    revision: u64,
    file: File,
    loader: Latest<Log>,
}

impl PlayLog {
    pub fn setup(&mut self, waker: Waker) {
        self.loader.set_waker(waker);
    }

    /// Starts reading the file in `dir` (the library's folder).
    pub fn load(&mut self, dir: Option<&Path>) {
        let Some(path) = dir.map(|d| d.join(FILE)) else {
            self.loaded = true;
            return;
        };
        self.file.path = Some(path.clone());
        let lock = self.file.lock.clone();
        self.loader.request((), move |()| {
            // Under the writers' lock, so no line is read half written.
            let _held = lock.lock();
            std::fs::read_to_string(&path)
                .map(|text| parse(&text))
                .unwrap_or_default()
        });
    }

    /// Takes the file once it has been read. True when the log changed.
    pub fn poll(&mut self) -> bool {
        let Some(read) = self.loader.take() else {
            return false;
        };
        self.log = merge(read, std::mem::take(&mut self.early));
        self.loaded = true;
        self.revision += 1;
        if self.writes > 0 {
            self.prune();
        }
        true
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Writes one play (`logPlay`).
    pub fn log(&mut self, track: &Saved, at: i64) {
        let carries = self.log.add(track, at);
        if !self.loaded {
            self.early.push((track.clone(), at));
        }
        let row = PlayRow {
            id: track.id.clone(),
            at,
        };
        // Before the file is read, the memory cannot say whether the track is new to it.
        let track_line = (carries || !self.loaded).then_some(track);
        self.file.push(Op::Append(line(&row, track_line)));
        self.writes += 1;
        self.revision += 1;
        if self.writes % PRUNE_EVERY == 1 && self.loaded {
            self.prune();
        }
    }

    /// Forgets every play (`clearPlayLog`), in memory and on disk.
    pub fn clear(&mut self) {
        // A read still on its way would bring the plays back.
        self.loader.cancel();
        self.loaded = true;
        self.log = Log::default();
        self.early.clear();
        self.revision += 1;
        self.file.push(Op::Replace(String::new()));
    }

    fn prune(&mut self) {
        if self.log.prune(PLAY_LOG_LIMIT) {
            self.file.push(Op::Replace(self.log.render()));
        }
    }

    /// Plays between `from` and `to` (inclusive, ms), oldest first (`readPlays`).
    pub fn between(&self, from: i64, to: i64) -> Vec<LoggedPlay> {
        self.log.between(Some(from), Some(to))
    }

    /// The log as it is now, to read on a worker (Musify Conclude's).
    pub fn snapshot(&self) -> Log {
        self.log.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::model::track;

    fn ids(plays: &[LoggedPlay]) -> Vec<(&str, i64)> {
        plays.iter().map(|p| (p.track.id.as_str(), p.at)).collect()
    }

    #[test]
    fn plays_are_read_back_in_time_order_with_their_tracks() {
        let mut log = Log::default();
        assert!(log.add(&track("a"), 30));
        assert!(log.add(&track("b"), 10));
        assert!(!log.add(&track("a"), 20));
        assert_eq!(
            ids(&log.between(None, None)),
            [("b", 10), ("a", 20), ("a", 30)]
        );
        assert_eq!(
            ids(&log.between(Some(20), Some(30))),
            [("a", 20), ("a", 30)]
        );
        assert_eq!(ids(&log.between(Some(11), Some(19))), []);
        assert_eq!(log.first_at(), Some(10));
    }

    #[test]
    fn a_track_rides_only_on_lines_where_it_changed() {
        let mut log = Log::default();
        let mut renamed = track("a");
        assert!(log.add(&renamed, 1));
        assert!(!log.add(&renamed, 2));
        renamed.title = "Tên mới".into();
        assert!(log.add(&renamed, 3));
        assert_eq!(log.between(None, None)[0].track.title, "Tên mới");
    }

    #[test]
    fn the_file_reads_back_as_it_was_written() {
        let mut log = Log::default();
        let mut text = String::new();
        for (id, at) in [("a", 5), ("b", 7), ("a", 9)] {
            let carries = log.add(&track(id), at);
            text.push_str(&line(
                &PlayRow { id: id.into(), at },
                carries.then(|| track(id)).as_ref(),
            ));
        }
        assert_eq!(
            text.lines().next(),
            Some(
                r#"{"id":"a","at":5,"track":{"id":"a","title":"Title a","artist":"Artist","thumbnail":null,"duration":200}}"#
            )
        );
        assert_eq!(parse(&text), log);
        assert_eq!(parse(&log.render()), log);
    }

    #[test]
    fn damaged_lines_are_skipped() {
        let text = concat!(
            "{\"id\":\"a\",\"at\":3,\"track\":{\"id\":\"a\",\"title\":\"A\"}}\n",
            "{\"id\":\"a\",\"at\":\"later\"}\n",
            "not json\n",
            "{\"id\":\"b\",\"at\":4}\n",
            "{\"id\":\"a\",\"at\":1",
        );
        let log = parse(text);
        assert_eq!(log.rows.len(), 2);
        // A play whose track was never written is not shown, as `readPlays` drops it.
        assert_eq!(ids(&log.between(None, None)), [("a", 3)]);
    }

    #[test]
    fn the_oldest_go_beyond_the_limit_with_tracks_no_play_is_left_for() {
        let mut log = Log::default();
        for (i, id) in ["old", "a", "b", "a"].iter().enumerate() {
            log.add(&track(id), i as i64);
        }
        assert!(!log.prune(4));
        assert!(log.prune(3));
        assert_eq!(
            ids(&log.between(None, None)),
            [("a", 1), ("b", 2), ("a", 3)]
        );
        assert!(!log.tracks.contains_key("old"));
        assert_eq!(parse(&log.render()), log);
    }

    /// Polls until `done` or two seconds pass, as the window's frames would.
    fn soon(mut done: impl FnMut() -> bool) -> bool {
        for _ in 0..200 {
            if done() {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        false
    }

    #[test]
    fn plays_reach_the_file_and_are_read_back_at_the_next_launch() {
        let dir = std::env::temp_dir().join(format!("musify-play-log-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut first = PlayLog::default();
        first.load(Some(&dir));
        assert!(soon(|| first.poll()), "the empty log was never read");
        first.log(&track("a"), 10);
        first.log(&track("b"), 20);
        first.log(&track("a"), 30);
        let path = dir.join(FILE);
        assert!(soon(
            || std::fs::read_to_string(&path).is_ok_and(|t| t.lines().count() == 3)
        ));

        let mut next = PlayLog::default();
        next.load(Some(&dir));
        assert!(soon(|| next.poll()), "the log was never read back");
        assert_eq!(
            ids(&next.between(0, 100)),
            [("a", 10), ("b", 20), ("a", 30)]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn plays_logged_before_the_file_is_read_are_kept_once() {
        let mut play_log = PlayLog::default();
        play_log.log(&track("early"), 50);
        assert_eq!((play_log.early.len(), play_log.revision()), (1, 1));
        // The read saw the early play (it was appended first); the late one it missed.
        let mut read = Log::default();
        read.add(&track("kept"), 10);
        read.add(&track("early"), 50);
        let merged = merge(read, vec![(track("early"), 50), (track("late"), 60)]);
        assert_eq!(
            ids(&merged.between(None, None)),
            [("kept", 10), ("early", 50), ("late", 60)]
        );
    }
}
