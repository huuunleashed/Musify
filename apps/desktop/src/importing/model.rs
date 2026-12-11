//! Turning a list from elsewhere into tracks that play here (`apps/web/src/library/importing.ts`):
//! a pasted song list, a CSV export, or a link the server read. Entries without a YouTube id are
//! found by search, and only a result that plausibly is the song is taken. Pure, apart from
//! `find_all`, which is handed its search function.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use serde::Deserialize;

use crate::api::{ApiError, Track};
use crate::library::sorting::fold_text;

/// A song to find: from a pasted line, a CSV row, or a Spotify list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wanted {
    pub title: String,
    pub artist: String,
    pub duration: Option<f64>,
}

impl Wanted {
    fn named(title: &str, artist: &str) -> Self {
        Self {
            title: title.to_owned(),
            artist: artist.to_owned(),
            duration: None,
        }
    }

    /// "Title — Artist", or the title alone (`describe`).
    pub fn describe(&self) -> String {
        if self.artist.is_empty() {
            self.title.clone()
        } else {
            format!("{} — {}", self.title, self.artist)
        }
    }
}

pub const MAX_IMPORT: usize = 1000;

/// Lower case, without accents, brackets or punctuation: for comparing titles (`plain`). The
/// accents are folded by the library's table (Vietnamese and the Latin letters titles use),
/// where the web asks the browser to decompose every letter.
pub fn plain(text: &str) -> String {
    let folded = without_brackets(&fold_text(text));
    let mut out = String::with_capacity(folded.len());
    let mut gap = false;
    for c in folded.chars() {
        if c.is_alphanumeric() {
            if gap && !out.is_empty() {
                out.push(' ');
            }
            gap = false;
            out.push(c);
        } else {
            gap = true;
        }
    }
    out
}

