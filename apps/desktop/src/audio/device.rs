//! Optional Windows-side lookup. Only an audio URL crosses the process boundary.
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

fn executable() -> Option<PathBuf> {
    let beside = std::env::current_exe().ok()?.with_file_name("yt-dlp.exe");
    std::iter::once(beside)
        .chain(
            std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
                .filter(|dir| dir.is_absolute())
                .map(|dir| dir.join("yt-dlp.exe")),
        )
        .find(|path| path.is_file())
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

pub fn resolve(id: &str, stop: &AtomicBool) -> Option<String> {
    if stop.load(Ordering::Acquire)
        || id.len() != 11
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    {
        return None;
    }
    let mut cmd = Command::new(executable()?);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd
        .args([
            "--ignore-config",
            "--no-playlist",
            "--no-cache-dir",
            "--extractor-retries",
            "0",
            "--retries",
            "0",
            "--socket-timeout",
            "4",
            "--extractor-args",
            "youtube:player_client=visionos",
            "-f",
            "140",
            "-g",
        ])
        .arg(format!("https://www.youtube.com/watch?v={id}"))
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let deadline = Instant::now() + Duration::from_secs(7);
    // Drain concurrently so a long signed address cannot fill the Windows pipe.
    let out = child.stdout.take()?;
    let reader = std::thread::Builder::new().spawn(move || {
        let mut text = String::new();
        out.take(16384).read_to_string(&mut text).ok()?;
        media_url(&text)
    });
    while reader.is_ok() && !stop.load(Ordering::Acquire) && Instant::now() < deadline {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return reader.ok()?.join().ok()?,
            Ok(Some(_)) => return None,
            Err(_) => break,
            Ok(None) => std::thread::sleep(Duration::from_millis(40)),
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    None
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
}
