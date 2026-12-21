//! What plays: the queue, the current track's audio (`audio::Engine`: decoded here, through the
//! equalizer, out through Rune's `AudioOutput`), moving through the queue, and asking the server
//! for the next track ahead of time. Volume, shuffle, repeat and the queue's edits follow the web
//! player (`apps/web/src/player/store.ts`, `queue.ts`, `volume.ts`).

use rune::Waker;

use crate::api::{Api, Track};
use crate::audio::engine::DEVICE_LOST;
use crate::audio::spectrum::{Reading, Spectrum};
use crate::audio::{Engine, Failure, Input, Mix};
use crate::downloads::Local;
use crate::equalizer::Equalizer;
use crate::settings::player_prefs::PlayerPrefs;

mod loudness;
mod shared;
pub use shared::{Action, Change, FollowStep, Hold, Note, Sharing, Snapshot};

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
    /// The current track's audio, from the moment it is asked for.
    engine: Option<Engine>,
    /// Slider position, 0..1. What is heard is `volume::amplitude_for` of it.
    volume: f32,
    muted: bool,
    normalize: bool,
    levels: loudness::Levels,
    /// The equalizer's settings, applied to whatever plays.
    equalizer: Equalizer,
    pub shuffle: bool,
    pub repeat: Repeat,
    /// The order the queue had before shuffle was switched on.
    unshuffled: Option<Vec<Track>>,
    /// Pause when the current track ends instead of moving on (the sleep timer's "Hết bài
    /// này"). Cleared when it fires; `take_slept` tells the timer.
    pub stop_at_end: bool,
    slept: bool,
    /// The track's end has been acted on, so a track that stays ended is not acted on again.
    ended: bool,
    /// Tracks kept on this computer: played from the disk, with no connection (`setLocalAudio`).
    local: Local,

    pub error: Option<String>,
    waker: Option<Waker>,
    /// A listening room's hold on the player, and what it is to be told (`shared.rs`).
    link: shared::Link,
    /// The generation whose first audible moment has been seen.
    started: u64,
    /// The levels of what is being heard, for the visuals that follow the music.
    spectrum: Spectrum,
    ahead_for: Option<String>,
    /// While the listener drags the position, what the bar shows.
    pub scrub: Option<f64>,
    last_seen: (f64, bool, u8),
    generation: u64,
    /// The generation a track that broke off was opened afresh as, and where (`may_recover`).
    recovered: Option<(u64, f64)>,
    /// Tracks passed over in a row because the server could not give them.
    skipped: u32,
    /// The title of one just passed over, for the window to say so.
    passed_over: Option<String>,
    rng: u64,
}

impl Default for Playback {
    fn default() -> Self {
        Self {
            queue: Vec::new(),
            index: None,
            engine: None,
            volume: volume::DEFAULT_VOLUME,
            muted: false,
            normalize: true,
            levels: loudness::Levels::default(),
            equalizer: Equalizer::default(),
            shuffle: false,
            repeat: Repeat::Off,
            unshuffled: None,
            stop_at_end: false,
            slept: false,
            ended: false,
            local: Local::default(),
            error: None,
            waker: None,
            link: shared::Link::default(),
            started: 0,
            spectrum: Spectrum::default(),
            ahead_for: None,
            scrub: None,
            last_seen: (0.0, false, 0),
            generation: 0,
            recovered: None,
            skipped: 0,
            passed_over: None,
            rng: seed(),
        }
    }
}

/// Where a track is, for noticing changes and for the debug log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Idle = 0,
    Loading = 1,
    Paused = 2,
    Playing = 3,
    Ended = 4,
    Failed = 5,
}

impl Playback {
    /// Takes the waker, and the equalizer's saved settings.
    pub fn setup(&mut self, waker: Waker) {
        self.levels.setup(waker.clone());
        self.waker = Some(waker);
        self.equalizer = Equalizer::load();
    }

    /// Takes the handle on the tracks kept on this computer (`downloads`).
    pub fn set_local(&mut self, local: Local) {
        self.local = local;
    }

