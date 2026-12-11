//! The downloads' files, in the local app data folder (`%LOCALAPPDATA%\Musify\downloads`): one
//! `<id>.m4a` per track and `index.json` listing them, in the web's row shape
//! (`apps/web/src/downloads/db.ts` keeps the same two things in IndexedDB).
//!
//! A download is written under a temporary name and renamed when it is whole, so a crash or a
//! power cut leaves either a complete file or one the next launch sweeps away. The index is
//! written beside itself and renamed over the old one.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::model::{SavedTrack, parse_saved, to_row};

/// `<local app data>\Musify`, where the product's name is the folder a listener would look for.
const APP_FOLDER: &str = "Musify";
const INDEX: &str = "index.json";
const AUDIO_EXTENSION: &str = "m4a";
const PART_EXTENSION: &str = "part";

/// The folder downloads live in. Big files belong in Local, not in Roaming with the library:
/// `AppDirs::state` is `%LOCALAPPDATA%\Musify`, and `RUNE_DIRS_ROOT` moves it for test runs.
pub fn folder() -> Option<PathBuf> {
    rune::dirs::AppDirs::new(APP_FOLDER).map(|d| d.state().join("downloads"))
}

pub fn audio_path(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.{AUDIO_EXTENSION}"))
}

/// Where attempt `attempt` of a track is written until it is whole: one name per attempt, so a
/// cancelled attempt that is still winding down never shares a file with the next.
pub fn part_path(dir: &Path, id: &str, attempt: u64) -> PathBuf {
    dir.join(format!("{id}.{attempt}.{PART_EXTENSION}"))
}

pub fn index_path(dir: &Path) -> PathBuf {
    dir.join(INDEX)
}

/// The index as text.
pub fn index_text(rows: &[SavedTrack]) -> String {
    let tracks: Vec<Value> = rows.iter().map(to_row).collect();
    serde_json::to_string_pretty(&json!({ "version": 1, "tracks": tracks }))
        .unwrap_or_else(|_| String::from("{\"version\":1,\"tracks\":[]}"))
}

/// What the folder holds: the tracks the index lists whose audio is there whole, newest first.
/// Rows that no longer make sense (no file, a file of another size) are left out, and so are
/// half-written downloads, which are deleted. Audio nothing lists is deleted too, but only when
/// the index itself was read: an index that cannot be read must never cost the listener their
/// music.
pub fn load(dir: &Path) -> Vec<SavedTrack> {
    let raw: Option<Value> = std::fs::read_to_string(index_path(dir))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok());
    let listed = raw
        .as_ref()
        .and_then(|v| v.get("tracks"))
        .and_then(Value::as_array);
    let mut rows: Vec<SavedTrack> = listed
        .map(|list| list.iter().filter_map(parse_saved).collect())
        .unwrap_or_default();
    let mut seen = HashSet::new();
    rows.retain(|row| seen.insert(row.id.clone()) && whole(dir, row));
    rows.sort_by(|a, b| b.saved_at.total_cmp(&a.saved_at));
    sweep(dir, &rows, listed.is_some());
    rows
}

/// Whether the audio of a row is there, and the size the row remembers.
fn whole(dir: &Path, row: &SavedTrack) -> bool {
    match std::fs::metadata(audio_path(dir, &row.id)) {
        Ok(meta) => meta.is_file() && (row.size == 0 || meta.len() == row.size),
        Err(_) => false,
    }
}

