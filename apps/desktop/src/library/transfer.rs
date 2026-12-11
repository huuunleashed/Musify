//! Moving a library between devices as a file (`apps/web/src/library/transfer.ts`): export
//! everything to JSON, import by merging, so nothing already here is lost. The file is the web's,
//! field for field, so one made by the web app imports here and the other way round.
//! "Xuất thư viện" and "Nhập thư viện" are on the Settings page (`views::settings`).

use std::path::{Path, PathBuf};

use rune::{FileDialogOptions, Tx};
use serde::Serialize;
use serde_json::Value;

use super::model::{HISTORY_LIMIT, HistoryEntry, LibraryData, Playlist, Saved, sanitize_library};
use super::now_ms;
use crate::app::State;

const FORMAT: &str = "musify-library";
/// What this file was called before the app was renamed: still read.
const FORMER_FORMAT: &str = "aurora-library";
const VERSION: u32 = 1;
/// A file far larger than any library is not one: it is not read.
const MOST_BYTES: u64 = 64 << 20;

/// The file, its keys in the order the web writes them.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Export<'a> {
    format: &'static str,
    version: u32,
    exported_at: i64,
    favorites: &'a [Saved],
    history: &'a [HistoryEntry],
    playlists: &'a [Playlist],
}

/// The library as the file holds it (`exportLibrary`): favourites, history and playlists, not
/// the recent searches, indented by two spaces as `JSON.stringify(…, null, 2)` does.
pub fn export_library(data: &LibraryData, exported_at: f64) -> String {
    let file = Export {
        format: FORMAT,
        version: VERSION,
        exported_at: exported_at as i64,
        favorites: &data.synced.favorites,
        history: &data.synced.history,
        playlists: &data.synced.playlists,
    };
    serde_json::to_string_pretty(&file).unwrap_or_default()
}

/// Reads an exported file. `None` if it is not a library export at all.
pub fn parse_library_file(text: &str) -> Option<LibraryData> {
    let value: Value = serde_json::from_str(text).ok()?;
    match value.get("format").and_then(Value::as_str) {
        Some(FORMAT | FORMER_FORMAT) => Some(sanitize_library(&value)),
        _ => None,
    }
}

/// Combines two libraries. Existing entries win on conflicts and keep their order; new ones are
/// added after them. Playlists with the same id are merged track by track.
pub fn merge_libraries(existing: &LibraryData, incoming: &LibraryData) -> LibraryData {
    let (have, other) = (&existing.synced, &incoming.synced);

    let mut favorites = have.favorites.clone();
    for track in &other.favorites {
        if !favorites.iter().any(|t| t.id == track.id) {
            favorites.push(track.clone());
        }
    }

    // One entry per track, keeping whichever play was more recent (a track keeps the place it
    // first had, as a `Map` does, so equal times sort as they would on the web).
    let mut latest: Vec<HistoryEntry> = Vec::new();
    for entry in have.history.iter().chain(&other.history) {
        match latest.iter_mut().find(|e| e.track.id == entry.track.id) {
            Some(seen) if entry.played_at > seen.played_at => *seen = entry.clone(),
            Some(_) => {}
            None => latest.push(entry.clone()),
        }
    }
    latest.sort_by(|a, b| b.played_at.total_cmp(&a.played_at));
    latest.truncate(HISTORY_LIMIT);

    let mut playlists: Vec<Playlist> = have
        .playlists
        .iter()
        .map(|playlist| {
            let Some(theirs) = other.playlists.iter().find(|p| p.id == playlist.id) else {
                return playlist.clone();
            };
            let mut merged = playlist.clone();
            for track in &theirs.tracks {
                if !playlist.tracks.iter().any(|t| t.id == track.id) {
                    merged.tracks.push(track.clone());
                }
            }
            merged
        })
        .collect();
    for playlist in &other.playlists {
        if !have.playlists.iter().any(|p| p.id == playlist.id) {
            playlists.push(playlist.clone());
        }
    }

    LibraryData {
        synced: super::model::Synced {
            favorites,
            history: latest,
            playlists,
        },
        recent_searches: existing.recent_searches.clone(),
    }
}