/// Takes out what is in `(…)` and `[…]`, each as short as it can be and within a line.
fn without_brackets(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(['(', '[']) {
        let close = if rest[at..].starts_with('(') {
            ')'
        } else {
            ']'
        };
        let after = &rest[at + 1..];
        let line = after.find('\n').unwrap_or(after.len());
        match after[..line].find(close) {
            Some(end) => {
                out.push_str(&rest[..at]);
                out.push(' ');
                rest = &after[end + 1..];
            }
            None => {
                out.push_str(&rest[..=at]);
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// How well a search result matches what was asked for: 3 for the same title, 1.5 for one title
/// inside the other, plus one for each word of the artist that appears. Zero means it is not the
/// song.
pub fn match_score(wanted: &Wanted, candidate: &Track) -> f64 {
    let want_title = plain(&wanted.title);
    let got_title = plain(&candidate.title);
    let got_artist = plain(&candidate.artist);
    let mut score = 0.0;
    if !want_title.is_empty() && got_title == want_title {
        score += 3.0;
    } else if !want_title.is_empty()
        && !got_title.is_empty()
        && (got_title.contains(&want_title) || want_title.contains(&got_title))
    {
        score += 1.5;
    }
    for word in plain(&wanted.artist).split(' ') {
        if word.chars().count() > 1 && (got_artist.contains(word) || got_title.contains(word)) {
            score += 1.0;
        }
    }
    score
}

/// The result most likely to be the song, or `None` if none is.
pub fn best_match<'a>(wanted: &Wanted, candidates: &'a [Track]) -> Option<&'a Track> {
    let mut best = None;
    let mut best_score = 0.0;
    for candidate in candidates {
        let score = match_score(wanted, candidate);
        if score > best_score {
            best = Some(candidate);
            best_score = score;
        }
    }
    best
}

/// The line without its list marker: "1. ", "#4) ", "• ", "- ".
fn without_marker(line: &str) -> &str {
    let numbered = || {
        let rest = line.strip_prefix('#').unwrap_or(line);
        let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        if digits == 0 {
            return None;
        }
        let rest = rest[digits..].trim_start();
        let rest = rest.strip_prefix(['.', ')', ':', '-'])?;
        Some(rest.trim_start())
    };
    if let Some(rest) = numbered() {
        return rest;
    }
    match line.chars().next() {
        Some('-' | '•' | '*' | '–' | '—') => {
            let rest = &line[line.chars().next().map_or(0, char::len_utf8)..];
            let spaced = rest.trim_start();
            // The marker must be followed by a space, or it is part of the title ("-Hero").
            if spaced.len() < rest.len() {
                spaced
            } else {
                line
            }
        }
        _ => line,
    }
}

/// "Title - Artist" at the first dash, bar or "by" that has space on both sides.
fn split_title_artist(line: &str) -> Option<(&str, &str)> {
    for (at, _) in line.char_indices().skip(1) {
        let rest = &line[at..];
        let after_space = rest.trim_start();
        if after_space.len() == rest.len() {
            continue;
        }
        let separator = ["-", "—", "–", "|"]
            .iter()
            .find(|s| after_space.starts_with(**s))
            .map(|s| s.len())
            .or_else(|| {
                let word = after_space.get(..2)?;
                word.eq_ignore_ascii_case("by").then_some(2)
            });
        let Some(len) = separator else { continue };
        let tail = &after_space[len..];
        let artist = tail.trim_start();
        if artist.len() < tail.len() && !artist.is_empty() {
            return Some((&line[..at], artist));
        }
    }
    None
}

/// One song per line, in the forms people paste:
///
/// ```text
/// 1. Sơn Tùng M-TP - Lạc Trôi      • Đi Về Nhà | Đen
/// Lạc Trôi by Sơn Tùng M-TP        Lạc Trôi
/// ```
///
/// "A - B" is read as title, artist; the search finds it either way round.
pub fn parse_text_list(text: &str) -> Vec<Wanted> {
    let mut out = Vec::new();
    for raw in lines(text) {
        if out.len() >= MAX_IMPORT {
            break;
        }
        let line = without_marker(raw.trim()).trim();
        if line.is_empty() {
            continue;
        }
        match split_title_artist(line) {
            Some((title, artist)) if !title.trim().is_empty() => {
                out.push(Wanted::named(title.trim(), artist.trim()));
            }
            _ => out.push(Wanted::named(line, "")),
        }
    }
    out
}

/// Lines split on `\r\n`, `\n` and `\r`.
fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.split(['\n', '\r'])
}

/// Splits one CSV line, honouring double-quoted fields.
pub fn split_csv_line(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' && chars.peek() == Some(&'"') {
                current.push('"');
                chars.next();
            } else if c == '"' {
                quoted = false;
            } else {
                current.push(c);
            }
        } else if c == '"' {
            quoted = true;
        } else if c == ',' {
            fields.push(current.trim().to_owned());
            current.clear();
        } else {
            current.push(c);
        }
    }
    fields.push(current.trim().to_owned());
    fields
}

const TITLE_COLUMNS: [&str; 5] = ["track name", "name", "title", "song", "song name"];
const ARTIST_COLUMNS: [&str; 5] = [
    "artist name(s)",
    "artist name",
    "artist(s)",
    "artist",
    "artists",
];

