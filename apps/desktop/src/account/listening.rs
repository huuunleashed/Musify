//! "Thói quen nghe": what this device has heard, from the library's play counts
//! (`summarize`, `topTracks`, `topArtists` in `apps/web/src/library/stats.ts`).

use std::collections::HashMap;

use crate::browse::{artist_key, credited_artists, fold_text};
use crate::library::stats::PlayStat;

/// Tracks and artists listed (`TOP_COUNT`).
pub const TOP_COUNT: usize = 8;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    pub plays: u64,
    /// Plays times track length; tracks of unknown length add nothing.
    pub seconds: f64,
    pub tracks: usize,
    pub artists: usize,
    /// When counting began (ms), or `None` with nothing counted.
    pub since: Option<f64>,
}

pub fn summarize(stats: &[PlayStat]) -> Summary {
    let mut artists = std::collections::HashSet::new();
    let mut out = Summary {
        tracks: stats.len(),
        ..Summary::default()
    };
    for stat in stats {
        out.plays += stat.count;
        let length = stat.track.duration.filter(|d| d.is_finite()).unwrap_or(0.0);
        out.seconds += stat.count as f64 * length;
        for name in credited_artists(&stat.track.artist) {
            artists.insert(artist_key(&name));
        }
        if out.since.is_none_or(|since| stat.first_played_at < since) {
            out.since = Some(stat.first_played_at);
        }
    }
    out.artists = artists.len();
    out
}

/// Most played first; between equals, the one heard most recently.
pub fn top_tracks(stats: &[PlayStat], limit: usize) -> Vec<PlayStat> {
    let mut sorted = stats.to_vec();
    sorted.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then(b.last_played_at.total_cmp(&a.last_played_at))
    });
    sorted.truncate(limit);
    sorted
}

#[derive(Clone, Debug, PartialEq)]
pub struct ArtistStat {
    pub name: String,
    pub plays: u64,
}

/// Letters outside printable ASCII: accents and đ. Between two spellings heard as often, the one
/// with more of them is shown ("Đen" over "Den").
fn accents(name: &str) -> usize {
    name.chars().filter(|c| !(' '..='~').contains(c)).count()
}

/// Plays per credited artist, most played first, each under its most heard spelling.
pub fn top_artists(stats: &[PlayStat], limit: usize) -> Vec<ArtistStat> {
    // Per artist: plays, and each spelling with its plays in the order first met.
    let mut by_key: HashMap<String, (u64, Vec<(String, u64)>)> = HashMap::new();
    for stat in stats {
        for name in credited_artists(&stat.track.artist) {
            let (plays, spellings) = by_key.entry(artist_key(&name)).or_default();
            *plays += stat.count;
            match spellings.iter_mut().find(|(n, _)| *n == name) {
                Some((_, count)) => *count += stat.count,
                None => spellings.push((name, stat.count)),
            }
        }
    }
    let mut out: Vec<ArtistStat> = by_key
        .into_values()
        .map(|(plays, spellings)| {
            let mut best: Option<&(String, u64)> = None;
            for spelling in &spellings {
                let better = best.is_none_or(|(name, count)| {
                    spelling.1 > *count
                        || (spelling.1 == *count && accents(&spelling.0) > accents(name))
                });
                if better {
                    best = Some(spelling);
                }
            }
            ArtistStat {
                name: best.map(|(n, _)| n.clone()).unwrap_or_default(),
                plays,
            }
        })
        .collect();
    out.sort_by(|a, b| {
        b.plays
            .cmp(&a.plays)
            .then_with(|| fold_text(&a.name).cmp(&fold_text(&b.name)))
            .then_with(|| a.name.cmp(&b.name))
    });
    out.truncate(limit);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::model::Saved;

    fn stat(
        id: &str,
        artist: &str,
        count: u64,
        duration: Option<f64>,
        first: f64,
        last: f64,
    ) -> PlayStat {
        PlayStat {
            track: Saved {
                id: id.into(),
                title: id.into(),
                artist: artist.into(),
                thumbnail: None,
                duration,
            },
            count,
            first_played_at: first,
            last_played_at: last,
        }
    }

    #[test]
    fn the_summary_adds_plays_time_tracks_and_artists() {
        let stats = [
            stat("a", "MIN, Trúc Nhân", 3, Some(200.0), 50.0, 90.0),
            stat("b", "Đen", 2, None, 10.0, 20.0),
            stat("c", "Den ft. MIN", 1, Some(100.0), 30.0, 40.0),
        ];
        let s = summarize(&stats);
        assert_eq!(s.plays, 6);
        assert_eq!(s.seconds, 700.0);
        assert_eq!(s.tracks, 3);
        // MIN, Trúc Nhân, Đen (and Den, the same artist).
        assert_eq!(s.artists, 3);
        assert_eq!(s.since, Some(10.0));
        assert_eq!(summarize(&[]), Summary::default());
    }

    #[test]
    fn top_tracks_rank_by_plays_then_the_latest_heard() {
        let stats = [
            stat("a", "x", 2, None, 0.0, 10.0),
            stat("b", "x", 5, None, 0.0, 5.0),
            stat("c", "x", 2, None, 0.0, 30.0),
        ];
        let ids: Vec<_> = top_tracks(&stats, 2)
            .into_iter()
            .map(|s| s.track.id)
            .collect();
        assert_eq!(ids, ["b", "c"]);
    }

    #[test]
    fn artists_join_their_spellings_and_show_the_most_heard() {
        let stats = [
            stat("a", "Den", 2, None, 0.0, 0.0),
            stat("b", "Đen", 2, None, 0.0, 0.0),
            stat("c", "MIN, Den", 1, None, 0.0, 0.0),
            stat("d", "Bích Phương", 4, None, 0.0, 0.0),
        ];
        let top = top_artists(&stats, 8);
        // Đen 2 + Den 3 = 5; "Den" was heard more often, so it is the name shown.
        assert_eq!(
            top,
            [
                ArtistStat {
                    name: "Den".into(),
                    plays: 5
                },
                ArtistStat {
                    name: "Bích Phương".into(),
                    plays: 4
                },
                ArtistStat {
                    name: "MIN".into(),
                    plays: 1
                },
            ]
        );
        // A tie between spellings goes to the one with accents.
        let tie = top_artists(
            &[
                stat("a", "Den", 1, None, 0.0, 0.0),
                stat("b", "Đen", 1, None, 0.0, 0.0),
            ],
            8,
        );
        assert_eq!(tie[0].name, "Đen");
        assert_eq!(top_artists(&stats, 1).len(), 1);
    }
}
