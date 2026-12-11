//! What plays: the queue, the current clip (Rune's `Player`: Media Foundation decodes, WASAPI
//! plays), moving through the queue, and asking the server for the next track ahead of time.
//! Volume, shuffle, repeat and the queue's edits follow the web player (`apps/web/src/player/
//! store.ts`, `queue.ts`, `volume.ts`).

use std::sync::{Arc, Mutex};
use std::time::Instant;

use rune::{Player, PlayerState, Waker};
use rune_media::HttpRangeStream;

use crate::api::{Api, Track};
use crate::stream;

/// The server is asked to fetch the next track once this much of the current one has played,
/// as the web player does, so yt-dlp has minutes to get it ready.
const AHEAD_AFTER: f64 = 10.0;
/// "Previous" restarts the track past this point, as every player does.
const RESTART_AFTER: f64 = 3.0;

/// What happens at the end of a track (`RepeatMode`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

impl Repeat {
    /// The order the repeat button cycles through.
    pub fn cycled(self) -> Self {
        match self {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Repeat::Off => "Lặp lại: tắt",
            Repeat::All => "Lặp lại: cả hàng chờ",
            Repeat::One => "Lặp lại: một bài",
        }
    }
}

pub struct Playback {
    pub queue: Vec<Track>,
    pub index: Option<usize>,
    clip: Option<Player>,
    /// Slider position, 0..1. What is heard is `volume::amplitude_for` of it.
    volume: f32,
    muted: bool,
    pub shuffle: bool,
    pub repeat: Repeat,
    /// The order the queue had before shuffle was switched on.
    unshuffled: Option<Vec<Track>>,
    /// Pause when the current track ends instead of moving on (the sleep timer's "Hết bài
    /// này"). Cleared when it fires; `take_slept` tells the timer.
    pub stop_at_end: bool,
    slept: bool,
    /// The clip's end has been acted on, so a clip that stays `Ended` is not acted on again.
    ended: bool,

    pub error: Option<String>,
    waker: Option<Waker>,
    ahead_for: Option<String>,
    /// While the listener drags the position, what the bar shows.
    pub scrub: Option<f64>,
    last_seen: (f64, bool, u8),
    /// A worker opening the current track: its number, so an answer for a track the listener
    /// has already moved past is dropped.
    opening: Option<u64>,
    opened: Arc<Mutex<Option<Opened>>>,
    generation: u64,
    clock: Clock,
    rng: u64,
}

/// Where the track is, kept here as well: Rune reports a Windows audio clip's position only
/// when the file states its length, and the server zeroes the length in YouTube's fragmented
/// MP4 headers (they are wrong on Apple devices). So the bar follows this clock, which runs
/// while the clip plays and stops while it pauses, loads or seeks.
#[derive(Clone, Copy, Debug, Default)]
struct Clock {
    base: f64,
    since: Option<Instant>,
}

impl Clock {
    fn now(&self) -> f64 {
        self.base + self.since.map_or(0.0, |s| s.elapsed().as_secs_f64())
    }
    fn set(&mut self, at: f64, running: bool) {
        self.base = at;
        self.since = running.then(Instant::now);
    }
    fn run(&mut self, running: bool) {
        if running != self.since.is_some() {
            self.set(self.now(), running);
        }
    }
}

type Opened = (u64, Result<HttpRangeStream, String>);

impl Default for Playback {
    fn default() -> Self {
        Self {
            queue: Vec::new(),
            index: None,
            clip: None,
            volume: volume::DEFAULT_VOLUME,
            muted: false,
            shuffle: false,
            repeat: Repeat::Off,
            unshuffled: None,
            stop_at_end: false,
            slept: false,
            ended: false,
            error: None,
            waker: None,
            ahead_for: None,
            scrub: None,
            last_seen: (0.0, false, 0),
            opening: None,
            opened: Arc::new(Mutex::new(None)),
            generation: 0,
            clock: Clock::default(),
            rng: seed(),
        }
    }
}

fn state_tag(s: &PlayerState) -> u8 {
    match s {
        PlayerState::Loading => 1,
        PlayerState::Ready => 2,
        PlayerState::Playing => 3,
        PlayerState::Ended => 4,
        PlayerState::Failed(_) => 5,
        _ => 0,
    }
}

impl Playback {
    pub fn setup(&mut self, waker: Waker) {
        self.waker = Some(waker);
    }

