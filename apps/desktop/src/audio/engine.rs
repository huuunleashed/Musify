//! One track playing: a worker opens the stream and reads the file's header, then a thread
//! of its own decodes fragment by fragment into the ring, a few seconds ahead of what is heard;
//! Rune's `AudioOutput` asks for samples from the device's audio thread, and they go through the
//! filters on their way out (`Feed::render`).
//!
//! Where the track is comes from the device: the frame a seek landed on plus the frames Rune
//! says were heard since (`AudioPosition::heard_frames`, latency-adjusted). While bytes are
//! late nothing is handed to the device, so nothing is heard and the time holds.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use rune::Waker;
use rune_media::{
    AudioOutput, AudioOutputSpec, AudioOutputState, AudioRenderInfo, HttpRangeStream, SampleFormat,
};

use super::aac::{self, Aac};
use super::ahead::Ahead;
use super::filter::{Chain, Mix};
use super::local::LocalFile;
use super::mp4::{Demuxer, Source};
use super::ring::{self, Ring};
use super::spectrum::FFT_SIZE;
use super::tap::Tap;
use crate::{diary, stream};

/// How far ahead of the device the decoder runs. Bytes the network is late with eat into this
/// before anything is heard missing, and a stream that broke off is opened again behind it: the
/// live server takes about five seconds to find a track's other file.
const AHEAD_SECONDS: f64 = 15.0;
/// The device's own buffer: what a change to the equalizer or the volume waits behind.
const DEVICE_LATENCY: Duration = Duration::from_millis(50);
/// After a seek or when the music ran dry, it fades in over this long instead of clicking.
const FADE_SECONDS: f64 = 0.006;
/// Times a stream that broke off is opened again before the track counts as broken.
const REOPENS: u32 = 3;
/// The waits between tries to open a stream (a server waking up, a line coming back).
const OPEN_WAITS: [Duration; 2] = [Duration::from_millis(500), Duration::from_millis(1500)];
/// Frames that fail to decode in a row before the track counts as broken.
const BAD_FRAMES: u32 = 50;

/// How a failure begins when the sound device went away (headphones pulled out).
pub const DEVICE_LOST: &str = "the audio device was lost";

/// Why a track stopped: it could not be opened, or it broke while playing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    Open(String),
    Play(String),
}

/// What the render callback shares with the decoder thread and the window.
struct Feed {
    ring: Mutex<Ring>,
    /// Wakes the decoder: room in the ring, a seek, or stop.
    wake: Condvar,
    chain: Mutex<Option<Chain>>,
    /// The newest mix the window asked for, taken by the next render.
    mix: Mutex<Option<Mix>>,
    /// The device asked for more than there was (bytes late, not the end).
    starved: AtomicBool,
    /// Times the music ran dry after it had been heard: what the listener calls a stutter.
    dry: AtomicU32,
    /// Every frame of the track has been handed to the device.
    drained: AtomicBool,
    /// What went out, mixed to one channel, for the spectrum analyser to read.
    tap: Tap,
    waker: Option<Waker>,
}

impl Feed {
    fn notify_window(&self) {
        if let Some(w) = &self.waker {
            w();
        }
    }