/// A playlist exported as CSV (Exportify and the like). Fails with a message for the listener
/// when there is no title column.
pub fn parse_csv_list(text: &str) -> Result<Vec<Wanted>, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut rows = lines(text).filter(|line| !line.trim().is_empty());
    let Some(header) = rows.next() else {
        return Ok(Vec::new());
    };
    let columns: Vec<String> = split_csv_line(header)
        .iter()
        .map(|c| c.to_lowercase())
        .collect();
    let find = |names: &[&str]| {
        names
            .iter()
            .filter_map(|name| columns.iter().position(|c| c == name))
            .next()
    };
    let Some(title_at) = find(&TITLE_COLUMNS) else {
        return Err(
            "Không tìm thấy cột tên bài hát trong tệp CSV. Cần cột \"Track Name\" hoặc \"Name\"."
                .into(),
        );
    };
    let artist_at = find(&ARTIST_COLUMNS);
    let mut out = Vec::new();
    for row in rows {
        if out.len() >= MAX_IMPORT {
            break;
        }
        let fields = split_csv_line(row);
        let title = fields.get(title_at).map_or("", |t| t.trim());
        // Exportify joins several artists with commas inside one quoted field.
        let artist = artist_at
            .and_then(|at| fields.get(at))
            .map_or("", |a| a.trim());
        if !title.is_empty() {
            out.push(Wanted::named(title, artist));
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------- what the server read

/// A track in a list the server read (`ImportedTrack`).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct ImportedTrack {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub thumbnail: Option<String>,
    #[serde(default)]
    pub duration: f64,
    /// Has a YouTube id and can be played as it is.
    #[serde(default)]
    pub ready: bool,
}

/// `POST /import/resolve`'s answer (`ImportedList`).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ImportedList {
    /// `youtube` or `spotify`.
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub cover: Option<String>,
    #[serde(default)]
    pub tracks: Vec<ImportedTrack>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub convert_url: Option<String>,
}

/// A track read from a link that already plays here.
pub fn ready_track(track: &ImportedTrack) -> Option<Track> {
    let id = track.id.as_deref().filter(|id| !id.is_empty())?;
    if !track.ready {
        return None;
    }
    Some(Track {
        id: id.to_owned(),
        title: track.title.clone(),
        artist: track.artist.clone(),
        thumbnail: track.thumbnail.clone(),
        duration: track.duration,
        rank: None,
    })
}

/// What an imported list asks of the search: tracks that play as they are, and songs to find.
pub fn split_list(list: &ImportedList) -> (Vec<Track>, Vec<Wanted>) {
    let ready = list.tracks.iter().filter_map(ready_track).collect();
    let wanted = list
        .tracks
        .iter()
        .filter(|t| !t.ready || t.id.as_deref().is_none_or(str::is_empty))
        .map(|t| Wanted {
            title: t.title.clone(),
            artist: t.artist.clone(),
            duration: Some(t.duration),
        })
        .collect();
    (ready, wanted)
}

// ---------------------------------------------------------------- finding them

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
    pub found: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub tracks: Vec<Track>,
    pub missing: Vec<Wanted>,
}

/// How long to wait when the server says there were too many searches.
pub const SLOW_DOWN_MS: u64 = 8000;

