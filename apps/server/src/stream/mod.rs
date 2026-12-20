//! Audio: from a video id to bytes a browser can play.
//!
//! - `format` — which stream a listener gets (quality, container). Pure.
//! - `resolver` — where that stream lives on the CDN: a quick address that may
//!   cover only the start of the file, and a slower one for all of it.
//! - `cache` — the track on disk, readable while it downloads. Knows no source.
//! - `priority` — who waits when yt-dlp is busy: a play before work ahead.
//! - `mp4` — the header fix Apple devices need. Pure.
//! - `range` — the `Range` header. Pure.
//!
//! This module ties them together. It is the cache's source: it starts a track
//! from the quick address so playback begins at once, carries on from the
//! whole-file address when that has been found, and makes sure the two are the
//! same file before joining them.

pub mod cache;
pub mod format;
pub mod loudness;
pub mod mp4;
pub mod priority;
pub mod range;
pub mod resolver;

use std::{
    collections::HashMap,
    io,
    panic::AssertUnwindSafe,
    path::Path,
    sync::{Arc, Mutex as StdMutex, OnceLock, PoisonError, Weak},
    time::{Duration, Instant},
};

use futures_util::{FutureExt, stream};
use reqwest::{
    StatusCode,
    header::{CONTENT_LENGTH, CONTENT_RANGE, RANGE},
};
use tokio::{sync::Mutex, task::JoinHandle};

use crate::cache::TtlCache;
use cache::{AudioCache, ByteStream, Handle, Opened, Opener, SourceError};
use format::{Container, Quality, cache_key, cache_keys};
use priority::{Need, Urgency};
use resolver::{AudioResolver, ResolveError, ResolvedAudio, WholeFile};

/// How long the CDN gets to start answering.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
/// How long the quick lookup gets. Past this it is not quick, and the slower
/// one is asked instead.
const QUICK_TIMEOUT: Duration = Duration::from_secs(5);
/// A track whose two addresses turned out to be different files is fetched
/// from the whole-file address alone for this long.
const SLOW_MEMORY: Duration = Duration::from_secs(30 * 60);
/// After two refusals use a known alternative for the last attempt if possible.
const ADDRESS_TRIES: u32 = 3;
/// The wait before asking again after the CDN refused an address, times the
/// refusals so far.
const REFUSAL_PAUSE: Duration = if cfg!(test) {
    Duration::from_millis(5)
} else {
    Duration::from_millis(500)
};
/// A lookup that failed for a reason that may pass is asked once more after
/// this. The listener has most of a minute of the opening in hand by then.
const LOOKUP_PAUSE: Duration = if cfg!(test) {
    Duration::from_millis(5)
} else {
    Duration::from_secs(3)
};

/// The size of one request when a file has to be fetched a piece at a time.
const PIECE: u64 = 1024 * 1024;
/// A quick start that is refused is tried once more at this fraction of its
/// length: the reach is an estimate, and a refusal costs 50 ms.
const SHORTER_START: u64 = 4;

const CDN_UNREACHABLE: &str = "Không tải được âm thanh từ YouTube. Thử lại sau giây lát.";
const SOURCE_CHANGED: &str = "Nguồn âm thanh đổi giữa chừng. Hãy phát lại bài này.";

/// Skip the quick opening for a while. Only the first new download gets
/// the saved address, since a signed address may itself expire or fail.
struct Restart {
    saved: StdMutex<Option<ResolvedAudio>>,
    refusals: u32,
}

type Restarts = Arc<TtlCache<String, Arc<Restart>>>;

pub struct StreamService<R> {
    resolver: Arc<R>,
    cache: Arc<AudioCache>,
    http: reqwest::Client,
    slow: Restarts,
    /// How urgent each running download is, by cache key, so a play can move
    /// up a track that was being fetched ahead. A download's entry lives as
    /// long as its source.
    urgencies: StdMutex<HashMap<String, Weak<Urgency>>>,
}

/// The size of the whole file, from a `Content-Range: bytes a-b/total` header.
fn total_from_content_range(value: &str) -> Option<u64> {
    value.rsplit_once('/')?.1.trim().parse().ok()
}

/// One value from an address's query string.
fn query_value<'a>(url: &'a str, name: &str) -> Option<&'a str> {
    url.split_once('?')?
        .1
        .split('&')
        .find_map(|pair| pair.strip_prefix(name)?.strip_prefix('='))
}

/// Whether two CDN addresses were handed out to different addresses of this
/// server (their `ip` values). An address only serves the one it was issued
/// to, so a server whose requests leave from several would see refusals.
fn issued_apart(one: &ResolvedAudio, other: &ResolvedAudio) -> Option<bool> {
    Some(query_value(&one.url, "ip")? != query_value(&other.url, "ip")?)
}

/// The last byte of the piece that starts at `start`.
fn piece_end(start: u64, piece: u64, total: Option<u64>) -> u64 {
    let end = start.saturating_add(piece.max(1) - 1);
    total.map_or(end, |total| end.min(total.saturating_sub(1)))
}

/// What the CDN said to one request.
enum Answer {
    /// It is sending the bytes asked for.
    Body {
        response: reqwest::Response,
        total: Option<u64>,
    },
    /// The address has expired, or this part of the file is not served from it.
    Refused,
    Unreachable,
}

/// Asks the CDN for the file from `start`, up to `end` or to the end of the file.
async fn ask(
    http: &reqwest::Client,
    audio: &ResolvedAudio,
    start: u64,
    end: Option<u64>,
) -> Answer {
    let range = end.map_or_else(
        || format!("bytes={start}-"),
        |end| format!("bytes={start}-{end}"),
    );
    let mut request = http.get(&audio.url).header(RANGE, range);
    for (name, value) in &audio.headers {
        if !name.eq_ignore_ascii_case("range") && !name.eq_ignore_ascii_case("host") {
            request = request.header(name, value);
        }
    }
    let Ok(Ok(response)) = tokio::time::timeout(CONNECT_TIMEOUT, request.send()).await else {
        return Answer::Unreachable;
    };

    let status = response.status();
    let header = |name| {
        response
            .headers()
            .get(name)
            .and_then(|value: &reqwest::header::HeaderValue| value.to_str().ok())
            .map(str::to_owned)
    };
    let total = match status {
        StatusCode::PARTIAL_CONTENT => header(CONTENT_RANGE)
            .as_deref()
            .and_then(total_from_content_range)
            .or(audio.size),
        // The whole file from the start is as good as a range from zero.
        StatusCode::OK if start == 0 => header(CONTENT_LENGTH)
            .and_then(|raw| raw.parse().ok())
            .or(audio.size),
        StatusCode::FORBIDDEN | StatusCode::GONE | StatusCode::UNAUTHORIZED => {
            return Answer::Refused;
        }
        _ => {
            tracing::warn!(%status, start, "cdn answered unexpectedly");
            return Answer::Unreachable;
        }
    };
    Answer::Body { response, total }
}

/// The file a download has committed to. Once listeners have its opening
/// bytes, everything that follows must come from the same encoding.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Shape {
    total: Option<u64>,
    content_type: String,
    itag: Option<u32>,
    video: bool,
}