    /// Rune's render callback: frames from the ring at the device's index, through the filters.
    fn render(&self, out: &mut [f32], info: AudioRenderInfo) -> usize {
        let want = out.len() / aac::CHANNELS;
        let mut chain = lock(&self.chain);
        let Some(chain) = chain.as_mut() else {
            return 0;
        };
        if let Ok(mut pending) = self.mix.try_lock()
            && let Some(mix) = pending.take()
        {
            chain.set(&mix);
        }
        let fade = (FADE_SECONDS * f64::from(info.sample_rate())) as usize;
        let mut ring = lock(&self.ring);
        if ring.take_fresh() {
            chain.reset();
            chain.fade_in(fade);
        }
        let n = ring.render(info.frame_index(), out, &mut |s| chain.process(s));
        let (done, exhausted, heard) = (ring.is_done(), ring.exhausted(), ring.heard());
        drop(ring);
        // What the speakers are about to play, for the analyser: wait-free, so it cannot hold
        // the callback up.
        self.tap
            .write(info.frame_index(), &out[..n * aac::CHANNELS], aac::CHANNELS);
        self.wake.notify_one();
        if n < want && !done {
            if !self.starved.swap(true, Ordering::AcqRel) {
                if heard {
                    self.dry.fetch_add(1, Ordering::Relaxed);
                }
                // Whatever comes next starts from silence: fade it in.
                chain.fade_in(fade);
                self.notify_window();
            }
        } else if n > 0 && self.starved.swap(false, Ordering::AcqRel) {
            self.notify_window();
        }
        if exhausted && !self.drained.swap(true, Ordering::AcqRel) {
            self.notify_window();
        }
        n
    }
}

/// The window's side of a track, behind one lock.
struct Control {
    /// The listener wants it playing.
    playing: bool,
    output: Option<AudioOutput>,
    rate: Option<u32>,
    duration: Option<f64>,
    /// Where the track opens; the time shown until it has.
    start_at: f64,
    failure: Option<Failure>,
    /// `finish` was called on the output, and the output has drained.
    finishing: bool,
    ended: bool,
}

struct Shared {
    feed: Arc<Feed>,
    control: Mutex<Control>,
    stop: AtomicBool,
    stream: Mutex<Option<HttpRangeStream>>,
    /// Set with the ring's lock held when a seek starts a new epoch, cleared the same way when
    /// the decoder takes it up: a read waiting for the server gives up.
    moved: Arc<AtomicBool>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Where a track's bytes come from.
#[derive(Clone, Debug)]
pub enum Input {
    /// The server, over HTTP `Range` with the session as a Bearer header.
    Remote {
        url: String,
        token: Option<String>,
        local_id: Option<String>,
    },
    /// A copy kept on this computer (`downloads`): no connection needed.
    File(PathBuf),
}

/// A track, playing or ready to. Dropping it stops it at once.
pub struct Engine {
    shared: Arc<Shared>,
}

impl Engine {
    /// Opens `input` on a worker and starts at `at` seconds, playing if `playing`. Returns at
    /// once.
    pub fn open(input: Input, at: f64, mix: Mix, playing: bool, waker: Option<Waker>) -> Self {
        let feed = Arc::new(Feed {
            ring: Mutex::new(Ring::default()),
            wake: Condvar::new(),
            chain: Mutex::new(None),
            mix: Mutex::new(Some(mix)),
            starved: AtomicBool::new(false),
            dry: AtomicU32::new(0),
            drained: AtomicBool::new(false),
            tap: Tap::default(),
            waker,
        });
        let shared = Arc::new(Shared {
            feed,
            control: Mutex::new(Control {
                playing,
                output: None,
                rate: None,
                duration: None,
                start_at: at.max(0.0),
                failure: None,
                finishing: false,
                ended: false,
            }),
            stop: AtomicBool::new(false),
            stream: Mutex::new(None),
            moved: Arc::default(),
        });
        let worker = shared.clone();
        let spawned = rune::task::spawn("musify-open", move || {
            if let Err(why) = start(&worker, &input) {
                fail(&worker, Failure::Open(why));
            }
        });
        if let Err(e) = spawned {
            fail(&shared, Failure::Open(e.to_string()));
        }
        Self { shared }
    }

    fn control(&self) -> MutexGuard<'_, Control> {
        lock(&self.shared.control)
    }

    #[cfg(test)]
    pub(super) fn interrupt_stream(&self) {
        lock(&self.shared.stream)
            .as_ref()
            .expect("active stream")
            .cancel();
    }

    pub fn play(&self) {
        let mut c = self.control();
        c.playing = true;
        if let Some(out) = &c.output {
            out.play();
        }
    }