    /// Whether a track is kept on this computer.
    pub fn is_local(&self, id: &str) -> bool {
        self.local.has(id)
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
        if tracks.is_empty() || self.intercepted(Action::Play) {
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
        self.notify(Change::Track);
    }

    /// Counts the tracks opened, so a track started again is a new play (the library records
    /// each play once, as the web player's `recorded` and `counted` do).
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Plays the queue's `index`, leaving the queue as it is (a row in "Hàng chờ").
    pub fn play_at(&mut self, api: &Api, index: usize) {
        if index < self.queue.len() && !self.intercepted(Action::Play) {
            self.index = Some(index);
            self.open(api);
            self.notify(Change::Track);
        }
    }

    /// Plays the current track from the start.
    fn open(&mut self, api: &Api) {
        self.open_at(api, 0.0);
    }

    /// Opens the current track at `at` seconds; the engine's worker asks the server for the
    /// file and starts it once the first fragment is in.
    fn open_at(&mut self, api: &Api, at: f64) {
        self.open_with(api, at, true);
    }

    /// [`Self::open_at`], paused when `playing` is false (a room that is not playing).
    fn open_with(&mut self, api: &Api, at: f64, playing: bool) {
        self.error = None;
        self.scrub = None;
        self.ahead_for = None;
        self.ended = false;
        // Dropping the old track stops it at once.
        self.engine = None;
        let Some(id) = self.current_id() else {
            return;
        };
        self.generation += 1;
        // A copy on the disk is played in place of the server's, which needs no account and no
        // connection.
        let input = match self.local.path(&id).filter(|p| p.is_file()) {
            Some(path) => Input::File(path),
            None => Input::Remote {
                url: api.stream_url(&id),
                local_id: (api.origin() == crate::config::LIVE).then(|| id.clone()),
                token: api.token().map(str::to_owned),
            },
        };
        let measure = self.normalize && matches!(&input, Input::Remote { .. });
        self.levels.playing(measure.then_some(id.as_str()));
        self.engine = Some(Engine::open(
            input,
            at,
            self.mix(),
            playing,
            self.waker.clone(),
        ));
    }

    /// The current track again from the start, without fetching it again (repeat one, or play
    /// pressed on a track that has ended).
    fn restart(&mut self) {
        let Some(e) = &self.engine else { return };
        e.seek(0.0);
        e.play();
        self.generation += 1;
        self.ended = false;
        self.ahead_for = None;
        self.error = None;
    }

    pub fn is_playing(&self) -> bool {
        self.engine.as_ref().is_some_and(Engine::is_playing)
    }

    pub fn is_loading(&self) -> bool {
        self.engine.as_ref().is_some_and(Engine::is_loading)
    }

    pub fn toggle(&mut self, api: &Api) {
        if self.intercepted(Action::Toggle) {
            return;
        }
        match &self.engine {
            // "Thử lại" picks up where it broke off.
            Some(e) if e.failure().is_some() => {
                let at = e.time();
                self.open_at(api, if at < 1.0 { 0.0 } else { at });
                self.notify(Change::Track);
                return;
            }
            // Pressing play on a finished track plays it again, as an audio element does.
            Some(e) if e.ended() => self.restart(),
            Some(e) if e.is_playing() => e.pause(),
            Some(e) => e.play(),
            None if self.current().is_some() => self.open(api),
            None => return,
        }
        self.notify(Change::State);
    }

    pub fn pause(&mut self) {
        if let Some(e) = &self.engine {
            e.pause();
            self.notify(Change::State);
        }
    }

    /// The next track, wrapping to the first while the whole queue repeats.
    pub fn next(&mut self, api: &Api) {
        if !self.intercepted(Action::Skip) {
            self.advance(api);
        }
    }

    /// Moves on to the track that follows: the head of a room's queue first, for whoever leads
    /// the room, else the next one of the listener's own. False when there is none.
    fn advance(&mut self, api: &Api) -> bool {
        if let Some(head) = self.shared_next() {
            self.queue = queue::insert_next(&self.queue, self.current_id().as_deref(), &head);
            self.index = self.queue.iter().position(|t| t.id == head.id);
            self.open(api);
            self.notify(Change::Track);
            return true;
        }
        let Some(i) = self
            .index
            .and_then(|i| queue::index_after(self.queue.len(), i, self.repeat))
        else {
            return false;
        };
        self.index = Some(i);
        self.open(api);
        self.notify(Change::Track);
        true
    }

    /// Whether `next` would move on (repeat counts): the media overlay's Next button.
    pub fn has_next(&self) -> bool {
        self.shared_next().is_some()
            || self
                .index
                .and_then(|i| queue::index_after(self.queue.len(), i, self.repeat))
                .is_some()
    }

    pub fn previous(&mut self, api: &Api) {
        if self.intercepted(Action::Skip) {
            return;
        }
        if self.time() > RESTART_AFTER || self.index == Some(0) {
            self.seek(0.0);
        } else if let Some(i) = self.index.filter(|i| *i > 0) {
            self.index = Some(i - 1);
            self.open(api);
            self.notify(Change::Track);
        }
    }

    pub fn seek(&mut self, seconds: f64) {
        if self.current().is_none() || self.intercepted(Action::Seek) {
            return;
        }
        self.jump(seconds);
        self.notify(Change::Seek);
    }

    /// Moves to `seconds` without asking anyone: what a seek is once it is allowed.
    fn jump(&mut self, seconds: f64) {
        let to = seconds.clamp(0.0, self.duration().max(0.0));
        if let Some(e) = &self.engine {
            e.seek(to);
            self.ended = false;
        }
    }

    // ------------------------------------------------------------ a room's hold

    /// The head of the room's queue, when this listener is the one who moves the room on.
    fn shared_next(&self) -> Option<Track> {
        self.link
            .hold
            .as_ref()
            .filter(|h| h.leads)
            .and_then(|h| h.next.clone())
    }

    /// The room's say in an action (see `Link::intercept`).
    fn intercepted(&mut self, action: Action) -> bool {
        let playing = self.is_playing();
        self.link.intercept(action, playing)
    }

    /// Writes down for the room that playback changed, when a room holds the player.
    fn notify(&mut self, change: Change) {
        if self.link.hold.is_some() {
            let snapshot = self.snapshot();
            self.link.notes.push(Note::Changed(change, snapshot));
        }
    }

    /// Playback as it is this instant.
    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            track: self.current().cloned(),
            playing: self.is_playing() && self.error.is_none(),
            position: self.time(),
        }
    }

    /// Whether a room holds the player, and whether this listener steers it.
    pub fn sharing(&self) -> Sharing {
        self.link.sharing()
    }

    /// What the room last told the player about this listener's place in it.
    pub fn held(&self) -> Option<&Hold> {
        self.link.hold.as_ref()
    }

    /// A room takes hold of the player, or lets go with `None`.
    pub fn hold(&mut self, hold: Option<Hold>) {
        if self.link.hold == hold {
            return;
        }
        if hold.is_none() {
            // Left the room while waiting on it: nothing is coming.
            self.link.waiting = false;
            self.link.notes.clear();
        }
        self.link.hold = hold;
    }

    /// What the player wrote down since the room last looked.
    pub fn take_notes(&mut self) -> Vec<Note> {
        std::mem::take(&mut self.link.notes)
    }

    /// Moves on from a track that ended while the room was expected to choose the next one: for
    /// a listener who has just become the one who chooses.
    pub fn carry_on(&mut self, api: &Api) {
        if !std::mem::take(&mut self.link.waiting) {
            return;
        }
        if !self.advance(api) {
            self.notify(Change::State);
        }
    }

    /// Carries out the room's instruction. Never written down for the room: it is the room's own.
    pub fn follow(&mut self, api: &Api, step: FollowStep) {
        let Some(track) = step.track else {
            if let Some(e) = &self.engine {
                e.pause();
            }
            return;
        };
        let same = self.current().is_some_and(|c| c.id == track.id);
        let broken = self
            .engine
            .as_ref()
            .is_none_or(|e| e.failure().is_some() || e.ended())
            || self.error.is_some();
        if !same {
            self.queue = queue::insert_next(&self.queue, self.current_id().as_deref(), &track);
            self.index = self.queue.iter().position(|t| t.id == track.id);
        }
        if !same || broken {
            // Another track, or one never loaded, failed or played to its end: load it at the
            // room's place.
            self.link.waiting = false;
            self.open_with(api, step.position.unwrap_or(0.0), step.playing);
            return;
        }
        if let Some(at) = step.position {
            self.jump(at);
        }
        match (&self.engine, step.playing) {
            (Some(e), true) if !e.is_playing() => e.play(),
            (Some(e), false) if e.is_playing() => e.pause(),
            _ => {}
        }
    }

    /// Where the track is: what the device has played of it, or where the listener drags to.
    pub fn time(&self) -> f64 {
        if let Some(t) = self.scrub {
            return t;
        }
        let Some(e) = &self.engine else { return 0.0 };
        e.time().clamp(0.0, self.duration().max(0.0))
    }

    /// The levels of what the speakers are playing at `now` (seconds on the frame clock), as the
    /// web's analyser gives them: bytes, 0 to 255, each `bin_hz` wide. Silence while paused,
    /// loading or ended. One reading a frame however many visuals ask.
    pub fn spectrum(&mut self, now: f64) -> Reading<'_> {
        let engine = self.engine.as_ref();
        self.spectrum.read(now, |into| engine?.heard(into))
    }

    /// The track's length: the file's own index, else the catalogue's.
    pub fn duration(&self) -> f64 {
        self.engine
            .as_ref()
            .and_then(Engine::duration)
            .or_else(|| self.current().map(|t| t.duration).filter(|d| *d > 0.0))
            .unwrap_or(0.0)
    }

    // ------------------------------------------------------------ volume and equalizer

    /// The slider's position, 0..1.
    pub fn volume(&self) -> f32 {
        self.volume
    }

    pub fn muted(&self) -> bool {
        self.muted
    }

    pub fn set_normalization(&mut self, enabled: bool) {
        if self.normalize == enabled {
            return;
        }
        self.normalize = enabled;
        let id = self.current_id().filter(|id| enabled && !self.is_local(id));
        self.levels.playing(id.as_deref());
        self.apply_mix();
    }

    pub fn downloaded(&mut self, id: &str) {
        self.levels.downloaded(id);
    }

    pub fn poll_loudness(&mut self, api: &Api, tx: &mut rune::Tx) {
        if let Some(id) = self.levels.poll(api, tx)
            && self.normalize
            && self.current().is_some_and(|track| track.id == id)
        {
            self.apply_mix();
        }
    }

    /// Moves the slider (which also unmutes, as on the web).
    pub fn set_volume(&mut self, level: f32) {
        self.volume = if level.is_finite() {
            level.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.muted = false;
        self.apply_mix();
    }

    pub fn toggle_muted(&mut self) {
        self.muted = !self.muted;
        self.apply_mix();
    }

    /// What is kept between launches (`PREFS_KEY` on the web).
    pub fn prefs(&self) -> PlayerPrefs {
        PlayerPrefs {
            volume: self.volume,
            muted: self.muted,
            normalize: self.normalize,
            shuffle: self.shuffle,
            repeat: self.repeat,
        }
    }

    /// Takes what was kept: the first queue is shuffled, or repeats, as the listener left it.
    pub fn adopt_prefs(&mut self, prefs: PlayerPrefs) {
        self.volume = prefs.volume;
        self.muted = prefs.muted;
        self.normalize = prefs.normalize;
        self.shuffle = prefs.shuffle;
        self.repeat = prefs.repeat;
        self.apply_mix();
    }

    pub fn equalizer(&self) -> &Equalizer {
        &self.equalizer
    }

    /// Changes the equalizer's settings (saved as they change) and what is heard.
    pub fn equalize(&mut self, change: impl FnOnce(&mut Equalizer)) {
        change(&mut self.equalizer);
        self.apply_mix();
    }

    fn mix(&self) -> Mix {
        let (gains, preamp_db) = self.equalizer.settings.heard();
        Mix {
            gains,
            preamp_db,
            normalization_db: self
                .current()
                .filter(|_| self.normalize)
                .and_then(|track| self.levels.get(&track.id))
                .unwrap_or(0.0),
            volume: volume::amplitude_for(self.volume),
            muted: self.muted,
        }
    }

    fn apply_mix(&self) {
        if let Some(e) = &self.engine {
            e.set_mix(self.mix());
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

    /// "Phát tiếp theo": `track` right after the current one, or played now when nothing is.
    pub fn play_next(&mut self, api: &Api, track: Track) {
        if self.current().is_none() {
            self.start(api, vec![track], 0);
            return;
        }
        let q = queue::insert_next(&self.queue, self.current_id().as_deref(), &track);
        self.replace_queue(q);
    }

    /// "Thêm vào hàng chờ": `track` at the end of the queue, or played now when nothing is.
    pub fn enqueue(&mut self, api: &Api, track: Track) {
        if self.current().is_none() {
            self.start(api, vec![track], 0);
            return;
        }
        let q = queue::append(&self.queue, &track);
        self.replace_queue(q);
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

    /// The title of a track that could not play and was passed over since the last call.
    pub fn take_passed_over(&mut self) -> Option<String> {
        self.passed_over.take()
    }

    /// Moves on at the end of a track, reports a failure, fetches ahead. Returns whether the
    /// bar should redraw, and whether to keep ticking (something is playing or loading).
    pub fn poll(&mut self, api: &Api) -> (bool, bool) {
        let Some(engine) = &self.engine else {
            return (false, false);
        };
        engine.poll();
        let failure = engine.failure();
        let ended = engine.ended();
        if let Some(Failure::Play(why)) = &failure
            && self.error.is_none()
            && may_recover(self.recovered, self.generation, engine.time())
            && (why.contains(DEVICE_LOST)
                || self.current_id().is_some_and(|id| !self.is_local(&id)))
        {
            // The engine opens a broken stream again by itself (`Decoding::reopen`). What comes
            // here is what it could not go on from: the sound device was lost (headphones pulled
            // out), or the file that came back plays at another rate. The track opens afresh
            // where the listener was.
            let (at, playing) = (engine.time(), engine.wants_play());
            crate::diary::note(&format!("opening the track afresh at {at:.1} s: {why}"));
            self.open_with(api, at, playing);
            self.recovered = Some((self.generation, at));
            return (true, true);
        }
        if ended && !self.ended {
            self.ended = true;
            let reached = self.time();
            if reached < 1.0 {
                // It never really played: moving on would run through the whole queue in a
                // moment.
                eprintln!("musify: the track ended without playing");
                self.error = Some("Không phát được bài này. Thử lại hoặc chọn bài khác.".into());
            } else if self.stop_at_end {
                self.stop_at_end = false;
                self.slept = true;
                self.notify(Change::State);
            } else if self.link.hold.as_ref().is_some_and(|h| !h.host) {
                // The room, not this player, says what comes next.
                self.link.waiting = true;
            } else if self.repeat == Repeat::One {
                self.restart();
                self.notify(Change::Track);
                return (true, true);
            } else if self.advance(api) {
                return (true, true);
            } else {
                // Nothing left: a room is told the music has stopped.
                self.notify(Change::State);
            }
        }
        if let Some(failure) = failure
            && self.error.is_none()
        {
            let (Failure::Open(why) | Failure::Play(why)) = &failure;
            let wanted = self.engine.as_ref().is_some_and(Engine::wants_play);
            // A room's guest goes where the room goes.
            let led = self.link.hold.as_ref().is_some_and(|h| !h.host);
            if wanted && !led && self.repeat != Repeat::One && passes_over(self.skipped, why) {
                let title = self.current().map(|t| t.title.clone());
                let skipped = self.skipped + 1;
                if self.advance(api) {
                    self.skipped = skipped;
                    self.passed_over = title;
                    return (true, true);
                }
            }
            self.error = Some(match (crate::stream::reason_of(why), &failure) {
                (Some(reason), _) => reason.to_owned(),
                (None, Failure::Open(_)) => {
                    "Không tải được bài này. Thử lại hoặc chọn bài khác.".into()
                }
                (None, Failure::Play(_)) => {
                    "Không phát được bài này. Thử lại hoặc chọn bài khác.".into()
                }
            });
        }
        let time = self.time();
        if time >= AHEAD_AFTER
            && self.repeat != Repeat::One
            && let Some(next) = self
                .index
                .and_then(|i| queue::index_after(self.queue.len(), i, self.repeat))
                .and_then(|i| self.queue.get(i))
            && Some(next.id.as_str()) != self.current().map(|t| t.id.as_str())
            && self.ahead_for.as_deref() != Some(next.id.as_str())
            // The server has nothing to get ready for a track that is on this computer.
            && !self.is_local(&next.id)
        {
            self.ahead_for = Some(next.id.clone());
            let (api, id) = (api.clone(), next.id.clone());
            let _ = rune::task::spawn("musify-ahead", move || api.resolve_ahead(&id));
        }
        let phase = self.phase();
        if phase == Phase::Playing && time > SETTLED {
            self.skipped = 0;
        }
        if phase == Phase::Playing && self.started != self.generation {
            // The first moment this track is heard: a room is told exactly where it is.
            self.started = self.generation;
            self.notify(Change::Started);
        }
        let seen = ((time * 4.0).floor() / 4.0, self.is_playing(), phase as u8);
        if cfg!(debug_assertions)
            && (seen.2 != self.last_seen.2 || (seen.0 as i64 / 3 != self.last_seen.0 as i64 / 3))
        {
            eprintln!("musify: player {phase:?} at {time:.1} s");
        }
        let changed = seen != self.last_seen;
        self.last_seen = seen;
        let busy = matches!(phase, Phase::Playing | Phase::Loading);
        (changed, busy)
    }

    fn phase(&self) -> Phase {
        match &self.engine {
            None => Phase::Idle,
            Some(e) if e.failure().is_some() || self.error.is_some() => Phase::Failed,
            Some(e) if e.ended() => Phase::Ended,
            Some(e) if e.is_loading() => Phase::Loading,
            Some(e) if e.is_playing() => Phase::Playing,
            Some(_) => Phase::Paused,
        }
    }
}

/// Seconds of a track that count as it playing.
const SETTLED: f64 = 5.0;
/// Tracks passed over in a row before the player stops and says so: past this it is the server
/// or the line, not the tracks, and running through the queue would lose the listener's place.
const MOST_SKIPPED: u32 = 3;

/// Whether a track that broke off at `at` may be opened afresh: once, and again whenever it has
/// played on since the last time.
fn may_recover(last: Option<(u64, f64)>, generation: u64, at: f64) -> bool {
    last.is_none_or(|(g, then)| g != generation || at > then + SETTLED)
}

/// Whether the next track should play in place of one that failed with `why`: only when it is the
/// track that cannot play. With no connection the next one would fail the same way.
fn passes_over(skipped: u32, why: &str) -> bool {
    skipped < MOST_SKIPPED
        && [
            "HTTP 4",
            "HTTP 5",
            "unsupported audio",
            "not an MP4",
            "would not decode",
        ]
        .iter()
        .any(|w| why.contains(w))
        && !why.contains("HTTP 401")
}

#[cfg(test)]
mod failure_tests {
    use super::*;

    #[test]
    fn a_track_opens_afresh_once_and_again_after_it_has_played_on() {
        assert!(may_recover(None, 4, 0.0));
        assert!(!may_recover(Some((4, 30.0)), 4, 30.2));
        assert!(may_recover(Some((4, 30.0)), 4, 90.0));
        assert!(may_recover(Some((4, 30.0)), 5, 0.0));
    }

    #[test]
    fn only_a_track_that_cannot_play_is_passed_over_and_not_the_whole_queue() {
        assert!(passes_over(0, "remote server returned HTTP 404"));
        assert!(passes_over(
            2,
            "unsupported audio: AAC object type 5 (only AAC-LC plays)"
        ));
        assert!(!passes_over(3, "remote server returned HTTP 404"));
        assert!(!passes_over(0, "remote server returned HTTP 401"));
        assert!(!passes_over(
            0,
            "remote transport error: connection refused"
        ));
        assert!(!passes_over(0, "the audio device was lost: unplugged"));
    }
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

    /// `insertNext`: `track` right after the current one, moved there if it was waiting
    /// elsewhere. The current track stays where it is.
    pub fn insert_next(queue: &[Track], current: Option<&str>, track: &Track) -> Vec<Track> {
        if current == Some(track.id.as_str()) {
            return queue.to_vec();
        }
        let mut out: Vec<Track> = queue.iter().filter(|t| t.id != track.id).cloned().collect();
        let at = position(&out, current).map_or(0, |i| i + 1);
        out.insert(at, track.clone());
        out
    }

    /// `append`: `track` at the end, unless it is already in the queue.
    pub fn append(queue: &[Track], track: &Track) -> Vec<Track> {
        let mut out = queue.to_vec();
        if !out.iter().any(|t| t.id == track.id) {
            out.push(track.clone());
        }
        out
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
        fn play_next_lands_after_the_current_track_and_moves_it_if_waiting() {
            assert_eq!(
                ids(&insert_next(&q("abcd"), Some("b"), &track("x"))),
                "abxcd"
            );
            assert_eq!(
                ids(&insert_next(&q("abcd"), Some("b"), &track("d"))),
                "abdc"
            );
            assert_eq!(
                ids(&insert_next(&q("abcd"), Some("b"), &track("a"))),
                "bacd"
            );
            // The current track is left alone.
            assert_eq!(
                ids(&insert_next(&q("abcd"), Some("b"), &track("b"))),
                "abcd"
            );
        }

        #[test]
        fn adding_to_the_queue_appends_once() {
            assert_eq!(ids(&append(&q("abc"), &track("x"))), "abcx");
            assert_eq!(ids(&append(&q("abc"), &track("a"))), "abc");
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
    fn with_nothing_open_the_bar_rests_at_zero_with_the_catalogue_length() {
        let mut p = Playback {
            queue: tracks("a"),
            index: Some(0),
            ..Playback::default()
        };
        p.queue[0].duration = 200.0;
        assert_eq!((p.time(), p.duration()), (0.0, 200.0));
        p.seek(30.0);
        assert_eq!(p.time(), 0.0);
        assert!(!p.is_playing() && !p.is_loading());
        assert_eq!(
            p.poll(&Api::new("http://localhost:9".into())),
            (false, false)
        );
    }

    #[test]
    fn the_equalizer_and_the_volume_make_what_is_heard() {
        use crate::equalizer::FLAT;
        let mut p = Playback::default();
        assert_eq!(p.mix().gains, FLAT);
        p.equalize(|eq| eq.apply_preset("rock"));
        p.set_volume(0.5);
        let mix = p.mix();
        assert_eq!((mix.gains[0], mix.preamp_db), (5.0, -3.0));
        assert!((mix.volume - 0.25).abs() < 1e-6);
        p.equalize(|eq| eq.set_enabled(false));
        assert_eq!((p.mix().gains, p.mix().preamp_db), (FLAT, 0.0));
        p.toggle_muted();
        assert!(p.mix().muted);
    }

    fn api() -> Api {
        Api::new("http://localhost:9".into())
    }

    fn hold(leads: bool, host: bool, next: Option<&str>) -> Hold {
        Hold {
            leads,
            host,
            room_plays: true,
            next: next.map(|id| Track {
                id: id.into(),
                title: id.into(),
                ..Track::default()
            }),
        }
    }

    fn playing_abc() -> Playback {
        Playback {
            queue: tracks("abc"),
            index: Some(0),
            ..Playback::default()
        }
    }

    #[test]
    fn a_follower_is_refused_what_only_the_room_may_decide() {
        let mut p = playing_abc();
        p.hold(Some(hold(false, false, None)));
        assert_eq!(p.sharing(), Sharing::Following);
        p.start(&api(), tracks("xyz"), 1);
        p.play_at(&api(), 2);
        p.seek(30.0);
        p.next(&api());
        p.previous(&api());
        // Nothing moved, and each refusal was written down for the room to answer.
        assert_eq!(
            (p.queue.len(), p.current().map(|t| t.id.as_str())),
            (3, Some("a"))
        );
        assert_eq!(
            p.take_notes(),
            vec![
                Note::Refused(Action::Play),
                Note::Refused(Action::Play),
                Note::Refused(Action::Seek),
                Note::Refused(Action::Skip),
                Note::Refused(Action::Skip),
            ]
        );
        assert!(p.take_notes().is_empty());
    }

    #[test]
    fn what_a_leader_does_is_written_down_for_the_room() {
        let mut p = playing_abc();
        // A room that is paused: its host starts it again with play.
        p.hold(Some(Hold {
            room_plays: false,
            ..hold(true, true, None)
        }));
        p.seek(12.0);
        let notes = p.take_notes();
        assert!(matches!(notes.as_slice(), [Note::Changed(Change::Seek, _)]));
        p.toggle(&api());
        p.pause();
        let kinds: Vec<Change> = p
            .take_notes()
            .into_iter()
            .filter_map(|n| match n {
                Note::Changed(c, _) => Some(c),
                _ => None,
            })
            .collect();
        // A restored track is loaded by "play" (the audio itself is not under test), then paused.
        assert_eq!(kinds, vec![Change::State, Change::State]);
    }

    #[test]
    fn a_leader_moves_on_to_the_head_of_the_rooms_queue_before_their_own() {
        let mut p = playing_abc();
        p.hold(Some(hold(true, true, Some("q"))));
        assert!(p.has_next());
        p.next(&api());
        assert_eq!(p.current().map(|t| t.id.as_str()), Some("q"));
        let order: String = p.queue.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(order, "aqbc");
        let notes = p.take_notes();
        assert!(matches!(
            notes.as_slice(),
            [Note::Changed(Change::Track, Snapshot { track: Some(t), .. })] if t.id == "q"
        ));
    }

    #[test]
    fn the_room_drives_the_player_without_it_writing_anything_down() {
        let mut p = playing_abc();
        p.hold(Some(hold(false, false, None)));
        p.follow(
            &api(),
            FollowStep {
                track: Some(Track {
                    id: "r".into(),
                    title: "r".into(),
                    ..Track::default()
                }),
                position: Some(12.0),
                playing: false,
            },
        );
        assert_eq!(p.current().map(|t| t.id.as_str()), Some("r"));
        // Next to what was playing, as `insertNext` puts it.
        let order: String = p.queue.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(order, "arbc");
        assert!(p.take_notes().is_empty());
        // A silent room silences the player and leaves the queue alone.
        p.follow(
            &api(),
            FollowStep {
                track: None,
                position: None,
                playing: false,
            },
        );
        assert_eq!(p.queue.len(), 4);
        assert!(!p.is_playing());
    }

    #[test]
    fn a_new_host_carries_on_from_a_track_that_ended_while_it_waited_for_the_old_one() {
        let mut p = playing_abc();
        p.hold(Some(hold(false, false, None)));
        p.link.waiting = true;
        // Becoming the host (the room says so by handing over a new hold): carry on once.
        p.hold(Some(hold(true, true, None)));
        p.carry_on(&api());
        assert_eq!(p.current().map(|t| t.id.as_str()), Some("b"));
        assert!(!p.link.waiting);
        // Nothing was waiting any more.
        p.carry_on(&api());
        assert_eq!(p.current().map(|t| t.id.as_str()), Some("b"));
    }

    #[test]
    fn leaving_the_room_lets_go_of_the_player_and_what_it_was_told() {
        let mut p = playing_abc();
        p.hold(Some(hold(false, false, None)));
        p.next(&api());
        p.link.waiting = true;
        p.hold(None);
        assert_eq!(p.sharing(), Sharing::Off);
        assert!(p.take_notes().is_empty() && !p.link.waiting);
        // The player is the listener's own again.
        p.seek(5.0);
        assert!(p.take_notes().is_empty());
    }
}