impl Shape {
    fn same_encoding(&self, audio: &ResolvedAudio) -> bool {
        self.video == audio.video && self.itag == audio.itag
    }

    /// Whether an address that reports this size and type is the same file.
    /// A size that is not stated cannot contradict.
    fn fits(&self, total: Option<u64>, content_type: &str) -> bool {
        self.content_type == content_type
            && match (self.total, total) {
                (Some(known), Some(offered)) => known == offered,
                _ => true,
            }
    }
}

/// Of two failed lookups, the one worth telling the listener about.
fn prefer(quick: Option<ResolveError>, whole: ResolveError) -> ResolveError {
    match (quick, whole) {
        // "This video cannot be played" is the more useful of two failures.
        (_, whole @ ResolveError::Unplayable(_)) => whole,
        (Some(quick), _) => quick,
        (None, whole) => whole,
    }
}

fn cdn_unreachable(temporary: bool) -> SourceError {
    SourceError {
        message: CDN_UNREACHABLE.into(),
        temporary,
    }
}

/// The lookup of the whole-file address, which runs beside the download.
#[derive(Default)]
enum Lookup {
    #[default]
    NotAsked,
    Running(JoinHandle<Result<WholeFile, ResolveError>>),
    Known(ResolvedAudio),
    /// Kept for the rest of this download once asked again (`Source::whole`):
    /// a lookup costs seconds, and a third rarely answers differently.
    Failed(ResolveError),
}

/// The cache may reopen after a broken or timed-out join. Keep its budget
/// and the alternative across opens of the same download.
#[derive(Default)]
struct Addresses {
    lookup: Lookup,
    refusals: u32,
    alternative: Option<ResolvedAudio>,
    asked_again: bool,
}

/// An open request for part of the file, and what the file is.
struct Answered {
    response: reqwest::Response,
    total: Option<u64>,
    content_type: String,
    duration: Option<f64>,
}

/// Everything one download needs in order to open, and reopen, its source.
struct Source<R> {
    resolver: Arc<R>,
    http: reqwest::Client,
    id: String,
    key: String,
    quality: Quality,
    container: Container,
    slow: Restarts,
    urgency: Arc<Urgency>,
    shape: OnceLock<Shape>,
    /// The quick address, once found. It also names the encoding (`itag`) the
    /// whole-file lookup asks for.
    quick: OnceLock<ResolvedAudio>,
    addresses: Mutex<Addresses>,
    stopped: OnceLock<SourceError>,
}

impl<R: AudioResolver> Source<R> {
    fn new(
        service: &StreamService<R>,
        id: &str,
        quality: Quality,
        container: Container,
        urgency: Arc<Urgency>,
    ) -> Self {
        Self {
            resolver: service.resolver.clone(),
            http: service.http.clone(),
            id: id.to_owned(),
            key: cache_key(id, quality, container),
            quality,
            container,
            slow: service.slow.clone(),
            urgency,
            shape: OnceLock::new(),
            quick: OnceLock::new(),
            addresses: Mutex::default(),
            stopped: OnceLock::new(),
        }
    }

    async fn open(self: &Arc<Self>, offset: u64) -> Result<Opened, SourceError> {
        if let Some(error) = self.stopped.get() {
            return Err(error.clone());
        }
        let started = Instant::now();
        let mut quick_error = None;
        // The quick start is for a file nobody has any of yet.
        if offset == 0 && self.shape.get().is_none() {
            if let Some(restart) = self.slow.get(&self.key) {
                let saved = restart
                    .saved
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .take();
                if let Some(audio) = saved {
                    let mut addresses = self.addresses.lock().await;
                    addresses.lookup = Lookup::Known(audio);
                    addresses.refusals = restart.refusals;
                }
            } else {
                match self.start_quickly().await {
                    Ok(Some(opened)) => {
                        tracing::info!(
                            id = self.id,
                            now = self.urgency.is_now(),
                            ms = started.elapsed().as_millis(),
                            "audio opened from the quick address"
                        );
                        return Ok(opened);
                    }
                    Ok(None) => {}
                    Err(error) => quick_error = Some(error),
                }
            }
        }
        let rest = self.rest(offset, quick_error).await?;
        tracing::info!(
            id = self.id,
            offset,
            now = self.urgency.is_now(),
            ms = started.elapsed().as_millis(),
            "audio opened from the whole-file address"
        );
        Ok(Opened {
            total: rest.total,
            content_type: rest.content_type,
            duration: rest.duration,
            body: body_of(rest.response),
        })
    }

    /// Starts the file from the quick address and sets off the lookup of the
    /// whole-file one. `Ok(None)` when the start has to come from that one too.
    async fn start_quickly(self: &Arc<Self>) -> Result<Option<Opened>, ResolveError> {
        let quick = match self.quick.get() {
            Some(known) => known.clone(),
            None => {
                // rustypipe 0.11.4 unwraps a failed visitor-data request.
                // Keep that failure inside the disposable lookup future, or
                // the cache is left waiting for a download that has exited.
                let lookup = self.resolver.quick(&self.id, self.quality, self.container);
                let guarded = AssertUnwindSafe(lookup).catch_unwind();
                let found = match tokio::time::timeout(QUICK_TIMEOUT, guarded).await {
                    Ok(Ok(result)) => result?,
                    Ok(Err(_)) => {
                        tracing::warn!(
                            id = self.id,
                            "quick resolver panicked; trying the whole file"
                        );
                        return Err(ResolveError::Temporary(CDN_UNREACHABLE.into()));
                    }
                    Err(_) => return Err(ResolveError::Temporary(CDN_UNREACHABLE.into())),
                };
                self.quick.get_or_init(|| found).clone()
            }
        };

        let Some(reach) = quick.covers else {
            // This address serves the whole file: it is the whole-file address.
            let mut addresses = self.addresses.lock().await;
            if matches!(addresses.lookup, Lookup::NotAsked) {
                addresses.lookup = Lookup::Known(quick);
            }
            return Ok(None);
        };
        {
            let mut addresses = self.addresses.lock().await;
            if matches!(addresses.lookup, Lookup::NotAsked) {
                addresses.lookup = Lookup::Running(self.look_up_whole());
            }
        }

        for reach in [reach, reach / SHORTER_START] {
            let end = piece_end(0, reach, quick.size);
            match ask(&self.http, &quick, 0, Some(end)).await {
                Answer::Body { response, total } => {
                    let total = total.or(quick.size);
                    if self.admit(total, &quick).is_err() {
                        return Ok(None);
                    }
                    return Ok(Some(Opened {
                        total,
                        content_type: quick.content_type,
                        duration: quick.duration,
                        body: start_then_rest(self.clone(), response, total),
                    }));
                }
                Answer::Refused => {
                    tracing::debug!(id = self.id, reach, "the quick address refused the start");
                }
                Answer::Unreachable => break,
            }
        }
        Ok(None)
    }

    fn look_up_whole(&self) -> JoinHandle<Result<WholeFile, ResolveError>> {
        let resolver = self.resolver.clone();
        let id = self.id.clone();
        let (quality, container) = (self.quality, self.container);
        let itag = self.quick.get().and_then(|quick| quick.itag);
        let urgency = self.urgency.clone();
        tokio::spawn(async move {
            resolver
                .whole(&id, quality, container, itag, &urgency)
                .await
        })
    }