    pub fn pause(&self) {
        let mut c = self.control();
        c.playing = false;
        if let Some(out) = &c.output {
            out.pause();
        }
    }

    /// Goes to `seconds`: the ring starts again there, the device forgets what it held, and the
    /// decoder reads from the fragment that holds it.
    pub fn seek(&self, seconds: f64) {
        let mut c = self.control();
        let at = seconds.max(0.0);
        c.ended = false;
        c.finishing = false;
        let Some(rate) = c.rate else {
            c.start_at = at;
            return;
        };
        let feed = &self.shared.feed;
        {
            let mut ring = lock(&feed.ring);
            ring.reset((at * f64::from(rate)).round() as u64);
            self.shared.moved.store(true, Ordering::Release);
        }
        feed.drained.store(false, Ordering::Release);
        feed.starved.store(false, Ordering::Release);
        if let Some(out) = &c.output {
            out.flush();
            if c.playing {
                out.play();
            }
        }
        feed.wake.notify_all();
    }

    pub fn set_mix(&self, mix: Mix) {
        *lock(&self.shared.feed.mix) = Some(mix);
    }

    /// Seconds into the track that have reached the listener's ears.
    pub fn time(&self) -> f64 {
        let c = self.control();
        match (c.rate, &c.output) {
            (Some(rate), Some(out)) => {
                let base = lock(&self.shared.feed.ring).base();
                (base + out.position().heard_frames()) as f64 / f64::from(rate)
            }
            _ => c.start_at,
        }
    }

    /// Fills `into` (at most `FFT_SIZE` frames) with the mono mix of the frames just before the
    /// one the speakers are playing now, oldest first, and says the sample rate; `None` while
    /// nothing is playing, or the callback got ahead of the read (the next frame reads again).
    pub fn heard(&self, into: &mut [f32]) -> Option<u32> {
        debug_assert!(into.len() <= FFT_SIZE);
        let c = self.control();
        let (rate, out) = (c.rate?, c.output.as_ref()?);
        if !c.playing || c.ended {
            return None;
        }
        let heard = out.position().heard_frames();
        self.shared.feed.tap.read(heard, into).then_some(rate)
    }

    /// The length the file's index gives.
    pub fn duration(&self) -> Option<f64> {
        self.control().duration
    }

    pub fn is_playing(&self) -> bool {
        let c = self.control();
        c.playing && !c.ended && c.failure.is_none()
    }

    /// Whether the listener wants it playing, failed or not: what a track opened again in its
    /// place should do.
    pub fn wants_play(&self) -> bool {
        self.control().playing
    }

    /// Opening, or wanting to play with nothing to play yet (the first bytes, a seek, the
    /// network running late).
    pub fn is_loading(&self) -> bool {
        let c = self.control();
        if c.failure.is_some() || c.ended {
            return false;
        }
        if c.output.is_none() {
            return true;
        }
        let ring = lock(&self.shared.feed.ring);
        c.playing && ring.ahead() == 0 && !ring.is_done()
    }

    pub fn failure(&self) -> Option<Failure> {
        self.control().failure.clone()
    }

    pub fn ended(&self) -> bool {
        self.control().ended
    }

