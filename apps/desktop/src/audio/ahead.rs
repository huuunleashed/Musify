//! The file being played, fetched ahead on a thread of its own and kept in memory.
//!
//! The server can hold a request for seconds (the live one took up to 15 s to find a whole
//! file's address), and a file can turn out to have changed, at which Rune's stream drops all it
//! had. Neither may reach what has already arrived: the decoder reads from here, and waits only
//! for bytes that are not here yet.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use rune_media::ByteStream;

use super::mp4::Source;

/// What is fetched and kept at a time.
const CHUNK: u64 = 64 << 10;
/// How far past the decoder the file is fetched: about two minutes at 128 kbit/s.
const AHEAD: u64 = 2 << 20;
/// What is kept at most, a whole song several times over; a long mix lets go of what is
/// farthest from the decoder.
const MOST: usize = (12 << 20) / CHUNK as usize;
/// The pause after a failed fetch before asking again.
const PAUSE: Duration = Duration::from_secs(2);

#[derive(Default)]
struct Held {
    chunks: BTreeMap<u64, Arc<[u8]>>,
    /// Chunks being fetched now.
    coming: BTreeSet<u64>,
    /// Why a chunk did not come, until the decoder has been told.
    failed: BTreeMap<u64, io::Error>,
    /// The chunk the decoder read last.
    at: u64,
    stop: bool,
}

struct Inner {
    stream: Arc<dyn ByteStream>,
    held: Mutex<Held>,
    changed: Condvar,
    /// The listener has moved: what the decoder waits for is not wanted any more.
    moved: Arc<AtomicBool>,
}

pub struct Ahead {
    inner: Arc<Inner>,
}

impl Ahead {
    /// A read waiting for the server gives up with `Interrupted` when `moved` is set.
    pub fn new(stream: Arc<dyn ByteStream>, moved: Arc<AtomicBool>) -> io::Result<Self> {
        let inner = Arc::new(Inner {
            stream,
            held: Mutex::default(),
            changed: Condvar::new(),
            moved,
        });
        let fetcher = inner.clone();
        std::thread::Builder::new()
            .name("musify-fetch".into())
            .spawn(move || fetcher.fetch_ahead())?;
        Ok(Self { inner })
    }
}

impl Drop for Ahead {
    fn drop(&mut self) {
        self.inner.lock().stop = true;
        self.inner.changed.notify_all();
    }
}

impl Inner {
    fn lock(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn wait<'a>(&self, held: MutexGuard<'a, Held>, most: Duration) -> MutexGuard<'a, Held> {
        self.changed
            .wait_timeout(held, most)
            .map_or_else(|e| e.into_inner().0, |(g, _)| g)
    }

    /// Reads chunk `i`, marked as coming by the caller, and keeps it, or why it did not come.
    /// False when it did not.
    fn fetch(&self, i: u64) -> bool {
        let start = i * CHUNK;
        let mut bytes = vec![0; CHUNK.min(self.stream.len() - start) as usize];
        let mut done = 0;
        let mut result = Ok(());
        while done < bytes.len() {
            match self.stream.read_at(start + done as u64, &mut bytes[done..]) {
                Ok(0) => result = Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(n) => done += n,
                Err(e) => result = Err(e),
            }
            if result.is_err() {
                break;
            }
        }
        let mut held = self.lock();
        held.coming.remove(&i);
        let came = result.is_ok();
        if let Err(why) = result {
            held.failed.insert(i, why);
        } else {
            held.chunks.insert(i, bytes.into());
            while held.chunks.len() > MOST {
                let at = held.at;
                let first = held.chunks.first_key_value().map_or(at, |(k, _)| *k);
                let last = held.chunks.last_key_value().map_or(at, |(k, _)| *k);
                let far = if at.abs_diff(first) >= at.abs_diff(last) {
                    first
                } else {
                    last
                };
                held.chunks.remove(&far);
            }
        }
        drop(held);
        self.changed.notify_all();
        came
    }

    /// Chunk `i` for the decoder: held, on its way, or asked for now, beside what the fetcher
    /// may be waiting for.
    fn chunk(self: &Arc<Self>, i: u64) -> io::Result<Arc<[u8]>> {
        let mut held = self.lock();
        if held.at != i {
            held.at = i;
            self.changed.notify_all();
        }
        // An earlier failure was the fetcher's: it is asked for again before it counts.
        held.failed.remove(&i);
        loop {
            if let Some(c) = held.chunks.get(&i) {
                return Ok(c.clone());
            }
            if let Some(why) = held.failed.remove(&i) {
                return Err(why);
            }
            if self.moved.load(Ordering::Acquire) {
                return Err(io::ErrorKind::Interrupted.into());
            }
            if held.coming.insert(i) {
                let inner = self.clone();
                let spawned = std::thread::Builder::new()
                    .name("musify-fetch-now".into())
                    .spawn(move || inner.fetch(i));
                if let Err(e) = spawned {
                    held.coming.remove(&i);
                    return Err(e);
                }
            }
            held = self.wait(held, Duration::from_millis(50));
        }
    }

    fn fetch_ahead(&self) {
        let count = self.stream.len().div_ceil(CHUNK);
        let mut held = self.lock();
        while !held.stop {
            let end = (held.at + AHEAD / CHUNK).min(count);
            let next =
                (held.at..end).find(|i| !held.chunks.contains_key(i) && !held.coming.contains(i));
            let Some(i) = next else {
                held = self.wait(held, Duration::from_secs(5));
                continue;
            };
            held.coming.insert(i);
            drop(held);
            let came = self.fetch(i);
            held = self.lock();
            if !came {
                // The decoder asks again when it gets there, and says so if it fails too.
                let until = std::time::Instant::now() + PAUSE;
                while !held.stop && std::time::Instant::now() < until {
                    held = self.wait(held, PAUSE);
                }
            }
        }
    }
}