    /// The whole-file address, waiting for its lookup if that is still running.
    /// A lookup that failed for a reason that may pass is asked once more.
    async fn whole(&self, addresses: &mut Addresses) -> Result<ResolvedAudio, ResolveError> {
        loop {
            // Check again after each lookup. A way set aside after two
            // refusals can sort behind the video for the first time on
            // the very last lookup.
            if addresses.refusals == ADDRESS_TRIES - 1
                && let Some(other) = addresses.alternative.take()
            {
                tracing::info!(id = self.id, way = ?other.way, "trying alternate file after CDN refusals");
                addresses.lookup = Lookup::Known(other);
            }
            // Await by reference so the cache's idle timeout cannot detach a
            // running lookup and start another for the very same bytes.
            let task = match &mut addresses.lookup {
                Lookup::Known(audio) => return Ok(audio.clone()),
                Lookup::Failed(error) => return Err(error.clone()),
                Lookup::Running(task) => task,
                Lookup::NotAsked => {
                    if addresses.refusals > 0 {
                        tokio::time::sleep(REFUSAL_PAUSE * addresses.refusals).await;
                    }
                    addresses.lookup = Lookup::Running(self.look_up_whole());
                    continue;
                }
            };
            let result = task
                .await
                .unwrap_or_else(|_| Err(ResolveError::Temporary(CDN_UNREACHABLE.into())));
            addresses.lookup = Lookup::NotAsked;
            match result {
                Ok(WholeFile { audio, alternative }) => {
                    if alternative.is_some() {
                        addresses.alternative = alternative;
                    }
                    addresses.lookup = Lookup::Known(audio);
                }
                Err(error) => {
                    if let Some(other) = addresses.alternative.take() {
                        addresses.lookup = Lookup::Known(other);
                    } else if matches!(error, ResolveError::Temporary(_)) && !addresses.asked_again
                    {
                        addresses.asked_again = true;
                        tokio::time::sleep(LOOKUP_PAUSE).await;
                    } else {
                        addresses.lookup = Lookup::Failed(error);
                    }
                }
            }
        }
    }

    /// The file from `offset` on, from the whole-file address.
    async fn rest(
        &self,
        offset: u64,
        quick_error: Option<ResolveError>,
    ) -> Result<Answered, SourceError> {
        // An address can have expired or been refused by chance, and a fresh
        // one usually works.
        let mut addresses = self.addresses.lock().await;
        while addresses.refusals < ADDRESS_TRIES {
            let whole = match self.whole(&mut addresses).await {
                Ok(whole) => whole,
                Err(error) => return self.without_whole(offset, quick_error, error).await,
            };
            // A different encoding cannot be appended, even if the two files
            // happen to have the same length and MIME type.
            if self
                .shape
                .get()
                .is_some_and(|shape| !shape.same_encoding(&whole))
            {
                tracing::info!(id = self.id, offset, itag = ?whole.itag, "restarting audio with another encoding");
                return Err(self.restart(Some(whole), addresses.refusals));
            }
            match ask(&self.http, &whole, offset, None).await {
                Answer::Body { response, total } => {
                    self.admit(total, &whole)?;
                    self.resolver.served(&whole);
                    addresses.refusals = 0;
                    return Ok(Answered {
                        response,
                        total,
                        content_type: whole.content_type,
                        duration: whole.duration,
                    });
                }
                Answer::Refused => {
                    // Worth seeing in production: it is how a client whose
                    // addresses need a PO token shows up (songs stop mid-way).
                    tracing::warn!(
                        id = self.id,
                        offset,
                        way = ?whole.way,
                        issued_apart = ?self.quick.get().and_then(|quick| issued_apart(quick, &whole)),
                        "cdn refused the whole-file address"
                    );
                    self.resolver.refused(&whole);
                    addresses.refusals += 1;
                    addresses.lookup = Lookup::NotAsked;
                    if addresses
                        .alternative
                        .as_ref()
                        .is_some_and(|other| other.url == whole.url)
                    {
                        addresses.alternative = None;
                    }
                }
                Answer::Unreachable => return Err(cdn_unreachable(true)),
            }
        }
        Err(self.stopped.get_or_init(|| cdn_unreachable(false)).clone())
    }

    /// There is no whole-file address. The quick one is still worth a try:
    /// some tracks are served from it past its usual reach, a piece at a time.
    /// The download asks again for each piece.
    async fn without_whole(
        &self,
        offset: u64,
        quick_error: Option<ResolveError>,
        error: ResolveError,
    ) -> Result<Answered, SourceError> {
        let Some(quick) = self.quick.get() else {
            return Err(SourceError {
                message: prefer(quick_error, error).message().to_owned(),
                temporary: false,
            });
        };
        let known = self.shape.get().and_then(|shape| shape.total);
        let end = piece_end(offset, PIECE, known.or(quick.size));
        match ask(&self.http, quick, offset, Some(end)).await {
            Answer::Body { response, total } => {
                self.admit(total, quick)?;
                Ok(Answered {
                    response,
                    total,
                    content_type: quick.content_type.clone(),
                    duration: quick.duration,
                })
            }
            // Nothing more will come of this track now: say why the lookup failed.
            Answer::Refused => Err(SourceError {
                message: error.message().to_owned(),
                temporary: false,
            }),
            Answer::Unreachable => Err(cdn_unreachable(true)),
        }
    }

    /// Commits the download to a file on first use; afterwards, refuses an
    /// address that turns out to be a different one.
    fn admit(&self, total: Option<u64>, audio: &ResolvedAudio) -> Result<(), SourceError> {
        let shape = self.shape.get_or_init(|| Shape {
            total,
            content_type: audio.content_type.clone(),
            itag: audio.itag,
            video: audio.video,
        });
        if shape.same_encoding(audio) && shape.fits(total, &audio.content_type) {
            return Ok(());
        }
        tracing::warn!(
            id = self.id,
            started = ?shape,
            offered_total = ?total,
            offered_type = audio.content_type,
            "the two addresses for this track are different files"
        );
        Err(self.restart(None, 0))
    }

    fn restart(&self, audio: Option<ResolvedAudio>, refusals: u32) -> SourceError {
        self.slow.insert(
            self.key.clone(),
            Arc::new(Restart {
                saved: StdMutex::new(audio),
                refusals,
            }),
        );
        self.stopped
            .get_or_init(|| SourceError {
                message: SOURCE_CHANGED.into(),
                temporary: false,
            })
            .clone()
    }
}

fn body_of(response: reqwest::Response) -> ByteStream {
    Box::pin(stream::unfold(Some(response), |response| async move {
        let mut response = response?;
        match response.chunk().await {
            Ok(Some(chunk)) => Some((Ok(chunk), Some(response))),
            Ok(None) => None,
            Err(error) => Some((Err(io::Error::other(error)), None)),
        }
    }))
}

/// Where a download that began from the quick address has got to.
enum Stage<R> {
    /// Reading the opening of the file from the quick address.
    Start {
        response: reqwest::Response,
        source: Arc<Source<R>>,
        sent: u64,
        total: Option<u64>,
    },
    /// Reading the rest from the whole-file address.
    Rest(reqwest::Response),
}