    pub fn current(&self) -> Option<&Track> {
        self.index.and_then(|i| self.queue.get(i))
    }

    fn current_id(&self) -> Option<String> {
        self.current().map(|t| t.id.clone())
    }

    /// Replaces the queue and plays `index` of it. With shuffle on, what follows it is shuffled
    /// and the given order kept for switching shuffle off.
    pub fn start(&mut self, api: &Api, tracks: Vec<Track>, index: usize) {
        if tracks.is_empty() {
            return;
        }
        let index = index.min(tracks.len() - 1);
        if self.shuffle {
            let mut rng = self.rng;
            self.queue = queue::shuffle_upcoming(&tracks, index, &mut || next_random(&mut rng));
            self.rng = rng;
            self.unshuffled = Some(tracks);
        } else {
            self.queue = tracks;
            self.unshuffled = None;
        }
        self.index = Some(index);
        self.open(api);
    }

    /// Counts the tracks opened, so a track started again is a new play (the library records
    /// each play once, as the web player's `recorded` and `counted` do).
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Plays the queue's `index`, leaving the queue as it is (a row in "Hàng chờ").
    pub fn play_at(&mut self, api: &Api, index: usize) {
        if index < self.queue.len() {
            self.index = Some(index);
            self.open(api);
        }
    }

    /// Opens the current track on a worker (the stream asks the server for the file first);
    /// `poll` makes the clip when it is ready.
    fn open(&mut self, api: &Api) {
        self.error = None;
        self.scrub = None;
        self.ahead_for = None;
        self.ended = false;
        if let Some(old) = self.clip.take() {
            old.pause();
        }
        let Some(id) = self.current_id() else {
            return;
        };
        self.clock.set(0.0, false);
        self.generation += 1;
        let generation = self.generation;
        self.opening = Some(generation);
        let (url, token) = (api.stream_url(&id), api.token().map(str::to_owned));
        let (slot, waker) = (self.opened.clone(), self.waker.clone());
        let spawned = rune::task::spawn("musify-open", move || {
            let result = stream::open(&url, token.as_deref());
            if let Ok(mut s) = slot.lock() {
                *s = Some((generation, result));
            }
            if let Some(w) = waker {
                w();
            }
        });
        if spawned.is_err() {
            self.opening = None;
            self.error = Some("Không mở được bài này.".into());
        }
    }

    /// Makes the clip once its stream is open. True when something changed.
    fn take_opened(&mut self) -> bool {
        let Some((generation, result)) = self.opened.lock().ok().and_then(|mut s| s.take()) else {
            return false;
        };
        if self.opening != Some(generation) {
            return false;
        }
        self.opening = None;
        match result {
            Ok(stream) => {
                let clip = stream.audio_player();
                if let Some(w) = &self.waker {
                    clip.set_waker(w.clone());
                }
                clip.set_volume(volume::amplitude_for(self.volume));
                clip.set_muted(self.muted);
                clip.play();
                self.clip = Some(clip);
            }
            Err(why) => {
                eprintln!("musify: could not open the stream: {why}");
                self.error = Some("Không tải được bài này. Thử lại hoặc chọn bài khác.".into());
            }
        }
        true
    }

    pub fn is_playing(&self) -> bool {
        self.clip.as_ref().is_some_and(Player::is_playing)
    }

    pub fn is_loading(&self) -> bool {
        self.opening.is_some()
            || self
                .clip
                .as_ref()
                .is_some_and(|c| matches!(c.state(), PlayerState::Loading))
    }

    pub fn toggle(&mut self, api: &Api) {
        match &self.clip {
            Some(c) if c.is_playing() => c.pause(),
            // Pressing play on a finished track plays it again, as an audio element does.
            Some(c) if matches!(c.state(), PlayerState::Failed(_) | PlayerState::Ended) => {
                self.open(api)
            }
            Some(c) => c.play(),
            None if self.current().is_some() && self.opening.is_none() => self.open(api),
            None => {}
        }
    }

    pub fn pause(&mut self) {
        if let Some(c) = &self.clip {
            c.pause();
        }
    }

    /// The next track, wrapping to the first while the whole queue repeats.
    pub fn next(&mut self, api: &Api) {
        if let Some(i) = self
            .index
            .and_then(|i| queue::index_after(self.queue.len(), i, self.repeat))
        {
            self.index = Some(i);
            self.open(api);
        }
    }

