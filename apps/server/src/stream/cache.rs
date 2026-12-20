//! Audio on disk: each track is downloaded once and served from the file.
//!
//! A track being downloaded (an *ingest*) can already be read: readers follow
//! the file as it grows, so playback starts with the first bytes while the same
//! single connection pulls the rest. When the download completes the track
//! becomes an *entry*; the least recently used entries are deleted when the
//! cache outgrows its limit.
//!
//! Nothing here knows where audio comes from. A caller supplies an `Opener`
//! that can open the audio at a byte offset, which is also how a broken
//! download resumes.

use std::{
    collections::HashMap,
    io,
    path::PathBuf,
    pin::Pin,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use bytes::Bytes;
use futures_util::{Stream, StreamExt, stream};
use serde::{Deserialize, Serialize};
use tokio::{
    fs::{File, OpenOptions},
    io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt, SeekFrom},
    sync::watch,
};

use super::mp4::{SCAN_LIMIT, patch_fragmented_mp4};
use crate::cache::TtlCache;

pub type ByteStream = Pin<Box<dyn Stream<Item = io::Result<Bytes>> + Send>>;

/// What a source says when it is opened.
pub struct Opened {
    /// Size of the whole file, when the source states it.
    pub total: Option<u64>,
    pub content_type: String,
    /// Seconds.
    pub duration: Option<f64>,
    /// The bytes from the requested offset onwards.
    pub body: ByteStream,
}

/// A source that could not be opened, in words fit to show a listener.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceError {
    pub message: String,
    /// Whether trying again might work.
    pub temporary: bool,
}

type OpenFuture = Pin<Box<dyn Future<Output = Result<Opened, SourceError>> + Send>>;
/// Opens the audio at a byte offset.
pub type Opener = Box<dyn Fn(u64) -> OpenFuture + Send + Sync>;

/// What is known about a track's audio.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Meta {
    /// Size in bytes; `None` only while a source that does not state it is downloading.
    pub size: Option<u64>,
    pub content_type: String,
    pub duration: Option<f64>,
}

/// A complete track on disk.
#[derive(Debug)]
pub struct Entry {
    pub key: String,
    path: PathBuf,
    pub meta: Meta,
    /// Logical clock value of the last use, for eviction.
    used: AtomicU64,
}

