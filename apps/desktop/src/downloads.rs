//! Tracks kept on this computer for listening without a connection (`apps/web/src/downloads/
//! store.ts`). A download is the whole audio file fetched from the stream endpoint
//! (`fetch.rs`), written under `%LOCALAPPDATA%\Musify\downloads` with the lyrics beside it in an
//! index (`disk.rs`). The player and the lyrics panel are told about local copies through
//! `Local`, so they play and read them instead of asking the server.
//!
//! Two downloads run at once and the rest wait their turn. Work goes to workers and comes back
//! through one inbox, taken in `poll`. The page that lists them is `views::downloads`.

pub mod disk;
pub mod fetch;
pub mod local;
pub mod model;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rune::{Tx, Waker};

use crate::api::Track;
use crate::app::{Route, State};
use crate::library::disk::Disk;
use crate::library::model::Saved;
use crate::library::now_ms;
pub use fetch::Progress;
use fetch::{Failure, Fetched};
pub use local::Local;
use model::{Kept, SavedTrack, Transfer, next_to_start, slim_track, to_queue};

/// How often progress reaches the screen while bytes arrive (`PROGRESS_INTERVAL_MS`).
const PROGRESS_EVERY: Duration = Duration::from_millis(200);

/// A track's mark in a list: on this computer, or on its way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Saved,
    Loading,
}

/// A download in flight: its track, and what its worker shares with the window.
struct Running {
    track: Track,
    attempt: u64,
    progress: Arc<Progress>,
}

/// A download that may start now.
struct Start {
    track: Track,
    attempt: u64,
    progress: Arc<Progress>,
}

/// What a worker hands back.
enum Outcome {
    Done {
        attempt: u64,
        track: Track,
        size: u64,
        mime: String,
        lyrics: Kept,
    },
    Failed {
        attempt: u64,
        track: Track,
        why: Failure,
    },
    /// Cancelled, and wound down.
    Stopped { attempt: u64 },
    /// How much room the disk has.
    Free(Option<u64>),
}

#[derive(Default)]
pub struct Downloads {
    local: Local,
    /// The folder the downloads live in; none when this computer has no place for them.
    dir: Option<PathBuf>,
    index: Disk,
    /// False until the index has been read.
    pub ready: bool,
    running: Vec<Running>,
    /// Asked for, waiting for a free slot.
    waiting: Vec<Track>,
    /// Tracks finished since the queue last ran dry, for one toast instead of one each.
    batch: usize,
    attempts: u64,
    /// Bytes the disk has free for the downloads.
    pub free: Option<u64>,
    inbox: Arc<Mutex<Vec<Outcome>>>,
    waker: Option<Waker>,
}

impl Downloads {
    /// The handle the player, the lyrics panel and the library read from.
    pub fn local(&self) -> &Local {
        &self.local
    }

    /// Whether this computer has a place to keep downloads.
    pub fn supported(&self) -> bool {
        self.dir.is_some()
    }

    pub fn count(&self) -> usize {
        self.local.count()
    }

    /// What a list marks a track with, if anything.
    pub fn mark(&self, id: &str) -> Option<Mark> {
        if self.local.has(id) {
            Some(Mark::Saved)
        } else if self.is_queued(id) {
            Some(Mark::Loading)
        } else {
            None
        }
    }

    fn is_queued(&self, id: &str) -> bool {
        self.running.iter().any(|r| r.track.id == id) || self.waiting.iter().any(|t| t.id == id)
    }

    /// Saved, in flight, or waiting.
    fn taken(&self, id: &str) -> bool {
        self.local.has(id) || self.is_queued(id)
    }

    /// The downloads in flight, as far as they have got.
    pub fn transfers(&self) -> Vec<Transfer> {
        self.running
            .iter()
            .map(|r| {
                let (received, total) = r.progress.counts();
                Transfer {
                    track: r.track.clone(),
                    received,
                    total,
                }
            })
            .collect()
    }

    /// One track's download, if it is in flight.
    pub fn transfer(&self, id: &str) -> Option<Transfer> {
        self.transfers().into_iter().find(|t| t.track.id == id)
    }

    pub fn waiting(&self) -> usize {
        self.waiting.len()
    }

    /// Downloads in flight and waiting.
    pub fn busy(&self) -> bool {
        !self.running.is_empty() || !self.waiting.is_empty()
    }

    /// How many of `tracks` are neither saved nor on their way (`DownloadAll`).
    pub fn missing(&self, tracks: &[Saved]) -> usize {
        tracks.iter().filter(|t| !self.taken(&t.id)).count()
    }

    // ------------------------------------------------------------ the queue

