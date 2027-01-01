//! Playback against a server that behaves as the live one does on a bad day: a request that
//! reaches past the quick opening waits while the whole file's address is looked up (5 of 48
//! songs waited over 6 s in the 2026-12 logs, the longest 15 s), and sometimes the file that
//! comes is another one, the 360p video's.
//!
//! They play real music in real time, so they are run by hand:
//! `MUSIFY_CHECK_DASH=<itag 140> MUSIFY_CHECK_MP4=<itag 18> cargo test stall_tests -- --ignored
//! --nocapture --test-threads 1`.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::sleep;
use std::time::{Duration, Instant};

use super::engine::{Engine, Input};
use super::filter::Mix;

/// Where the quick opening ends.
const JOIN: usize = 650_000;

struct Server {
    audio: Vec<u8>,
    /// What is served once the join has found another file.
    video: Option<Vec<u8>>,
    hold: Duration,
    began: Instant,
    joined: AtomicBool,
    found: AtomicBool,
}

impl Server {
    fn start(audio: Vec<u8>, video: Option<Vec<u8>>, hold: Duration) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
        let url = format!(
            "http://localhost:{}/track",
            listener.local_addr().expect("an address").port()
        );
        let server = Arc::new(Self {
            audio,
            video,
            hold,
            began: Instant::now(),
            joined: AtomicBool::new(false),
            found: AtomicBool::new(false),
        });
        std::thread::spawn(move || {
            for client in listener.incoming().flatten() {
                let server = server.clone();
                std::thread::spawn(move || server.serve(client));
            }
        });
        url
    }

    fn serve(&self, mut client: TcpStream) {
        let mut reader = BufReader::new(client.try_clone().expect("a reader"));
        loop {
            let (mut head, mut range, mut line) = (false, None, String::new());
            if reader.read_line(&mut line).unwrap_or(0) == 0 {
                return;
            }
            head |= line.starts_with("HEAD");
            loop {
                line.clear();
                if reader.read_line(&mut line).unwrap_or(0) == 0 {
                    return;
                }
                if line.trim().is_empty() {
                    break;
                }
                if let Some(r) = line.to_ascii_lowercase().strip_prefix("range: bytes=") {
                    let (a, b) = r.trim().split_once('-').expect("a range");
                    range = Some((a.parse::<usize>().expect("a start"), b.parse().ok()));
                }
            }
            let other = self.video.as_ref();
            let switched = other.is_some() && self.joined.load(Ordering::Acquire);
            let file = match other {
                Some(v) if switched => v,
                _ => &self.audio,
            };
            let (start, end) = range
                .map_or((0, file.len() - 1), |(a, b): (usize, Option<usize>)| {
                    (a, b.unwrap_or(usize::MAX).min(file.len() - 1))
                });
            if !head && !switched && end >= JOIN {
                // The lookup starts with the track and everyone past the opening waits for it.
                sleep(self.hold.saturating_sub(self.began.elapsed()));
                if other.is_some() {
                    self.joined.store(true, Ordering::Release);
                    return;
                }
            } else if switched && !self.found.swap(true, Ordering::AcqRel) {
                // The other file's own lookup.
                sleep(self.hold);
            }
            let answer = format!(
                "HTTP/1.1 {}\r\nContent-Type: audio/mp4\r\nAccept-Ranges: bytes\r\nContent-Length: {}\r\n{}\r\n",
                if range.is_some() {
                    "206 Partial Content"
                } else {
                    "200 OK"
                },
                end + 1 - start,
                range.map_or(String::new(), |_| format!(
                    "Content-Range: bytes {start}-{end}/{}\r\n",
                    file.len()
                )),
            );
            if client.write_all(answer.as_bytes()).is_err()
                || (!head && client.write_all(&file[start..=end]).is_err())
            {
                return;
            }
        }
    }
}

