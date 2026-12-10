//! Combining this device's library with the account's copy (`apps/web/src/sync/merge.ts`).
//! Pure.
//!
//! Three-way: besides this device's version (`local`) and the account's (`remote`) there is
//! the version both last agreed on (`base`). That is what tells an addition on one side from a
//! deletion on the other: a track missing from `local` but present in `base` was removed here,
//! one missing from `base` was added there. Without a base (the first sync of a device)
//! everything on either side is kept.

use std::collections::{HashMap, HashSet};

use serde_json::Value;

use crate::library::model::{
    HISTORY_LIMIT, HistoryEntry, Playlist, Saved, Synced, sanitize_library,
};

/// The side that changed a value since `base`; this device's when both did.
fn pick_changed<T: Clone + PartialEq>(base: Option<&T>, local: &T, remote: &T) -> T {
    match base {
        Some(b) if local == b => remote.clone(),
        _ => local.clone(),
    }
}

/// Where the other side's additions go.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Additions {
    First,
    Last,
}

/// Merges three versions of a list of things with ids. Kept: whatever both sides have, and
/// whatever one side added. Dropped: whatever one side removed. Order follows this device; the
/// other side's additions go first or last. `combine` merges an item both sides have.
pub fn merge_list<T: Clone>(
    base: Option<&[T]>,
    local: &[T],
    remote: &[T],
    key: impl Fn(&T) -> &str,
    additions: Additions,
    combine: impl Fn(Option<&T>, &T, &T) -> T,
) -> Vec<T> {
    let base_by_id: HashMap<&str, &T> = base.unwrap_or(&[]).iter().map(|i| (key(i), i)).collect();
    let remote_by_id: HashMap<&str, &T> = remote.iter().map(|i| (key(i), i)).collect();
    let local_ids: HashSet<&str> = local.iter().map(&key).collect();

    let kept = local.iter().filter_map(|item| {
        let id = key(item);
        match remote_by_id.get(id) {
            Some(theirs) => Some(combine(base_by_id.get(id).copied(), item, theirs)),
            // Missing over there: removed there if they had it before, else new here.
            None if base_by_id.contains_key(id) => None,
            None => Some(item.clone()),
        }
    });
    let added = remote.iter().filter(|item| {
        let id = key(item);
        !local_ids.contains(id) && !base_by_id.contains_key(id)
    });
    match additions {
        Additions::First => added.cloned().chain(kept).collect(),
        Additions::Last => kept.chain(added.cloned()).collect(),
    }
}

fn track_id(t: &Saved) -> &str {
    &t.id
}

fn merge_playlist(base: Option<&Playlist>, local: &Playlist, remote: &Playlist) -> Playlist {
    Playlist {
        id: local.id.clone(),
        name: pick_changed(base.map(|b| &b.name), &local.name, &remote.name),
        created_at: local.created_at.min(remote.created_at),
        tracks: merge_list(
            base.map(|b| b.tracks.as_slice()),
            &local.tracks,
            &remote.tracks,
            track_id,
            Additions::Last,
            pick_changed,
        ),
    }
}

fn later_play(
    _: Option<&HistoryEntry>,
    local: &HistoryEntry,
    remote: &HistoryEntry,
) -> HistoryEntry {
    if remote.played_at > local.played_at {
        remote.clone()
    } else {
        local.clone()
    }
}

pub fn merge_library(base: Option<&Synced>, local: &Synced, remote: &Synced) -> Synced {
    // Newest first on both devices, so the other side's new favourites lead.
    let favorites = merge_list(
        base.map(|b| b.favorites.as_slice()),
        &local.favorites,
        &remote.favorites,
        track_id,
        Additions::First,
        pick_changed,
    );
    let mut history = merge_list(
        base.map(|b| b.history.as_slice()),
        &local.history,
        &remote.history,
        |e: &HistoryEntry| e.track.id.as_str(),
        Additions::First,
        later_play,
    );
    history.sort_by(|a, b| b.played_at.total_cmp(&a.played_at));
    history.truncate(HISTORY_LIMIT);
    let playlists = merge_list(
        base.map(|b| b.playlists.as_slice()),
        &local.playlists,
        &remote.playlists,
        |p: &Playlist| p.id.as_str(),
        Additions::First,
        merge_playlist,
    );
    Synced {
        favorites,
        history,
        playlists,
    }
}

