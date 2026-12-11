//! "Nhập playlist" (`apps/web/src/features/library/ImportPlaylist.tsx`): brings a playlist in
//! from elsewhere, from a YouTube, YouTube Music or Spotify link the server reads, a pasted list
//! of songs, or a CSV file. Songs without a YouTube id are found by search, a few at a time, and
//! only kept when they match (`model.rs`). The panel is `views::import`.
//!
//! Work goes to workers and comes back through one inbox, taken in `poll`. Each answer carries
//! the number of the attempt it belongs to, so a link read that was abandoned never lands on the
//! next one.

pub mod api;
pub mod model;

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rune::{FileDialogOptions, TextEdit, Tx, Waker};

use crate::api::{ApiError, Track};
use crate::app::{Route, State};
use crate::library::Tab;
use crate::library::model::Saved;
use model::{Found, ImportedList, Progress, Wanted, find_all, parse_csv_list, parse_text_list};

/// Where the songs come from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Source {
    /// "Đường link".
    #[default]
    Link,
    /// "Danh sách bài".
    Text,
}

/// A list read and ready to import: some tracks play as they are, others must be found.
#[derive(Clone, Debug, PartialEq)]
pub struct Pending {
    pub name: String,
    pub cover: Option<String>,
    pub ready: Vec<Track>,
    pub wanted: Vec<Wanted>,
    pub note: Option<String>,
    pub convert_url: Option<String>,
    /// Where it came from, in a few words.
    pub origin: &'static str,
}