impl Source for Ahead {
    fn size(&self) -> u64 {
        self.inner.stream.len()
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() || offset >= self.size() {
            return Ok(0);
        }
        let chunk = self.inner.chunk(offset / CHUNK)?;
        let from = (offset % CHUNK) as usize;
        let n = buf.len().min(chunk.len() - from);
        buf[..n].copy_from_slice(&chunk[from..from + n]);
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use std::time::Instant;

    const C: usize = CHUNK as usize;

    /// A file whose bytes are their chunk's number, which can stop answering from a chunk on.
    struct Slow {
        chunks: u64,
        stuck_from: u64,
        broken: AtomicBool,
        reads: AtomicUsize,
    }

    impl ByteStream for Slow {
        fn len(&self) -> u64 {
            self.chunks * CHUNK
        }
        fn mime(&self) -> &str {
            "audio/mp4"
        }
        fn ext(&self) -> &str {
            "m4a"
        }
        fn read_at(&self, offset: u64, dst: &mut [u8]) -> io::Result<usize> {
            self.reads.fetch_add(1, Ordering::SeqCst);
            if offset / CHUNK >= self.stuck_from {
                loop {
                    if self.broken.load(Ordering::SeqCst) {
                        return Err(io::Error::other("changed"));
                    }
                    std::thread::sleep(Duration::from_millis(2));
                }
            }
            dst.fill((offset / CHUNK) as u8);
            Ok(dst.len())
        }
    }

    fn open(chunks: u64, stuck_from: u64) -> (Arc<Slow>, Ahead) {
        let slow = Arc::new(Slow {
            chunks,
            stuck_from,
            broken: AtomicBool::new(false),
            reads: AtomicUsize::new(0),
        });
        (
            slow.clone(),
            Ahead::new(slow, Arc::default()).expect("a thread"),
        )
    }

    fn settle(what: impl Fn() -> bool) {
        let began = Instant::now();
        while !what() {
            assert!(began.elapsed() < Duration::from_secs(5), "never settled");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn what_has_arrived_is_read_while_the_server_holds_the_rest_and_after_it_breaks() {
        let (slow, ahead) = open(20, 6);
        settle(|| ahead.inner.lock().chunks.len() == 6);
        let mut b = [0; 16];
        let began = Instant::now();
        for i in 0..6 {
            assert_eq!(ahead.read_at(i * CHUNK + 5, &mut b).expect("held"), 16);
            assert_eq!(b, [i as u8; 16]);
        }
        assert!(began.elapsed() < Duration::from_millis(500), "it waited");
        slow.broken.store(true, Ordering::SeqCst);
        assert!(ahead.read_at(6 * CHUNK, &mut b).is_err());
        assert_eq!(ahead.read_at(0, &mut b).expect("still held"), 16);
    }

    #[test]
    fn a_seek_does_not_wait_for_what_the_server_holds() {
        let (_, ahead) = open(20, 3);
        let moved = ahead.inner.moved.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            moved.store(true, Ordering::Release);
        });
        let mut b = [0; 4];
        let why = ahead.read_at(5 * CHUNK, &mut b).expect_err("interrupted");
        assert_eq!(why.kind(), io::ErrorKind::Interrupted);
        ahead.inner.moved.store(false, Ordering::Release);
        assert_eq!(ahead.read_at(0, &mut b).expect("held"), 4);
    }

    #[test]
    fn each_chunk_is_asked_for_once_and_a_read_stops_at_its_end() {
        let (slow, ahead) = open(8, u64::MAX);
        let mut b = vec![0; C];
        for i in 0..8 {
            assert_eq!(ahead.read_at(i * CHUNK, &mut b).expect("reads"), C);
        }
        assert_eq!(slow.reads.load(Ordering::SeqCst), 8);
        assert_eq!(ahead.read_at(CHUNK - 4, &mut b).expect("reads"), 4);
        assert_eq!(ahead.read_at(8 * CHUNK, &mut b).expect("the end"), 0);
    }

    #[test]
    fn a_long_file_is_not_kept_whole() {
        let (_, ahead) = open(600, u64::MAX);
        let mut b = [0; 4];
        for i in 0..600 {
            ahead.read_at(i * CHUNK, &mut b).expect("reads");
        }
        let held = ahead.inner.lock();
        assert!(held.chunks.len() <= MOST);
        assert!(held.chunks.contains_key(&599));
    }
}