/// A library as the server stored it, cleaned like anything read from storage.
pub fn parse_synced(raw: &Value) -> Synced {
    sanitize_library(raw).synced
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::model::track;

    fn strings(
        base: Option<&[&str]>,
        local: &[&str],
        remote: &[&str],
        add: Additions,
    ) -> Vec<String> {
        let own = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let base = base.map(own);
        merge_list(
            base.as_deref(),
            &own(local),
            &own(remote),
            String::as_str,
            add,
            pick_changed,
        )
    }

    #[test]
    fn keeps_what_one_side_added_and_drops_what_one_side_removed() {
        // Here: removed b, added d. There: removed c, added e.
        let merged = strings(
            Some(&["a", "b", "c"]),
            &["d", "a", "c"],
            &["e", "a", "b"],
            Additions::First,
        );
        assert_eq!(merged, ["e", "d", "a"]);
    }

    #[test]
    fn keeps_everything_from_both_sides_on_a_first_sync() {
        assert_eq!(
            strings(None, &["a", "b"], &["b", "c"], Additions::Last),
            ["a", "b", "c"]
        );
    }

    #[test]
    fn keeps_an_item_both_sides_removed_out() {
        assert_eq!(
            strings(Some(&["a", "b"]), &["a"], &["a"], Additions::Last),
            ["a"]
        );
    }

    fn playlist(id: &str, name: &str, tracks: Vec<Saved>, created_at: f64) -> Playlist {
        Playlist {
            id: id.into(),
            name: name.into(),
            created_at,
            tracks,
        }
    }

    fn played(id: &str, at: f64) -> HistoryEntry {
        HistoryEntry {
            track: track(id),
            played_at: at,
        }
    }

    fn ids(tracks: &[Saved]) -> Vec<&str> {
        tracks.iter().map(|t| t.id.as_str()).collect()
    }

    #[test]
    fn merges_favourites_history_and_playlists_from_two_devices() {
        let base = Synced {
            favorites: vec![track("a"), track("b")],
            history: vec![played("a", 10.0)],
            playlists: vec![playlist("p1", "Chill", vec![track("a")], 1.0)],
        };
        let local = Synced {
            favorites: vec![track("n"), track("a")], // added n, removed b
            history: vec![played("n", 30.0), played("a", 10.0)],
            playlists: vec![playlist("p1", "Chill", vec![track("a"), track("x")], 1.0)],
        };
        let remote = Synced {
            favorites: vec![track("r"), track("a"), track("b")], // added r
            history: vec![played("a", 40.0), played("r", 20.0)],
            playlists: vec![
                playlist("p2", "Mới", vec![], 5.0),
                playlist("p1", "Chill tối", vec![track("a"), track("y")], 1.0),
            ],
        };
        let merged = merge_library(Some(&base), &local, &remote);
        assert_eq!(ids(&merged.favorites), ["r", "n", "a"]);
        let history: Vec<_> = merged
            .history
            .iter()
            .map(|e| (e.track.id.as_str(), e.played_at))
            .collect();
        assert_eq!(history, [("a", 40.0), ("n", 30.0), ("r", 20.0)]);
        let lists: Vec<_> = merged.playlists.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(lists, ["p2", "p1"]);
        assert_eq!(merged.playlists[1].name, "Chill tối");
        assert_eq!(ids(&merged.playlists[1].tracks), ["a", "x", "y"]);
    }

    #[test]
    fn a_playlist_deleted_on_either_side_goes() {
        let base = Synced {
            playlists: vec![playlist("p1", "A", vec![], 1.0)],
            ..Synced::default()
        };
        let remote = Synced {
            playlists: vec![playlist("p1", "A đổi tên", vec![], 1.0)],
            ..Synced::default()
        };
        assert!(
            merge_library(Some(&base), &Synced::default(), &remote)
                .playlists
                .is_empty()
        );
    }

    #[test]
    fn clearing_the_history_on_one_device_clears_it_everywhere() {
        let both = Synced {
            history: vec![played("a", 10.0)],
            ..Synced::default()
        };
        assert!(
            merge_library(Some(&both), &Synced::default(), &both)
                .history
                .is_empty()
        );
    }

    #[test]
    fn a_device_signing_in_for_the_first_time_adds_its_library_to_the_account() {
        let local = Synced {
            favorites: vec![track("mine")],
            ..Synced::default()
        };
        let remote = Synced {
            favorites: vec![track("theirs")],
            ..Synced::default()
        };
        assert_eq!(
            ids(&merge_library(None, &local, &remote).favorites),
            ["theirs", "mine"]
        );
    }

    #[test]
    fn the_account_copy_is_read_like_a_stored_library() {
        let raw = serde_json::json!({
            "favorites": [{"id": "a", "title": "A", "artist": "X", "thumbnail": null, "duration": null}],
            "history": [], "playlists": [], "recentSearches": ["kept on the device only"]
        });
        let synced = parse_synced(&raw);
        assert_eq!(synced.favorites[0].duration, None);
        assert_eq!(
            serde_json::to_value(&synced).unwrap(),
            serde_json::json!({
                "favorites": [{"id": "a", "title": "A", "artist": "X", "thumbnail": null, "duration": null}],
                "history": [], "playlists": []
            })
        );
    }
}
