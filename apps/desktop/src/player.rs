//! What plays: the queue, the current clip (Rune's `Player`: Media Foundation decodes, WASAPI
//! plays), moving through the queue, and asking the server for the next track ahead of time.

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

pub struct Playback {
    pub queue: Vec<Track>,
    pub index: Option<usize>,
    clip: Option<Player>,
    /// Slider position, 0..1. What is heard is its square, so the low end has room.
    volume: f32,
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
            volume: 0.6,
            error: None,
            waker: None,
            ahead_for: None,
            scrub: None,
            last_seen: (0.0, false, 0),
            opening: None,
            opened: Arc::new(Mutex::new(None)),
            generation: 0,
            clock: Clock::default(),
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

    /// Replaces the queue and plays `index` of it.
    pub fn start(&mut self, api: &Api, tracks: Vec<Track>, index: usize) {
        if tracks.is_empty() {
            return;
        }
        self.queue = tracks;
        self.index = Some(index.min(self.queue.len() - 1));
        self.open(api);
    }

    /// Counts the tracks opened, so a track started again is a new play (the library records
    /// each play once, as the web player's `recorded` and `counted` do).
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Opens the current track on a worker (the stream asks the server for the file first);
    /// `poll` makes the clip when it is ready.
    fn open(&mut self, api: &Api) {
        self.error = None;
        self.scrub = None;
        self.ahead_for = None;
        if let Some(old) = self.clip.take() {
            old.pause();
        }
        let Some(id) = self.current().map(|t| t.id.clone()) else {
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
                clip.set_volume(self.volume * self.volume);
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
            Some(c) if matches!(c.state(), PlayerState::Failed(_)) => self.open(api),
            Some(c) => c.play(),
            None if self.current().is_some() && self.opening.is_none() => self.open(api),
            None => {}
        }
    }

    pub fn has_next(&self) -> bool {
        self.index.is_some_and(|i| i + 1 < self.queue.len())
    }

    pub fn next(&mut self, api: &Api) {
        if let Some(i) = self.index.filter(|i| i + 1 < self.queue.len()) {
            self.index = Some(i + 1);
            self.open(api);
        }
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
        let rune = clip.time();
        let t = if rune > 0.0 { rune } else { self.clock.now() };
        t.clamp(0.0, self.duration().max(0.0))
    }

    /// The clip's own length once known, else the catalogue's.
    pub fn duration(&self) -> f64 {
        self.clip
            .as_ref()
            .and_then(Player::duration)
            .filter(|d| *d > 0.0)
            .or_else(|| self.current().map(|t| t.duration))
            .unwrap_or(0.0)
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
            PlayerState::Ended => {
                if self.has_next() {
                    self.next(api);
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
            && let Some(next) = self.index.and_then(|i| self.queue.get(i + 1))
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