    /// Whether `next` would move on (repeat counts): the media overlay's Next button.
    pub fn has_next(&self) -> bool {
        self.index
            .and_then(|i| queue::index_after(self.queue.len(), i, self.repeat))
            .is_some()
    }

    pub fn previous(&mut self, api: &Api) {
        if self.time() > RESTART_AFTER || self.index == Some(0) {
            self.seek(0.0);
        } else if let Some(i) = self.index.filter(|i| *i > 0) {
            self.index = Some(i - 1);
            self.open(api);
        }
    }

    pub fn seek(&mut self, seconds: f64) {
        let to = seconds.clamp(0.0, self.duration().max(0.0));
        if let Some(c) = &self.clip {
            c.seek(to);
            self.clock.set(to, false);
        }
    }

    pub fn time(&self) -> f64 {
        if let Some(t) = self.scrub {
            return t;
        }
        let Some(clip) = &self.clip else { return 0.0 };
        self.clip_time(clip).clamp(0.0, self.duration().max(0.0))
    }

    /// Where the clip is. Rune reads an audio clip's position off its own clock only when it
    /// knows the file's length; otherwise its `time` stays wherever the last seek put it, and a
    /// seek froze the bar there (2026-12-11). A length that is not the track's (see
    /// `rune_length`) would pin the bar too. Anything else follows `clock`.
    fn clip_time(&self, clip: &Player) -> f64 {
        if self.rune_length().is_some() {
            clip.time()
        } else {
            self.clock.now()
        }
    }

    /// The clip's length as Rune reads it from the file, when it is the track's. The server
    /// zeroes the lengths in YouTube's fragmented MP4 headers and leaves the fragment index, and
    /// a length read off part of a file would clamp the bar near its start while the music
    /// played on, so it has to agree with the catalogue's.
    fn rune_length(&self) -> Option<f64> {
        let read = self.clip.as_ref().and_then(Player::duration);
        trusted_length(read, self.current().map_or(0.0, |t| t.duration))
    }

    /// The track's length: the file's when it agrees with the catalogue, else the catalogue's.
    pub fn duration(&self) -> f64 {
        self.rune_length()
            .or_else(|| self.current().map(|t| t.duration).filter(|d| *d > 0.0))
            .unwrap_or(0.0)
    }

    // ------------------------------------------------------------ volume

    /// The slider's position, 0..1.
    pub fn volume(&self) -> f32 {
        self.volume
    }

    pub fn muted(&self) -> bool {
        self.muted
    }

