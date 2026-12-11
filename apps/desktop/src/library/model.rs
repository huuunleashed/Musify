//! Pure library operations: favourites, listening history and playlists
//! (`apps/web/src/library/model.ts`). The shapes are the web's, field for field and in the same
//! order, so the library an account syncs reads the same in the web app and here.

use serde::{Serialize, Serializer};
use serde_json::Value;

use crate::api::Track;

pub const HISTORY_LIMIT: usize = 200;
pub const RECENT_SEARCH_LIMIT: usize = 8;
const PLAYLIST_NAME_LIMIT: usize = 80;

/// A track as the library keeps it: the web's `storable(track)`, nothing a chart adds.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Saved {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub thumbnail: Option<String>,
    /// Seconds. `null` on the web when unknown, so it stays optional here.
    #[serde(serialize_with = "number::optional")]
    pub duration: Option<f64>,
}

impl Saved {
    pub fn from_track(t: &Track) -> Self {
        Self {
            id: t.id.clone(),
            title: t.title.clone(),
            artist: t.artist.clone(),
            thumbnail: t.thumbnail.clone(),
            duration: Some(t.duration).filter(|d| d.is_finite()),
        }
    }

    /// What the player takes.
    pub fn to_track(&self) -> Track {
        Track {
            id: self.id.clone(),
            title: self.title.clone(),
            artist: self.artist.clone(),
            thumbnail: self.thumbnail.clone(),
            duration: self.duration.unwrap_or(0.0),
            rank: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub track: Saved,
    /// Epoch milliseconds.
    #[serde(serialize_with = "number::plain")]
    pub played_at: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Playlist {
    pub id: String,
    pub name: String,
    #[serde(serialize_with = "number::plain")]
    pub created_at: f64,
    pub tracks: Vec<Saved>,
}

/// What the account keeps of a library (`SyncedLibrary`): not the recent searches.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Synced {
    pub favorites: Vec<Saved>,
    pub history: Vec<HistoryEntry>,
    pub playlists: Vec<Playlist>,
}

/// Everything kept on the device (`LibraryData`, `musify.library.v1` on the web).
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryData {
    #[serde(flatten)]
    pub synced: Synced,
    /// Kept so the file reads as the web's; this client's search does not list them yet.
    pub recent_searches: Vec<String>,
}

/// Numbers as JavaScript writes them: whole numbers without a `.0`.
mod number {
    use super::Serializer;

    pub fn plain<S: Serializer>(v: &f64, s: S) -> Result<S::Ok, S::Error> {
        if v.fract() == 0.0 && v.abs() < 9.0e15 {
            s.serialize_i64(*v as i64)
        } else {
            s.serialize_f64(*v)
        }
    }

    pub fn optional<S: Serializer>(v: &Option<f64>, s: S) -> Result<S::Ok, S::Error> {
        match v {
            Some(v) => plain(v, s),
            None => s.serialize_none(),
        }
    }
}

/// Adds to the front, or removes if it is already a favourite.
pub fn toggle_favorite(favorites: &[Saved], track: &Saved) -> Vec<Saved> {
    if favorites.iter().any(|t| t.id == track.id) {
        favorites
            .iter()
            .filter(|t| t.id != track.id)
            .cloned()
            .collect()
    } else {
        std::iter::once(track.clone())
            .chain(favorites.iter().cloned())
            .collect()
    }
}

/// Newest first, one entry per track, capped.
pub fn record_play(history: &[HistoryEntry], track: &Saved, played_at: f64) -> Vec<HistoryEntry> {
    std::iter::once(HistoryEntry {
        track: track.clone(),
        played_at,
    })
    .chain(history.iter().filter(|e| e.track.id != track.id).cloned())
    .take(HISTORY_LIMIT)
    .collect()
}

pub fn clean_playlist_name(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(PLAYLIST_NAME_LIMIT)
        .collect()
}

pub fn add_to_playlist(playlists: &[Playlist], playlist_id: &str, track: &Saved) -> Vec<Playlist> {
    playlists
        .iter()
        .map(|p| {
            if p.id != playlist_id || p.tracks.iter().any(|t| t.id == track.id) {
                p.clone()
            } else {
                let mut p = p.clone();
                p.tracks.push(track.clone());
                p
            }
        })
        .collect()
}

/// `addAllToPlaylist`: appends the tracks the playlist lacks, each once, in their order.
pub fn add_all_to_playlist(
    playlists: &[Playlist],
    playlist_id: &str,
    tracks: &[Saved],
) -> Vec<Playlist> {
    playlists
        .iter()
        .map(|p| {
            if p.id != playlist_id {
                return p.clone();
            }
            let mut p = p.clone();
            for t in tracks {
                if !p.tracks.iter().any(|kept| kept.id == t.id) {
                    p.tracks.push(t.clone());
                }
            }
            p
        })
        .collect()
}

pub fn remove_from_playlist(
    playlists: &[Playlist],
    playlist_id: &str,
    track_id: &str,
) -> Vec<Playlist> {
    playlists
        .iter()
        .map(|p| {
            let mut p = p.clone();
            if p.id == playlist_id {
                p.tracks.retain(|t| t.id != track_id);
            }
            p
        })
        .collect()
}

/// A track from storage: anything without a string id and title is not one.
pub fn saved_from(value: &Value) -> Option<Saved> {
    let o = value.as_object()?;
    Some(Saved {
        id: o.get("id")?.as_str()?.to_owned(),
        title: o.get("title")?.as_str()?.to_owned(),
        artist: o
            .get("artist")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        thumbnail: o
            .get("thumbnail")
            .and_then(Value::as_str)
            .map(str::to_owned),
        duration: o.get("duration").and_then(Value::as_f64),
    })
}

fn list(value: Option<&Value>) -> &[Value] {
    value.and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

/// Rebuilds library data from whatever was stored. Anything malformed is dropped rather than
/// trusted: a file can be edited, truncated or from an older build, and the account's copy
/// was written by any version of either app.
pub fn sanitize_library(raw: &Value) -> LibraryData {
    let Some(data) = raw.as_object() else {
        return LibraryData::default();
    };
    let favorites = list(data.get("favorites"))
        .iter()
        .filter_map(saved_from)
        .collect();
    let history = list(data.get("history"))
        .iter()
        .filter_map(|e| {
            let o = e.as_object()?;
            Some(HistoryEntry {
                track: saved_from(o.get("track")?)?,
                played_at: o.get("playedAt")?.as_f64()?,
            })
        })
        .take(HISTORY_LIMIT)
        .collect();
    let playlists = list(data.get("playlists"))
        .iter()
        .filter_map(|p| {
            let o = p.as_object()?;
            Some(Playlist {
                id: o.get("id")?.as_str()?.to_owned(),
                name: o.get("name")?.as_str()?.to_owned(),
                created_at: o.get("createdAt").and_then(Value::as_f64).unwrap_or(0.0),
                tracks: list(o.get("tracks"))
                    .iter()
                    .filter_map(saved_from)
                    .collect(),
            })
        })
        .collect();
    let recent_searches = list(data.get("recentSearches"))
        .iter()
        .filter_map(|t| t.as_str().map(str::to_owned))
        .take(RECENT_SEARCH_LIMIT)
        .collect();
    LibraryData {
        synced: Synced {
            favorites,
            history,
            playlists,
        },
        recent_searches,
    }
}

/// A random version 4 UUID, as `crypto.randomUUID()` gives the web's playlists. Std's hasher
/// keys come from the OS's randomness, so no crate is needed for a few ids.
pub fn new_id() -> String {
    use std::hash::{BuildHasher, Hasher};
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let half = |salt: u64| {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u128(nanos);
        h.write_u64(n);
        h.write_u64(salt);
        h.finish()
    };
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&half(1).to_le_bytes());
    bytes[8..].copy_from_slice(&half(2).to_le_bytes());
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

#[cfg(test)]
pub(crate) fn track(id: &str) -> Saved {
    Saved {
        id: id.into(),
        title: format!("Title {id}"),
        artist: "Artist".into(),
        thumbnail: None,
        duration: Some(200.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ids(tracks: &[Saved]) -> Vec<&str> {
        tracks.iter().map(|t| t.id.as_str()).collect()
    }

    #[test]
    fn adding_a_list_appends_what_the_playlist_lacks_once_each() {
        let lists = vec![
            Playlist {
                id: "p".into(),
                name: "Mới".into(),
                created_at: 0.0,
                tracks: vec![track("b")],
            },
            Playlist {
                id: "q".into(),
                name: "Khác".into(),
                created_at: 0.0,
                tracks: vec![],
            },
        ];
        let added = add_all_to_playlist(
            &lists,
            "p",
            &[track("a"), track("b"), track("c"), track("a")],
        );
        assert_eq!(ids(&added[0].tracks), ["b", "a", "c"]);
        assert!(added[1].tracks.is_empty(), "other playlists are left alone");
    }

    #[test]
    fn a_favourite_goes_to_the_front_and_a_second_toggle_removes_it() {
        let once = toggle_favorite(&[track("a")], &track("b"));
        assert_eq!(ids(&once), ["b", "a"]);
        assert_eq!(ids(&toggle_favorite(&once, &track("b"))), ["a"]);
    }

    #[test]
    fn a_track_from_a_chart_keeps_only_the_library_fields() {
        let t = Track {
            id: "x".into(),
            title: "T".into(),
            artist: "A".into(),
            thumbnail: Some("https://i.ytimg.com/x.jpg".into()),
            duration: 261.0,
            rank: Some(4),
        };
        let saved = Saved::from_track(&t);
        assert_eq!(
            serde_json::to_value(&saved).unwrap(),
            json!({"id":"x","title":"T","artist":"A","thumbnail":"https://i.ytimg.com/x.jpg","duration":261})
        );
        // The chart's rank is not the library's to keep.
        assert_eq!(saved.to_track(), Track { rank: None, ..t });
    }

    #[test]
    fn a_replayed_track_moves_to_the_front_instead_of_repeating() {
        let history = record_play(
            &record_play(&record_play(&[], &track("a"), 1.0), &track("b"), 2.0),
            &track("a"),
            3.0,
        );
        let got: Vec<_> = history
            .iter()
            .map(|e| (e.track.id.as_str(), e.played_at))
            .collect();
        assert_eq!(got, [("a", 3.0), ("b", 2.0)]);
    }

    #[test]
    fn history_is_capped() {
        let mut history = record_play(&[], &track("0"), 0.0);
        for i in 1..=HISTORY_LIMIT + 5 {
            history = record_play(&history, &track(&i.to_string()), i as f64);
        }
        assert_eq!(history.len(), HISTORY_LIMIT);
        assert_eq!(history[0].track.id, (HISTORY_LIMIT + 5).to_string());
    }

    fn playlists() -> Vec<Playlist> {
        vec![
            Playlist {
                id: "p1".into(),
                name: "One".into(),
                created_at: 1.0,
                tracks: vec![track("a")],
            },
            Playlist {
                id: "p2".into(),
                name: "Two".into(),
                created_at: 2.0,
                tracks: vec![],
            },
        ]
    }

    #[test]
    fn a_track_is_added_once_and_only_to_the_chosen_playlist() {
        let next = add_to_playlist(
            &add_to_playlist(&playlists(), "p1", &track("b")),
            "p1",
            &track("b"),
        );
        assert_eq!(ids(&next[0].tracks), ["a", "b"]);
        assert_eq!(next[1], playlists()[1]);
    }

    #[test]
    fn a_track_is_removed_from_a_playlist() {
        assert!(
            remove_from_playlist(&playlists(), "p1", "a")[0]
                .tracks
                .is_empty()
        );
    }

    #[test]
    fn playlist_names_are_normalised() {
        assert_eq!(
            clean_playlist_name("  Nhạc   buổi  sáng "),
            "Nhạc buổi sáng"
        );
        assert_eq!(clean_playlist_name(&"x".repeat(200)).chars().count(), 80);
        assert_eq!(clean_playlist_name("   "), "");
    }

    #[test]
    fn junk_reads_as_an_empty_library() {
        assert_eq!(sanitize_library(&Value::Null), LibraryData::default());
        assert_eq!(sanitize_library(&json!("nope")), LibraryData::default());
        assert_eq!(
            sanitize_library(&json!({"favorites": "x", "history": 4})),
            LibraryData::default()
        );
    }

    #[test]
    fn valid_entries_are_kept_and_malformed_ones_dropped() {
        let a = serde_json::to_value(track("a")).unwrap();
        let clean = sanitize_library(&json!({
            "favorites": [a, {"id": 5}, null, {"id": "b", "title": "B"}],
            "history": [{"track": a, "playedAt": 9}, {"track": track_json("c")}, "x"],
            "playlists": [{"id": "p", "name": "P", "tracks": [a, {}]}, {"name": "no id"}],
            "recentSearches": ["ok", 7],
        }));
        assert_eq!(ids(&clean.synced.favorites), ["a", "b"]);
        assert_eq!(
            clean.synced.favorites[1],
            Saved {
                id: "b".into(),
                title: "B".into(),
                artist: String::new(),
                thumbnail: None,
                duration: None,
            }
        );
        assert_eq!(clean.synced.history.len(), 1);
        assert_eq!(
            clean.synced.playlists,
            [Playlist {
                id: "p".into(),
                name: "P".into(),
                created_at: 0.0,
                tracks: vec![track("a")],
            }]
        );
        assert_eq!(clean.recent_searches, ["ok"]);
    }

    fn track_json(id: &str) -> Value {
        serde_json::to_value(track(id)).unwrap()
    }

    #[test]
    fn a_library_writes_the_web_shape_with_whole_numbers() {
        let data = LibraryData {
            synced: Synced {
                favorites: vec![],
                history: vec![HistoryEntry {
                    track: track("a"),
                    played_at: 1_733_800_000_000.0,
                }],
                playlists: vec![],
            },
            recent_searches: vec![],
        };
        assert_eq!(
            serde_json::to_string(&data).unwrap(),
            r#"{"favorites":[],"history":[{"track":{"id":"a","title":"Title a","artist":"Artist","thumbnail":null,"duration":200},"playedAt":1733800000000}],"playlists":[],"recentSearches":[]}"#
        );
        assert_eq!(
            sanitize_library(&serde_json::to_value(&data).unwrap()),
            data
        );
    }

    #[test]
    fn new_ids_look_like_uuids_and_differ() {
        let (a, b) = (new_id(), new_id());
        assert_ne!(a, b);
        assert_eq!(a.len(), 36);
        assert_eq!(&a[14..15], "4");
        assert!(matches!(&a[19..20], "8" | "9" | "a" | "b"));
    }
}
