//! What a download is, and the small decisions around it (`apps/web/src/downloads/model.ts`).
//! No storage, no network.

use std::io;

use serde_json::{Value, json};

use crate::api::{Lyrics, Track};
use crate::library::model::Saved;

/// At most this many tracks are fetched at once; the rest wait their turn.
pub const CONCURRENT_DOWNLOADS: usize = 2;

/// The lyrics kept beside a download (`lyrics?: Lyrics | null` on the web's `SavedTrack`).
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Kept {
    /// Not fetched: ask the server when the lyrics are wanted (`undefined`).
    #[default]
    Unknown,
    /// The server said the track has none (`null`).
    Missing,
    Found(Lyrics),
}

impl Kept {
    /// What the lyrics panel is told: nothing when there is no saved answer.
    pub fn answer(&self) -> Option<Option<Lyrics>> {
        match self {
            Kept::Unknown => None,
            Kept::Missing => Some(None),
            Kept::Found(l) => Some(Some(l.clone())),
        }
    }

    /// A fetched answer: `Ok(None)` is "the server has none", an error is "not fetched".
    pub fn from_fetch<E>(fetched: Result<Option<Lyrics>, E>) -> Kept {
        match fetched {
            Ok(Some(l)) => Kept::Found(l),
            Ok(None) => Kept::Missing,
            Err(_) => Kept::Unknown,
        }
    }

    fn to_json(&self) -> Option<Value> {
        match self {
            Kept::Unknown => None,
            Kept::Missing => Some(Value::Null),
            Kept::Found(l) => Some(json!({
                "synced": l.synced,
                "plain": l.plain,
                "instrumental": l.instrumental,
            })),
        }
    }

    fn parse(raw: Option<&Value>) -> Kept {
        match raw {
            Some(Value::Null) => Kept::Missing,
            Some(Value::Object(o)) => Kept::Found(Lyrics {
                synced: o.get("synced").and_then(Value::as_str).map(str::to_owned),
                plain: o.get("plain").and_then(Value::as_str).map(str::to_owned),
                instrumental: o.get("instrumental") == Some(&Value::Bool(true)),
            }),
            _ => Kept::Unknown,
        }
    }
}

/// A track on this computer: what the lists show, and what is kept beside the audio.
#[derive(Clone, Debug, PartialEq)]
pub struct SavedTrack {
    pub id: String,
    pub track: Saved,
    /// Bytes of audio on the disk.
    pub size: u64,
    pub mime: String,
    /// Epoch milliseconds.
    pub saved_at: f64,
    pub lyrics: Kept,
}

/// A download in flight.
#[derive(Clone, Debug, PartialEq)]
pub struct Transfer {
    pub track: Track,
    pub received: u64,
    /// `None` when the server streams without saying how much is coming.
    pub total: Option<u64>,
}

impl Transfer {
    /// 0–1, or `None` when the size of the download is not known.
    pub fn fraction(&self) -> Option<f64> {
        match self.total {
            Some(total) if total > 0 => Some((self.received as f64 / total as f64).min(1.0)),
            _ => None,
        }
    }

    /// "42%", or how much has arrived when there is no total to compare with. Empty until the
    /// first byte: the server may still be fetching the track itself.
    pub fn label(&self) -> String {
        match self.fraction() {
            Some(done) => format!("{}%", (done * 100.0).floor() as u32),
            None if self.received > 0 => format_bytes(self.received as f64),
            None => String::new(),
        }
    }
}

/// Only what a list needs is kept: chart ranks do not belong to a saved track.
pub fn slim_track(track: &Track) -> Saved {
    Saved::from_track(track)
}