    /// Moves the slider (which also unmutes, as on the web).
    pub fn set_volume(&mut self, level: f32) {
        self.volume = if level.is_finite() {
            level.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.muted = false;
        if let Some(c) = &self.clip {
            c.set_volume(volume::amplitude_for(self.volume));
            c.set_muted(false);
        }
    }

    pub fn toggle_muted(&mut self) {
        self.muted = !self.muted;
        if let Some(c) = &self.clip {
            c.set_muted(self.muted);
        }
    }

    // ------------------------------------------------------------ the queue

    /// Tracks that played before the current one, oldest first.
    pub fn played(&self) -> &[Track] {
        match self.index {
            Some(i) => &self.queue[..i.min(self.queue.len())],
            None => &[],
        }
    }

    /// Tracks after the current one, in play order.
    pub fn upcoming(&self) -> &[Track] {
        match self.index {
            Some(i) if i < self.queue.len() => &self.queue[i + 1..],
            _ => &[],
        }
    }

    /// The queue changed under the current track: find it again.
    fn replace_queue(&mut self, queue: Vec<Track>) {
        let id = self.current_id();
        self.queue = queue;
        self.index = id.and_then(|id| self.queue.iter().position(|t| t.id == id));
    }

    /// Removes a waiting track; the current one is never removed.
    pub fn remove(&mut self, id: &str) {
        let q = queue::remove(&self.queue, self.current_id().as_deref(), id);
        self.replace_queue(q);
    }

    /// Moves a waiting track one place earlier (-1) or later (+1).
    pub fn nudge(&mut self, id: &str, step: i32) {
        let q = queue::move_upcoming(&self.queue, self.current_id().as_deref(), id, step);
        self.replace_queue(q);
    }

    /// Puts the waiting tracks in the order of `ids` (a drag in the queue).
    pub fn reorder(&mut self, ids: &[String]) {
        let q = queue::reorder_upcoming(&self.queue, self.current_id().as_deref(), ids);
        self.replace_queue(q);
    }

    /// Drops everything after the current track.
    pub fn clear_upcoming(&mut self) {
        if let Some(i) = self.index {
            self.queue.truncate(i + 1);
        }
    }

    pub fn toggle_shuffle(&mut self) {
        let current = self.current_id();
        if self.shuffle {
            self.shuffle = false;
            if let Some(original) = self.unshuffled.take() {
                let q = queue::restore_order(&self.queue, current.as_deref(), &original);
                self.replace_queue(q);
            }
        } else {
            self.shuffle = true;
            self.unshuffled = Some(self.queue.clone());
            if let Some(i) = self.index {
                let mut rng = self.rng;
                let q = queue::shuffle_upcoming(&self.queue, i, &mut || next_random(&mut rng));
                self.rng = rng;
                self.replace_queue(q);
            }
        }
    }

    pub fn cycle_repeat(&mut self) {
        self.repeat = self.repeat.cycled();
    }

    /// Whether a track ended into the sleep timer's pause since the last call.
    pub fn take_slept(&mut self) -> bool {
        std::mem::take(&mut self.slept)
    }

    /// Moves on at the end of a track, reports a failure, fetches ahead. Returns whether the
    /// bar should redraw, and whether to keep ticking (something is playing or loading).
    pub fn poll(&mut self, api: &Api) -> (bool, bool) {
        let opened = self.take_opened();
        let Some(clip) = self.clip.clone() else {
            return (opened, self.opening.is_some());
        };
        let state = clip.state();
        match &state {
            PlayerState::Ended if !self.ended => {
                self.ended = true;
                let reached = self.clip_time(&clip);
                if reached < 1.0 {
                    // It never really played: moving on would run through the whole queue
                    // in a moment.
                    eprintln!("musify: the track ended without playing");
                    self.error =
                        Some("Không phát được bài này. Thử lại hoặc chọn bài khác.".into());
                } else if self.stop_at_end {
                    self.stop_at_end = false;
                    self.slept = true;
                } else if self.repeat == Repeat::One {
                    self.open(api);
                    return (true, true);
                } else if let Some(i) = self
                    .index
                    .and_then(|i| queue::index_after(self.queue.len(), i, self.repeat))
                {
                    self.index = Some(i);
                    self.open(api);
                    return (true, true);
                }
            }
            PlayerState::Failed(why) if self.error.is_none() => {
                eprintln!("musify: playback failed: {why}");
                self.error = Some("Không phát được bài này. Thử lại hoặc chọn bài khác.".into());
            }
            _ => {}
        }
        self.clock
            .run(matches!(state, PlayerState::Playing) && !clip.is_seeking());
        let time = self.time();
        if time >= AHEAD_AFTER
            && self.repeat != Repeat::One
            && let Some(next) = self
                .index
                .and_then(|i| queue::index_after(self.queue.len(), i, self.repeat))
                .and_then(|i| self.queue.get(i))
            && Some(next.id.as_str()) != self.current().map(|t| t.id.as_str())
            && self.ahead_for.as_deref() != Some(next.id.as_str())
        {
            self.ahead_for = Some(next.id.clone());
            let (api, id) = (api.clone(), next.id.clone());
            let _ = rune::task::spawn("musify-ahead", move || api.resolve_ahead(&id));
        }
        let seen = (
            (time * 4.0).floor() / 4.0,
            clip.is_playing(),
            state_tag(&state),
        );
        if cfg!(debug_assertions)
            && (seen.2 != self.last_seen.2 || (seen.0 as i64 / 3 != self.last_seen.0 as i64 / 3))
        {
            eprintln!("musify: player {state:?} at {time:.1} s");
        }
        let changed = opened || seen != self.last_seen;
        self.last_seen = seen;
        let busy =
            matches!(state, PlayerState::Playing | PlayerState::Loading) || clip.is_seeking();
        (changed, busy)
    }
}

/// How far a file's length may stray from the catalogue's and still be the same recording.
const LENGTH_SLACK: f64 = 5.0;

/// `read`, the length Rune found in the file, if it is one Rune follows (positive) and the
/// catalogue's `listed` length, when there is one, agrees with it.
fn trusted_length(read: Option<f64>, listed: f64) -> Option<f64> {
    let read = read.filter(|d| d.is_finite() && *d > 0.0)?;
    let agrees = !(listed.is_finite() && listed > 0.0)
        || (read - listed).abs() <= LENGTH_SLACK.max(listed * 0.05);
    agrees.then_some(read)
}

/// A seed for shuffling: the clock's nanoseconds, never zero (xorshift's one dead state).
fn seed() -> u64 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64);
    nanos | 1
}

