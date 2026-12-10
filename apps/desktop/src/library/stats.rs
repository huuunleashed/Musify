//! Listening statistics kept on the device: how often each track has been played
//! (`apps/web/src/library/stats.ts`). The library sorts by them ("Số lần nghe", "Nghe gần
//! nhất") and its detailed view shows them.

use serde::Serialize;
use serde_json::Value;

use super::model::{Saved, saved_from};

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayStat {
    pub track: Saved,
    pub count: u64,
    pub first_played_at: f64,
    pub last_played_at: f64,
}

/// Tracks remembered; beyond this the ones not heard for longest are forgotten.
pub const STATS_LIMIT: usize = 1000;
/// A track counts as played once this much of it has been heard…
const PLAY_THRESHOLD_SECONDS: f64 = 30.0;
/// …or half of it, for tracks shorter than a minute.
const PLAY_THRESHOLD_FRACTION: f64 = 0.5;

/// Whether the listener has heard enough of a track for it to count. A skip does not.
pub fn counts_as_play(position: f64, duration: f64) -> bool {
    let threshold = if duration.is_finite() && duration > 0.0 {
        PLAY_THRESHOLD_SECONDS.min(duration * PLAY_THRESHOLD_FRACTION)
    } else {
        PLAY_THRESHOLD_SECONDS
    };
    position >= threshold
}

/// Adds one play of `track`. Most recently played first.
pub fn count_play(stats: &[PlayStat], track: &Saved, at: f64) -> Vec<PlayStat> {
    let entry = match stats.iter().find(|s| s.track.id == track.id) {
        Some(known) => PlayStat {
            track: track.clone(),
            count: known.count + 1,
            first_played_at: known.first_played_at,
            last_played_at: at,
        },
        None => PlayStat {
            track: track.clone(),
            count: 1,
            first_played_at: at,
            last_played_at: at,
        },
    };
    std::iter::once(entry)
        .chain(stats.iter().filter(|s| s.track.id != track.id).cloned())
        .take(STATS_LIMIT)
        .collect()
}

/// Rebuilds stats from storage, dropping anything that does not hold up.
pub fn sanitize_stats(raw: &Value) -> Vec<PlayStat> {
    let Some(items) = raw.as_array() else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let o = item.as_object()?;
            let track = saved_from(o.get("track")?)?;
            let count = o
                .get("count")?
                .as_f64()
                .filter(|c| c.is_finite() && *c >= 1.0)?;
            let last = o.get("lastPlayedAt").and_then(Value::as_f64).unwrap_or(0.0);
            Some(PlayStat {
                track,
                count: count.floor() as u64,
                first_played_at: o
                    .get("firstPlayedAt")
                    .and_then(Value::as_f64)
                    .unwrap_or(last),
                last_played_at: last,
            })
        })
        .take(STATS_LIMIT)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::model::track;
    use serde_json::json;

    #[test]
    fn thirty_seconds_or_half_a_short_track_counts() {
        assert!(!counts_as_play(29.9, 240.0));
        assert!(counts_as_play(30.0, 240.0));
        assert!(counts_as_play(20.0, 40.0));
        assert!(!counts_as_play(19.0, 40.0));
        assert!(counts_as_play(30.0, f64::NAN));
        assert!(!counts_as_play(10.0, 0.0));
    }

    #[test]
    fn a_play_counts_up_and_leads_the_list() {
        let once = count_play(&[], &track("a"), 10.0);
        let twice = count_play(&count_play(&once, &track("b"), 20.0), &track("a"), 30.0);
        assert_eq!(twice[0].track.id, "a");
        assert_eq!(
            (
                twice[0].count,
                twice[0].first_played_at,
                twice[0].last_played_at
            ),
            (2, 10.0, 30.0)
        );
        assert_eq!(twice[1].track.id, "b");
    }

    #[test]
    fn stored_stats_are_cleaned() {
        let a = serde_json::to_value(track("a")).unwrap();
        let stats = sanitize_stats(&json!([
            {"track": a, "count": 3.7, "lastPlayedAt": 5},
            {"track": a, "count": 0},
            {"track": {"id": 1}, "count": 2},
            "x"
        ]));
        assert_eq!(stats.len(), 1);
        assert_eq!((stats[0].count, stats[0].first_played_at), (3, 5.0));
        assert!(sanitize_stats(&json!({})).is_empty());
    }
}