/// The opening of the file from the quick address, then the rest of it from
/// the whole-file one, as a single run of bytes.
fn start_then_rest<R: AudioResolver>(
    source: Arc<Source<R>>,
    response: reqwest::Response,
    total: Option<u64>,
) -> ByteStream {
    let first = Stage::Start {
        response,
        source,
        sent: 0,
        total,
    };
    Box::pin(stream::unfold(Some(first), |stage| async move {
        let mut stage = stage?;
        loop {
            stage = match stage {
                Stage::Rest(mut response) => {
                    return match response.chunk().await {
                        Ok(Some(chunk)) => Some((Ok(chunk), Some(Stage::Rest(response)))),
                        Ok(None) => None,
                        Err(error) => Some((Err(io::Error::other(error)), None)),
                    };
                }
                Stage::Start {
                    mut response,
                    source,
                    sent,
                    total,
                } => match response.chunk().await {
                    Ok(Some(chunk)) => {
                        let sent = sent + chunk.len() as u64;
                        let next = Stage::Start {
                            response,
                            source,
                            sent,
                            total,
                        };
                        return Some((Ok(chunk), Some(next)));
                    }
                    Err(error) => return Some((Err(io::Error::other(error)), None)),
                    // A file shorter than the quick address reaches is done here.
                    Ok(None) if total.is_some_and(|total| sent >= total) => return None,
                    Ok(None) => {
                        let joining = Instant::now();
                        match source.rest(sent, None).await {
                            Ok(rest) => {
                                // Beside the refusals, so the logs say how often a join works.
                                tracing::info!(
                                    id = source.id,
                                    offset = sent,
                                    ms = joining.elapsed().as_millis(),
                                    "audio carried on from the whole-file address"
                                );
                                Stage::Rest(rest.response)
                            }
                            Err(error) => {
                                return Some((Err(io::Error::other(error.message)), None));
                            }
                        }
                    }
                },
            };
        }
    }))
}

impl<R: AudioResolver> StreamService<R> {
    pub fn new(resolver: Arc<R>, cache_dir: &Path, max_bytes: u64) -> Result<Self, String> {
        let cache = AudioCache::load(cache_dir.to_path_buf(), max_bytes)
            .map_err(|error| format!("audio cache at {}: {error}", cache_dir.display()))?;
        let (bytes, tracks) = cache.usage();
        tracing::info!(
            dir = %cache_dir.display(),
            tracks,
            megabytes = bytes / (1024 * 1024),
            "audio cache ready"
        );
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .build()
            .map_err(|error| error.to_string())?;
        Ok(Self {
            resolver,
            cache,
            http,
            slow: Arc::new(TtlCache::new(SLOW_MEMORY, 512)),
            urgencies: StdMutex::new(HashMap::new()),
        })
    }

    /// The track if it is already on disk or downloading, and the key of the
    /// copy that has it.
    fn find(&self, id: &str, quality: Quality, container: Container) -> Option<(String, Handle)> {
        cache_keys(id, quality, container)
            .into_iter()
            .find_map(|key| self.cache.peek(&key).map(|handle| (key, handle)))
    }

    /// The track if it is already on disk or downloading.
    pub fn peek(&self, id: &str, quality: Quality, container: Container) -> Option<Handle> {
        self.find(id, quality, container).map(|(_, handle)| handle)
    }

    /// The track, starting its download if need be. `Err` is the reason a very
    /// recent attempt failed. `need` says whether a listener is waiting for it.
    pub fn open(
        &self,
        id: &str,
        quality: Quality,
        container: Container,
        need: Need,
    ) -> Result<Handle, String> {
        let (key, handle) = match self.find(id, quality, container) {
            Some(found) => found,
            None => {
                let key = cache_key(id, quality, container);
                // A recent failure is the answer, unless it was the two addresses
                // differing: the next download takes the file from one, so may work.
                if let Some(reason) = self.cache.failure(&key)
                    && reason != SOURCE_CHANGED
                {
                    return Err(reason);
                }
                let handle = self.cache.open(&key, || {
                    let urgency = Urgency::new(need);
                    self.track_urgency(&key, &urgency);
                    let source = Arc::new(Source::new(self, id, quality, container, urgency));
                    let opener: Opener = Box::new(move |offset| {
                        let source = source.clone();
                        Box::pin(async move { source.open(offset).await })
                    });
                    opener
                });
                (key, handle)
            }
        };
        // A download someone else began ahead, which a listener now waits for.
        if need == Need::Now && matches!(handle, Handle::Ingest(_)) {
            self.raise(&key);
        }
        Ok(handle)
    }

    fn track_urgency(&self, key: &str, urgency: &Arc<Urgency>) {
        let mut urgencies = self
            .urgencies
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        urgencies.retain(|_, running| running.strong_count() > 0);
        urgencies.insert(key.to_owned(), Arc::downgrade(urgency));
    }

    fn raise(&self, key: &str) {
        let urgency = self
            .urgencies
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(key)
            .and_then(Weak::upgrade);
        if let Some(urgency) = urgency
            && !urgency.is_now()
        {
            tracing::info!(key, "a track fetched ahead is now playing; moving it up");
            urgency.raise();
        }
    }

    /// The cache's figures, for the admin dashboard.
    pub fn figures(&self) -> cache::CacheFigures {
        self.cache.figures()
    }

    pub fn resolver(&self) -> &R {
        &self.resolver
    }
}

#[cfg(test)]
mod tests {
    use std::{
        collections::VecDeque,
        net::SocketAddr,
        sync::{
            Mutex as StdMutex,
            atomic::{AtomicUsize, Ordering},
        },
    };

    use axum::{
        Router,
        body::Body,
        extract::{Path as UrlPath, State},
        http::{HeaderMap, Response as HttpResponse},
        routing::get,
    };
    use futures_util::StreamExt;

    use super::*;
    use range::{RangeRequest, parse_range};

    /// How far the fake quick address reaches.
    const REACH: u64 = 1000;

    fn track() -> Vec<u8> {
        (0..5000u32).map(|n| (n % 251) as u8).collect()
    }

    fn other_track() -> Vec<u8> {
        (0..6200u32).map(|n| (n % 13) as u8).collect()
    }

    #[derive(Clone, Default)]
    struct Cdn {
        /// Requests still to be refused at `/expiring`.
        refusals: Arc<AtomicUsize>,
        /// Every request seen, as "path range".
        seen: Arc<StdMutex<Vec<String>>>,
    }

    fn refuse() -> HttpResponse<Body> {
        HttpResponse::builder()
            .status(403)
            .body(Body::empty())
            .unwrap()
    }