/// Deletes half-written downloads, and, when `unlisted` says so, audio no row lists.
fn sweep(dir: &Path, keep: &[SavedTrack], unlisted: bool) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let wanted: HashSet<String> = keep
        .iter()
        .map(|r| format!("{}.{AUDIO_EXTENSION}", r.id))
        .collect();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let stray = name.ends_with(&format!(".{PART_EXTENSION}"))
            || (unlisted
                && name.ends_with(&format!(".{AUDIO_EXTENSION}"))
                && !wanted.contains(&name));
        if stray {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Deletes the audio of tracks that were removed.
pub fn remove_audio(dir: &Path, ids: &[String]) {
    for id in ids {
        let _ = std::fs::remove_file(audio_path(dir, id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::downloads::model::Kept;
    use crate::library::model::Saved;

    /// A folder of its own for one test.
    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("musify-downloads-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn row(id: &str, size: u64, saved_at: f64) -> SavedTrack {
        SavedTrack {
            id: id.into(),
            track: Saved {
                id: id.into(),
                title: format!("T {id}"),
                artist: "A".into(),
                thumbnail: None,
                duration: Some(200.0),
            },
            size,
            mime: "audio/mp4".into(),
            saved_at,
            lyrics: Kept::Unknown,
        }
    }

    fn write_index(dir: &Path, rows: &[SavedTrack]) {
        std::fs::write(index_path(dir), index_text(rows)).unwrap();
    }

    fn put(dir: &Path, id: &str, bytes: usize) {
        std::fs::write(audio_path(dir, id), vec![7u8; bytes]).unwrap();
    }

    #[test]
    fn what_was_written_is_read_back_newest_first() {
        let dir = scratch("roundtrip");
        put(&dir, "aaa", 10);
        put(&dir, "bbb", 20);
        let rows = [row("aaa", 10, 1.0), row("bbb", 20, 2.0)];
        write_index(&dir, &rows);
        let loaded = load(&dir);
        let ids: Vec<_> = loaded.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["bbb", "aaa"]);
        assert_eq!(loaded[0], rows[1]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_row_without_its_audio_or_with_the_wrong_amount_of_it_is_dropped() {
        let dir = scratch("dropped");
        put(&dir, "whole", 10);
        put(&dir, "short", 4);
        let rows = [
            row("whole", 10, 3.0),
            row("short", 10, 2.0),
            row("gone", 10, 1.0),
        ];
        write_index(&dir, &rows);
        let ids: Vec<_> = load(&dir).into_iter().map(|r| r.id).collect();
        assert_eq!(ids, ["whole"]);
        // The truncated file is not left behind to be mistaken for a download.
        assert!(!audio_path(&dir, "short").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn half_written_downloads_and_unlisted_audio_are_swept_away() {
        let dir = scratch("sweep");
        put(&dir, "kept", 5);
        put(&dir, "orphan", 5);
        std::fs::write(part_path(&dir, "half", 3), b"partial").unwrap();
        write_index(&dir, &[row("kept", 5, 1.0)]);
        load(&dir);
        let mut left: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(left, ["index.json", "kept.m4a"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn audio_is_never_swept_away_because_the_index_could_not_be_read() {
        let dir = scratch("unreadable");
        put(&dir, "aaa", 10);
        std::fs::write(index_path(&dir), "{ not json").unwrap();
        assert!(load(&dir).is_empty());
        assert!(audio_path(&dir, "aaa").exists());
        // No index at all is the same: nothing says the audio is not wanted.
        std::fs::remove_file(index_path(&dir)).unwrap();
        assert!(load(&dir).is_empty());
        assert!(audio_path(&dir, "aaa").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_or_broken_index_is_an_empty_one() {
        let dir = scratch("broken");
        assert!(load(&dir).is_empty());
        std::fs::write(index_path(&dir), "{ not json").unwrap();
        assert!(load(&dir).is_empty());
        std::fs::write(index_path(&dir), "[]").unwrap();
        assert!(load(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_track_listed_twice_is_kept_once() {
        let dir = scratch("twice");
        put(&dir, "aaa", 10);
        let rows = [row("aaa", 10, 1.0), row("aaa", 10, 2.0)];
        write_index(&dir, &rows);
        assert_eq!(load(&dir).len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn removing_audio_takes_only_the_named_tracks() {
        let dir = scratch("remove");
        put(&dir, "aaa", 1);
        put(&dir, "bbb", 1);
        remove_audio(&dir, &["aaa".to_owned(), "never-there".to_owned()]);
        assert!(!audio_path(&dir, "aaa").exists());
        assert!(audio_path(&dir, "bbb").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
