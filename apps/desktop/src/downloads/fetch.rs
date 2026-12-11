//! One download, start to finish, on a worker (`fetchAudio` and `run` in
//! `apps/web/src/downloads/store.ts`): the whole file from `/api/stream/:id?ahead=1` with the
//! session's token, written to a temporary name as it arrives, checked, and renamed when it is
//! whole. Blocking: call it on a worker.

use std::fs::File;
use std::io::{self, BufWriter, Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use ureq::Agent;
use ureq::config::IpFamily;

use super::disk;
use super::model::{Kept, is_out_of_space};
use crate::api::{Api, Track, encode};
use crate::audio::aac::Aac;
use crate::audio::local::LocalFile;
use crate::audio::mp4::Demuxer;

/// More than any track is: a server gone wrong cannot fill the disk.
const MOST: u64 = 512 << 20;
const CHUNK: usize = 64 << 10;

/// What a worker shares with the window while it runs.
#[derive(Default)]
pub struct Progress {
    pub received: AtomicU64,
    /// 0 until the server says how much is coming.
    pub total: AtomicU64,
    pub cancelled: AtomicBool,
}

impl Progress {
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }

    /// What the window shows: bytes in, and the total when it is known.
    pub fn counts(&self) -> (u64, Option<u64>) {
        let total = self.total.load(Ordering::Relaxed);
        (
            self.received.load(Ordering::Relaxed),
            (total > 0).then_some(total),
        )
    }
}

/// What came of it.
#[derive(Debug)]
pub enum Fetched {
    Done {
        size: u64,
        mime: String,
        lyrics: Kept,
    },
    Cancelled,
}

#[derive(Debug, PartialEq)]
pub enum Failure {
    /// The disk is full.
    Space,
    Other(String),
}

impl From<io::Error> for Failure {
    fn from(e: io::Error) -> Self {
        if is_out_of_space(&e) {
            Failure::Space
        } else {
            Failure::Other(e.to_string())
        }
    }
}

fn other(why: impl std::fmt::Display) -> Failure {
    Failure::Other(why.to_string())
}

fn agent(origin: &str) -> Agent {
    let mut config = Agent::config_builder()
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(10)))
        // The server may be fetching the track itself first (yt-dlp takes seconds, more when
        // it is busy), so the headers can be a while.
        .timeout_recv_response(Some(Duration::from_secs(120)))
        .timeout_global(Some(Duration::from_secs(600)))
        .user_agent(concat!(
            "MusifyDesktop/",
            env!("CARGO_PKG_VERSION"),
            " (Windows)"
        ));
    if origin.starts_with("http://localhost:") {
        // As `stream::open`: the local server listens on IPv4 only.
        config = config.ip_family(IpFamily::Ipv4Only);
    }
    config.build().into()
}

/// Fetches `track` into `dir` as `<id>.m4a`, with its lyrics. `attempt` names the temporary file.
/// The AAC in MP4 the player reads is asked for (`fmt=m4a`): what the browser would be given
/// depends on its user agent, and this player does not read WebM.
pub fn run(
    api: &Api,
    dir: &Path,
    track: &Track,
    attempt: u64,
    progress: &Progress,
) -> Result<Fetched, Failure> {
    std::fs::create_dir_all(dir)?;
    let part = disk::part_path(dir, &track.id, attempt);
    let result = finish(api, dir, &part, track, progress);
    if !matches!(result, Ok(Fetched::Done { .. })) {
        let _ = std::fs::remove_file(&part);
    }
    result
}

fn finish(
    api: &Api,
    dir: &Path,
    part: &Path,
    track: &Track,
    progress: &Progress,
) -> Result<Fetched, Failure> {
    let Some(mime) = fetch(api, part, track, progress)? else {
        return Ok(Fetched::Cancelled);
    };
    // Best effort: a track is worth keeping even when its lyrics cannot be had.
    let lyrics = Kept::from_fetch(api.lyrics(track));
    if progress.is_cancelled() {
        return Ok(Fetched::Cancelled);
    }
    let size = std::fs::metadata(part)?.len();
    std::fs::rename(part, disk::audio_path(dir, &track.id))?;
    Ok(Fetched::Done { size, mime, lyrics })
}

