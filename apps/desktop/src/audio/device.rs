//! Bundled Windows-side lookup. Only an audio URL crosses the process boundary.
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

fn executable() -> Option<PathBuf> {
    let helper = std::env::current_exe().ok()?.with_file_name("yt-dlp.exe");
    helper.is_file().then_some(helper)
}

fn media_url(value: &str) -> Option<String> {
    let uri = value.trim().parse::<ureq::http::Uri>().ok()?;
    let host = uri.host()?;
    (uri.scheme_str() == Some("https")
        && host.ends_with(".googlevideo.com")
        && uri.authority()?.as_str() == host
        && uri.path() == "/videoplayback")
        .then(|| value.trim().to_owned())
}

// The demuxer can also read AAC-LC interleaved with video in format 18.
// Prefer audio alone unless the previous audio URL already failed to open.
const AUDIO: &str = "140[protocol=https]/ba[protocol=https][ext=m4a][acodec=mp4a.40.2]";
const MP4: &str = "18[protocol=https][acodec=mp4a.40.2]";
const CLIENTS: [&str; 2] = ["visionos", "android_vr,visionos"];

pub fn open<T>(
    id: &str,
    stop: &AtomicBool,
    mut accept: impl FnMut(&str) -> Result<T, &'static str>,
) -> Option<T> {
    // The integration test serves generated AAC on loopback and forces
    // the first lookup to fail. Release builds only accept video IDs.
    #[cfg(test)]
    if id.starts_with("http://localhost:") {
        return attempts(stop, |clients| {
            if clients == CLIENTS[0] {
                Err("simulated lookup failure")
            } else {
                accept(id)
            }
        });
    }
    if stop.load(Ordering::Acquire)
        || id.len() != 11
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    {
        return None;
    }
    let Some(helper) = executable() else {
        crate::diary::note("device playback: helper missing");
        return None;
    };
    let mut media_failed = false;
    attempts(stop, |clients| {
        let format = if clients == CLIENTS[0] {
            AUDIO.to_owned()
        } else if media_failed {
            format!("{MP4}/{AUDIO}")
        } else {
            format!("{AUDIO}/{MP4}")
        };
        let url = resolve(&helper, id, clients, &format, stop)?;
        if stop.load(Ordering::Acquire) {
            return Err("cancelled");
        }
        media_failed = true;
        accept(&url)
    })
}

fn attempts<T>(
    stop: &AtomicBool,
    mut run: impl FnMut(&str) -> Result<T, &'static str>,
) -> Option<T> {
    for clients in CLIENTS {
        if stop.load(Ordering::Acquire) {
            break;
        }
        let began = Instant::now();
        match run(clients) {
            Ok(value) => return Some(value),
            Err(_) if stop.load(Ordering::Acquire) => break,
            Err(reason) => crate::diary::note(&format!(
                "device playback ({clients}, {:.1}s): {reason}",
                began.elapsed().as_secs_f32()
            )),
        }
    }
    None
}

fn resolve(
    helper: &std::path::Path,
    id: &str,
    clients: &str,
    format: &str,
    stop: &AtomicBool,
) -> Result<String, &'static str> {
    let mut cmd = Command::new(helper);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd
        .args([
            "--ignore-config",
            "--no-plugin-dirs",
            "--no-js-runtimes",
            "--no-playlist",
            "--no-cache-dir",
            "--extractor-retries",
            "0",
            "--retries",
            "0",
            "--socket-timeout",
            "4",
            "--extractor-args",
            &format!("youtube:player_client={clients}"),
            "-f",
            format,
            "-g",
        ])
        .arg(format!("https://www.youtube.com/watch?v={id}"))
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|_| "helper launch failed")?;
    let deadline = Instant::now() + Duration::from_secs(10);
    // Drain concurrently so a long signed address cannot fill the Windows pipe.
    let out = child.stdout.take().ok_or("helper pipe missing")?;
    let reader = std::thread::Builder::new().spawn(move || {
        let mut text = String::new();
        out.take(16384).read_to_string(&mut text).ok()?;
        media_url(&text)
    });
    let Ok(reader) = reader else {
        let _ = child.kill();
        let _ = child.wait();
        return Err("reader unavailable");
    };
    while !stop.load(Ordering::Acquire) && Instant::now() < deadline {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => {
                return reader.join().ok().flatten().ok_or("no valid media URL");
            }
            Ok(Some(_)) => return Err("lookup failed"),
            Err(_) => break,
            Ok(None) => std::thread::sleep(Duration::from_millis(40)),
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    Err(if Instant::now() >= deadline {
        "lookup timed out"
    } else {
        "lookup interrupted"
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_a_single_https_media_address() {
        assert!(media_url("https://rr1.googlevideo.com/videoplayback?a=1\r\n").is_some());
        for bad in [
            "http://rr1.googlevideo.com/videoplayback",
            "https://evilgooglevideo.com/videoplayback",
            "https://user@rr1.googlevideo.com/videoplayback",
            "https://rr1.googlevideo.com/videoplayback\nother",
        ] {
            assert!(media_url(bad).is_none());
        }
    }

    #[test]
    fn retries_the_whole_open_and_stops_after_success_or_cancellation() {
        let stop = AtomicBool::new(false);
        let mut calls = Vec::new();
        assert_eq!(
            attempts(&stop, |client| {
                calls.push(client.to_owned());
                if calls.len() == 1 {
                    Err("media open failed")
                } else {
                    Ok(42)
                }
            }),
            Some(42)
        );
        assert_eq!(calls, CLIENTS);
        let mut count = 0;
        assert_eq!(
            attempts(&stop, |_| {
                count += 1;
                Ok(1)
            }),
            Some(1)
        );
        assert_eq!(count, 1);
        assert_eq!(
            attempts::<()>(&stop, |_| {
                count += 1;
                stop.store(true, Ordering::Release);
                Err("cancelled")
            }),
            None
        );
        assert_eq!(count, 2);
    }
}