    /// Puts what is not taken yet at the back of the line; returns what was added.
    fn queue(&mut self, tracks: &[Track]) -> Vec<Track> {
        let fresh = to_queue(tracks, |id| self.taken(id));
        self.waiting.extend(fresh.iter().cloned());
        fresh
    }

    /// Moves as many waiting tracks into the free slots as there are.
    fn take_starts(&mut self) -> Vec<Start> {
        let starting = next_to_start(&self.waiting, self.running.len());
        self.waiting.drain(..starting.len());
        starting
            .into_iter()
            .map(|track| {
                self.attempts += 1;
                let start = Start {
                    track: track.clone(),
                    attempt: self.attempts,
                    progress: Arc::new(Progress::default()),
                };
                self.running.push(Running {
                    track,
                    attempt: start.attempt,
                    progress: start.progress.clone(),
                });
                start
            })
            .collect()
    }

    /// Takes a finished attempt out of the line. `None` when it was cancelled before.
    fn finish(&mut self, attempt: u64) -> Option<Running> {
        let at = self.running.iter().position(|r| r.attempt == attempt)?;
        Some(self.running.remove(at))
    }

    /// Stops asking for a track, whether it waits or runs. Whether anything was stopped.
    fn drop_queued(&mut self, id: &str) -> bool {
        let waiting = self.waiting.len();
        self.waiting.retain(|t| t.id != id);
        let mut stopped = self.waiting.len() != waiting;
        if let Some(at) = self.running.iter().position(|r| r.track.id == id) {
            self.running.remove(at).progress.cancel();
            stopped = true;
        }
        stopped
    }

    /// The list with a finished download at the front, in place of its older copy.
    fn with(&self, saved: SavedTrack) -> Vec<SavedTrack> {
        let id = saved.id.clone();
        std::iter::once(saved)
            .chain(self.local.rows().into_iter().filter(|r| r.id != id))
            .collect()
    }

    fn commit(&mut self, rows: Vec<SavedTrack>) {
        self.local.set(self.dir.clone(), rows.clone());
        if self.dir.is_some() {
            self.index.write("index.json", disk::index_text(&rows));
        }
    }
}

pub fn setup(s: &mut State, waker: Waker) {
    s.downloads.waker = Some(waker);
    let local = s.downloads.local.clone();
    s.playback.set_local(local.clone());
    s.now_playing.lyrics.set_local(local.clone());
    s.library.local = local;
}

/// After the first frame: what the folder holds.
pub fn start(s: &mut State) {
    let d = &mut s.downloads;
    d.dir = disk::folder();
    if let Some(dir) = d.dir.clone() {
        d.index = Disk::at(dir.clone());
        let rows = disk::load(&dir);
        d.local.set(Some(dir), rows);
    }
    d.ready = true;
    measure_free(s);
}

// ---------------------------------------------------------------- what the listener asks for

/// "Tải về để nghe offline".
pub fn download(s: &mut State, track: &Track) {
    download_all(s, std::slice::from_ref(track));
}

/// Queues every track of a list that is not on the computer yet. Returns how many.
pub fn download_all(s: &mut State, tracks: &[Track]) -> usize {
    if !s.downloads.supported() {
        s.toast
            .show("Máy này không cho Musify lưu nhạc để nghe offline.");
        return 0;
    }
    let tracks: Vec<Track> = tracks
        .iter()
        .filter(|t| model::is_file_safe(&t.id))
        .cloned()
        .collect();
    let fresh = s.downloads.queue(&tracks);
    let api = s.api.clone();
    for t in &fresh {
        s.art
            .want(&api, t.thumbnail.as_deref(), crate::art::Size::Thumb);
    }
    pump(s);
    fresh.len()
}

/// "Hủy tải".
pub fn cancel(s: &mut State, id: &str) {
    if s.downloads.drop_queued(id) {
        pump(s);
    }
}

/// "Xóa bản đã tải": the copy goes from the disk.
pub fn remove(s: &mut State, id: &str) {
    let rows: Vec<SavedTrack> = s
        .downloads
        .local
        .rows()
        .into_iter()
        .filter(|r| r.id != id)
        .collect();
    s.downloads.commit(rows);
    delete_audio(&s.downloads, vec![id.to_owned()]);
    measure_free(s);
}

/// "Xóa hết": every download stops and every copy goes.
pub fn clear(s: &mut State) {
    let d = &mut s.downloads;
    for r in d.running.drain(..) {
        r.progress.cancel();
    }
    d.waiting.clear();
    d.batch = 0;
    let ids: Vec<String> = d.local.rows().into_iter().map(|r| r.id).collect();
    d.commit(Vec::new());
    delete_audio(&s.downloads, ids);
    measure_free(s);
}

fn delete_audio(d: &Downloads, ids: Vec<String>) {
    let Some(dir) = d.dir.clone() else { return };
    let _ = rune::task::spawn("musify-downloads-remove", move || {
        disk::remove_audio(&dir, &ids)
    });
}