/// Finds every wanted song, `concurrency` searches at a time, keeping the list's order.
/// `search` fails with a status of 429 when told to slow down; that is waited out (`wait`, in
/// milliseconds) and retried twice. Stops early, with what it has, once `cancel` is set.
pub fn find_all(
    wanted: &[Wanted],
    search: &(dyn Fn(&str) -> Result<Vec<Track>, ApiError> + Sync),
    cancel: &AtomicBool,
    concurrency: usize,
    on_progress: &(dyn Fn(Progress) + Sync),
    wait: &(dyn Fn(u64) + Sync),
) -> Found {
    struct Shared {
        results: Vec<Option<Track>>,
        /// Songs searched for to the end; after a cancel the rest were never tried.
        settled: Vec<bool>,
        done: usize,
        found: usize,
    }
    let shared = Mutex::new(Shared {
        results: vec![None; wanted.len()],
        settled: vec![false; wanted.len()],
        done: 0,
        found: 0,
    });
    let next = AtomicUsize::new(0);
    let stopped = || cancel.load(Ordering::Acquire);

    let attempt = |query: &str| -> Result<Vec<Track>, ApiError> {
        let mut tries = 0;
        loop {
            match search(query) {
                Ok(found) => return Ok(found),
                Err(e) if stopped() || e.status != 429 || tries >= 2 => return Err(e),
                Err(_) => {
                    wait(SLOW_DOWN_MS);
                    tries += 1;
                }
            }
        }
    };
    let find_one = |song: &Wanted| -> Result<Option<Track>, ApiError> {
        let with_artist = if song.artist.is_empty() {
            song.title.clone()
        } else {
            format!("{} {}", song.title, song.artist)
        };
        let found = attempt(&with_artist)?;
        let matched = best_match(song, &found).cloned();
        if matched.is_some() || song.artist.is_empty() {
            return Ok(matched);
        }
        // Artists are spelled many ways; the title alone sometimes does better.
        let found = attempt(&song.title)?;
        Ok(best_match(song, &found).cloned())
    };
    let worker = || {
        while !stopped() {
            let index = next.fetch_add(1, Ordering::AcqRel);
            let Some(song) = wanted.get(index) else {
                return;
            };
            // One failed search does not stop the import: it counts as not found.
            let matched = find_one(song).unwrap_or(None);
            // The search may have been cancelled while it was running.
            if stopped() {
                return;
            }
            let progress = {
                let mut shared = shared.lock().unwrap_or_else(|e| e.into_inner());
                if matched.is_some() {
                    shared.found += 1;
                }
                shared.results[index] = matched;
                shared.settled[index] = true;
                shared.done += 1;
                Progress {
                    done: shared.done,
                    total: wanted.len(),
                    found: shared.found,
                }
            };
            on_progress(progress);
        }
    };
    std::thread::scope(|scope| {
        for _ in 0..concurrency.min(wanted.len()) {
            scope.spawn(worker);
        }
    });

    let shared = shared.into_inner().unwrap_or_else(|e| e.into_inner());
    let mut out = Found::default();
    for (index, song) in wanted.iter().enumerate() {
        if !shared.settled[index] {
            continue;
        }
        match &shared.results[index] {
            Some(track) => out.tracks.push(track.clone()),
            None => out.missing.push(song.clone()),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU64;

    fn result(id: &str, title: &str, artist: &str) -> Track {
        Track {
            id: id.into(),
            title: title.into(),
            artist: artist.into(),
            thumbnail: None,
            duration: 200.0,
            rank: None,
        }
    }

    fn wanted(title: &str, artist: &str) -> Wanted {
        Wanted::named(title, artist)
    }

    #[test]
    fn titles_are_compared_without_accents_case_or_brackets() {
        assert_eq!(plain("Lạc Trôi (Official Music Video)"), "lac troi");
        assert_eq!(plain("ĐI VỀ NHÀ [Lyrics]"), "di ve nha");
        assert_eq!(plain("  Anti-Hero!  "), "anti hero");
        assert_eq!(plain("Beyoncé – Halo"), "beyonce halo");
        assert_eq!(plain("a (b) c [d] e"), "a c e");
        // A bracket that never closes is only punctuation.
        assert_eq!(plain("Song (live"), "song live");
        assert_eq!(plain(""), "");
    }

    #[test]
    fn the_same_song_scores_above_a_cover_or_a_different_one() {
        let want = wanted("Lạc Trôi", "Sơn Tùng M-TP");
        let same = match_score(&want, &result("1", "Lạc Trôi", "Sơn Tùng M-TP"));
        let cover = match_score(&want, &result("2", "Lạc Trôi (Cover)", "Someone"));
        let other = match_score(&want, &result("3", "Hãy Trao Cho Anh", "Sơn Tùng M-TP"));
        assert!(same > cover, "{same} {cover}");
        assert!(same > other, "{same} {other}");
        // Same title (3) and the words of the artist: "son", "tung", "tp" ("m" is one letter).
        assert_eq!(same, 6.0);
        assert_eq!(cover, 3.0, "the bracket is not part of the title");
    }

    #[test]
    fn the_best_result_is_taken_or_none_when_nothing_plausibly_is_the_song() {
        let want = wanted("Babydoll", "Jamie Miller");
        let right = result("b", "Babydoll", "Jamie Miller");
        let candidates = [result("a", "Baby", "Justin Bieber"), right.clone()];
        assert_eq!(best_match(&want, &candidates), Some(&right));
        assert_eq!(
            best_match(&want, &[result("c", "Something Else", "Nobody")]),
            None
        );
        assert_eq!(best_match(&want, &[]), None);
    }

    #[test]
    fn a_pasted_list_is_read_in_the_ways_people_write_it() {
        assert_eq!(
            parse_text_list(
                "1. Lạc Trôi - Sơn Tùng M-TP\n• Đi Về Nhà | Đen\n\nPayphone by Maroon 5\n#4) Chỉ Một Mình\n- Hai Triệu Năm — Đen"
            ),
            [
                wanted("Lạc Trôi", "Sơn Tùng M-TP"),
                wanted("Đi Về Nhà", "Đen"),
                wanted("Payphone", "Maroon 5"),
                wanted("Chỉ Một Mình", ""),
                wanted("Hai Triệu Năm", "Đen"),
            ]
        );
    }

    #[test]
    fn a_hyphen_inside_a_title_stays() {
        assert_eq!(parse_text_list("Anti-Hero"), [wanted("Anti-Hero", "")]);
        // Only a marker followed by a space is a marker.
        assert_eq!(parse_text_list("-Hero"), [wanted("-Hero", "")]);
        // A number that is part of the title is not a marker.
        assert_eq!(
            parse_text_list("21 Guns - Green Day"),
            [wanted("21 Guns", "Green Day")]
        );
        assert_eq!(parse_text_list("99 Problems"), [wanted("99 Problems", "")]);
    }

    #[test]
    fn the_first_separator_with_space_on_both_sides_splits_and_blank_lines_are_skipped() {
        assert_eq!(
            parse_text_list("A - B - C\r\n\r\n   \r\nBY - X"),
            [wanted("A", "B - C"), wanted("BY", "X")]
        );
        assert_eq!(
            parse_text_list("Song BY Singer"),
            [wanted("Song", "Singer")]
        );
        assert_eq!(parse_text_list("Standby"), [wanted("Standby", "")]);
        assert_eq!(parse_text_list("Song - "), [wanted("Song -", "")]);
        assert!(parse_text_list("").is_empty());
    }

    #[test]
    fn a_list_is_read_up_to_the_most_songs() {
        let text = (0..MAX_IMPORT + 5)
            .map(|i| format!("Song {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(parse_text_list(&text).len(), MAX_IMPORT);
    }

    #[test]
    fn an_exportify_file_is_read_with_its_quoted_comma_joined_artists() {
        let csv = "Track URI,Track Name,Artist Name(s),Duration (ms)\r\n\
                   spotify:track:1,\"Hello, World\",\"Artist A,Artist B\",1000\r\n\
                   spotify:track:2,\"Say \"\"Hi\"\"\",C,2000\r\n";
        assert_eq!(
            parse_csv_list(csv).unwrap(),
            [
                wanted("Hello, World", "Artist A,Artist B"),
                wanted("Say \"Hi\"", "C")
            ]
        );
    }

    #[test]
    fn a_csv_without_a_title_column_says_what_is_missing() {
        let why = parse_csv_list("Foo,Bar\n1,2").unwrap_err();
        assert!(why.contains("Track Name"), "{why}");
        assert!(why.starts_with("Không tìm thấy cột tên bài hát"));
    }

    #[test]
    fn a_csv_may_start_with_a_byte_order_mark_and_leave_the_artist_out() {
        assert_eq!(
            parse_csv_list("\u{feff}Name\nA\n\nB\n").unwrap(),
            [wanted("A", ""), wanted("B", "")]
        );
        assert_eq!(parse_csv_list("").unwrap(), []);
    }

    #[test]
    fn a_line_is_split_as_a_spreadsheet_would() {
        assert_eq!(split_csv_line("a, \"b, c\" ,d"), ["a", "b, c", "d"]);
        assert_eq!(split_csv_line(""), [""]);
    }

    #[test]
    fn a_playable_imported_track_becomes_a_library_track() {
        let ready = ImportedTrack {
            id: Some("abc".into()),
            title: "T".into(),
            artist: "A".into(),
            thumbnail: Some("x".into()),
            duration: 0.0,
            ready: true,
        };
        let track = ready_track(&ready).expect("plays as it is");
        assert_eq!((track.id.as_str(), track.duration), ("abc", 0.0));
        assert_eq!(track.thumbnail.as_deref(), Some("x"));
        let unready = ImportedTrack {
            id: None,
            ready: false,
            duration: 3.0,
            ..ready.clone()
        };
        assert_eq!(ready_track(&unready), None);
        // A track that says it is ready but has no id is not.
        assert_eq!(
            ready_track(&ImportedTrack {
                id: Some(String::new()),
                ..ready
            }),
            None
        );
    }

    #[test]
    fn a_list_the_server_read_splits_into_what_plays_and_what_must_be_found() {
        let list: ImportedList = serde_json::from_str(
            r#"{
              "source": "spotify", "type": "playlist", "name": "Mine", "cover": null,
              "tracks": [
                { "id": "aaaaaaaaaaa", "title": "Ready", "artist": "A", "duration": 214, "ready": true },
                { "title": "Find me", "artist": "B", "duration": 179, "ready": false }
              ],
              "note": "Chỉ đọc 100 bài", "convertUrl": "https://example.com/convert", "cached": false
            }"#,
        )
        .unwrap();
        assert_eq!(
            list.convert_url.as_deref(),
            Some("https://example.com/convert")
        );
        let (ready, wanted_songs) = split_list(&list);
        assert_eq!(ready.len(), 1);
        assert_eq!(ready[0].id, "aaaaaaaaaaa");
        assert_eq!(
            wanted_songs,
            [Wanted {
                title: "Find me".into(),
                artist: "B".into(),
                duration: Some(179.0)
            }]
        );
        assert_eq!(wanted_songs[0].describe(), "Find me — B");
        assert_eq!(wanted("Only", "").describe(), "Only");
    }

    // ------------------------------------------------------------ find_all

    fn catalogue() -> Vec<Track> {
        vec![
            result("1", "Lạc Trôi", "Sơn Tùng M-TP"),
            result("2", "Đi Về Nhà", "Đen, JustaTee"),
            result("3", "Payphone", "Maroon 5"),
        ]
    }

    fn search(query: &str) -> Result<Vec<Track>, ApiError> {
        Ok(catalogue()
            .into_iter()
            .filter(|t| plain(query).contains(&plain(&t.title)))
            .collect())
    }

    fn no_wait(_: u64) {}
    fn no_progress(_: Progress) {}

    #[test]
    fn it_finds_what_it_can_in_the_lists_order_and_says_what_it_could_not() {
        let seen = Mutex::new(Vec::new());
        let found = find_all(
            &[
                wanted("Payphone", "Maroon 5"),
                wanted("Unknown Song", "Nobody"),
                wanted("Lạc Trôi", "Sơn Tùng M-TP"),
            ],
            &search,
            &AtomicBool::new(false),
            3,
            &|p| seen.lock().unwrap().push(p.done),
            &no_wait,
        );
        let ids: Vec<_> = found.tracks.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["3", "1"]);
        assert_eq!(found.missing, [wanted("Unknown Song", "Nobody")]);
        let mut seen = seen.into_inner().unwrap();
        seen.sort();
        assert_eq!(seen, [1, 2, 3]);
    }

    #[test]
    fn it_reports_how_many_it_has_found_so_far() {
        let last = Mutex::new(Progress::default());
        find_all(
            &[wanted("Payphone", ""), wanted("Nothing", "")],
            &search,
            &AtomicBool::new(false),
            1,
            &|p| *last.lock().unwrap() = p,
            &no_wait,
        );
        assert_eq!(
            *last.lock().unwrap(),
            Progress {
                done: 2,
                total: 2,
                found: 1
            }
        );
    }

    #[test]
    fn it_waits_and_tries_again_when_told_to_slow_down() {
        let calls = AtomicU64::new(0);
        let waits = Mutex::new(Vec::new());
        let busy = |query: &str| {
            if calls.fetch_add(1, Ordering::SeqCst) == 0 {
                Err(ApiError {
                    status: 429,
                    message: String::new(),
                    code: None,
                })
            } else {
                search(query)
            }
        };
        let found = find_all(
            &[wanted("Payphone", "Maroon 5")],
            &busy,
            &AtomicBool::new(false),
            3,
            &no_progress,
            &|ms| waits.lock().unwrap().push(ms),
        );
        assert_eq!(found.tracks.len(), 1);
        assert_eq!(*waits.lock().unwrap(), [SLOW_DOWN_MS]);
    }

    #[test]
    fn it_gives_up_on_a_song_after_two_waits_and_counts_it_missing() {
        let always_busy = |_: &str| {
            Err(ApiError {
                status: 429,
                message: String::new(),
                code: None,
            })
        };
        let waits = AtomicU64::new(0);
        let found = find_all(
            &[wanted("Payphone", "Maroon 5")],
            &always_busy,
            &AtomicBool::new(false),
            1,
            &no_progress,
            &|_| {
                waits.fetch_add(1, Ordering::SeqCst);
            },
        );
        assert_eq!(waits.load(Ordering::SeqCst), 2);
        assert!(found.tracks.is_empty());
        assert_eq!(found.missing.len(), 1);
    }

    #[test]
    fn a_failed_search_is_counted_as_not_found_and_the_rest_go_on() {
        let flaky = |query: &str| {
            if query.contains("Broken") {
                Err(ApiError {
                    status: 500,
                    message: String::new(),
                    code: None,
                })
            } else {
                search(query)
            }
        };
        let found = find_all(
            &[wanted("Broken", "X"), wanted("Payphone", "")],
            &flaky,
            &AtomicBool::new(false),
            1,
            &no_progress,
            &no_wait,
        );
        assert_eq!(found.tracks.len(), 1);
        assert_eq!(found.missing, [wanted("Broken", "X")]);
    }

    #[test]
    fn the_title_alone_is_tried_when_the_artist_finds_nothing() {
        let asked = Mutex::new(Vec::new());
        let by_title_only = |query: &str| {
            asked.lock().unwrap().push(query.to_owned());
            if query == "Payphone" {
                search(query)
            } else {
                Ok(Vec::new())
            }
        };
        let found = find_all(
            &[wanted("Payphone", "Someone Else")],
            &by_title_only,
            &AtomicBool::new(false),
            1,
            &no_progress,
            &no_wait,
        );
        assert_eq!(found.tracks.len(), 1);
        assert_eq!(
            *asked.lock().unwrap(),
            ["Payphone Someone Else", "Payphone"]
        );
    }

    #[test]
    fn it_stops_when_cancelled_and_does_not_count_untried_songs_as_missing() {
        let cancel = AtomicBool::new(false);
        let slow = |query: &str| {
            cancel.store(true, Ordering::SeqCst);
            search(query)
        };
        let found = find_all(
            &[
                wanted("Payphone", "Maroon 5"),
                wanted("Lạc Trôi", ""),
                wanted("Đi Về Nhà", ""),
            ],
            &slow,
            &cancel,
            1,
            &no_progress,
            &no_wait,
        );
        assert_eq!(found, Found::default());
    }
}