/// xorshift64*: plenty for shuffling a queue, and no dependency.
fn next_random(state: &mut u64) -> f64 {
    let mut x = *state;
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    *state = x;
    (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
}

/// The volume slider and what the ear hears (`volume.ts`). Loudness follows roughly the
/// logarithm of amplitude, so a slider that sets amplitude directly spends most of its travel
/// near "loud". Squaring it gives an even feel: halfway is a quarter of the amplitude (about
/// −12 dB), which sounds like half as loud.
pub mod volume {
    /// Where the slider starts for someone who has never moved it.
    pub const DEFAULT_VOLUME: f32 = 0.6;

    fn clamp(v: f32) -> f32 {
        if v.is_finite() {
            v.clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// Clip volume (amplitude, 0–1) for a slider position (0–1).
    pub fn amplitude_for(level: f32) -> f32 {
        let p = clamp(level);
        p * p
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn is_quieter_in_the_middle_than_a_straight_line() {
            assert!((amplitude_for(0.5) - 0.25).abs() < 1e-6);
            assert_eq!(amplitude_for(1.0), 1.0);
            assert_eq!(amplitude_for(0.0), 0.0);
        }

        #[test]
        fn round_trips_and_clamps() {
            assert!((amplitude_for(0.37).sqrt() - 0.37).abs() < 1e-6);
            assert_eq!(amplitude_for(2.0), 1.0);
            assert_eq!(amplitude_for(f32::NAN), 0.0);
        }

        #[test]
        fn starts_well_below_full_volume() {
            assert!(amplitude_for(DEFAULT_VOLUME) < 0.4);
        }
    }
}

/// Pure queue operations (`queue.ts`). Playback applies them; nothing here touches audio.
/// Ids are unique in a queue, as on the web.
pub mod queue {
    use super::Repeat;
    use crate::api::Track;

    fn position(queue: &[Track], id: Option<&str>) -> Option<usize> {
        let id = id?;
        queue.iter().position(|t| t.id == id)
    }

    /// What plays after `index`: the next one, or the first again while the queue repeats.
    pub fn index_after(len: usize, index: usize, repeat: Repeat) -> Option<usize> {
        if index + 1 < len {
            Some(index + 1)
        } else if repeat == Repeat::All && len > 0 {
            Some(0)
        } else {
            None
        }
    }

    /// Removes a waiting track. The current track is never removed.
    pub fn remove(queue: &[Track], current: Option<&str>, id: &str) -> Vec<Track> {
        if current == Some(id) {
            return queue.to_vec();
        }
        queue.iter().filter(|t| t.id != id).cloned().collect()
    }

    /// Shuffles everything after `index` (Fisher–Yates), leaving what has played in place.
    /// `random` gives numbers in 0..1, injectable so tests are deterministic.
    pub fn shuffle_upcoming(
        queue: &[Track],
        index: usize,
        random: &mut dyn FnMut() -> f64,
    ) -> Vec<Track> {
        let split = (index + 1).min(queue.len());
        let mut out = queue.to_vec();
        let tail = &mut out[split..];
        for i in (1..tail.len()).rev() {
            let j = ((random() * (i + 1) as f64).floor() as usize).min(i);
            tail.swap(i, j);
        }
        out
    }

    /// Undoes a shuffle: tracks after the current one return to the order they had in
    /// `original`. Tracks added while shuffled keep their place at the end.
    pub fn restore_order(queue: &[Track], current: Option<&str>, original: &[Track]) -> Vec<Track> {
        let split = position(queue, current).map_or(0, |i| i + 1);
        let rank = |id: &str| original.iter().position(|t| t.id == id);
        let mut known: Vec<&Track> = queue[split..]
            .iter()
            .filter(|t| rank(&t.id).is_some())
            .collect();
        known.sort_by_key(|t| rank(&t.id));
        let added = queue[split..].iter().filter(|t| rank(&t.id).is_none());
        queue[..split]
            .iter()
            .chain(known)
            .chain(added)
            .cloned()
            .collect()
    }

    /// Puts the waiting tracks named in `order` into that order. Waiting tracks it does not
    /// name keep their own order, after the named ones. What has played, and the current
    /// track, stay where they are.
    pub fn reorder_upcoming(
        queue: &[Track],
        current: Option<&str>,
        order: &[String],
    ) -> Vec<Track> {
        let split = position(queue, current).map_or(0, |i| i + 1);
        let rank = |id: &str| order.iter().position(|o| o == id);
        let mut named: Vec<&Track> = queue[split..]
            .iter()
            .filter(|t| rank(&t.id).is_some())
            .collect();
        named.sort_by_key(|t| rank(&t.id));
        let unnamed = queue[split..].iter().filter(|t| rank(&t.id).is_none());
        queue[..split]
            .iter()
            .chain(named)
            .chain(unnamed)
            .cloned()
            .collect()
    }

    /// Moves a waiting track one place earlier (-1) or later (+1). At either end of the
    /// waiting tracks nothing changes: it never jumps ahead of the current track.
    pub fn move_upcoming(
        queue: &[Track],
        current: Option<&str>,
        id: &str,
        step: i32,
    ) -> Vec<Track> {
        let mut next = queue.to_vec();
        let now = position(queue, current).map_or(-1, |i| i as i64);
        let Some(from) = position(queue, Some(id)) else {
            return next;
        };
        let to = from as i64 + i64::from(step);
        if from as i64 <= now || to <= now || to >= queue.len() as i64 {
            return next;
        }
        let moved = next.remove(from);
        next.insert(to as usize, moved);
        next
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn track(id: &str) -> Track {
            Track {
                id: id.into(),
                title: id.into(),
                duration: 1.0,
                ..Track::default()
            }
        }
        fn q(ids: &str) -> Vec<Track> {
            ids.chars().map(|c| track(&c.to_string())).collect()
        }
        fn ids(tracks: &[Track]) -> String {
            tracks.iter().map(|t| t.id.as_str()).collect()
        }
        fn names(s: &[&str]) -> Vec<String> {
            s.iter().map(|x| (*x).to_owned()).collect()
        }

        #[test]
        fn moves_forward_and_wraps_only_when_repeating_all() {
            assert_eq!(index_after(4, 0, Repeat::Off), Some(1));
            assert_eq!(index_after(4, 3, Repeat::Off), None);
            assert_eq!(index_after(4, 3, Repeat::All), Some(0));
            assert_eq!(index_after(4, 3, Repeat::One), None);
            assert_eq!(index_after(0, 0, Repeat::All), None);
        }

        #[test]
        fn removes_waiting_tracks_but_never_the_current_one() {
            assert_eq!(ids(&remove(&q("abcd"), Some("b"), "d")), "abc");
            assert_eq!(ids(&remove(&q("abcd"), Some("b"), "b")), "abcd");
        }

        #[test]
        fn shuffle_reorders_only_what_is_still_to_come() {
            let shuffled = ids(&shuffle_upcoming(&q("abcde"), 1, &mut || 0.0));
            assert_eq!(&shuffled[..2], "ab");
            let mut rest: Vec<char> = shuffled[2..].chars().collect();
            rest.sort_unstable();
            assert_eq!(rest.into_iter().collect::<String>(), "cde");
            assert_ne!(shuffled, "abcde");
        }

        #[test]
        fn restores_the_original_order_and_keeps_later_additions_last() {
            let shuffled = q("abdec");
            assert_eq!(
                ids(&restore_order(&shuffled, Some("b"), &q("abcd"))),
                "abcde"
            );
        }

        #[test]
        fn puts_the_waiting_tracks_in_the_order_asked_for() {
            let long = q("abcde");
            assert_eq!(
                ids(&reorder_upcoming(
                    &long,
                    Some("b"),
                    &names(&["e", "c", "d"])
                )),
                "abecd"
            );
            assert_eq!(
                ids(&reorder_upcoming(
                    &long,
                    Some("c"),
                    &names(&["a", "e", "d", "b"])
                )),
                "abced"
            );
            assert_eq!(
                ids(&reorder_upcoming(&long, Some("a"), &names(&["d", "b"]))),
                "adbce"
            );
            assert_eq!(
                ids(&reorder_upcoming(&long, Some("a"), &names(&["zzz", "c"]))),
                "acbde"
            );
        }

        #[test]
        fn moves_one_waiting_track_a_place_at_a_time_and_stops_at_the_ends() {
            let long = q("abcde");
            assert_eq!(ids(&move_upcoming(&long, Some("a"), "d", -1)), "abdce");
            assert_eq!(ids(&move_upcoming(&long, Some("a"), "d", 1)), "abced");
            assert_eq!(ids(&move_upcoming(&long, Some("b"), "c", -1)), "abcde");
            assert_eq!(ids(&move_upcoming(&long, Some("b"), "e", 1)), "abcde");
            assert_eq!(ids(&move_upcoming(&long, Some("c"), "a", 1)), "abcde");
            assert_eq!(ids(&move_upcoming(&long, Some("a"), "nope", 1)), "abcde");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tracks(ids: &str) -> Vec<Track> {
        ids.chars()
            .map(|c| Track {
                id: c.to_string(),
                title: c.to_string(),
                ..Track::default()
            })
            .collect()
    }

    #[test]
    fn queue_edits_keep_the_current_track_current() {
        let mut p = Playback {
            queue: tracks("abcde"),
            index: Some(2),
            ..Playback::default()
        };
        assert_eq!(p.played().len(), 2);
        assert_eq!(p.upcoming().len(), 2);
        p.remove("a");
        assert_eq!(
            (p.index, p.current().map(|t| t.id.as_str())),
            (Some(1), Some("c"))
        );
        p.nudge("e", -1);
        assert_eq!(p.upcoming()[0].id, "e");
        p.clear_upcoming();
        assert!(p.upcoming().is_empty());
        assert_eq!(p.current().map(|t| t.id.as_str()), Some("c"));
    }

    #[test]
    fn shuffle_on_then_off_gives_the_order_back() {
        let mut p = Playback {
            queue: tracks("abcdefgh"),
            index: Some(1),
            ..Playback::default()
        };
        p.toggle_shuffle();
        assert!(p.shuffle);
        assert_eq!(p.current().map(|t| t.id.as_str()), Some("b"));
        p.toggle_shuffle();
        let order: String = p.queue.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(order, "abcdefgh");
    }

    #[test]
    fn the_slider_unmutes_and_clamps() {
        let mut p = Playback::default();
        p.toggle_muted();
        assert!(p.muted());
        p.set_volume(1.7);
        assert_eq!((p.volume(), p.muted()), (1.0, false));
    }

    #[test]
    fn repeat_cycles_off_all_one() {
        assert_eq!(Repeat::Off.cycled(), Repeat::All);
        assert_eq!(Repeat::All.cycled(), Repeat::One);
        assert_eq!(Repeat::One.cycled(), Repeat::Off);
    }

    #[test]
    fn the_files_length_is_used_only_when_it_is_the_tracks() {
        // Nothing read, or nothing Rune follows: the catalogue's and the app's own clock.
        assert_eq!(trusted_length(None, 180.0), None);
        assert_eq!(trusted_length(Some(0.0), 180.0), None);
        assert_eq!(trusted_length(Some(f64::NAN), 180.0), None);
        // The same recording, a second or two apart.
        assert_eq!(trusted_length(Some(179.4), 180.0), Some(179.4));
        assert_eq!(trusted_length(Some(279.0), 282.0), Some(279.0));
        // A length read off part of the file would pin the bar near the start.
        assert_eq!(trusted_length(Some(9.8), 180.0), None);
        assert_eq!(trusted_length(Some(360.0), 180.0), None);
        // No catalogue length to check against: the file's is all there is.
        assert_eq!(trusted_length(Some(212.4), 0.0), Some(212.4));
    }

    #[test]
    fn the_clock_runs_from_a_seek_while_playing_and_holds_while_not() {
        let mut clock = Clock::default();
        clock.set(42.0, false);
        assert_eq!(clock.now(), 42.0);
        clock.run(true);
        std::thread::sleep(std::time::Duration::from_millis(30));
        let moved = clock.now();
        assert!(moved > 42.0 && moved < 43.0, "{moved}");
        clock.run(false);
        let held = clock.now();
        std::thread::sleep(std::time::Duration::from_millis(20));
        assert_eq!(clock.now(), held);
    }
}