/// What an import added, for the confirmation message (`importSummary`).
pub fn import_summary(before: &LibraryData, after: &LibraryData) -> String {
    let favorites = after.synced.favorites.len() as i64 - before.synced.favorites.len() as i64;
    let playlists = after.synced.playlists.len() as i64 - before.synced.playlists.len() as i64;
    if favorites == 0 && playlists == 0 {
        return "Thư viện đã có đủ, không có gì mới để thêm.".into();
    }
    format!("Đã thêm {favorites} bài yêu thích và {playlists} playlist.")
}

/// `2026-12-11`, the day in UTC, as `new Date(ms).toISOString().slice(0, 10)` writes it.
pub fn iso_date(ms: f64) -> String {
    let days = (ms as i64).div_euclid(86_400_000);
    // Howard Hinnant's `civil_from_days`.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// The name the Save dialog proposes.
pub fn file_name(ms: f64) -> String {
    format!("musify-thu-vien-{}.json", iso_date(ms))
}

fn file_options(title: &str) -> FileDialogOptions {
    FileDialogOptions {
        title: title.into(),
        ..FileDialogOptions::default()
    }
    .filter("Thư viện Musify (.json)", &["json"])
}

/// "Xuất thư viện": asks where to save, then writes the file.
pub fn export_to_file(tx: &mut Tx) {
    let options = FileDialogOptions {
        file_name: Some(file_name(now_ms())),
        ..file_options("Xuất thư viện")
    };
    tx.save_file(options, |s: &mut State, result, _: &mut Tx| match result {
        Ok(Some(path)) => {
            let text = export_library(&s.library.data, now_ms());
            match std::fs::write(with_extension(path), text) {
                Ok(()) => s.toast.show("Đã xuất thư viện"),
                Err(e) => {
                    eprintln!("musify: could not write the library: {e}");
                    s.toast.show("Không lưu được tệp này.");
                }
            }
        }
        Ok(None) => {}
        Err(e) => {
            eprintln!("musify: no file dialog: {e}");
            s.toast.show("Không mở được hộp chọn tệp.");
        }
    });
}

/// A name typed without its extension is saved with one.
fn with_extension(path: PathBuf) -> PathBuf {
    if path.extension().is_some() {
        path
    } else {
        path.with_extension("json")
    }
}

/// "Nhập thư viện": asks for a file, then merges it in.
pub fn import_from_file(tx: &mut Tx) {
    tx.open_file(
        file_options("Nhập thư viện"),
        |s: &mut State, result, _: &mut Tx| match result {
            Ok(Some(path)) => import_file(s, &path),
            Ok(None) => {}
            Err(e) => {
                eprintln!("musify: no file dialog: {e}");
                s.toast.show("Không mở được hộp chọn tệp.");
            }
        },
    );
}

fn import_file(s: &mut State, path: &Path) {
    let big = std::fs::metadata(path).is_ok_and(|m| m.len() > MOST_BYTES);
    let text = if big {
        None
    } else {
        match std::fs::read(path) {
            // Read as a browser reads a file's text: what is not UTF-8 is replaced.
            Ok(bytes) => Some(String::from_utf8_lossy(&bytes).into_owned()),
            Err(e) => {
                eprintln!("musify: could not read {}: {e}", path.display());
                s.toast.show("Không đọc được tệp này.");
                return;
            }
        }
    };
    let Some(incoming) = text.as_deref().and_then(parse_library_file) else {
        s.toast.show("Tệp này không phải bản xuất thư viện Musify");
        return;
    };
    let before = s.library.data.clone();
    s.library.import_data(&incoming);
    s.toast.show(import_summary(&before, &s.library.data));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::model::Synced;
    use serde_json::json;

    fn track(id: &str) -> Saved {
        Saved {
            id: id.into(),
            title: id.into(),
            artist: "A".into(),
            thumbnail: None,
            duration: Some(100.0),
        }
    }

    fn playlist(id: &str, name: &str, created: f64, tracks: &[&str]) -> Playlist {
        Playlist {
            id: id.into(),
            name: name.into(),
            created_at: created,
            tracks: tracks.iter().map(|t| track(t)).collect(),
        }
    }

    fn entry(id: &str, played_at: f64) -> HistoryEntry {
        HistoryEntry {
            track: track(id),
            played_at,
        }
    }

    fn library(
        favorites: &[&str],
        history: Vec<HistoryEntry>,
        playlists: Vec<Playlist>,
    ) -> LibraryData {
        LibraryData {
            synced: Synced {
                favorites: favorites.iter().map(|t| track(t)).collect(),
                history,
                playlists,
            },
            recent_searches: Vec::new(),
        }
    }

    fn ids(tracks: &[Saved]) -> Vec<&str> {
        tracks.iter().map(|t| t.id.as_str()).collect()
    }

    #[test]
    fn it_round_trips_favourites_history_and_playlists_but_not_search_terms() {
        let mut data = library(
            &["a"],
            vec![entry("b", 5.0)],
            vec![playlist("p", "P", 1.0, &["c"])],
        );
        data.recent_searches = vec!["private".into()];
        let file = export_library(&data, 1000.0);
        assert!(!file.contains("private"));
        let mut expected = data.clone();
        expected.recent_searches.clear();
        assert_eq!(parse_library_file(&file), Some(expected));
    }

    #[test]
    fn it_reads_files_exported_before_the_app_was_renamed() {
        let file = export_library(&library(&["a"], vec![], vec![]), 1000.0)
            .replace("musify-library", "aurora-library");
        let read = parse_library_file(&file).expect("still read");
        assert_eq!(ids(&read.synced.favorites), ["a"]);
    }

    #[test]
    fn it_rejects_files_that_are_not_library_exports() {
        assert_eq!(parse_library_file("not json"), None);
        assert_eq!(parse_library_file("{\"favorites\":[]}"), None);
        assert_eq!(parse_library_file("[]"), None);
        assert_eq!(parse_library_file("{\"format\":\"something-else\"}"), None);
        assert_eq!(parse_library_file("null"), None);
    }

    /// What the web's `exportLibrary` writes for the fixtures of `transfer.test.ts` (made by
    /// running it: `exportLibrary({ favorites: [a], history: [b at 5], playlists: [p] }, 1000)`).
    const FROM_THE_WEB: &str = r#"{
  "format": "musify-library",
  "version": 1,
  "exportedAt": 1000,
  "favorites": [
    {
      "id": "a",
      "title": "a",
      "artist": "A",
      "thumbnail": null,
      "duration": 100
    }
  ],
  "history": [
    {
      "track": {
        "id": "b",
        "title": "b",
        "artist": "A",
        "thumbnail": null,
        "duration": 100
      },
      "playedAt": 5
    }
  ],
  "playlists": [
    {
      "id": "p",
      "name": "P",
      "createdAt": 1,
      "tracks": [
        {
          "id": "c",
          "title": "c",
          "artist": "A",
          "thumbnail": null,
          "duration": 100
        }
      ]
    }
  ]
}"#;

    #[test]
    fn a_file_the_web_wrote_reads_here_and_the_one_written_here_is_the_same_text() {
        let read = parse_library_file(FROM_THE_WEB).expect("the web's file reads");
        let expected = library(
            &["a"],
            vec![entry("b", 5.0)],
            vec![playlist("p", "P", 1.0, &["c"])],
        );
        assert_eq!(read, expected);
        // And back: byte for byte what `JSON.stringify(…, null, 2)` wrote.
        assert_eq!(export_library(&read, 1000.0), FROM_THE_WEB);
    }

    #[test]
    fn a_track_keeps_every_field_through_a_trip() {
        let mut data = library(&[], vec![], vec![]);
        data.synced.favorites = vec![Saved {
            id: "x".into(),
            title: "Lạc Trôi \"live\"".into(),
            artist: "Sơn Tùng M-TP".into(),
            thumbnail: Some("https://i.ytimg.com/vi/x/hq.jpg".into()),
            duration: Some(215.5),
        }];
        let again = parse_library_file(&export_library(&data, 7.0)).unwrap();
        assert_eq!(again.synced.favorites, data.synced.favorites);
        let value: Value = serde_json::from_str(&export_library(&data, 7.0)).unwrap();
        assert_eq!(value["favorites"][0]["duration"], json!(215.5));
        assert_eq!(value["exportedAt"], json!(7));
    }

    #[test]
    fn new_favourites_come_after_existing_ones_without_duplicates() {
        let merged = merge_libraries(
            &library(&["a", "b"], vec![], vec![]),
            &library(&["b", "c"], vec![], vec![]),
        );
        assert_eq!(ids(&merged.synced.favorites), ["a", "b", "c"]);
    }

    #[test]
    fn the_most_recent_play_of_each_track_is_kept_newest_first() {
        let merged = merge_libraries(
            &library(&[], vec![entry("a", 10.0)], vec![]),
            &library(&[], vec![entry("a", 30.0), entry("b", 20.0)], vec![]),
        );
        let got: Vec<_> = merged
            .synced
            .history
            .iter()
            .map(|e| (e.track.id.as_str(), e.played_at))
            .collect();
        assert_eq!(got, [("a", 30.0), ("b", 20.0)]);
    }

    #[test]
    fn history_stays_within_its_limit() {
        let many: Vec<HistoryEntry> = (0..HISTORY_LIMIT + 50)
            .map(|i| entry(&format!("t{i}"), i as f64))
            .collect();
        let merged = merge_libraries(&library(&[], vec![], vec![]), &library(&[], many, vec![]));
        assert_eq!(merged.synced.history.len(), HISTORY_LIMIT);
        assert_eq!(
            merged.synced.history[0].track.id,
            format!("t{}", HISTORY_LIMIT + 49)
        );
    }

    #[test]
    fn playlists_with_the_same_id_are_merged_and_the_rest_are_appended() {
        let merged = merge_libraries(
            &library(&[], vec![], vec![playlist("p", "Mine", 1.0, &["a"])]),
            &library(
                &[],
                vec![],
                vec![
                    playlist("p", "Theirs", 9.0, &["a", "b"]),
                    playlist("q", "New", 2.0, &[]),
                ],
            ),
        );
        let names: Vec<_> = merged
            .synced
            .playlists
            .iter()
            .map(|p| p.name.as_str())
            .collect();
        assert_eq!(names, ["Mine", "New"]);
        assert_eq!(ids(&merged.synced.playlists[0].tracks), ["a", "b"]);
    }

    #[test]
    fn search_terms_are_never_imported() {
        let mut mine = library(&[], vec![], vec![]);
        mine.recent_searches = vec!["mine".into()];
        let mut theirs = library(&[], vec![], vec![]);
        theirs.recent_searches = vec!["theirs".into()];
        assert_eq!(merge_libraries(&mine, &theirs).recent_searches, ["mine"]);
    }

    #[test]
    fn the_summary_says_what_was_added_or_that_nothing_was() {
        let before = library(&["a"], vec![], vec![]);
        assert!(import_summary(&before, &before).contains("không có gì mới"));
        let after = library(&["a", "b"], vec![], vec![playlist("p", "P", 1.0, &[])]);
        assert_eq!(
            import_summary(&before, &after),
            "Đã thêm 1 bài yêu thích và 1 playlist."
        );
    }

    #[test]
    fn the_file_is_named_for_the_day_in_utc() {
        // 2026-12-11 at 11:00 UTC, and the same day at 19:30 UTC.
        assert_eq!(iso_date(1_796_986_800_000.0), "2026-12-11");
        assert_eq!(
            file_name(1_796_986_800_000.0 + 8.5 * 3_600_000.0),
            "musify-thu-vien-2026-12-11.json"
        );
        assert_eq!(iso_date(0.0), "1970-01-01");
        // A leap day, and the day after it.
        assert_eq!(iso_date(1_709_164_800_000.0), "2024-02-29");
        assert_eq!(iso_date(1_709_251_200_000.0), "2024-03-01");
        assert_eq!(iso_date(951_782_400_000.0), "2000-02-29");
    }

    #[test]
    fn a_name_typed_without_an_extension_is_saved_as_json() {
        assert_eq!(
            with_extension(PathBuf::from("C:/x/backup")),
            PathBuf::from("C:/x/backup.json")
        );
        assert_eq!(
            with_extension(PathBuf::from("C:/x/backup.json")),
            PathBuf::from("C:/x/backup.json")
        );
    }
}