    /// A stand-in for YouTube's CDN:
    /// - `/quick` serves the track, but nothing past `REACH`;
    /// - `/open` and `/whole` serve all of it;
    /// - `/other` serves a different file;
    /// - `/expiring` refuses a set number of requests, then serves the track;
    /// - `/gone` refuses everything.
    async fn serve(
        State(cdn): State<Cdn>,
        UrlPath(name): UrlPath<String>,
        headers: HeaderMap,
    ) -> HttpResponse<Body> {
        let range = headers
            .get("range")
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        cdn.seen
            .lock()
            .unwrap()
            .push(format!("{name} {}", range.as_deref().unwrap_or("-")));

        let data = if name == "other" {
            other_track()
        } else {
            track()
        };
        let total = data.len() as u64;
        let (start, end) = match parse_range(range.as_deref(), total) {
            RangeRequest::Bytes { start, end } => (start, end),
            _ => (0, total - 1),
        };
        let open_ended = range.as_deref().is_some_and(|raw| raw.ends_with('-'));
        match name.as_str() {
            "quick" if open_ended || end >= REACH => return refuse(),
            "gone" => return refuse(),
            "expiring" => {
                let left = cdn.refusals.load(Ordering::SeqCst);
                if left > 0 {
                    cdn.refusals.store(left - 1, Ordering::SeqCst);
                    return refuse();
                }
            }
            _ => {}
        }
        let slice = data[usize::try_from(start).unwrap()..=usize::try_from(end).unwrap()].to_vec();
        HttpResponse::builder()
            .status(206)
            .header("content-range", format!("bytes {start}-{end}/{total}"))
            .body(Body::from(slice))
            .unwrap()
    }