    /// From the window's poll: lets the output drain once everything has been handed over, and
    /// notices the end and a lost device.
    pub fn poll(&self) {
        let mut c = self.control();
        let Some(out) = c.output.clone() else { return };
        if !c.finishing && self.shared.feed.drained.load(Ordering::Acquire) {
            out.finish();
            c.finishing = true;
        }
        match out.state() {
            AudioOutputState::Ended if c.finishing && !c.ended => {
                c.ended = true;
                // At the end a track stops, as an audio element does: a seek does not restart it.
                c.playing = false;
            }
            AudioOutputState::DeviceLost(why) if c.failure.is_none() => {
                c.failure = Some(Failure::Play(format!("{DEVICE_LOST}: {why}")));
            }
            _ => {}
        }
        let dry = self.shared.feed.dry.swap(0, Ordering::Relaxed);
        if dry > 0 {
            diary::note("the music ran dry");
        }
        for event in out.take_events() {
            if cfg!(debug_assertions) {
                eprintln!("musify: audio {event:?}");
            }
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        let shared = &self.shared;
        shared.stop.store(true, Ordering::Release);
        shared.moved.store(true, Ordering::Release);
        if let Some(s) = lock(&shared.stream).as_ref() {
            s.cancel();
        }
        let output = {
            let mut c = lock(&shared.control);
            c.playing = false;
            c.output.take()
        };
        if let Some(out) = output {
            out.pause();
        }
        shared.feed.wake.notify_all();
    }
}

fn fail(shared: &Shared, failure: Failure) {
    if shared.stop.load(Ordering::Acquire) {
        return;
    }
    let mut c = lock(&shared.control);
    if c.failure.is_none() {
        diary::note(&format!("playback failed: {failure:?}"));
        c.failure = Some(failure);
    }
    drop(c);
    shared.feed.notify_window();
}

/// The file, for the demuxer: over HTTP ranges, or from the disk.
enum Bytes {
    Http(Ahead),
    File(LocalFile),
}

impl Source for Bytes {
    fn size(&self) -> u64 {
        match self {
            Bytes::Http(s) => s.size(),
            Bytes::File(f) => f.size(),
        }
    }
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Bytes::Http(s) => s.read_at(offset, buf),
            Bytes::File(f) => f.read_at(offset, buf),
        }
    }
}

/// The track's bytes. A stream that will not open is tried again, unless the server's answer is
/// that it never will, or that it has tried and cannot get the audio.
fn open_bytes(shared: &Shared, input: &Input) -> Result<Bytes, String> {
    let (url, token) = match input {
        Input::Remote { url, token, .. } => (url, token),
        Input::File(path) => {
            return LocalFile::open(path)
                .map(Bytes::File)
                .map_err(|e| format!("{}: {e}", path.display()));
        }
    };
    let mut waits = OPEN_WAITS.iter();
    if shared.stop.load(Ordering::Acquire) {
        return Err(String::new());
    }
    loop {
        let why = match stream::open(url, token.as_deref()) {
            Ok(stream) => {
                let mut current = lock(&shared.stream);
                if shared.stop.load(Ordering::Acquire) {
                    stream.cancel();
                }
                *current = Some(stream.clone());
                return Ahead::new(Arc::new(stream), shared.moved.clone())
                    .map(Bytes::Http)
                    .map_err(|e| e.to_string());
            }
            Err(why) => why,
        };
        let settled = why.contains("HTTP 4") || why.contains(stream::REFUSAL);
        let Some(wait) = waits.next().filter(|_| !settled) else {
            return Err(why);
        };
        std::thread::sleep(*wait);
        if shared.stop.load(Ordering::Acquire) {
            return Err(why);
        }
    }
}

fn open_device(
    shared: &Shared,
    input: &Input,
    resume: Option<(u32, f64)>,
) -> Option<(Demuxer<Bytes>, Aac)> {
    let Input::Remote {
        local_id: Some(id), ..
    } = input
    else {
        return None;
    };
    super::device::open(id, &shared.stop, |url| {
        // Raw transport errors may contain the signed URL. Only log the stage.
        let stream = stream::direct(url).map_err(|_| "media request failed")?;
        {
            let mut current = lock(&shared.stream);
            if shared.stop.load(Ordering::Acquire) {
                stream.cancel();
                return Err("cancelled");
            }
            if let Some(old) = current.replace(stream.clone()) {
                old.cancel();
            }
        }
        let ahead =
            Ahead::new(Arc::new(stream), shared.moved.clone()).map_err(|_| "buffer failed")?;
        let mut demuxer = Demuxer::open(Bytes::Http(ahead)).map_err(|_| "invalid MP4")?;
        let decoder = Aac::new(&demuxer.track().config).map_err(|_| "unsupported AAC")?;
        if let Some((rate, at)) = resume {
            if demuxer.track().sample_rate != rate {
                return Err("sample rate changed");
            }
            demuxer.seek(at).map_err(|_| "resume seek failed")?;
        }
        Ok((demuxer, decoder))
    })
}