/// What an import came to.
#[derive(Clone, Debug, PartialEq)]
pub struct Done {
    pub playlist: String,
    pub name: String,
    pub added: usize,
    pub total: usize,
    pub missing: Vec<Wanted>,
    pub stopped: bool,
    /// "Không tìm thấy N bài" unfolded.
    pub missing_open: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Phase {
    #[default]
    Input,
    Reading,
    Preview(Pending),
    /// Searching for `Pending::wanted`; how far it has got is `Import::progress`.
    Importing(Pending),
    Done(Done),
}

/// What a worker hands back.
enum Outcome {
    Read {
        run: u64,
        result: Result<ImportedList, ApiError>,
    },
    Found {
        run: u64,
        playlist: String,
        name: String,
        ready: usize,
        total: usize,
        found: Found,
        stopped: bool,
    },
}

/// The panel, as the web keeps it in `ImportPlaylist`'s state.
#[derive(Default)]
pub struct Import {
    /// The panel is up in place of the "Nhập playlist" button.
    pub open: bool,
    pub source: Source,
    pub link: TextEdit,
    pub text: TextEdit,
    /// "Tên playlist".
    pub name: TextEdit,
    pub phase: Phase,
    pub error: Option<String>,
    /// Which read or search is the current one.
    run: u64,
    cancel: Arc<AtomicBool>,
    progress: Arc<Mutex<Progress>>,
    /// The progress last shown, to tell when the window must draw again.
    shown: Progress,
    inbox: Arc<Mutex<Vec<Outcome>>>,
    waker: Option<Waker>,
}

impl Import {
    /// How far the search has got.
    pub fn progress(&self) -> Progress {
        *self.progress.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn stop_work(&self) {
        self.cancel.store(true, Ordering::Release);
    }
}

fn post(inbox: &Mutex<Vec<Outcome>>, waker: Option<&Waker>, outcome: Outcome) {
    if let Ok(mut list) = inbox.lock() {
        list.push(outcome);
    }
    if let Some(w) = waker {
        w();
    }
}

pub fn setup(s: &mut State, waker: Waker) {
    s.importer.waker = Some(waker);
}

// ---------------------------------------------------------------- the panel

/// "Nhập playlist": the panel opens.
pub fn open(s: &mut State) {
    s.importer.open = true;
}

/// "Đóng": whatever is running stops, and the panel starts again from nothing next time.
pub fn close(s: &mut State) {
    let i = &mut s.importer;
    i.stop_work();
    // The old inbox and waker stay: a search still winding down reports through them.
    *i = Import {
        run: i.run,
        inbox: i.inbox.clone(),
        waker: i.waker.take(),
        ..Import::default()
    };
}

/// "Nguồn".
pub fn choose_source(s: &mut State, source: Source) {
    s.importer.source = source;
    s.importer.error = None;
}

/// "Chọn nguồn khác" and "Nhập danh sách khác": back to choosing where the songs come from.
pub fn reset(s: &mut State) {
    s.importer.stop_work();
    s.importer.error = None;
    s.importer.phase = Phase::Input;
}

fn preview(s: &mut State, list: Pending) {
    let api = s.api.clone();
    s.art
        .want(&api, list.cover.as_deref(), crate::art::Size::Tile);
    let i = &mut s.importer;
    i.name = TextEdit::default();
    i.name.replace_text(list.name.clone());
    i.error = None;
    i.phase = Phase::Preview(list);
}

/// "Đọc link": asks the server to read the link.
pub fn read_link(s: &mut State) {
    let url = s.importer.link.text.trim().to_owned();
    if url.is_empty() || s.importer.phase == Phase::Reading {
        return;
    }
    s.importer.run += 1;
    let run = s.importer.run;
    s.importer.error = None;
    s.importer.phase = Phase::Reading;
    let (api, inbox, waker) = (
        s.api.clone(),
        s.importer.inbox.clone(),
        s.importer.waker.clone(),
    );
    let _ = rune::task::spawn("musify-import-read", move || {
        let result = api.import_resolve(&url);
        post(&inbox, waker.as_ref(), Outcome::Read { run, result });
    });
}

/// "Đọc danh sách": the pasted songs.
pub fn read_text(s: &mut State) {
    let wanted = parse_text_list(&s.importer.text.text);
    if wanted.is_empty() {
        s.importer.error =
            Some("Danh sách trống. Mỗi dòng một bài, ví dụ “Lạc Trôi - Sơn Tùng M-TP”.".into());
        return;
    }
    preview(
        s,
        Pending {
            name: "Danh sách đã nhập".into(),
            cover: None,
            ready: Vec::new(),
            wanted,
            note: None,
            convert_url: None,
            origin: "danh sách",
        },
    );
}

/// "Chọn tệp CSV": Windows' Open dialog, then the file.
pub fn choose_csv(tx: &mut Tx) {
    let options = FileDialogOptions {
        title: "Chọn tệp CSV".into(),
        ..FileDialogOptions::default()
    }
    .filter("Tệp CSV", &["csv"]);
    tx.open_file(options, |s: &mut State, result, _: &mut Tx| match result {
        Ok(Some(path)) => read_csv(s, &path),
        Ok(None) => {}
        Err(e) => {
            eprintln!("musify: no file dialog: {e}");
            s.toast.show("Không mở được hộp chọn tệp.");
        }
    });
}

/// A file far larger than any playlist is not one: it is not read.
const MOST_CSV_BYTES: u64 = 16 << 20;

fn read_csv(s: &mut State, path: &Path) {
    match csv_from(path) {
        Ok(list) => preview(s, list),
        Err(why) => s.importer.error = Some(why),
    }
}

fn csv_from(path: &Path) -> Result<Pending, String> {
    const UNREADABLE: &str = "Không đọc được tệp này.";
    if std::fs::metadata(path).is_ok_and(|m| m.len() > MOST_CSV_BYTES) {
        return Err(UNREADABLE.into());
    }
    let bytes = std::fs::read(path).map_err(|e| {
        eprintln!("musify: could not read {}: {e}", path.display());
        UNREADABLE.to_owned()
    })?;
    let wanted = parse_csv_list(&String::from_utf8_lossy(&bytes))?;
    if wanted.is_empty() {
        return Err("Tệp CSV không có bài hát nào.".into());
    }
    Ok(Pending {
        name: list_name(path),
        cover: None,
        ready: Vec::new(),
        wanted,
        note: None,
        convert_url: None,
        origin: "tệp CSV",
    })
}

/// The file's name without its extension, or the list's own when there is nothing left.
fn list_name(path: &Path) -> String {
    path.file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "Danh sách đã nhập".into())
}

fn pending_from(list: ImportedList) -> Pending {
    let (ready, wanted) = model::split_list(&list);
    Pending {
        name: list.name,
        cover: list.cover,
        ready,
        wanted,
        note: list.note,
        convert_url: list.convert_url,
        origin: if list.source == "spotify" {
            "Spotify"
        } else {
            "YouTube"
        },
    }
}

fn saved_of(tracks: &[Track]) -> Vec<Saved> {
    tracks.iter().map(Saved::from_track).collect()
}

/// "Nhập vào playlist mới": makes the playlist, adds what plays as it is, and goes looking for
/// the rest.
pub fn start(s: &mut State) {
    let Phase::Preview(list) = &s.importer.phase else {
        return;
    };
    let list = list.clone();
    let typed = s.importer.name.text.clone();
    let name = if typed.is_empty() {
        list.name.clone()
    } else {
        typed
    };
    let Some(playlist) = s.library.create_playlist(&name, None) else {
        s.importer.error = Some("Hãy đặt tên cho playlist.".into());
        return;
    };
    let final_name = s
        .library
        .playlist(&playlist)
        .map_or(name, |p| p.name.clone());
    let total = list.ready.len() + list.wanted.len();
    if !list.ready.is_empty() {
        s.library
            .add_all_to_playlist(&playlist, &saved_of(&list.ready));
    }
    s.importer.error = None;
    if list.wanted.is_empty() {
        s.importer.phase = Phase::Done(Done {
            playlist,
            name: final_name,
            added: list.ready.len(),
            total,
            missing: Vec::new(),
            stopped: false,
            missing_open: false,
        });
        return;
    }

    let i = &mut s.importer;
    i.run += 1;
    let run = i.run;
    i.cancel = Arc::new(AtomicBool::new(false));
    *i.progress.lock().unwrap_or_else(|e| e.into_inner()) = Progress {
        done: 0,
        total: list.wanted.len(),
        found: 0,
    };
    i.shown = Progress::default();
    i.phase = Phase::Importing(list.clone());
    let (api, cancel, progress, inbox, waker) = (
        s.api.clone(),
        i.cancel.clone(),
        i.progress.clone(),
        i.inbox.clone(),
        i.waker.clone(),
    );
    let ready = list.ready.len();
    let _ = rune::task::spawn("musify-import", move || {
        let found = find_all(
            &list.wanted,
            &|query| api.search(query, 0).map(|page| page.results),
            &cancel,
            3,
            &|now| {
                *progress.lock().unwrap_or_else(|e| e.into_inner()) = now;
                if let Some(w) = &waker {
                    w();
                }
            },
            &|ms| wait(ms, &cancel),
        );
        let stopped = cancel.load(Ordering::Acquire);
        post(
            &inbox,
            waker.as_ref(),
            Outcome::Found {
                run,
                playlist,
                name: final_name,
                ready,
                total,
                found,
                stopped,
            },
        );
    });
}

/// Waits `ms`, in short steps so a cancel is noticed at once.
fn wait(ms: u64, cancel: &AtomicBool) {
    let mut left = ms;
    while left > 0 && !cancel.load(Ordering::Acquire) {
        let step = left.min(100);
        std::thread::sleep(Duration::from_millis(step));
        left -= step;
    }
}

/// "Dừng và giữ các bài đã tìm thấy".
pub fn stop(s: &mut State) {
    s.importer.stop_work();
}

/// Whether the page the panel sits on is showing: Thư viện, "Playlist", no playlist open.
fn on_its_page(s: &State) -> bool {
    s.route == Route::Library
        && s.library.page.tab == Tab::Playlists
        && s.library.page.playlist.is_none()
}

/// Takes what workers finished. Returns whether anything shown changed.
pub fn poll(s: &mut State) -> bool {
    let outcomes: Vec<Outcome> = match s.importer.inbox.lock() {
        Ok(mut list) => std::mem::take(&mut *list),
        Err(_) => Vec::new(),
    };
    let mut changed = !outcomes.is_empty();
    for outcome in outcomes {
        apply(s, outcome);
    }
    // Leaving the page stops any search in progress (what keeps going is the playlist's, which
    // gets what was found).
    if s.importer.open && !on_its_page(s) {
        close(s);
        changed = true;
    }
    if matches!(s.importer.phase, Phase::Importing(_)) {
        let now = s.importer.progress();
        if now != s.importer.shown {
            s.importer.shown = now;
            changed = true;
        }
    }
    changed
}

fn apply(s: &mut State, outcome: Outcome) {
    match outcome {
        Outcome::Read { run, result } => {
            // Abandoned: another link was asked for, or the panel was closed.
            if run != s.importer.run || s.importer.phase != Phase::Reading {
                return;
            }
            match result {
                Ok(list) => {
                    let pending = pending_from(list);
                    preview(s, pending);
                }
                Err(e) => {
                    s.importer.error = Some(if e.message.is_empty() {
                        "Không đọc được đường link này.".into()
                    } else {
                        e.message
                    });
                    s.importer.phase = Phase::Input;
                }
            }
        }
        Outcome::Found {
            run,
            playlist,
            name,
            ready,
            total,
            found,
            stopped,
        } => {
            // What was found goes into the playlist whether or not the panel is still up.
            s.library
                .add_all_to_playlist(&playlist, &saved_of(&found.tracks));
            if run == s.importer.run && matches!(s.importer.phase, Phase::Importing(_)) {
                s.importer.phase = Phase::Done(Done {
                    playlist,
                    name,
                    added: ready + found.tracks.len(),
                    total,
                    missing: found.missing,
                    stopped,
                    missing_open: false,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_csv_is_named_for_its_file() {
        assert_eq!(list_name(Path::new("C:/x/Chill Vibes.csv")), "Chill Vibes");
        assert_eq!(list_name(Path::new("C:/x/no-extension")), "no-extension");
        assert_eq!(list_name(Path::new("")), "Danh sách đã nhập");
    }

    #[test]
    fn a_list_the_server_read_becomes_what_the_preview_shows() {
        let list = ImportedList {
            source: "spotify".into(),
            name: "Mine".into(),
            cover: Some("https://x/c.jpg".into()),
            note: Some("note".into()),
            convert_url: Some("https://convert".into()),
            tracks: vec![
                model::ImportedTrack {
                    id: Some("aaaaaaaaaaa".into()),
                    title: "Ready".into(),
                    ready: true,
                    ..Default::default()
                },
                model::ImportedTrack {
                    title: "Find".into(),
                    artist: "B".into(),
                    ..Default::default()
                },
            ],
        };
        let pending = pending_from(list);
        assert_eq!(
            (pending.origin, pending.ready.len(), pending.wanted.len()),
            ("Spotify", 1, 1)
        );
        assert_eq!(pending.convert_url.as_deref(), Some("https://convert"));
        let youtube = pending_from(ImportedList {
            source: "youtube".into(),
            ..ImportedList::default()
        });
        assert_eq!(youtube.origin, "YouTube");
    }

    #[test]
    fn a_csv_file_is_read_with_its_own_words_for_what_is_wrong() {
        let dir = std::env::temp_dir().join(format!("musify-import-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let good = dir.join("Songs.csv");
        std::fs::write(
            &good,
            "\u{feff}Track Name,Artist Name(s)\nLạc Trôi,Sơn Tùng M-TP\n",
        )
        .unwrap();
        let read = csv_from(&good).expect("reads");
        assert_eq!(read.name, "Songs");
        assert_eq!(read.origin, "tệp CSV");
        assert_eq!(read.wanted.len(), 1);
        assert_eq!(read.wanted[0].artist, "Sơn Tùng M-TP");

        let empty = dir.join("Empty.csv");
        std::fs::write(&empty, "Track Name\n").unwrap();
        assert_eq!(
            csv_from(&empty).unwrap_err(),
            "Tệp CSV không có bài hát nào."
        );

        let odd = dir.join("Odd.csv");
        std::fs::write(&odd, "Foo,Bar\n1,2\n").unwrap();
        assert!(csv_from(&odd).unwrap_err().contains("Track Name"));

        assert_eq!(
            csv_from(&dir.join("missing.csv")).unwrap_err(),
            "Không đọc được tệp này."
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_wait_ends_at_once_when_the_work_is_stopped() {
        let cancel = AtomicBool::new(true);
        let began = std::time::Instant::now();
        wait(8000, &cancel);
        assert!(began.elapsed() < Duration::from_millis(500));
        let go = AtomicBool::new(false);
        let began = std::time::Instant::now();
        wait(150, &go);
        assert!(began.elapsed() >= Duration::from_millis(140));
    }
}