    async fn cdn() -> (SocketAddr, Cdn) {
        let state = Cdn::default();
        let app = Router::new()
            .route("/{name}", get(serve))
            .with_state(state.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        (address, state)
    }

    fn address(cdn: SocketAddr, name: &str, covers: Option<u64>, itag: u32) -> ResolvedAudio {
        ResolvedAudio {
            url: format!("http://{cdn}/{name}"),
            content_type: "audio/webm".into(),
            size: None,
            duration: Some(120.0),
            headers: Vec::new(),
            itag: Some(itag),
            covers,
            way: Some(0),
            video: false,
        }
    }

    const BLOCKED: &str = "blocked";

    fn blocked() -> ResolveError {
        ResolveError::Temporary(BLOCKED.into())
    }

    /// A resolver that answers from a script.
    struct Scripted {
        quick: Result<ResolvedAudio, ResolveError>,
        /// One answer per whole-file lookup, in order; the last is repeated.
        whole: StdMutex<VecDeque<Result<ResolvedAudio, ResolveError>>>,
        alternative: StdMutex<Option<ResolvedAudio>>,
        /// The itag each whole-file lookup asked for.
        asked: StdMutex<Vec<Option<u32>>>,
        /// The addresses the CDN refused, as reported back.
        refused: StdMutex<Vec<Option<usize>>>,
        /// The addresses the CDN served, as reported back.
        served: AtomicUsize,
    }

    impl Scripted {
        fn new(
            quick: Result<ResolvedAudio, ResolveError>,
            whole: Vec<Result<ResolvedAudio, ResolveError>>,
        ) -> Arc<Self> {
            Arc::new(Self {
                quick,
                whole: StdMutex::new(whole.into()),
                alternative: StdMutex::new(None),
                asked: StdMutex::new(Vec::new()),
                refused: StdMutex::new(Vec::new()),
                served: AtomicUsize::new(0),
            })
        }
    }

    impl AudioResolver for Scripted {
        async fn quick(
            &self,
            id: &str,
            _quality: Quality,
            _container: Container,
        ) -> Result<ResolvedAudio, ResolveError> {
            assert_ne!(id, "panic", "visitor data request failed");
            self.quick.clone()
        }

        async fn whole(
            &self,
            _id: &str,
            _quality: Quality,
            _container: Container,
            itag: Option<u32>,
            _urgency: &Urgency,
        ) -> Result<WholeFile, ResolveError> {
            self.asked.lock().unwrap().push(itag);
            let mut answers = self.whole.lock().unwrap();
            let audio = if answers.len() > 1 {
                answers.pop_front().unwrap()
            } else {
                answers.front().cloned().unwrap()
            }?;
            Ok(WholeFile {
                audio,
                alternative: self.alternative.lock().unwrap().take(),
            })
        }

        fn refused(&self, audio: &ResolvedAudio) {
            self.refused.lock().unwrap().push(audio.way);
        }

        fn served(&self, _audio: &ResolvedAudio) {
            self.served.fetch_add(1, Ordering::SeqCst);
        }
    }

    fn source(resolver: Arc<Scripted>, slow: Restarts) -> Arc<Source<Scripted>> {
        Arc::new(Source {
            resolver,
            http: reqwest::Client::new(),
            id: "abc".into(),
            key: "best_abc".into(),
            quality: Quality::Best,
            container: Container::Any,
            slow,
            urgency: Urgency::new(Need::Now),
            shape: OnceLock::new(),
            quick: OnceLock::new(),
            addresses: Mutex::default(),
            stopped: OnceLock::new(),
        })
    }

    fn no_memory() -> Restarts {
        Arc::new(TtlCache::new(SLOW_MEMORY, 8))
    }

    /// Reads a body to its end: the bytes, and the error that cut it short.
    async fn drain(mut body: ByteStream) -> (Vec<u8>, Option<String>) {
        let mut bytes = Vec::new();
        while let Some(chunk) = body.next().await {
            match chunk {
                Ok(chunk) => bytes.extend_from_slice(&chunk),
                Err(error) => return (bytes, Some(error.to_string())),
            }
        }
        (bytes, None)
    }

    #[tokio::test]
    async fn starts_from_the_quick_address_and_finishes_from_the_whole_one() {
        let (at, cdn) = cdn().await;
        let resolver = Scripted::new(
            Ok(address(at, "quick", Some(REACH), 251)),
            vec![Ok(address(at, "whole", None, 251))],
        );
        let source = source(resolver.clone(), no_memory());

        let opened = source.open(0).await.unwrap();
        assert_eq!(opened.total, Some(5000));
        assert_eq!(opened.content_type, "audio/webm");
        let (bytes, error) = drain(opened.body).await;
        assert_eq!(error, None);
        assert_eq!(bytes, track());

        // The whole-file lookup was asked for the encoding already being played…
        assert_eq!(*resolver.asked.lock().unwrap(), vec![Some(251)]);
        // …and the CDN was asked for each part once, from the right address.
        assert_eq!(
            *cdn.seen.lock().unwrap(),
            vec!["quick bytes=0-999", "whole bytes=1000-"]
        );
    }

    #[tokio::test]
    async fn a_refused_start_comes_from_the_whole_file_address_instead() {
        let (at, cdn) = cdn().await;
        let resolver = Scripted::new(
            Ok(address(at, "gone", Some(REACH), 251)),
            vec![Ok(address(at, "whole", None, 251))],
        );
        let opened = source(resolver, no_memory()).open(0).await.unwrap();
        let (bytes, error) = drain(opened.body).await;
        assert_eq!(error, None);
        assert_eq!(bytes, track());
        // A shorter start was tried before giving the quick address up.
        assert_eq!(
            *cdn.seen.lock().unwrap(),
            vec!["gone bytes=0-999", "gone bytes=0-249", "whole bytes=0-"]
        );
    }

    #[tokio::test]
    async fn a_start_that_reaches_too_far_is_tried_again_shorter() {
        let (at, cdn) = cdn().await;
        // The resolver expects four times what this track's address serves.
        let resolver = Scripted::new(
            Ok(address(at, "quick", Some(4 * REACH), 251)),
            vec![Ok(address(at, "whole", None, 251))],
        );
        let opened = source(resolver, no_memory()).open(0).await.unwrap();
        let (bytes, error) = drain(opened.body).await;
        assert_eq!(error, None);
        assert_eq!(bytes, track());
        assert_eq!(
            *cdn.seen.lock().unwrap(),
            vec![
                "quick bytes=0-3999",
                "quick bytes=0-999",
                "whole bytes=1000-"
            ]
        );
    }

    #[tokio::test]
    async fn without_a_quick_address_the_whole_file_one_serves_everything() {
        let (at, _) = cdn().await;
        let resolver = Scripted::new(Err(blocked()), vec![Ok(address(at, "whole", None, 140))]);
        let opened = source(resolver.clone(), no_memory()).open(0).await.unwrap();
        assert_eq!(drain(opened.body).await.0, track());
        // Nothing was being played yet, so no encoding was asked for.
        assert_eq!(*resolver.asked.lock().unwrap(), vec![None]);
    }

    #[tokio::test]
    async fn a_quick_address_that_serves_everything_needs_no_second_lookup() {
        let (at, cdn) = cdn().await;
        let resolver = Scripted::new(Ok(address(at, "open", None, 251)), vec![Err(blocked())]);
        let opened = source(resolver.clone(), no_memory()).open(0).await.unwrap();
        assert_eq!(drain(opened.body).await.0, track());
        assert!(resolver.asked.lock().unwrap().is_empty());
        assert_eq!(*cdn.seen.lock().unwrap(), vec!["open bytes=0-"]);
    }

    #[tokio::test]
    async fn resumes_from_the_whole_file_address() {
        let (at, _) = cdn().await;
        let resolver = Scripted::new(
            Ok(address(at, "quick", Some(REACH), 251)),
            vec![Ok(address(at, "whole", None, 251))],
        );
        let source = source(resolver, no_memory());
        // A download that broke off 400 bytes in asks again from there.
        drop(source.open(0).await.unwrap());
        let opened = source.open(400).await.unwrap();
        assert_eq!(opened.total, Some(5000));
        assert_eq!(drain(opened.body).await.0, track()[400..]);
    }

    #[tokio::test]
    async fn never_joins_two_different_files() {
        let (at, _) = cdn().await;
        let slow = no_memory();
        let resolver = Scripted::new(
            Ok(address(at, "quick", Some(REACH), 251)),
            vec![Ok(address(at, "other", None, 140))],
        );
        let first = source(resolver.clone(), slow.clone());
        let opened = first.open(0).await.unwrap();
        let (bytes, error) = drain(opened.body).await;
        // The start arrived, then the download stopped rather than splice.
        assert_eq!(bytes, track()[..1000]);
        assert_eq!(error.as_deref(), Some(SOURCE_CHANGED));
        // Asked to carry on, it says the same, and that retrying will not help.
        let again = first.open(1000).await.err().unwrap();
        assert_eq!(again.message, SOURCE_CHANGED);
        assert!(!again.temporary);

        // The next download of this track takes one file from one address.
        let second = source(resolver, slow);
        let opened = second.open(0).await.unwrap();
        assert_eq!(opened.total, Some(6200));
        let (bytes, error) = drain(opened.body).await;
        assert_eq!(error, None);
        assert_eq!(bytes, other_track());
    }

    #[tokio::test]
    async fn asks_for_a_fresh_address_when_the_cdn_refuses_one() {
        let (at, cdn) = cdn().await;
        cdn.refusals.store(1, Ordering::SeqCst);
        let resolver = Scripted::new(Err(blocked()), vec![Ok(address(at, "expiring", None, 251))]);
        let opened = source(resolver.clone(), no_memory()).open(0).await.unwrap();
        assert_eq!(drain(opened.body).await.0, track());
        assert_eq!(resolver.asked.lock().unwrap().len(), 2);
        // Told of both, so a way refused again and again can be set aside,
        // and one that works is kept.
        assert_eq!(*resolver.refused.lock().unwrap(), [Some(0)]);
        assert_eq!(resolver.served.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn three_addresses_are_tried_before_the_cdns_refusals_are_final() {
        let (at, cdn) = cdn().await;
        cdn.refusals.store(2, Ordering::SeqCst);
        let resolver = Scripted::new(
            Ok(address(at, "quick", Some(REACH), 251)),
            vec![Ok(address(at, "expiring", None, 251))],
        );
        let opened = source(resolver.clone(), no_memory()).open(0).await.unwrap();
        let (bytes, error) = drain(opened.body).await;
        assert_eq!((bytes, error), (track(), None));
        assert_eq!(resolver.asked.lock().unwrap().len(), 3);
        assert_eq!(*resolver.refused.lock().unwrap(), [Some(0), Some(0)]);
    }

    #[tokio::test]
    async fn a_panicking_quick_lookup_does_not_strand_the_download() {
        let (at, _) = cdn().await;
        let resolver = Scripted::new(Err(blocked()), vec![Ok(address(at, "whole", None, 140))]);
        let service = service(resolver, "quick-panic");
        let handle = service
            .open("panic", Quality::Best, Container::Any, Need::Now)
            .unwrap();
        let result = tokio::time::timeout(Duration::from_secs(3), drain(handle.read(0, None)))
            .await
            .unwrap();
        assert_eq!(result, (track(), None));
    }

    #[tokio::test]
    async fn the_last_lookup_can_be_the_first_to_offer_an_alternative() {
        let (at, cdn) = cdn().await;
        let resolver = Scripted::new(Err(blocked()), vec![Ok(address(at, "gone", None, 251))]);
        let source = source(resolver.clone(), no_memory());
        source.addresses.lock().await.refusals = 2;
        *resolver.alternative.lock().unwrap() = Some(address(at, "other", None, 140));
        let opened = source.open(0).await.unwrap();
        assert_eq!(drain(opened.body).await, (other_track(), None));
        assert_eq!(*cdn.seen.lock().unwrap(), ["other bytes=0-"]);
    }

    #[tokio::test]
    async fn a_refused_join_restarts_with_the_video_from_the_first_lookup() {
        let (at, cdn) = cdn().await;
        let resolver = Scripted::new(
            Ok(address(at, "quick", Some(REACH), 140)),
            vec![Ok(address(at, "gone", None, 140))],
        );
        let mut other = address(at, "other", None, 18);
        other.video = true;
        other.content_type = "audio/mp4".into();
        *resolver.alternative.lock().unwrap() = Some(other);
        let service = service(resolver.clone(), "alternate");
        let open = || {
            service
                .open("abc", Quality::Best, Container::M4a, Need::Now)
                .unwrap()
        };
        let (bytes, error) = drain(open().read(0, None)).await;
        assert_eq!(bytes, track()[..1000]);
        assert_eq!(error.as_deref(), Some(SOURCE_CHANGED));

        // The second lookup offered only the refused file. The player's
        // recovery still has the first lookup's video, with no new lookup.
        let second = open();
        assert_eq!(second.meta().await.unwrap().content_type, "audio/mp4");
        assert_eq!(drain(second.read(0, None)).await, (other_track(), None));
        assert_eq!(*resolver.asked.lock().unwrap(), [Some(140), Some(140)]);
        assert_eq!(
            *cdn.seen.lock().unwrap(),
            [
                "quick bytes=0-999",
                "gone bytes=1000-",
                "gone bytes=1000-",
                "other bytes=0-"
            ]
        );
    }

    #[tokio::test]
    async fn a_refused_alternative_does_not_start_another_round() {
        let (at, cdn) = cdn().await;
        let resolver = Scripted::new(
            Ok(address(at, "quick", Some(REACH), 251)),
            vec![Ok(address(at, "gone", None, 251))],
        );
        let mut other = address(at, "gone", None, 18);
        other.url.push_str("?alternative");
        other.video = true;
        *resolver.alternative.lock().unwrap() = Some(other);
        let service = service(resolver.clone(), "alternate-gone");
        let open = || service.open("abc", Quality::Best, Container::Any, Need::Now);
        let (_, error) = drain(open().unwrap().read(0, None)).await;
        assert_eq!(error.as_deref(), Some(SOURCE_CHANGED));
        assert_eq!(
            open().unwrap().meta().await.err().as_deref(),
            Some(CDN_UNREACHABLE)
        );
        assert_eq!(open().err().as_deref(), Some(CDN_UNREACHABLE));
        assert_eq!(cdn.seen.lock().unwrap().len(), 4);
        assert_eq!(resolver.asked.lock().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn the_cache_cannot_double_the_join_refusal_budget() {
        let (at, _) = cdn().await;
        let resolver = Scripted::new(
            Ok(address(at, "quick", Some(REACH), 251)),
            vec![Ok(address(at, "gone", None, 251))],
        );
        let service = service(resolver.clone(), "join-refused");
        let open = || service.open("abc", Quality::Best, Container::Any, Need::Now);
        let (bytes, error) = drain(open().unwrap().read(0, None)).await;
        assert_eq!(bytes, track()[..1000]);
        assert_eq!(error.as_deref(), Some(CDN_UNREACHABLE));
        assert_eq!(open().err().as_deref(), Some(CDN_UNREACHABLE));
        assert_eq!(resolver.asked.lock().unwrap().len(), 3);
    }

    #[tokio::test]
    async fn without_an_opening_the_alternative_can_play_immediately() {
        let (at, _) = cdn().await;
        let resolver = Scripted::new(Err(blocked()), vec![Ok(address(at, "gone", None, 251))]);
        *resolver.alternative.lock().unwrap() = Some(address(at, "other", None, 140));
        let opened = source(resolver.clone(), no_memory()).open(0).await.unwrap();
        assert_eq!(drain(opened.body).await, (other_track(), None));
        assert_eq!(*resolver.asked.lock().unwrap(), [None, None]);
    }

    #[tokio::test]
    async fn gives_up_when_fresh_addresses_are_refused_too() {
        let (at, _) = cdn().await;
        let resolver = Scripted::new(Err(blocked()), vec![Ok(address(at, "gone", None, 251))]);
        let error = source(resolver.clone(), no_memory())
            .open(0)
            .await
            .err()
            .unwrap();
        assert_eq!(error.message, CDN_UNREACHABLE);
        assert!(!error.temporary);
        assert_eq!(resolver.asked.lock().unwrap().len(), 3);
        assert_eq!(resolver.served.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn a_lookup_that_failed_for_a_passing_reason_is_asked_once_more() {
        let (at, _) = cdn().await;
        let resolver = Scripted::new(
            Ok(address(at, "quick", Some(REACH), 251)),
            vec![Err(blocked()), Ok(address(at, "whole", None, 251))],
        );
        let opened = source(resolver.clone(), no_memory()).open(0).await.unwrap();
        let (bytes, error) = drain(opened.body).await;
        // The listener heard the whole track, not the opening and silence.
        assert_eq!((bytes, error), (track(), None));
        assert_eq!(*resolver.asked.lock().unwrap(), [Some(251), Some(251)]);
    }

    #[tokio::test]
    async fn a_lookup_is_asked_again_once_per_download_and_not_for_a_lost_video() {
        let (at, _) = cdn().await;
        let resolver = Scripted::new(
            Ok(address(at, "quick", Some(REACH), 251)),
            vec![Err(blocked())],
        );
        let download = source(resolver.clone(), no_memory());
        drain(download.open(0).await.unwrap().body).await;
        assert!(download.open(1000).await.is_err());
        assert_eq!(resolver.asked.lock().unwrap().len(), 2);

        let gone = Scripted::new(
            Ok(address(at, "quick", Some(REACH), 251)),
            vec![Err(ResolveError::Unplayable("gone".into()))],
        );
        let (_, error) = drain(
            source(gone.clone(), no_memory())
                .open(0)
                .await
                .unwrap()
                .body,
        )
        .await;
        assert_eq!(error.as_deref(), Some("gone"));
        assert_eq!(gone.asked.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn without_a_whole_file_address_an_unrestricted_track_comes_in_pieces() {
        let (at, cdn) = cdn().await;
        // The address reaches 1000 bytes as far as anyone knows, but this
        // track is served past that.
        let resolver = Scripted::new(
            Ok(address(at, "open", Some(REACH), 251)),
            vec![Err(blocked())],
        );
        let source = source(resolver.clone(), no_memory());
        let mut bytes = Vec::new();
        let mut opens = 0;
        // The download asks again from where each answer ended.
        while bytes.len() < 5000 {
            opens += 1;
            let opened = source.open(bytes.len() as u64).await.unwrap();
            let (piece, error) = drain(opened.body).await;
            assert_eq!(error, None);
            assert!(!piece.is_empty());
            bytes.extend_from_slice(&piece);
        }
        assert_eq!(bytes, track());
        // The start and the piece after it came in one go; a piece here is
        // larger than what is left of this small file.
        assert_eq!(opens, 1);
        assert_eq!(
            *cdn.seen.lock().unwrap(),
            vec!["open bytes=0-999", "open bytes=1000-4999"]
        );
        // The failed lookup was asked again once, and not for every piece.
        assert_eq!(resolver.asked.lock().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn a_restricted_track_without_a_whole_file_address_stops_with_the_reason() {
        let (at, _) = cdn().await;
        let resolver = Scripted::new(
            Ok(address(at, "quick", Some(REACH), 251)),
            vec![Err(blocked())],
        );
        let source = source(resolver, no_memory());
        let opened = source.open(0).await.unwrap();
        let (bytes, error) = drain(opened.body).await;
        assert_eq!(bytes, track()[..1000]);
        assert_eq!(error.as_deref(), Some(BLOCKED));
        let again = source.open(1000).await.err().unwrap();
        assert_eq!(again.message, BLOCKED);
        assert!(!again.temporary);
    }

    #[tokio::test]
    async fn says_which_failure_matters_when_both_lookups_fail() {
        let unplayable = ResolveError::Unplayable("gone".into());
        let both = Scripted::new(Err(blocked()), vec![Err(unplayable.clone())]);
        let error = source(both, no_memory()).open(0).await.err().unwrap();
        assert_eq!(error.message, "gone");
        assert!(!error.temporary);

        assert_eq!(prefer(Some(unplayable.clone()), blocked()), unplayable);
        assert_eq!(prefer(None, blocked()), blocked());
        assert_eq!(
            prefer(Some(blocked()), ResolveError::Temporary("later".into())),
            blocked()
        );
    }

    fn service(resolver: Arc<Scripted>, name: &str) -> StreamService<Scripted> {
        let dir =
            std::env::temp_dir().join(format!("musify-stream-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        StreamService::new(resolver, &dir, 64 * 1024 * 1024).unwrap()
    }

    fn is_now(service: &StreamService<Scripted>, key: &str) -> Option<bool> {
        let urgency = service.urgencies.lock().unwrap().get(key)?.upgrade()?;
        Some(urgency.is_now())
    }

    #[tokio::test]
    async fn a_play_moves_up_a_track_that_was_being_fetched_ahead() {
        let (at, _cdn) = cdn().await;
        let resolver = Scripted::new(Err(blocked()), vec![Ok(address(at, "whole", None, 251))]);
        let service = service(resolver, "raise");

        let ahead = service
            .open("abc", Quality::Best, Container::Any, Need::Ahead)
            .unwrap();
        assert!(matches!(ahead, Handle::Ingest(_)));
        assert_eq!(is_now(&service, "best_abc"), Some(false));

        // The same download, now with a listener waiting for it.
        let now = service
            .open("abc", Quality::Best, Container::Any, Need::Now)
            .unwrap();
        assert!(matches!(now, Handle::Ingest(_)));
        assert_eq!(is_now(&service, "best_abc"), Some(true));
        let (bytes, error) = drain(now.read(0, None)).await;
        assert_eq!((bytes, error), (track(), None));
    }

    #[tokio::test]
    async fn the_copy_made_for_apple_serves_a_listener_who_takes_anything() {
        let (at, cdn) = cdn().await;
        // An address that serves the whole file, so the download is one request.
        let resolver = Scripted::new(Ok(address(at, "whole", None, 140)), vec![Err(blocked())]);
        let service = service(resolver, "apple");

        let apple = service
            .open("abc", Quality::Best, Container::M4a, Need::Now)
            .unwrap();
        let (bytes, _) = drain(apple.read(0, None)).await;
        assert_eq!(bytes, track());
        for _ in 0..200 {
            if matches!(
                service.peek("abc", Quality::Best, Container::M4a),
                Some(Handle::Entry(_))
            ) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }

        let any = service
            .open("abc", Quality::Best, Container::Any, Need::Now)
            .unwrap();
        assert!(matches!(any, Handle::Entry(_)));
        assert_eq!(drain(any.read(0, None)).await.0, track());
        assert_eq!(cdn.seen.lock().unwrap().len(), 1, "fetched once");
        // Not the other way: an Apple device is not given a copy that may be Opus.
        service
            .open("def", Quality::Best, Container::Any, Need::Now)
            .unwrap();
        assert!(service.peek("def", Quality::Best, Container::M4a).is_none());
    }

    #[tokio::test]
    async fn a_failed_download_is_the_answer_for_a_while_without_asking_again() {
        let resolver = Scripted::new(Err(blocked()), vec![Err(blocked())]);
        let service = service(resolver.clone(), "remembered");
        let first = service
            .open("abc", Quality::Best, Container::Any, Need::Now)
            .unwrap();
        assert_eq!(first.meta().await.err().as_deref(), Some(BLOCKED));
        let asked = resolver.asked.lock().unwrap().len();

        // The browser's own retry, then the player asking why: both answered
        // at once with the reason, and YouTube is not asked again.
        for need in [Need::Now, Need::Ahead] {
            let again = service.open("abc", Quality::Best, Container::Any, need);
            assert_eq!(again.err().as_deref(), Some(BLOCKED));
        }
        assert_eq!(resolver.asked.lock().unwrap().len(), asked);
    }

    #[tokio::test]
    async fn a_track_whose_addresses_differed_is_tried_again_at_once() {
        let (at, _) = cdn().await;
        let resolver = Scripted::new(
            Ok(address(at, "quick", Some(REACH), 251)),
            vec![Ok(address(at, "other", None, 140))],
        );
        let service = service(resolver, "differed");
        let first = service
            .open("abc", Quality::Best, Container::Any, Need::Now)
            .unwrap();
        let (bytes, error) = drain(first.read(0, None)).await;
        assert_eq!(bytes, track()[..1000]);
        assert!(error.is_some());

        // The player's recovery: the next download takes one file from one
        // address, and it is not turned away by the failure just now.
        let second = service
            .open("abc", Quality::Best, Container::Any, Need::Now)
            .unwrap();
        let (bytes, error) = drain(second.read(0, None)).await;
        assert_eq!((bytes, error), (other_track(), None));
    }

    #[test]
    fn tells_whether_two_addresses_were_issued_to_the_same_server_address() {
        let audio = |url: &str| ResolvedAudio {
            url: url.into(),
            content_type: "audio/webm".into(),
            size: None,
            duration: None,
            headers: Vec::new(),
            itag: Some(251),
            covers: None,
            way: None,
            video: false,
        };
        let one = audio("https://rr1.googlevideo.com/videoplayback?expire=1&ip=203.0.113.7&id=o");
        let same = audio("https://rr4.googlevideo.com/videoplayback?ip=203.0.113.7&itag=251");
        let other = audio("https://rr4.googlevideo.com/videoplayback?itag=251&ip=198.51.100.2");
        let unsaid = audio("https://rr4.googlevideo.com/videoplayback?itag=251&vip=1");
        assert_eq!(issued_apart(&one, &same), Some(false));
        assert_eq!(issued_apart(&one, &other), Some(true));
        assert_eq!(issued_apart(&one, &unsaid), None);
        assert_eq!(query_value("https://x.test/a?ip=1&b=2", "b"), Some("2"));
        assert_eq!(query_value("https://x.test/a", "ip"), None);
    }

    #[test]
    fn a_file_is_the_same_only_if_size_and_type_agree() {
        let shape = Shape {
            total: Some(5000),
            content_type: "audio/webm".into(),
            itag: Some(251),
            video: false,
        };
        assert!(shape.fits(Some(5000), "audio/webm"));
        assert!(!shape.fits(Some(5001), "audio/webm"));
        assert!(!shape.fits(Some(5000), "audio/mp4"));
        // A size that is not stated cannot contradict.
        assert!(shape.fits(None, "audio/webm"));
    }

    #[test]
    fn reads_the_file_size_out_of_a_content_range() {
        assert_eq!(
            total_from_content_range("bytes 0-65535/4518360"),
            Some(4_518_360)
        );
        assert_eq!(total_from_content_range("bytes 100-199/200"), Some(200));
        assert_eq!(total_from_content_range("bytes 0-10/*"), None);
        assert_eq!(total_from_content_range("nonsense"), None);
    }

    #[test]
    fn pieces_stop_at_the_end_of_the_file() {
        const MB: u64 = 1024 * 1024;
        assert_eq!(piece_end(0, MB, Some(5 * MB)), MB - 1);
        assert_eq!(piece_end(MB, MB, Some(5 * MB)), 2 * MB - 1);
        // The last piece is whatever is left.
        assert_eq!(piece_end(4 * MB, MB, Some(4 * MB + 100)), 4 * MB + 99);
        // Size not known yet: ask for a full piece and let the answer say.
        assert_eq!(piece_end(0, MB, None), MB - 1);
    }
}
