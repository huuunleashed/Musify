//! What went wrong on this computer, for finding out why the music stuttered or the app closed:
//! `%LOCALAPPDATA%\Musify\playback.log`. A release build has no console. A line is a time (UTC)
//! and what happened; no titles, no account, nothing that is sent anywhere.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::mpsc::{Sender, channel};
use std::time::{SystemTime, UNIX_EPOCH};

const NAME: &str = "playback.log";
/// Past this the file becomes `playback.old.log` and a new one begins.
const MOST: u64 = 256 << 10;

static LINES: OnceLock<Sender<String>> = OnceLock::new();

fn path() -> Option<PathBuf> {
    rune::dirs::AppDirs::new("Musify").map(|d| d.state().join(NAME))
}

/// Starts the writer, and has a panic written down before the app closes on it.
pub fn start() {
    let (tx, rx) = channel::<String>();
    if LINES.set(tx).is_err() {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("musify-diary".into())
        .spawn(move || {
            for line in rx {
                write(&line);
            }
        });
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        write(&format!(
            "{} the app failed: {info}",
            stamp(SystemTime::now())
        ));
        before(info);
    }));
    note(concat!("Musify ", env!("CARGO_PKG_VERSION"), " started"));
}

/// Writes a line down. Returns at once: a thread of its own does the writing.
pub fn note(what: &str) {
    if cfg!(debug_assertions) {
        eprintln!("musify: {what}");
    }
    if let Some(lines) = LINES.get() {
        let _ = lines.send(format!("{} {what}", stamp(SystemTime::now())));
    }
}

fn write(line: &str) {
    let Some(path) = path() else { return };
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > MOST) {
        let _ = std::fs::rename(&path, path.with_extension("old.log"));
    }
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "{line}");
    }
}

/// `2026-12-16 13:46:33`, UTC.
fn stamp(at: SystemTime) -> String {
    let secs = at.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (days, s) = (secs / 86_400, secs % 86_400);
    // Days to a date, counting years from 1 March (Howard Hinnant's `civil_from_days`).
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}",
        s / 3600,
        s / 60 % 60,
        s % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn stamps_a_line_with_the_date_and_time() {
        let at = |s| stamp(UNIX_EPOCH + Duration::from_secs(s));
        assert_eq!(at(0), "1970-01-01 00:00:00");
        assert_eq!(at(951_826_154), "2000-02-29 12:09:14");
        assert_eq!(at(1_797_428_793), "2026-12-16 13:46:33");
    }
}