// ---------------------------------------------------------------- running them

/// Starts as many waiting downloads as there are free slots; when the line has run dry, says
/// how many finished.
fn pump(s: &mut State) {
    let starts = s.downloads.take_starts();
    if !starts.is_empty() {
        for start in starts {
            spawn(s, start);
        }
        return;
    }
    let d = &mut s.downloads;
    if d.waiting.is_empty() && d.running.is_empty() && d.batch > 0 {
        let n = std::mem::take(&mut d.batch);
        s.toast.show(if n == 1 {
            "Đã tải xong 1 bài".to_owned()
        } else {
            format!("Đã tải xong {n} bài")
        });
        measure_free(s);
    }
}

fn spawn(s: &mut State, start: Start) {
    let Some(dir) = s.downloads.dir.clone() else {
        return;
    };
    let (api, inbox, waker) = (
        s.api.clone(),
        s.downloads.inbox.clone(),
        s.downloads.waker.clone(),
    );
    let Start {
        track,
        attempt,
        progress,
    } = start;
    let work = {
        let (inbox, waker, track) = (inbox.clone(), waker.clone(), track.clone());
        move || {
            let outcome = match fetch::run(&api, &dir, &track, attempt, &progress) {
                Ok(Fetched::Done { size, mime, lyrics }) => Outcome::Done {
                    attempt,
                    track,
                    size,
                    mime,
                    lyrics,
                },
                Ok(Fetched::Cancelled) => Outcome::Stopped { attempt },
                Err(why) => Outcome::Failed {
                    attempt,
                    track,
                    why,
                },
            };
            post(&inbox, waker.as_ref(), outcome);
        }
    };
    if rune::task::spawn("musify-download", work).is_err() {
        post(
            &inbox,
            waker.as_ref(),
            Outcome::Failed {
                attempt,
                track,
                why: Failure::Other("no thread to download on".into()),
            },
        );
    }
}

fn post(inbox: &Mutex<Vec<Outcome>>, waker: Option<&Waker>, outcome: Outcome) {
    if let Ok(mut list) = inbox.lock() {
        list.push(outcome);
    }
    if let Some(w) = waker {
        w();
    }
}

fn measure_free(s: &State) {
    let Some(dir) = s.downloads.dir.clone() else {
        return;
    };
    let (inbox, waker) = (s.downloads.inbox.clone(), s.downloads.waker.clone());
    let _ = rune::task::spawn("musify-downloads-free", move || {
        post(
            &inbox,
            waker.as_ref(),
            Outcome::Free(crate::os::disk::free_bytes(&dir)),
        );
    });
}

/// Takes what workers finished, and keeps progress moving while the library page shows it.
/// Returns whether anything shown changed.
pub fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let outcomes: Vec<Outcome> = match s.downloads.inbox.lock() {
        Ok(mut list) => std::mem::take(&mut *list),
        Err(_) => Vec::new(),
    };
    let mut changed = !outcomes.is_empty();
    for outcome in outcomes {
        apply(s, outcome);
    }
    if !s.downloads.running.is_empty() && (s.route == Route::Library || s.library.menu.is_some()) {
        tx.wake_after(PROGRESS_EVERY);
        changed = true;
    }
    changed
}