/// The bytes into `part`. `Ok(None)` when cancelled; otherwise the content type.
fn fetch(
    api: &Api,
    part: &Path,
    track: &Track,
    progress: &Progress,
) -> Result<Option<String>, Failure> {
    let url = format!(
        "{}/api/stream/{}?fmt=m4a&ahead=1",
        api.origin(),
        encode(&track.id)
    );
    let mut request = agent(api.origin()).get(&url);
    // Listening may need an account; a download is listening later.
    if let Some(token) = api.token() {
        request = request.header("Authorization", format!("Bearer {token}"));
    }
    let mut response = request.call().map_err(other)?;
    if progress.is_cancelled() {
        return Ok(None);
    }
    let status = response.status().as_u16();
    if status != 200 {
        let text = response
            .body_mut()
            .with_config()
            .limit(64 << 10)
            .read_to_string()
            .unwrap_or_default();
        return Err(other(format!("stream answered {status}: {text}")));
    }
    let mime = response
        .body()
        .mime_type()
        .unwrap_or("audio/mp4")
        .to_owned();
    if !mime.starts_with("audio/") {
        return Err(other(format!("stream sent {mime}")));
    }
    if let Some(total) = response.body().content_length() {
        progress.total.store(total, Ordering::Relaxed);
    }
    let mut reader = response.body_mut().with_config().limit(MOST).reader();
    let mut out = BufWriter::new(File::create(part)?);
    let mut buf = vec![0u8; CHUNK];
    let mut received = 0u64;
    loop {
        if progress.is_cancelled() {
            return Ok(None);
        }
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n])?;
        received += n as u64;
        progress.received.store(received, Ordering::Relaxed);
    }
    out.flush()?;
    out.get_ref().sync_all()?;
    drop(out);
    if received == 0 {
        return Err(other("empty audio"));
    }
    // What is kept must be something this player plays.
    let demuxer = Demuxer::open(LocalFile::open(part)?).map_err(other)?;
    Aac::new(&demuxer.track().config).map_err(other)?;
    Ok(Some(mime))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;

    /// A server for one request: answers with `status`, `content_type` and `body`, but sends
    /// only `send` of the body's bytes, the first `pause` of them at once, and closes.
    struct Server {
        origin: String,
        asked: std::sync::mpsc::Receiver<String>,
    }

    fn serve(status: u16, content_type: &'static str, body: Vec<u8>, send: usize) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let (tx, asked) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            // The stream request, then the lyrics' (a 404 is "none"), until the test is done.
            while let Ok((mut socket, _)) = listener.accept() {
                let mut lines = BufReader::new(socket.try_clone().unwrap()).lines();
                let request = lines.next().and_then(Result::ok).unwrap_or_default();
                let mut auth = String::new();
                for line in lines.by_ref().map_while(Result::ok) {
                    if line.is_empty() {
                        break;
                    }
                    if line.to_ascii_lowercase().starts_with("authorization:") {
                        auth = line;
                    }
                }
                let _ = tx.send(format!("{request} | {auth}"));
                if request.contains("/lyrics") {
                    let _ = socket.write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 4\r\nConnection: close\r\n\r\nnull",
                    );
                    continue;
                }
                let head = format!(
                    "HTTP/1.1 {status} X\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = socket.write_all(head.as_bytes());
                let _ = socket.write_all(&body[..send.min(body.len())]);
            }
        });
        Server { origin, asked }
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("musify-fetch-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn track() -> Track {
        Track {
            id: "dQw4w9WgXcQ".into(),
            title: "Song".into(),
            artist: "Singer".into(),
            ..Track::default()
        }
    }

    fn api(server: &Server) -> Api {
        let mut api = Api::new(server.origin.clone());
        api.set_token(Some("tok".into()));
        api
    }

    fn leftovers(dir: &Path) -> Vec<String> {
        let mut names: Vec<_> = std::fs::read_dir(dir)
            .map(|d| {
                d.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }

    #[test]
    fn a_whole_track_is_kept_under_its_own_name_and_asked_for_as_the_player_plays_it() {
        let bytes = crate::audio::mp4::tests::file(2, true);
        let server = serve(200, "audio/mp4", bytes.clone(), bytes.len());
        let dir = scratch("whole");
        let progress = Progress::default();
        let fetched = run(&api(&server), &dir, &track(), 7, &progress).expect("downloads");
        let Fetched::Done { size, mime, lyrics } = fetched else {
            panic!("not done: {fetched:?}");
        };
        assert_eq!((size, mime.as_str()), (bytes.len() as u64, "audio/mp4"));
        // The lyrics answer was `null`: the track has none, which is worth remembering.
        assert_eq!(lyrics, Kept::Missing);
        assert_eq!(
            std::fs::read(disk::audio_path(&dir, "dQw4w9WgXcQ")).unwrap(),
            bytes
        );
        assert_eq!(leftovers(&dir), ["dQw4w9WgXcQ.m4a"]);
        assert_eq!(
            progress.counts(),
            (bytes.len() as u64, Some(bytes.len() as u64))
        );
        let request = server.asked.recv().unwrap();
        assert!(
            request.starts_with("GET /api/stream/dQw4w9WgXcQ?fmt=m4a&ahead=1 "),
            "{request}"
        );
        assert!(
            request.to_ascii_lowercase().ends_with("bearer tok"),
            "{request}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_track_cut_short_is_not_kept() {
        let bytes = crate::audio::mp4::tests::file(2, true);
        let server = serve(200, "audio/mp4", bytes.clone(), bytes.len() / 2);
        let dir = scratch("short");
        let outcome = run(&api(&server), &dir, &track(), 1, &Progress::default());
        assert!(matches!(outcome, Err(Failure::Other(_))), "{outcome:?}");
        assert!(leftovers(&dir).is_empty(), "{:?}", leftovers(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_the_server_refuses_is_a_failure_with_its_reason() {
        let server = serve(
            503,
            "application/json",
            r#"{"error":"Bài này không phát được"}"#.as_bytes().to_vec(),
            usize::MAX,
        );
        let dir = scratch("refused");
        let Err(Failure::Other(why)) = run(&api(&server), &dir, &track(), 1, &Progress::default())
        else {
            panic!("expected a failure");
        };
        assert!(
            why.contains("503") && why.contains("không phát được"),
            "{why}"
        );
        assert!(leftovers(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_is_not_audio_is_not_kept() {
        let server = serve(200, "text/html", b"<html>".to_vec(), usize::MAX);
        let dir = scratch("html");
        assert!(run(&api(&server), &dir, &track(), 1, &Progress::default()).is_err());
        assert!(leftovers(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn audio_the_player_cannot_read_is_not_kept() {
        let server = serve(200, "audio/mp4", vec![9u8; 5000], usize::MAX);
        let dir = scratch("unreadable");
        assert!(run(&api(&server), &dir, &track(), 1, &Progress::default()).is_err());
        assert!(leftovers(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_cancelled_download_leaves_nothing_behind() {
        let bytes = crate::audio::mp4::tests::file(2, true);
        let server = serve(200, "audio/mp4", bytes.clone(), bytes.len());
        let dir = scratch("cancelled");
        let progress = Progress::default();
        progress.cancel();
        let outcome = run(&api(&server), &dir, &track(), 1, &progress).expect("not a failure");
        assert!(matches!(outcome, Fetched::Cancelled));
        assert!(!disk::audio_path(&dir, "dQw4w9WgXcQ").exists());
        assert!(leftovers(&dir).is_empty(), "{:?}", leftovers(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_server_that_cannot_be_reached_is_a_failure() {
        let api = Api::new("http://127.0.0.1:1".into());
        let dir = scratch("unreachable");
        assert!(matches!(
            run(&api, &dir, &track(), 1, &Progress::default()),
            Err(Failure::Other(_))
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