/// Plays for `seconds` from `at` and returns how long nothing came out after the first sound,
/// and how far the music got.
fn listen(url: String, at: f64, seconds: u64) -> (Duration, f64) {
    let engine = Engine::open(
        Input::Remote {
            url,
            token: None,
            local_id: None,
        },
        at,
        Mix::default(),
        true,
        None,
    );
    let began = Instant::now();
    while engine.is_loading() && began.elapsed() < Duration::from_secs(20) {
        sleep(Duration::from_millis(5));
    }
    let (heard, mut silent, mut last) = (Instant::now(), Duration::ZERO, Instant::now());
    while heard.elapsed() < Duration::from_secs(seconds) {
        sleep(Duration::from_millis(10));
        engine.poll();
        if engine.is_loading() || engine.failure().is_some() {
            silent += last.elapsed();
        }
        last = Instant::now();
    }
    if let Some(why) = engine.failure() {
        println!("failed: {why:?}");
    }
    (silent, engine.time())
}

fn file(var: &str) -> Vec<u8> {
    std::fs::read(std::env::var(var).unwrap_or_else(|_| panic!("set {var}"))).expect("the file")
}

#[test]
#[ignore = "plays real music in real time"]
fn a_slow_join_is_not_heard() {
    let url = Server::start(file("MUSIFY_CHECK_DASH"), None, Duration::from_secs(12));
    let (silent, reached) = listen(url, 0.0, 20);
    println!("slow join: silent for {silent:?}, reached {reached:.1} s of 20");
    assert!(silent < Duration::from_millis(100), "silent for {silent:?}");
}

#[test]
#[ignore = "plays real music in real time"]
fn a_join_to_another_file_is_not_heard() {
    let url = Server::start(
        file("MUSIFY_CHECK_DASH"),
        Some(file("MUSIFY_CHECK_MP4")),
        Duration::from_secs(5),
    );
    // Past the end of what the opening held (about 40 s).
    let (silent, reached) = listen(url, 0.0, 55);
    println!("another file: silent for {silent:?}, reached {reached:.1} s of 55");
    assert!(silent < Duration::from_millis(100), "silent for {silent:?}");
}

#[test]
#[ignore = "needs yt-dlp, network and a Windows sound device"]
fn device_playback_and_server_fallback() {
    let fallback = Server::start(file("MUSIFY_CHECK_DASH"), None, Duration::ZERO);
    for (id, url) in [
        ("invalid", fallback),
        ("y2ey0IfnkSE", "http://localhost:1/unreachable".into()),
    ] {
        let engine = Engine::open(
            Input::Remote {
                url,
                token: None,
                local_id: Some(id.into()),
            },
            0.0,
            Mix {
                muted: true,
                ..Mix::default()
            },
            true,
            None,
        );
        let began = Instant::now();
        for target in [0.5, 3.5] {
            if target > 1.0 {
                engine.seek(3.0);
            }
            while engine.time() < target {
                engine.poll();
                assert_eq!(engine.failure(), None, "{id}");
                assert!(began.elapsed() < Duration::from_secs(24), "{id} timed out");
                sleep(Duration::from_millis(20));
            }
        }
        println!("{id} played and sought in {:?}", began.elapsed());
    }
}

#[test]
#[ignore = "needs a Windows audio device and a long generated AAC fixture"]
fn device_recovers_without_server() {
    let audio = file("MUSIFY_CHECK_DASH");
    assert!(audio.len() > 4 << 20);
    let engine = Engine::open(
        Input::Remote {
            url: "http://localhost:1/unreachable".into(),
            token: None,
            local_id: Some(Server::start(audio, None, Duration::ZERO)),
        },
        0.0,
        Mix {
            muted: true,
            ..Mix::default()
        },
        true,
        None,
    );
    let began = Instant::now();
    for target in [0.5, 250.5] {
        if target > 1.0 {
            // Seek beyond the two MiB read-ahead so the cancelled stream must reopen.
            engine.interrupt_stream();
            engine.seek(250.0);
        }
        while engine.time() < target {
            engine.poll();
            assert_eq!(engine.failure(), None);
            assert!(
                began.elapsed() < Duration::from_secs(25),
                "recovery timed out"
            );
            sleep(Duration::from_millis(20));
        }
    }
}