/// A track id is a file name here: only what a YouTube id is made of.
pub fn is_file_safe(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// A row read back from storage, checked before it is trusted (`parseSaved`).
pub fn parse_saved(raw: &Value) -> Option<SavedTrack> {
    let o = raw.as_object()?;
    let id = o.get("id")?.as_str()?;
    let track = o.get("track")?.as_object()?;
    if track.get("id")?.as_str()? != id
        || !track.get("title")?.is_string()
        || !track.get("artist")?.is_string()
        || !is_file_safe(id)
    {
        return None;
    }
    let saved = crate::library::model::saved_from(o.get("track")?)?;
    Some(SavedTrack {
        id: id.to_owned(),
        track: saved,
        size: o
            .get("size")
            .and_then(Value::as_f64)
            .filter(|n| *n > 0.0)
            .map_or(0, |n| n as u64),
        mime: o
            .get("mime")
            .and_then(Value::as_str)
            .unwrap_or("audio/mp4")
            .to_owned(),
        saved_at: o.get("savedAt").and_then(Value::as_f64).unwrap_or(0.0),
        lyrics: Kept::parse(o.get("lyrics")),
    })
}

/// A row as it is written: the web's shape, field for field.
pub fn to_row(saved: &SavedTrack) -> Value {
    let mut row = json!({
        "id": saved.id,
        "track": saved.track,
        "size": saved.size,
        "mime": saved.mime,
        "savedAt": saved.saved_at as i64,
    });
    if let (Some(lyrics), Some(o)) = (saved.lyrics.to_json(), row.as_object_mut()) {
        o.insert("lyrics".into(), lyrics);
    }
    row
}

/// "850 KB", "15,8 MB", "1,25 GB" (`formatBytes`, which writes numbers as `vi-VN` does: a comma
/// for the decimals, a point between thousands).
pub fn format_bytes(bytes: f64) -> String {
    if !bytes.is_finite() || bytes <= 0.0 {
        return "0 MB".into();
    }
    let megabytes = bytes / (1024.0 * 1024.0);
    if megabytes < 1.0 {
        return format!("{} KB", (bytes / 1024.0).round().max(1.0));
    }
    if megabytes < 1024.0 {
        return format!("{} MB", vi_number(megabytes, 1));
    }
    format!("{} GB", vi_number(megabytes / 1024.0, 2))
}

/// `Intl.NumberFormat('vi-VN', { maximumFractionDigits })`: rounded, trailing zeros dropped,
/// a comma before the decimals and a point between thousands.
fn vi_number(value: f64, decimals: usize) -> String {
    let fixed = format!("{value:.decimals$}");
    let (whole, fraction) = fixed.split_once('.').unwrap_or((&fixed, ""));
    let fraction = fraction.trim_end_matches('0');
    let mut grouped = String::new();
    for (i, digit) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            grouped.push('.');
        }
        grouped.push(digit);
    }
    if fraction.is_empty() {
        grouped
    } else {
        format!("{grouped},{fraction}")
    }
}

/// The tracks to start now, given how many are already running.
pub fn next_to_start<T: Clone>(waiting: &[T], running: usize) -> Vec<T> {
    let free = CONCURRENT_DOWNLOADS.saturating_sub(running);
    waiting.iter().take(free).cloned().collect()
}

/// Tracks worth queueing from a list: not saved, not in flight, not waiting, no repeats.
pub fn to_queue(tracks: &[Track], taken: impl Fn(&str) -> bool) -> Vec<Track> {
    let mut seen = std::collections::HashSet::new();
    let mut fresh = Vec::new();
    for track in tracks {
        if seen.contains(track.id.as_str()) || taken(&track.id) {
            continue;
        }
        seen.insert(track.id.as_str());
        fresh.push(track.clone());
    }
    fresh
}