impl Entry {
    /// Whether the file is still there, whole.
    fn on_disk(&self) -> bool {
        std::fs::metadata(&self.path).is_ok_and(|file| Some(file.len()) == self.meta.size)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum IngestState {
    Running,
    Done,
    /// With the reason, fit to show a listener.
    Failed(String),
}

#[derive(Debug, Clone)]
pub struct Progress {
    /// Known once the source has answered.
    pub meta: Option<Meta>,
    /// Bytes readers may take. Stays at zero for an MP4 until its header has been fixed.
    pub available: u64,
    pub state: IngestState,
}

/// A track that is being downloaded.
#[derive(Debug)]
pub struct Ingest {
    pub key: String,
    path: PathBuf,
    progress: watch::Sender<Progress>,
}

impl Ingest {
    pub fn progress(&self) -> Progress {
        self.progress.borrow().clone()
    }
}

#[derive(Clone)]
pub enum Handle {
    Entry(Arc<Entry>),
    Ingest(Arc<Ingest>),
}

/// How long a reader or a caller waits for a source that has gone quiet.
const STALL: Duration = Duration::from_secs(30);
/// How long the download waits for the next chunk before reopening the source.
const IDLE: Duration = Duration::from_secs(25);
/// Consecutive failed attempts to (re)open or continue before a download gives up.
const MAX_RETRIES: u32 = 4;
const READ_CHUNK: usize = 64 * 1024;

impl Handle {
    /// A background reader must never probe an incomplete file or hold up playback.
    pub(super) async fn complete_path(&self) -> Option<PathBuf> {
        match self {
            Self::Entry(entry) => Some(entry.path.clone()),
            Self::Ingest(ingest) => {
                let mut progress = ingest.progress.subscribe();
                let last = progress
                    .wait_for(|p| p.state != IngestState::Running)
                    .await
                    .ok()?;
                (last.state == IngestState::Done).then(|| ingest.path.clone())
            }
        }
    }

    /// The audio's size and type. For a download that has only just begun this
    /// waits for the source to answer; `Err` carries the reason it did not.
    pub async fn meta(&self) -> Result<Meta, String> {
        match self {
            Self::Entry(entry) => Ok(entry.meta.clone()),
            Self::Ingest(ingest) => {
                let mut progress = ingest.progress.subscribe();
                loop {
                    {
                        let now = progress.borrow_and_update();
                        if let IngestState::Failed(reason) = &now.state {
                            return Err(reason.clone());
                        }
                        if let Some(meta) = &now.meta {
                            return Ok(meta.clone());
                        }
                    }
                    match tokio::time::timeout(STALL, progress.changed()).await {
                        Ok(Ok(())) => {}
                        Ok(Err(_)) | Err(_) => return Err(TIMED_OUT.into()),
                    }
                }
            }
        }
    }

    /// Bytes `start..=end` (to the end of the audio when `end` is `None`).
    /// A download in progress is followed as it grows.
    pub fn read(&self, start: u64, end: Option<u64>) -> ByteStream {
        let (path, progress) = match self {
            Self::Entry(entry) => (entry.path.clone(), None),
            Self::Ingest(ingest) => (ingest.path.clone(), Some(ingest.progress.subscribe())),
        };
        let reader = Reader {
            path,
            file: None,
            position: start,
            end,
            progress,
        };
        Box::pin(stream::unfold(Some(reader), |reader| async move {
            let mut reader = reader?;
            match reader.next_chunk().await {
                Ok(Some(chunk)) => Some((Ok(chunk), Some(reader))),
                Ok(None) => None,
                // One error, then the stream ends.
                Err(error) => Some((Err(error), None)),
            }
        }))
    }
}

const TIMED_OUT: &str = "Nguồn phát phản hồi quá chậm. Thử lại sau giây lát.";
const INTERRUPTED: &str = "Tải bài hát bị gián đoạn. Thử lại sau giây lát.";

struct Reader {
    path: PathBuf,
    file: Option<File>,
    position: u64,
    end: Option<u64>,
    progress: Option<watch::Receiver<Progress>>,
}

impl Reader {
    /// How far this reader may read right now, waiting for a download if it must.
    /// `Ok(None)` means there is nothing more to read.
    async fn limit(&mut self) -> io::Result<Option<u64>> {
        let wanted = self.end.map(|end| end + 1);
        let Some(progress) = &mut self.progress else {
            // A finished file: as far as was asked for, or until the file itself ends.
            return Ok(Some(wanted.unwrap_or(u64::MAX)));
        };
        loop {
            {
                let now = progress.borrow_and_update();
                if now.available > self.position {
                    return Ok(Some(wanted.map_or(now.available, |w| w.min(now.available))));
                }
                match &now.state {
                    IngestState::Failed(reason) => return Err(io::Error::other(reason.clone())),
                    IngestState::Done => return Ok(None),
                    IngestState::Running => {}
                }
            }
            match tokio::time::timeout(STALL, progress.changed()).await {
                Ok(Ok(())) => {}
                Ok(Err(_)) | Err(_) => return Err(io::Error::other(TIMED_OUT)),
            }
        }
    }

    async fn next_chunk(&mut self) -> io::Result<Option<Bytes>> {
        if self.end.is_some_and(|end| self.position > end) {
            return Ok(None);
        }
        let Some(limit) = self.limit().await? else {
            return Ok(None);
        };
        if limit <= self.position {
            return Ok(None);
        }
        let file = match &mut self.file {
            Some(file) => file,
            slot => {
                let mut file = File::open(&self.path).await?;
                file.seek(SeekFrom::Start(self.position)).await?;
                slot.insert(file)
            }
        };
        let want = usize::try_from(limit - self.position).map_or(READ_CHUNK, |n| n.min(READ_CHUNK));
        let mut buffer = vec![0; want];
        let read = file.read(&mut buffer).await?;
        if read == 0 {
            // A complete file of unknown length simply ends here.
            return if self.end.is_none() && self.progress.is_none() {
                Ok(None)
            } else {
                Err(io::ErrorKind::UnexpectedEof.into())
            };
        }
        buffer.truncate(read);
        self.position += read as u64;
        Ok(Some(buffer.into()))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheFigures {
    pub tracks: usize,
    pub bytes: u64,
    pub max_bytes: u64,
    pub downloading: usize,
}

#[derive(Default)]
struct State {
    entries: HashMap<String, Arc<Entry>>,
    ingests: HashMap<String, Arc<Ingest>>,
    total_bytes: u64,
    clock: u64,
}

/// How long the reason a download failed is kept. A listener's player asks
/// again at once (the browser on its own, then to learn why), and each fresh
/// download asked yt-dlp anew: 30 lookups in two minutes on 2026-12-10, which
/// can only have prolonged YouTube's refusal.
pub const FAILURE_MEMORY: Duration = Duration::from_secs(20);

pub struct AudioCache {
    dir: PathBuf,
    max_bytes: u64,
    state: Mutex<State>,
    /// Why recent downloads failed, by key.
    failures: TtlCache<String, String>,
}

/// The cache keys are built from validated ids; this guards the file names anyway.
fn safe(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 80
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

impl AudioCache {
    /// Opens the cache in `dir`, keeping the complete tracks already there and
    /// clearing away downloads that never finished.
    pub fn load(dir: PathBuf, max_bytes: u64) -> io::Result<Arc<Self>> {
        std::fs::create_dir_all(&dir)?;
        let mut found: Vec<(std::time::SystemTime, Entry)> = Vec::new();
        let mut keep: Vec<PathBuf> = Vec::new();

        for item in std::fs::read_dir(&dir)?.flatten() {
            let path = item.path();
            if path.extension().is_none_or(|ext| ext != "json") {
                continue;
            }
            let Some(key) = path.file_stem().and_then(|stem| stem.to_str()) else {
                continue;
            };
            let audio = dir.join(format!("{key}.bin"));
            let meta = std::fs::read(&path)
                .ok()
                .and_then(|raw| serde_json::from_slice::<Meta>(&raw).ok());
            let on_disk = std::fs::metadata(&audio).ok();
            // The sidecar is written last, so it vouches for the audio beside it.
            if let (Some(meta), Some(on_disk), true) = (meta, on_disk, safe(key))
                && meta.size == Some(on_disk.len())
            {
                let used = on_disk
                    .modified()
                    .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
                keep.push(path.clone());
                keep.push(audio.clone());
                found.push((
                    used,
                    Entry {
                        key: key.to_owned(),
                        path: audio,
                        meta,
                        used: AtomicU64::new(0),
                    },
                ));
            }
        }
        // Anything not vouched for is a leftover: an unfinished download or a stray file.
        for item in std::fs::read_dir(&dir)?.flatten() {
            let path = item.path();
            if path.is_file() && !keep.contains(&path) {
                let _ = std::fs::remove_file(path);
            }
        }

        found.sort_by_key(|(used, _)| *used);
        let mut state = State::default();
        for (_, entry) in found {
            state.clock += 1;
            entry.used.store(state.clock, Ordering::Relaxed);
            state.total_bytes += entry.meta.size.unwrap_or(0);
            state.entries.insert(entry.key.clone(), Arc::new(entry));
        }
        let cache = Arc::new(Self {
            dir,
            max_bytes,
            state: Mutex::new(state),
            failures: TtlCache::new(FAILURE_MEMORY, 512),
        });
        cache.evict(None);
        Ok(cache)
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The track if it is on disk or on its way, without starting anything.
    pub fn peek(&self, key: &str) -> Option<Handle> {
        let mut state = self.state();
        if let Some(entry) = state.entries.get(key).cloned() {
            if entry.on_disk() {
                state.clock += 1;
                entry.used.store(state.clock, Ordering::Relaxed);
                return Some(Handle::Entry(entry));
            }
            // Removed behind the cache's back (something emptying the temp
            // folder, say). Forget it, so that it is fetched again rather than
            // promised and not delivered.
            tracing::warn!(key, "cached audio is gone from disk; forgetting it");
            state.entries.remove(key);
            state.total_bytes = state
                .total_bytes
                .saturating_sub(entry.meta.size.unwrap_or(0));
            let _ = std::fs::remove_file(self.dir.join(format!("{key}.json")));
        }
        state.ingests.get(key).cloned().map(Handle::Ingest)
    }

    /// The track, starting its download with `opener` if it is not here yet.
    /// Concurrent callers for one key share one download.
    pub fn open(self: &Arc<Self>, key: &str, opener: impl FnOnce() -> Opener) -> Handle {
        if let Some(handle) = self.peek(key) {
            return handle;
        }
        debug_assert!(safe(key), "cache keys are built from validated ids");
        let ingest = {
            let mut state = self.state();
            // Someone else may have started it between the two locks.
            if let Some(ingest) = state.ingests.get(key).cloned() {
                return Handle::Ingest(ingest);
            }
            let (progress, _) = watch::channel(Progress {
                meta: None,
                available: 0,
                state: IngestState::Running,
            });
            let ingest = Arc::new(Ingest {
                key: key.to_owned(),
                path: self.dir.join(format!("{key}.bin")),
                progress,
            });
            state.ingests.insert(key.to_owned(), ingest.clone());
            ingest
        };
        tokio::spawn(download(self.clone(), ingest.clone(), opener()));
        Handle::Ingest(ingest)
    }

    /// What the admin dashboard shows: what is on disk, what is on its way, the limit.
    pub fn figures(&self) -> CacheFigures {
        let state = self.state();
        CacheFigures {
            tracks: state.entries.len(),
            bytes: state.total_bytes,
            max_bytes: self.max_bytes,
            downloading: state.ingests.len(),
        }
    }

    /// Bytes on disk, and how many complete tracks they are.
    pub fn usage(&self) -> (u64, usize) {
        let state = self.state();
        (state.total_bytes, state.entries.len())
    }

    /// A download completed: record it, then make room if the cache is over its limit.
    fn complete(&self, ingest: &Ingest, meta: Meta) {
        let size = meta.size.unwrap_or(0);
        let sidecar = self.dir.join(format!("{}.json", ingest.key));
        let written = serde_json::to_vec(&meta)
            .map_err(io::Error::other)
            .and_then(|raw| std::fs::write(&sidecar, raw));
        if let Err(error) = written {
            // Still playable for those already listening; just not kept for next time.
            tracing::warn!(key = ingest.key, %error, "audio cache sidecar could not be written");
        }
        {
            let mut state = self.state();
            state.ingests.remove(&ingest.key);
            state.clock += 1;
            let entry = Arc::new(Entry {
                key: ingest.key.clone(),
                path: ingest.path.clone(),
                meta: meta.clone(),
                used: AtomicU64::new(state.clock),
            });
            state.total_bytes += size;
            state.entries.insert(ingest.key.clone(), entry);
        }
        ingest.progress.send_modify(|progress| {
            progress.meta = Some(meta);
            progress.available = size;
            progress.state = IngestState::Done;
        });
        self.evict(Some(&ingest.key));
    }

    fn abandon(&self, ingest: &Ingest, reason: String) {
        // Kept before anyone is told, so whoever asks again on hearing it finds it.
        self.failures.insert(ingest.key.clone(), reason.clone());
        self.state().ingests.remove(&ingest.key);
        let _ = std::fs::remove_file(&ingest.path);
        ingest
            .progress
            .send_modify(|progress| progress.state = IngestState::Failed(reason));
    }

    /// Why this track's download failed, if it did in the last `FAILURE_MEMORY`.
    pub fn failure(&self, key: &str) -> Option<String> {
        self.failures.get(&key.to_owned())
    }

    /// Deletes the least recently used tracks until the cache fits, sparing `keep`.
    fn evict(&self, keep: Option<&str>) {
        let mut state = self.state();
        while state.total_bytes > self.max_bytes {
            let Some(oldest) = state
                .entries
                .values()
                .filter(|entry| Some(entry.key.as_str()) != keep)
                .min_by_key(|entry| entry.used.load(Ordering::Relaxed))
                .cloned()
            else {
                break;
            };
            state.entries.remove(&oldest.key);
            state.total_bytes = state
                .total_bytes
                .saturating_sub(oldest.meta.size.unwrap_or(0));
            // A listener in the middle of this file keeps reading: the open file
            // outlives its name.
            let _ = std::fs::remove_file(&oldest.path);
            let _ = std::fs::remove_file(self.dir.join(format!("{}.json", oldest.key)));
        }
    }
}

async fn download(cache: Arc<AudioCache>, ingest: Arc<Ingest>, opener: Opener) {
    match fill(&ingest, &opener).await {
        Ok(meta) => cache.complete(&ingest, meta),
        Err(reason) => {
            tracing::warn!(key = ingest.key, reason, "audio download failed");
            cache.abandon(&ingest, reason);
        }
    }
}

/// Pulls the audio into the ingest's file, resuming if the source breaks off.
async fn fill(ingest: &Ingest, opener: &Opener) -> Result<Meta, String> {
    let storage = |error: io::Error| {
        tracing::error!(key = ingest.key, %error, "audio cache write failed");
        "Máy chủ không ghi được tệp âm thanh.".to_owned()
    };
    let mut file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&ingest.path)
        .await
        .map_err(storage)?;

    let mut written: u64 = 0;
    let mut meta: Option<Meta> = None;
    let mut failures: u32 = 0;
    // The opening bytes of an MP4 are held back until its header has been fixed.
    let mut head: Vec<u8> = Vec::new();
    let mut gate: Option<u64> = None;

    loop {
        let opened = match opener(written).await {
            Ok(opened) => opened,
            Err(error) => {
                failures += 1;
                if !error.temporary || failures > MAX_RETRIES {
                    return Err(error.message);
                }
                tokio::time::sleep(Duration::from_millis(400 * u64::from(failures))).await;
                continue;
            }
        };
        let known = meta.get_or_insert_with(|| {
            let fresh = Meta {
                size: opened.total,
                content_type: opened.content_type.clone(),
                duration: opened.duration,
            };
            if fresh.content_type == "audio/mp4" {
                let limit = SCAN_LIMIT as u64;
                gate = Some(fresh.size.map_or(limit, |size| size.min(limit)));
            }
            ingest
                .progress
                .send_modify(|progress| progress.meta = Some(fresh.clone()));
            fresh
        });
        let total = known.size;

        let mut body = opened.body;
        let ended = loop {
            match tokio::time::timeout(IDLE, body.next()).await {
                Ok(Some(Ok(chunk))) => {
                    file.write_all(&chunk).await.map_err(storage)?;
                    written += chunk.len() as u64;
                    failures = 0;

                    if let Some(limit) = gate {
                        let room = usize::try_from(limit).unwrap_or(SCAN_LIMIT) - head.len();
                        head.extend_from_slice(&chunk[..chunk.len().min(room)]);
                        if written < limit {
                            continue;
                        }
                        fix_header(&mut file, &mut head).await.map_err(storage)?;
                        gate = None;
                    }
                    // Readers open the file themselves: the bytes must be there before
                    // they are told about them.
                    file.flush().await.map_err(storage)?;
                    ingest
                        .progress
                        .send_modify(|progress| progress.available = written);
                }
                Ok(None) => break true,
                Ok(Some(Err(_))) | Err(_) => break false,
            }
        };

        let complete = total.map_or(ended, |total| written >= total);
        if complete {
            break;
        }
        failures += 1;
        if failures > MAX_RETRIES {
            return Err(INTERRUPTED.into());
        }
        tokio::time::sleep(Duration::from_millis(400 * u64::from(failures))).await;
    }

    if written == 0 {
        return Err(INTERRUPTED.into());
    }
    // A file shorter than the header window never reached the gate.
    if gate.is_some() {
        fix_header(&mut file, &mut head).await.map_err(storage)?;
    }
    file.flush().await.map_err(storage)?;
    let mut meta = meta.ok_or_else(|| INTERRUPTED.to_owned())?;
    meta.size = Some(written);
    Ok(meta)
}

/// Applies the fragmented-MP4 fix to the bytes collected so far and, if it
/// changed anything, rewrites the start of the file with them.
async fn fix_header(file: &mut File, head: &mut [u8]) -> io::Result<()> {
    if patch_fragmented_mp4(head) {
        file.seek(SeekFrom::Start(0)).await?;
        file.write_all(head).await?;
        file.seek(SeekFrom::End(0)).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{path::Path, sync::atomic::AtomicUsize};

    fn clear(dir: &Path) {
        let _ = std::fs::remove_dir_all(dir);
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("musify-cache-test-{name}-{}", std::process::id()));
        clear(&dir);
        dir
    }

    /// A source that serves `data` in `chunk`-byte pieces. With `fail_at`, the
    /// first open breaks off once that many bytes have gone out.
    fn source(
        data: Vec<u8>,
        chunk: usize,
        content_type: &'static str,
        fail_at: Option<usize>,
        opens: Arc<AtomicUsize>,
    ) -> Opener {
        Box::new(move |offset| {
            let data = data.clone();
            let attempt = opens.fetch_add(1, Ordering::SeqCst);
            Box::pin(async move {
                let total = data.len() as u64;
                let start = usize::try_from(offset).unwrap();
                let stop = match fail_at {
                    Some(limit) if attempt == 0 => limit.min(data.len()),
                    _ => data.len(),
                };
                let mut pieces: Vec<io::Result<Bytes>> = data[start.min(stop)..stop]
                    .chunks(chunk)
                    .map(|piece| Ok(Bytes::copy_from_slice(piece)))
                    .collect();
                if stop < data.len() {
                    pieces.push(Err(io::Error::other("connection reset")));
                }
                Ok(Opened {
                    total: Some(total),
                    content_type: content_type.to_owned(),
                    duration: Some(12.5),
                    body: Box::pin(stream::iter(pieces)),
                })
            })
        })
    }

    fn pattern(length: usize) -> Vec<u8> {
        (0..length)
            .map(|i| u8::try_from(i % 251).unwrap())
            .collect()
    }

    async fn collect(mut body: ByteStream) -> io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        while let Some(chunk) = body.next().await {
            bytes.extend_from_slice(&chunk?);
        }
        Ok(bytes)
    }

    async fn settled(cache: &AudioCache, key: &str) -> Handle {
        for _ in 0..200 {
            if let Some(handle @ Handle::Entry(_)) = cache.peek(key) {
                return handle;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("download of {key} did not complete");
    }

    #[tokio::test]
    async fn a_track_is_downloaded_once_and_read_back_whole() {
        let dir = temp_dir("whole");
        let cache = AudioCache::load(dir.clone(), u64::MAX).unwrap();
        let data = pattern(200_000);
        let opens = Arc::new(AtomicUsize::new(0));

        let handle = cache.open("best_aaaaaaaaaaa", || {
            source(data.clone(), 7000, "audio/webm", None, opens.clone())
        });
        let meta = handle.meta().await.unwrap();
        assert_eq!(meta.size, Some(200_000));
        assert_eq!(meta.content_type, "audio/webm");
        // Read while it downloads.
        assert_eq!(collect(handle.read(0, None)).await.unwrap(), data);

        let entry = settled(&cache, "best_aaaaaaaaaaa").await;
        assert_eq!(collect(entry.read(0, Some(199_999))).await.unwrap(), data);
        // A second request starts no second download.
        cache.open("best_aaaaaaaaaaa", || panic!("already cached"));
        assert_eq!(opens.load(Ordering::SeqCst), 1);
        assert_eq!(cache.usage(), (200_000, 1));
        assert_eq!(
            cache.figures(),
            CacheFigures {
                tracks: 1,
                bytes: 200_000,
                max_bytes: u64::MAX,
                downloading: 0
            }
        );
        clear(&dir);
    }

    #[tokio::test]
    async fn a_file_removed_behind_the_caches_back_is_fetched_again() {
        let dir = temp_dir("gone");
        let cache = AudioCache::load(dir.clone(), u64::MAX).unwrap();
        let data = pattern(90_000);
        let opens = Arc::new(AtomicUsize::new(0));
        let open = || {
            cache.open("best_ggggggggggg", || {
                source(data.clone(), 6000, "audio/webm", None, opens.clone())
            })
        };
        open();
        settled(&cache, "best_ggggggggggg").await;
        assert_eq!(cache.usage(), (90_000, 1));

        std::fs::remove_file(dir.join("best_ggggggggggg.bin")).unwrap();
        // It is no longer offered as cached, nor counted…
        assert!(cache.peek("best_ggggggggggg").is_none());
        assert_eq!(cache.usage(), (0, 0));
        // …and asking for it downloads it afresh.
        let handle = open();
        assert_eq!(collect(handle.read(0, None)).await.unwrap(), data);
        assert_eq!(opens.load(Ordering::SeqCst), 2);
        clear(&dir);
    }

    #[tokio::test]
    async fn a_range_is_exactly_the_bytes_asked_for() {
        let dir = temp_dir("range");
        let cache = AudioCache::load(dir.clone(), u64::MAX).unwrap();
        let data = pattern(150_000);
        let handle = cache.open("best_bbbbbbbbbbb", || {
            source(data.clone(), 4096, "audio/webm", None, Arc::default())
        });
        assert_eq!(
            collect(handle.read(70_000, Some(140_123))).await.unwrap(),
            data[70_000..=140_123]
        );
        assert_eq!(
            collect(handle.read(149_999, Some(149_999))).await.unwrap(),
            data[149_999..]
        );
        clear(&dir);
    }

    #[tokio::test]
    async fn a_broken_download_resumes_where_it_stopped() {
        let dir = temp_dir("resume");
        let cache = AudioCache::load(dir.clone(), u64::MAX).unwrap();
        let data = pattern(120_000);
        let opens = Arc::new(AtomicUsize::new(0));
        let handle = cache.open("best_ccccccccccc", || {
            source(
                data.clone(),
                5000,
                "audio/webm",
                Some(50_000),
                opens.clone(),
            )
        });
        assert_eq!(collect(handle.read(0, None)).await.unwrap(), data);
        assert_eq!(opens.load(Ordering::SeqCst), 2);
        clear(&dir);
    }

    #[tokio::test]
    async fn concurrent_requests_share_one_download() {
        let dir = temp_dir("shared");
        let cache = AudioCache::load(dir.clone(), u64::MAX).unwrap();
        let data = pattern(90_000);
        let opens = Arc::new(AtomicUsize::new(0));
        let first = cache.open("best_ddddddddddd", || {
            source(data.clone(), 3000, "audio/webm", None, opens.clone())
        });
        let second = cache.open("best_ddddddddddd", || panic!("already downloading"));
        let (a, b) = tokio::join!(
            collect(first.read(0, None)),
            collect(second.read(100, None))
        );
        assert_eq!(a.unwrap(), data);
        assert_eq!(b.unwrap(), data[100..]);
        assert_eq!(opens.load(Ordering::SeqCst), 1);
        clear(&dir);
    }

    #[tokio::test]
    async fn a_source_that_cannot_be_opened_fails_everyone_waiting() {
        let dir = temp_dir("failed");
        let cache = AudioCache::load(dir.clone(), u64::MAX).unwrap();
        let handle = cache.open("best_eeeeeeeeeee", || {
            Box::new(|_| {
                Box::pin(async {
                    Err(SourceError {
                        message: "Bài này không phát được.".into(),
                        temporary: false,
                    })
                })
            })
        });
        assert_eq!(cache.failure("best_eeeeeeeeeee"), None);
        assert_eq!(handle.meta().await.unwrap_err(), "Bài này không phát được.");
        // The reason is kept by the time anyone hears of the failure.
        assert_eq!(
            cache.failure("best_eeeeeeeeeee").as_deref(),
            Some("Bài này không phát được.")
        );
        assert!(collect(handle.read(0, None)).await.is_err());
        // Nothing is left behind; whether to try again is the caller's to decide.
        assert!(cache.peek("best_eeeeeeeeeee").is_none());
        assert!(!dir.join("best_eeeeeeeeeee.bin").exists());
        clear(&dir);
    }

    #[tokio::test]
    async fn complete_tracks_survive_a_restart_and_leftovers_do_not() {
        let dir = temp_dir("restart");
        {
            let cache = AudioCache::load(dir.clone(), u64::MAX).unwrap();
            let data = pattern(40_000);
            cache.open("best_fffffffffff", || {
                source(data, 8000, "audio/webm", None, Arc::default())
            });
            settled(&cache, "best_fffffffffff").await;
        }
        std::fs::write(dir.join("best_ggggggggggg.bin"), b"half a download").unwrap();

        let cache = AudioCache::load(dir.clone(), u64::MAX).unwrap();
        let Some(Handle::Entry(entry)) = cache.peek("best_fffffffffff") else {
            panic!("the complete track should have been kept");
        };
        assert_eq!(entry.meta.size, Some(40_000));
        assert_eq!(entry.meta.duration, Some(12.5));
        assert!(cache.peek("best_ggggggggggg").is_none());
        assert!(!dir.join("best_ggggggggggg.bin").exists());
        clear(&dir);
    }

    #[tokio::test]
    async fn the_least_recently_used_track_makes_room() {
        let dir = temp_dir("evict");
        // Room for two 30 kB tracks, not three.
        let cache = AudioCache::load(dir.clone(), 70_000).unwrap();
        for key in ["best_hhhhhhhhhhh", "best_iiiiiiiiiii"] {
            cache.open(key, || {
                source(pattern(30_000), 6000, "audio/webm", None, Arc::default())
            });
            settled(&cache, key).await;
        }
        // Use the first again, so the second is now the oldest.
        cache.peek("best_hhhhhhhhhhh");
        cache.open("best_jjjjjjjjjjj", || {
            source(pattern(30_000), 6000, "audio/webm", None, Arc::default())
        });
        settled(&cache, "best_jjjjjjjjjjj").await;

        assert!(cache.peek("best_hhhhhhhhhhh").is_some());
        assert!(cache.peek("best_iiiiiiiiiii").is_none());
        assert!(!dir.join("best_iiiiiiiiiii.bin").exists());
        assert_eq!(cache.usage(), (60_000, 2));
        clear(&dir);
    }

    #[tokio::test]
    async fn an_mp4_is_not_released_until_its_header_is_fixed() {
        use crate::stream::mp4::tests_support::fragmented_file;

        let dir = temp_dir("mp4");
        let cache = AudioCache::load(dir.clone(), u64::MAX).unwrap();
        let original = fragmented_file();
        let mut expected = original.clone();
        assert!(patch_fragmented_mp4(&mut expected));

        // Tiny chunks: the header arrives in many pieces.
        let handle = cache.open("m4a_best_kkkkkkkkkkk", || {
            source(original.clone(), 16, "audio/mp4", None, Arc::default())
        });
        let served = collect(handle.read(0, None)).await.unwrap();
        assert_eq!(
            served, expected,
            "listeners must only ever see the fixed header"
        );

        let entry = settled(&cache, "m4a_best_kkkkkkkkkkk").await;
        assert_eq!(collect(entry.read(0, None)).await.unwrap(), expected);
        clear(&dir);
    }
}