fn apply(s: &mut State, outcome: Outcome) {
    match outcome {
        Outcome::Free(free) => s.downloads.free = free,
        Outcome::Stopped { attempt } => {
            s.downloads.finish(attempt);
            pump(s);
        }
        Outcome::Failed {
            attempt,
            track,
            why,
        } => {
            // Cancelled and then failed on the way out: nothing to say.
            if s.downloads.finish(attempt).is_some() {
                if let Failure::Other(detail) = &why {
                    eprintln!("musify: download of {} failed: {detail}", track.id);
                }
                s.toast.show(match why {
                    Failure::Space => {
                        "Máy hết chỗ lưu. Xóa bớt nhạc đã tải rồi thử lại.".to_owned()
                    }
                    Failure::Other(_) => format!("Không tải được “{}”", track.title),
                });
            }
            pump(s);
        }
        Outcome::Done {
            attempt,
            track,
            size,
            mime,
            lyrics,
        } => {
            if s.downloads.finish(attempt).is_none() {
                // Cancelled just as it finished: the copy is not wanted, unless the track
                // has been asked for again or is already kept.
                if !s.downloads.taken(&track.id)
                    && let Some(dir) = &s.downloads.dir
                {
                    disk::remove_audio(dir, std::slice::from_ref(&track.id));
                }
                pump(s);
                return;
            }
            s.playback.downloaded(&track.id);
            let saved = SavedTrack {
                id: track.id.clone(),
                track: slim_track(&track),
                size,
                mime,
                saved_at: now_ms(),
                lyrics,
            };
            let rows = s.downloads.with(saved);
            s.downloads.commit(rows);
            s.downloads.batch += 1;
            pump(s);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::downloads::model::CONCURRENT_DOWNLOADS;

    fn track(id: &str) -> Track {
        Track {
            id: id.into(),
            title: format!("T {id}"),
            ..Track::default()
        }
    }

    fn saved(id: &str) -> SavedTrack {
        SavedTrack {
            id: id.into(),
            track: slim_track(&track(id)),
            size: 1,
            mime: "audio/mp4".into(),
            saved_at: 0.0,
            lyrics: Kept::Unknown,
        }
    }

    fn ids(tracks: &[Track]) -> Vec<&str> {
        tracks.iter().map(|t| t.id.as_str()).collect()
    }

    #[test]
    fn a_list_is_queued_once_whatever_it_repeats_and_whatever_is_taken() {
        let mut d = Downloads::default();
        d.local.set(None, vec![saved("kept")]);
        let fresh = d.queue(&[track("a"), track("kept"), track("a"), track("b")]);
        assert_eq!(ids(&fresh), ["a", "b"]);
        // Asking again adds nothing: they are waiting.
        assert!(d.queue(&[track("a"), track("b")]).is_empty());
        assert_eq!(d.waiting(), 2);
    }

    #[test]
    fn only_as_many_run_as_there_are_slots_and_a_finished_one_makes_room() {
        let mut d = Downloads::default();
        d.queue(&[track("a"), track("b"), track("c"), track("d")]);
        let first = d.take_starts();
        assert_eq!(first.len(), CONCURRENT_DOWNLOADS);
        assert_eq!(d.waiting(), 2);
        assert!(d.take_starts().is_empty(), "no free slot");
        d.finish(first[0].attempt).expect("it was running");
        let next = d.take_starts();
        assert_eq!(ids(&[next[0].track.clone()]), ["c"]);
        assert_eq!(d.waiting(), 1);
        // Each start is a new attempt.
        assert_ne!(first[0].attempt, next[0].attempt);
    }

    #[test]
    fn a_track_shows_as_loading_from_the_time_it_is_asked_for_until_it_is_kept() {
        let mut d = Downloads::default();
        assert_eq!(d.mark("a"), None);
        d.queue(&[track("a")]);
        assert_eq!(d.mark("a"), Some(Mark::Loading));
        assert!(d.transfer("a").is_none(), "waiting, not running");
        let started = d.take_starts();
        assert_eq!(d.mark("a"), Some(Mark::Loading));
        assert!(d.transfer("a").is_some());
        d.finish(started[0].attempt);
        d.local.set(None, vec![saved("a")]);
        assert_eq!(d.mark("a"), Some(Mark::Saved));
        assert!(d.transfer("a").is_none());
    }

    #[test]
    fn cancelling_stops_a_waiting_track_and_a_running_one_and_tells_the_worker() {
        let mut d = Downloads::default();
        d.queue(&[track("a"), track("b"), track("c")]);
        let started = d.take_starts();
        assert!(d.drop_queued("c"), "waiting");
        assert!(d.drop_queued("a"), "running");
        assert!(
            started[0]
                .progress
                .cancelled
                .load(std::sync::atomic::Ordering::Acquire)
        );
        assert!(
            !started[1]
                .progress
                .cancelled
                .load(std::sync::atomic::Ordering::Acquire)
        );
        assert!(!d.drop_queued("a"), "nothing left to stop");
        assert_eq!(d.mark("a"), None);
        assert_eq!(d.mark("b"), Some(Mark::Loading));
        // The cancelled worker's own report finds nothing to take out.
        assert!(d.finish(started[0].attempt).is_none());
    }

    #[test]
    fn a_kept_track_goes_to_the_front_and_replaces_its_older_copy() {
        let d = Downloads::default();
        d.local.set(None, vec![saved("old"), saved("same")]);
        let rows = d.with(saved("same"));
        let order: Vec<_> = rows.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(order, ["same", "old"]);
    }

    #[test]
    fn download_all_counts_what_is_missing_as_the_button_does() {
        let mut d = Downloads::default();
        d.local.set(None, vec![saved("kept")]);
        d.queue(&[track("waits")]);
        let list =
            |ids: &[&str]| -> Vec<Saved> { ids.iter().map(|id| slim_track(&track(id))).collect() };
        assert_eq!(d.missing(&list(&["kept", "waits", "new", "newer"])), 2);
        assert_eq!(d.missing(&list(&["kept", "waits"])), 0);
        assert_eq!(d.missing(&[]), 0);
    }
}