/// Whether a failed write was the disk running out of room (`QuotaExceededError`).
pub fn is_out_of_space(error: &io::Error) -> bool {
    // ERROR_HANDLE_DISK_FULL (39) and ERROR_DISK_FULL (112).
    error.kind() == io::ErrorKind::StorageFull || matches!(error.raw_os_error(), Some(39 | 112))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: &str) -> Track {
        Track {
            id: id.into(),
            title: format!("T {id}"),
            artist: "A".into(),
            thumbnail: None,
            duration: 200.0,
            rank: None,
        }
    }

    fn transfer(received: u64, total: Option<u64>) -> Transfer {
        Transfer {
            track: track("a"),
            received,
            total,
        }
    }

    #[test]
    fn bytes_read_in_a_unit_a_person_would() {
        assert_eq!(format_bytes(0.0), "0 MB");
        assert_eq!(format_bytes(300.0), "1 KB");
        assert_eq!(format_bytes(870.0 * 1024.0), "870 KB");
        assert_eq!(format_bytes(15_753_603.0), "15 MB");
        assert_eq!(format_bytes(3.26 * 1024.0 * 1024.0), "3,3 MB");
        assert_eq!(format_bytes(1.5 * 1024.0 * 1024.0 * 1024.0), "1,5 GB");
    }

    #[test]
    fn bytes_are_written_as_vietnamese_numbers_are() {
        assert_eq!(format_bytes(15.8 * 1024.0 * 1024.0), "15,8 MB");
        assert_eq!(format_bytes(1.25 * 1024.0 * 1024.0 * 1024.0), "1,25 GB");
        // Past a thousand there is a point between the thousands.
        assert_eq!(format_bytes(1000.5 * 1024.0 * 1024.0), "1.000,5 MB");
        assert_eq!(format_bytes(1234.0 * 1024.0 * 1024.0 * 1024.0), "1.234 GB");
    }

    #[test]
    fn bytes_do_not_print_nonsense() {
        assert_eq!(format_bytes(f64::NAN), "0 MB");
        assert_eq!(format_bytes(-5.0), "0 MB");
    }

    #[test]
    fn progress_is_a_share_of_the_total_when_the_server_gave_one() {
        assert_eq!(transfer(250, Some(1000)).fraction(), Some(0.25));
        assert_eq!(transfer(429, Some(1000)).label(), "42%");
    }

    #[test]
    fn progress_never_claims_more_than_everything() {
        assert_eq!(transfer(1200, Some(1000)).fraction(), Some(1.0));
    }

    #[test]
    fn progress_falls_back_to_what_has_arrived_when_the_total_is_unknown() {
        assert_eq!(transfer(2 * 1024 * 1024, None).fraction(), None);
        assert_eq!(transfer(2 * 1024 * 1024, None).label(), "2 MB");
    }

    #[test]
    fn progress_says_nothing_before_anything_has_arrived() {
        assert_eq!(transfer(0, None).label(), "");
        assert_eq!(transfer(0, Some(1000)).label(), "0%");
    }

    #[test]
    fn only_as_many_start_as_there_are_free_slots() {
        let waiting = ["a", "b", "c"];
        assert_eq!(next_to_start(&waiting, 0), ["a", "b"]);
        assert_eq!(next_to_start(&waiting, CONCURRENT_DOWNLOADS - 1), ["a"]);
        assert!(next_to_start(&waiting, CONCURRENT_DOWNLOADS).is_empty());
        assert!(next_to_start(&waiting, 9).is_empty());
    }

    #[test]
    fn what_is_already_taken_care_of_is_skipped_and_so_are_repeats() {
        let fresh = to_queue(&[track("a"), track("b"), track("a"), track("c")], |id| {
            id == "b"
        });
        let ids: Vec<_> = fresh.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["a", "c"]);
    }

    #[test]
    fn a_saved_track_drops_what_only_a_chart_row_carries() {
        let ranked = Track {
            rank: Some(3),
            ..track("a")
        };
        assert_eq!(slim_track(&ranked), slim_track(&track("a")));
        assert_eq!(
            serde_json::to_value(slim_track(&ranked)).unwrap(),
            json!({
                "id": "a", "title": "T a", "artist": "A", "thumbnail": null, "duration": 200
            })
        );
    }

    fn row() -> Value {
        json!({
            "id": "a",
            "track": { "id": "a", "title": "T a", "artist": "A", "thumbnail": null, "duration": 200 },
            "size": 3_000_000,
            "mime": "audio/mp4",
            "savedAt": 5,
        })
    }

    #[test]
    fn a_row_reads_back_as_it_was_written() {
        let mut with_none = row();
        with_none["lyrics"] = Value::Null;
        let saved = parse_saved(&with_none).unwrap();
        assert_eq!(saved.lyrics, Kept::Missing);
        assert_eq!(to_row(&saved), with_none);

        let saved = parse_saved(&row()).unwrap();
        assert_eq!(saved.lyrics, Kept::Unknown);
        assert_eq!(to_row(&saved), row());
        assert_eq!(saved.size, 3_000_000);
        assert_eq!(saved.saved_at, 5.0);
    }

    #[test]
    fn saved_lyrics_are_kept() {
        let mut with = row();
        with["lyrics"] = json!({ "synced": "[00:01.00] a", "plain": "a", "instrumental": false });
        let saved = parse_saved(&with).unwrap();
        let expected = Lyrics {
            synced: Some("[00:01.00] a".into()),
            plain: Some("a".into()),
            instrumental: false,
        };
        assert_eq!(saved.lyrics, Kept::Found(expected.clone()));
        assert_eq!(saved.lyrics.answer(), Some(Some(expected)));
        assert_eq!(to_row(&saved), with);
        assert_eq!(Kept::Missing.answer(), Some(None));
        assert_eq!(Kept::Unknown.answer(), None);
    }

    #[test]
    fn lyrics_that_could_not_be_fetched_are_asked_for_later() {
        assert_eq!(Kept::from_fetch::<()>(Ok(None)), Kept::Missing);
        assert_eq!(Kept::from_fetch(Err("offline")), Kept::Unknown);
        assert_eq!(
            Kept::from_fetch::<()>(Ok(Some(Lyrics::default()))),
            Kept::Found(Lyrics::default())
        );
    }

    #[test]
    fn rows_that_do_not_describe_a_track_are_refused() {
        assert!(parse_saved(&Value::Null).is_none());
        assert!(parse_saved(&json!({ "id": "a" })).is_none());
        let mut other = row();
        other["track"]["id"] = "b".into();
        assert!(parse_saved(&other).is_none());
        let mut untitled = row();
        untitled["track"]["title"] = 5.into();
        assert!(parse_saved(&untitled).is_none());
    }

    #[test]
    fn an_id_that_could_walk_out_of_the_folder_is_refused() {
        for id in ["..", "a/b", "a\\b", "C:", "", "a.m4a"] {
            let mut bad = row();
            bad["id"] = id.into();
            bad["track"]["id"] = id.into();
            assert!(parse_saved(&bad).is_none(), "{id:?}");
        }
        assert!(is_file_safe("dQw4w9WgXcQ"));
        assert!(is_file_safe("a-b_C9"));
    }

    #[test]
    fn fields_that_are_not_essential_are_repaired() {
        let saved = parse_saved(&json!({
            "id": "a", "track": { "id": "a", "title": "T", "artist": "A" }
        }))
        .unwrap();
        assert_eq!(saved.size, 0);
        assert_eq!(saved.mime, "audio/mp4");
        assert_eq!(saved.saved_at, 0.0);
        assert_eq!(saved.track.thumbnail, None);
        assert_eq!(saved.track.duration, None);
        assert_eq!(saved.lyrics, Kept::Unknown);
    }

    #[test]
    fn a_full_disk_is_recognised_and_nothing_else_is() {
        assert!(is_out_of_space(&io::Error::from_raw_os_error(112)));
        assert!(is_out_of_space(&io::Error::from(
            io::ErrorKind::StorageFull
        )));
        assert!(!is_out_of_space(&io::Error::from(io::ErrorKind::NotFound)));
    }
}