/// On a worker: the stream, the header, the decoder, the output; then the decoder thread.
fn start(shared: &Arc<Shared>, input: &Input) -> Result<(), String> {
    let began = std::time::Instant::now();
    let direct = open_device(shared, input, None);
    let on_device = direct.is_some();
    let (demuxer, decoder) = match direct {
        Some(pair) => {
            diary::note("audio source: device");
            pair
        }
        None => {
            if let Some(old) = lock(&shared.stream).take() {
                old.cancel();
            }
            let bytes = open_bytes(shared, input)?;
            let demuxer = Demuxer::open(bytes).map_err(|e| e.to_string())?;
            let decoder = Aac::new(&demuxer.track().config)?;
            (demuxer, decoder)
        }
    };
    if shared.stop.load(Ordering::Acquire) {
        return Ok(());
    }
    let header = began.elapsed();
    let track = demuxer.track().clone();
    let rate = track.sample_rate;
    let capacity = (AHEAD_SECONDS * f64::from(rate)) as usize + ring::keep_frames(rate) + 4096;

    let feed = shared.feed.clone();
    let mut chain = Chain::new(rate, aac::CHANNELS);
    if let Some(mix) = lock(&feed.mix).take() {
        chain.jump(&mix);
    }
    *lock(&feed.chain) = Some(chain);

    let render = feed.clone();
    let urgent = AtomicBool::new(false);
    let mut spec = AudioOutputSpec::new(SampleFormat::F32, rate, aac::CHANNELS as u16)
        .target_latency(DEVICE_LATENCY)
        .app_name("Musify")
        .stream_name("Musify")
        .on_render(move |out, info| {
            if !urgent.swap(true, Ordering::Relaxed) {
                // Rune leaves its audio thread at the normal priority, where a busy computer
                // makes it miss the device's 50 ms.
                crate::os::audio_thread();
            }
            render.render(out, info)
        });
    if let Some(w) = &feed.waker {
        spec = spec.waker(w.clone());
    }
    let output = AudioOutput::open(spec).map_err(|e| e.to_string())?;
    if cfg!(debug_assertions) {
        eprintln!(
            "musify: audio opening: header {} ms, device {} ms",
            header.as_millis(),
            began.elapsed().as_millis()
        );
    }

    {
        let mut c = lock(&shared.control);
        if shared.stop.load(Ordering::Acquire) {
            return Ok(());
        }
        c.rate = Some(rate);
        c.duration = demuxer.duration();
        let start = (c.start_at * f64::from(rate)).round() as u64;
        let mut ring = lock(&feed.ring);
        *ring = Ring::new(aac::CHANNELS, capacity, ring::keep_frames(rate));
        ring.reset(start);
        drop(ring);
        if c.playing {
            output.play();
        }
        c.output = Some(output);
    }
    feed.notify_window();

    let (decoding, input) = (shared.clone(), input.clone());
    std::thread::Builder::new()
        .name("musify-audio".into())
        .spawn(move || {
            let mut d = Decoding {
                shared: &decoding,
                input,
                demuxer,
                decoder,
                rate,
                // None yet: the first pass finds the ring's epoch new and goes to where the
                // track opens, as it would after a seek.
                epoch: 0,
                bad: 0,
                reopened: 0,
                on_device,
            };
            if let Err(why) = d.run() {
                fail(&decoding, Failure::Play(why));
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(())
}

struct Decoding<'a> {
    shared: &'a Shared,
    input: Input,
    demuxer: Demuxer<Bytes>,
    decoder: Aac,
    rate: u32,
    /// The ring's epoch this thread is decoding for.
    epoch: u64,
    bad: u32,
    reopened: u32,
    on_device: bool,
}

impl Decoding<'_> {
    fn stopped(&self) -> bool {
        self.shared.stop.load(Ordering::Acquire)
    }

    /// A seek is waiting to be taken up.
    fn moved(&self) -> bool {
        self.shared.moved.load(Ordering::Acquire)
    }

    fn run(&mut self) -> Result<(), String> {
        let feed = self.shared.feed.clone();
        let mut buf = Vec::new();
        let ahead = (AHEAD_SECONDS * f64::from(self.rate)) as u64;
        loop {
            // Wait until the ring wants more, a seek moves it, or the track is left.
            let base = {
                let mut ring = lock(&feed.ring);
                loop {
                    if self.stopped() {
                        return Ok(());
                    }
                    if ring.epoch() != self.epoch {
                        // Read together: a second seek right after the first must not pair
                        // one's epoch with the other's place.
                        self.shared.moved.store(false, Ordering::Release);
                        break Some((ring.epoch(), ring.base()));
                    }
                    if !ring.is_done() && ring.ahead() < ahead && ring.room() >= 4096 {
                        break None;
                    }
                    ring = feed
                        .wake
                        .wait_timeout(ring, Duration::from_millis(250))
                        .map(|(g, _)| g)
                        .unwrap_or_else(|e| e.into_inner().0);
                }
            };
            if let Some((epoch, base)) = base {
                self.epoch = epoch;
                let at = base as f64 / f64::from(self.rate);
                match self.demuxer.seek(at) {
                    Ok(_) => {}
                    Err(_) if self.stopped() => return Ok(()),
                    // The listener has moved again.
                    Err(_) if self.moved() => continue,
                    Err(e) => self.reopen(at, &e.to_string())?,
                }
                self.decoder.reset();
                continue;
            }
            let sample = match self.demuxer.next(&mut buf) {
                Ok(Some(s)) => s,
                Ok(None) => {
                    lock(&feed.ring).finish(self.epoch);
                    feed.notify_window();
                    continue;
                }
                Err(_) if self.stopped() => return Ok(()),
                Err(_) if self.moved() => continue,
                Err(e) => {
                    // What is in the ring plays on meanwhile.
                    let end = lock(&feed.ring).end();
                    self.reopen(end as f64 / f64::from(self.rate), &e.to_string())?;
                    continue;
                }
            };
            let timescale = u64::from(self.demuxer.track().timescale);
            let at = sample.time * u64::from(self.rate) / timescale;
            let pcm = match self.decoder.decode(&buf) {
                Ok(pcm) => {
                    self.bad = 0;
                    pcm
                }
                Err(why) => {
                    self.bad += 1;
                    if self.bad >= BAD_FRAMES {
                        if self.on_device {
                            let end = lock(&feed.ring).end();
                            self.reopen(
                                end as f64 / f64::from(self.rate),
                                "device AAC decode failed",
                            )?;
                            self.bad = 0;
                            continue;
                        }
                        return Err(format!("{} frames would not decode: {why}", self.bad));
                    }
                    continue;
                }
            };
            let mut ring = lock(&feed.ring);
            let mut taken = ring.push(self.epoch, at, pcm);
            let frames = pcm.len() / aac::CHANNELS;
            // A full ring takes part of a frame: wait for room for the rest.
            let shared = self.shared;
            while taken < frames
                && ring.epoch() == self.epoch
                && !shared.stop.load(Ordering::Acquire)
            {
                ring = feed
                    .wake
                    .wait_timeout(ring, Duration::from_millis(250))
                    .map(|(g, _)| g)
                    .unwrap_or_else(|e| e.into_inner().0);
                let rest = &pcm[taken * aac::CHANNELS..];
                taken += ring.push(self.epoch, at + taken as u64, rest);
            }
        }
    }

    /// The stream broke off (`why`): opens it again at `at` seconds. The server may now have
    /// another file for the track, its 360p video; the ring skips the frames it holds already.
    fn reopen(&mut self, at: f64, why: &str) -> Result<(), String> {
        let why = if self.on_device {
            "device stream interrupted"
        } else {
            why
        };
        if self.reopened >= REOPENS || matches!(self.input, Input::File(_)) {
            return Err(why.to_owned());
        }
        // Reserve the final recovery for the server if local reads keep failing.
        if self.on_device && self.reopened + 1 < REOPENS {
            if let Some((demuxer, decoder)) =
                open_device(self.shared, &self.input, Some((self.rate, at)))
            {
                if let Some(duration) = demuxer.duration() {
                    lock(&self.shared.control).duration = Some(duration);
                }
                self.demuxer = demuxer;
                self.decoder = decoder;
                self.reopened += 1;
                diary::note(&format!("device stream resumed at {at:.1} s"));
                return Ok(());
            }
            if self.moved() || self.stopped() {
                return Ok(());
            }
        }
        diary::note(&format!(
            "the stream broke off, opening it again at {at:.1} s: {why}"
        ));
        match self.open_again(at) {
            Ok(()) => {
                self.reopened += 1;
                self.on_device = false;
            }
            // The seek that cut it short goes first, and finds the stream broken still.
            Err(_) if self.moved() => {}
            Err(why) => return Err(why),
        }
        Ok(())
    }

    fn open_again(&mut self, at: f64) -> Result<(), String> {
        let bytes = open_bytes(self.shared, &self.input)?;
        let mut demuxer = Demuxer::open(bytes).map_err(|e| e.to_string())?;
        let track = demuxer.track();
        if track.sample_rate != self.rate {
            // The device plays at the first file's rate: the player opens the track afresh.
            return Err(format!("the track came back at {} Hz", track.sample_rate));
        }
        self.decoder = Aac::new(&track.config)?;
        demuxer.seek(at).map_err(|e| e.to_string())?;
        if let Some(duration) = demuxer.duration() {
            lock(&self.shared.control).duration = Some(duration);
        }
        self.demuxer = demuxer;
        Ok(())
    }
}

/// Decodes a whole file in memory with the same demuxer, decoder and filters as playback: for
/// checks that the music really goes through the equalizer.
#[cfg(test)]
pub fn render_file(bytes: Vec<u8>, mix: &Mix) -> Result<(u32, Vec<f32>), String> {
    let mut demuxer = Demuxer::open(bytes).map_err(|e| e.to_string())?;
    let track = demuxer.track().clone();
    let mut decoder = Aac::new(&track.config)?;
    let mut chain = Chain::new(track.sample_rate, aac::CHANNELS);
    chain.jump(mix);
    let mut out = Vec::new();
    let mut buf = Vec::new();
    while let Some(_s) = demuxer.next(&mut buf).map_err(|e| e.to_string())? {
        let mut pcm = decoder.decode(&buf)?.to_vec();
        chain.process(&mut pcm);
        out.extend(pcm);
    }
    Ok((track.sample_rate, out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread::sleep;

    const RATE: u32 = 48_000;

    /// A feed holding nothing yet, played by Rune's silent output: the same state machine and
    /// render callback as on a real device, paced by the clock.
    fn playing_feed() -> (Arc<Feed>, AudioOutput, u64) {
        let feed = Arc::new(Feed {
            ring: Mutex::new(Ring::new(
                aac::CHANNELS,
                RATE as usize * 2,
                ring::keep_frames(RATE),
            )),
            wake: Condvar::new(),
            chain: Mutex::new(Some(Chain::new(RATE, aac::CHANNELS))),
            mix: Mutex::new(None),
            starved: AtomicBool::new(false),
            dry: AtomicU32::new(0),
            drained: AtomicBool::new(false),
            tap: Tap::default(),
            waker: None,
        });
        let epoch = lock(&feed.ring).reset(0);
        let render = feed.clone();
        let spec = AudioOutputSpec::new(SampleFormat::F32, RATE, aac::CHANNELS as u16)
            .target_latency(DEVICE_LATENCY)
            .on_render(move |out, info| render.render(out, info));
        let output = AudioOutput::open_silent(spec).expect("a silent output");
        (feed, output, epoch)
    }

    fn music(frames: usize) -> Vec<f32> {
        vec![0.1; frames * aac::CHANNELS]
    }

    #[test]
    fn the_time_holds_while_the_music_is_late_and_moves_on_when_it_comes() {
        let (feed, output, epoch) = playing_feed();
        // A third of a second of music, then nothing: the network is late.
        let first = u64::from(RATE) / 3;
        lock(&feed.ring).push(epoch, 0, &music(first as usize));
        output.play();
        sleep(Duration::from_millis(800));
        let heard = output.position().heard_frames();
        assert!(
            heard <= first && heard + u64::from(RATE) / 20 >= first,
            "heard {heard} of {first}"
        );
        assert!(feed.starved.load(Ordering::Acquire));
        sleep(Duration::from_millis(300));
        assert_eq!(output.position().heard_frames(), heard, "the time held");
        // The rest arrives: it plays on from where it stopped.
        lock(&feed.ring).push(epoch, first, &music(first as usize));
        sleep(Duration::from_millis(800));
        let later = output.position().heard_frames();
        assert!(
            later > heard + u64::from(RATE) / 4 && later <= 2 * first,
            "heard {later}"
        );
        assert!(!feed.drained.load(Ordering::Acquire));
        lock(&feed.ring).finish(epoch);
        sleep(Duration::from_millis(100));
        assert!(feed.drained.load(Ordering::Acquire));
    }

    #[test]
    fn a_pause_holds_the_time_and_play_goes_on_from_it() {
        let (feed, output, epoch) = playing_feed();
        lock(&feed.ring).push(epoch, 0, &music(RATE as usize));
        output.play();
        sleep(Duration::from_millis(300));
        output.pause();
        // Rune settles the pause on its worker (the device's unheard frames are rewound): read
        // the position once it has, a fraction of a millisecond from the first reading.
        sleep(Duration::from_millis(50));
        let paused = output.position().heard_frames();
        sleep(Duration::from_millis(300));
        assert_eq!(output.position().heard_frames(), paused);
        output.play();
        sleep(Duration::from_millis(300));
        let after = output.position().heard_frames();
        assert!(
            after > paused + u64::from(RATE) / 10,
            "{paused} then {after}"
        );
    }
    #[test]
    fn the_tap_holds_what_the_device_plays_for_the_analyser() {
        use super::super::spectrum::Analyser;
        let (feed, output, epoch) = playing_feed();
        // Two seconds of a 1 kHz tone, quiet, in both channels.
        let tone: Vec<f32> = (0..RATE as usize * 2)
            .flat_map(|i| {
                let v = 0.01 * (std::f32::consts::TAU * 1000.0 * i as f32 / RATE as f32).sin();
                [v, v]
            })
            .collect();
        lock(&feed.ring).push(epoch, 0, &tone);
        output.play();
        sleep(Duration::from_millis(600));
        let heard = output.position().heard_frames();
        assert!(heard > u64::from(RATE) / 4, "heard {heard}");
        let mut window = vec![0.0; FFT_SIZE];
        assert!(feed.tap.read(heard, &mut window));
        let mut analyser = Analyser::default();
        let bytes = analyser.analyse(&window, 5.0);
        let (bin, level) = bytes
            .iter()
            .enumerate()
            .max_by_key(|(_, b)| **b)
            .expect("a spectrum");
        // 1 kHz is bin 42.7 of 23.4 Hz; the level is what a 0.01 tone gives (about âˆ’54 dB).
        assert!((42..=43).contains(&bin), "peak in bin {bin}");
        assert!((120..=175).contains(level), "level {level}");
        // The pause: the callback stops, and the window holds what was last heard.
        output.pause();
        sleep(Duration::from_millis(100));
        let held = output.position().heard_frames();
        sleep(Duration::from_millis(200));
        assert_eq!(output.position().heard_frames(), held);
    }
}
