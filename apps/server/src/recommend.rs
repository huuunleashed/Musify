//! Personalised recommendations ("Gợi ý cho bạn").
//!
//! The listener's device says what they like: a few tracks, artists and
//! genres. Three kinds of lead are followed from that —
//!
//! 1. the source's radio for up to three of the tracks,
//! 2. the best-known songs of one favourite artist and of two artists the
//!    source calls similar,
//! 3. a search for one genre —
//!
//! and the finds are blended: scored by where they came from and how high,
//! de-duplicated, tracks not heard yet first, no artist crowding the list.
//! Gathering talks to the source; blending is pure.

use std::{
    collections::{HashMap, HashSet},
    future::Future,
    pin::Pin,
    sync::LazyLock,
};

use futures_util::future::join_all;
use regex::Regex;

use crate::{
    search::{SearchTrack, search_track},
    ytmusic::{SearchSource, SourceTrack, UNKNOWN_ARTIST, is_video_id},
};

pub const DEFAULT_LIMIT: usize = 14;
pub const MIN_LIMIT: usize = 4;
pub const MAX_LIMIT: usize = 24;
pub const MAX_SHUFFLE_SEED: u32 = 999_999;

/// How many of the seed tracks have their radio fetched.
const ACTIVE_SEEDS: usize = 3;
const RADIO_TRACKS: usize = 16;
const GENRE_TRACKS: usize = 12;
const OWN_TRACKS: usize = 5;
const SIMILAR_ARTISTS: usize = 2;
const SIMILAR_TRACKS: usize = 6;
/// Shorter is a clip, longer is a mix or a compilation.
const SONG_SECONDS: std::ops::RangeInclusive<u32> = 60..=600;

/// What a listener's device knows about their taste.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Taste {
    /// Tracks to find more like, most telling first.
    pub seeds: Vec<String>,
    pub artists: Vec<String>,
    pub genres: Vec<String>,
    /// Tracks the listener already knows: offered only when nothing new is left.
    pub exclude: Vec<String>,
    pub limit: usize,
    /// Changes which seeds, artist and genre are used, so that "refresh" gives
    /// a different list.
    pub shuffle_seed: u32,
}

/// Video ids from untrusted input: valid ones, once each, at most `max`.
pub fn clean_ids<'a>(raw: impl IntoIterator<Item = &'a str>, max: usize) -> Vec<String> {
    let mut seen = HashSet::new();
    raw.into_iter()
        .map(str::trim)
        .filter(|id| is_video_id(id) && seen.insert(*id))
        .take(max)
        .map(str::to_owned)
        .collect()
}

/// Names from untrusted input: tabs and line breaks read as spaces, other
/// control characters dropped, whitespace collapsed, cut to `max_len`
/// characters, once each whatever the case.
pub fn clean_labels<'a>(
    raw: impl IntoIterator<Item = &'a str>,
    max: usize,
    max_len: usize,
) -> Vec<String> {
    let mut seen = HashSet::new();
    raw.into_iter()
        .filter_map(|label| {
            let printable: String = label
                .chars()
                .filter_map(|c| match c {
                    c if c.is_whitespace() => Some(' '),
                    c if c.is_control() => None,
                    c => Some(c),
                })
                .collect();
            let collapsed = printable.split_whitespace().collect::<Vec<_>>().join(" ");
            let cut: String = collapsed.chars().take(max_len).collect();
            let cut = cut.trim().to_owned();
            (!cut.is_empty() && seen.insert(cut.to_lowercase())).then_some(cut)
        })
        .take(max)
        .collect()
}

/// The search that stands for each genre the app offers.
fn genre_query(genre: &str) -> String {
    let known = match genre {
        "V-Pop" => "V-Pop Top Hits",
        "Rap / Hip-Hop" => "Rap Việt Chill",
        "Lo-Fi / Chill" => "Lofi Chill Beats",
        "Indie / Acoustic" => "Indie Vietnam Acoustic",
        "Ballad" => "V-Pop Ballad",
        "EDM / Remix" => "EDM Chill Pop",
        "R&B / Soul" => "R&B Soul Chill",
        "K-Pop" => "K-Pop Top Hits",
        "US-UK Pop" => "Pop Hits US UK",
        "C-Pop / Hoa ngữ" => "C-Pop Top Hits",
        "J-Pop / Anime" => "J-Pop Top Hits",
        "Rock" => "Alternative Pop Rock",
        other => return format!("{other} Top Hits"),
    };
    known.to_owned()
}

/// Which leads to follow for a taste.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub seeds: Vec<String>,
    pub artist: Option<String>,
    pub genre_query: Option<String>,
}

pub fn plan(taste: &Taste) -> Plan {
    let turn = taste.shuffle_seed as usize;
    let pick = |list: &[String]| (!list.is_empty()).then(|| list[turn % list.len()].clone());

    // A refresh starts from a different seed.
    let mut seeds = taste.seeds.clone();
    if seeds.len() > 1 && turn > 0 {
        let by = turn % seeds.len();
        seeds.rotate_left(by);
    }
    seeds.truncate(ACTIVE_SEEDS);

    let artist = pick(&taste.artists);
    let genre_query = match pick(&taste.genres) {
        Some(genre) => Some(genre_query(&genre)),
        // Nothing else to go on: fall back to what most listeners here play.
        None if seeds.is_empty() && artist.is_none() => Some(genre_query("V-Pop")),
        None => None,
    };
    Plan {
        seeds,
        artist,
        genre_query,
    }
}

/// Where a candidate was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Origin {
    Radio,
    RelatedArtist,
    Genre,
}

impl Origin {
    /// How much a find from here is worth: the radio of a track the listener
    /// played says most, a genre search least.
    fn weight(self) -> f64 {
        match self {
            Self::Radio => 2.6,
            Self::RelatedArtist => 2.3,
            Self::Genre => 1.4,
        }
    }
}

/// A playable song, as opposed to a clip, a mix or an entry with holes in it.
pub fn is_reasonable(track: &SearchTrack) -> bool {
    is_video_id(&track.id)
        && !track.title.trim().is_empty()
        && !track.artist.trim().is_empty()
        && track.artist != UNKNOWN_ARTIST
        // Zero means the length is not known.
        && (track.duration == 0 || SONG_SECONDS.contains(&track.duration))
}

static VERSION_NOTE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\((?:official|lyrics?|audio|mv|video|visualizer|live|hd|4k)[^)]*\)")
        .expect("static pattern is valid")
});
static BRACKETED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[[^\]]*\]").expect("static pattern is valid"));
static NOT_WORD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[^\p{L}\p{N}]+").expect("static pattern is valid"));
static CREDIT_SEPARATOR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i),|&|(?-u:\b)feat\.?(?-u:\b)|(?-u:\b)ft\.?(?-u:\b)|(?-u:\b)x(?-u:\b)")
        .expect("static pattern is valid")
});

/// The first name of a credit line, lower-cased: "Đen, JustaTee" → "đen".
fn primary_artist(artist: &str) -> String {
    let lower = artist.to_lowercase();
    let first = CREDIT_SEPARATOR.split(&lower).next().unwrap_or("").trim();
    if first.is_empty() {
        "unknown".to_owned()
    } else {
        first.to_owned()
    }
}

/// The same recording under two ids ("official video", "lyrics") has one key.
fn recording_key(title: &str, artist: &str) -> String {
    let lower = title.to_lowercase();
    let title = VERSION_NOTE.replace_all(&lower, "");
    let title = BRACKETED.replace_all(&title, "");
    let title = NOT_WORD.replace_all(&title, " ");
    let artist = primary_artist(artist);
    let artist = NOT_WORD.replace_all(&artist, " ");
    format!("{}::{}", title.trim(), artist.trim())
}

/// A stable pseudo-random number in `0..1` for a track and a shuffle seed
/// (FNV-1a), so that equally good candidates change places on refresh.
fn tie_breaker(id: &str, seed: u32) -> f64 {
    let mut hash: u32 = 2_166_136_261 ^ seed;
    for unit in id.encode_utf16() {
        hash ^= u32::from(unit);
        hash = hash.wrapping_mul(16_777_619);
    }
    f64::from(hash % 1000) / 1000.0
}

struct Candidate {
    track: SearchTrack,
    artist: String,
    heard: bool,
    score: f64,
}

/// Takes from `pool`, best first, until `limit`: never more than
/// `max_per_artist` songs by one artist, and not two in a row if avoidable.
fn pick_balanced<'a>(
    pool: &[&'a Candidate],
    chosen: &mut Vec<&'a Candidate>,
    limit: usize,
    max_per_artist: usize,
) {
    let mut remaining: Vec<&Candidate> = pool
        .iter()
        .copied()
        .filter(|candidate| !chosen.iter().any(|c| c.track.id == candidate.track.id))
        .collect();
    while chosen.len() < limit && !remaining.is_empty() {
        let last = chosen.last().map(|candidate| candidate.artist.as_str());
        let has_room = |candidate: &Candidate| {
            chosen
                .iter()
                .filter(|c| c.artist == candidate.artist)
                .count()
                < max_per_artist
        };
        let next = remaining
            .iter()
            .position(|c| has_room(c) && Some(c.artist.as_str()) != last)
            .or_else(|| remaining.iter().position(|c| has_room(c)));
        let Some(at) = next else { break };
        chosen.push(remaining.remove(at));
    }
}

/// Turns what the leads found into one list.
pub fn blend(pools: Vec<(Origin, Vec<SearchTrack>)>, taste: &Taste) -> Vec<SearchTrack> {
    let limit = taste.limit.clamp(MIN_LIMIT, MAX_LIMIT);
    let heard: HashSet<&str> = taste
        .exclude
        .iter()
        .chain(&taste.seeds)
        .map(String::as_str)
        .collect();
    let favourites: HashSet<String> = taste.artists.iter().map(|a| primary_artist(a)).collect();

    let mut candidates: Vec<Candidate> = Vec::new();
    let mut by_id: HashMap<String, usize> = HashMap::new();
    let mut recordings: HashSet<String> = HashSet::new();

    for (origin, tracks) in pools {
        let reasonable = tracks.into_iter().filter(is_reasonable);
        for (rank, track) in reasonable.enumerate() {
            if let Some(&at) = by_id.get(&track.id) {
                // Two leads arriving at the same track is the strongest sign there is.
                candidates[at].score += origin.weight() + 1.5;
                continue;
            }
            if !recordings.insert(recording_key(&track.title, &track.artist)) {
                continue;
            }
            let artist = primary_artist(&track.artist);
            let rank_bonus = (2.0 - rank as f64 * 0.12).max(0.2);
            // Someone new is worth more than one more song by a favourite.
            let novelty = if favourites.contains(&artist) {
                0.65
            } else {
                1.4
            };
            let tie = tie_breaker(&track.id, taste.shuffle_seed);
            by_id.insert(track.id.clone(), candidates.len());
            candidates.push(Candidate {
                heard: heard.contains(track.id.as_str()),
                score: origin.weight() + rank_bonus + novelty + tie * 0.9,
                artist,
                track,
            });
        }
    }

    let ranked = |heard: bool| {
        let mut pool: Vec<&Candidate> = candidates.iter().filter(|c| c.heard == heard).collect();
        pool.sort_by(|a, b| b.score.total_cmp(&a.score));
        pool
    };
    let (fresh, known) = (ranked(false), ranked(true));

    let mut chosen: Vec<&Candidate> = Vec::new();
    pick_balanced(&fresh, &mut chosen, limit, 2);
    // Not enough variety to fill the list: allow more by each artist…
    pick_balanced(&fresh, &mut chosen, limit, 4);
    // …and only then fall back on what the listener already knows.
    pick_balanced(&known, &mut chosen, limit, 2);
    chosen.into_iter().map(|c| c.track.clone()).collect()
}

fn shaped(tracks: Vec<SourceTrack>, fallback_artist: &str) -> impl Iterator<Item = SearchTrack> {
    tracks
        .into_iter()
        .map(move |track| search_track(track, fallback_artist))
}

/// Songs by a favourite artist and by two artists the source calls similar.
async fn related_artist_tracks<S: SearchSource>(
    source: &S,
    name: &str,
    shuffle_seed: u32,
) -> Result<Vec<SearchTrack>, String> {
    let found = source.search_artists(name).await?;
    let Some(artist) = found.into_iter().find(|artist| !artist.id.is_empty()) else {
        return Ok(Vec::new());
    };
    let page = source.artist(&artist.id).await?;

    let mut tracks: Vec<SearchTrack> = shaped(page.top_tracks, &page.name)
        .filter(is_reasonable)
        .take(OWN_TRACKS)
        .collect();

    let similar: Vec<_> = page
        .similar
        .into_iter()
        .filter(|other| !other.id.is_empty() && other.id != artist.id)
        .collect();
    if !similar.is_empty() {
        let start = shuffle_seed as usize % similar.len();
        let picked = (0..similar.len().min(SIMILAR_ARTISTS))
            .map(|step| &similar[(start + step) % similar.len()]);
        let pages = join_all(picked.map(|other| source.artist(&other.id))).await;
        for page in pages.into_iter().flatten() {
            tracks.extend(
                shaped(page.top_tracks, &page.name)
                    .filter(is_reasonable)
                    .take(SIMILAR_TRACKS),
            );
        }
    }
    Ok(tracks)
}

type Lead<'a> = Pin<Box<dyn Future<Output = Result<Vec<SearchTrack>, String>> + Send + 'a>>;

/// Follows every lead of the plan at once. A lead that fails is logged and
/// left out; `None` only if every one of them failed.
pub async fn gather<S: SearchSource>(
    source: &S,
    plan: &Plan,
    shuffle_seed: u32,
) -> Option<Vec<(Origin, Vec<SearchTrack>)>> {
    let mut leads: Vec<(Origin, Lead<'_>)> = Vec::new();
    for seed in &plan.seeds {
        leads.push((
            Origin::Radio,
            Box::pin(async move {
                let radio = source.radio(seed).await?;
                Ok(shaped(radio, UNKNOWN_ARTIST)
                    .filter(|track| track.id != *seed)
                    .take(RADIO_TRACKS)
                    .collect())
            }),
        ));
    }
    if let Some(artist) = &plan.artist {
        leads.push((
            Origin::RelatedArtist,
            Box::pin(related_artist_tracks(source, artist, shuffle_seed)),
        ));
    }
    if let Some(query) = &plan.genre_query {
        leads.push((
            Origin::Genre,
            Box::pin(async move {
                let found = source.search_tracks(query).await?;
                Ok(shaped(found, UNKNOWN_ARTIST)
                    .filter(is_reasonable)
                    .take(GENRE_TRACKS)
                    .collect())
            }),
        ));
    }

    let (origins, futures): (Vec<Origin>, Vec<Lead<'_>>) = leads.into_iter().unzip();
    let mut pools = Vec::new();
    for (origin, outcome) in origins.into_iter().zip(join_all(futures).await) {
        match outcome {
            Ok(tracks) => pools.push((origin, tracks)),
            Err(error) => tracing::warn!(?origin, %error, "a recommendation lead failed"),
        }
    }
    (!pools.is_empty()).then_some(pools)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: &str, title: &str, artist: &str) -> SearchTrack {
        SearchTrack {
            id: format!("{id:_<11}"),
            title: title.to_owned(),
            artist: artist.to_owned(),
            thumbnail: None,
            duration: 200,
            duration_label: Some("3:20".into()),
        }
    }

    fn taste(limit: usize) -> Taste {
        Taste {
            limit,
            ..Taste::default()
        }
    }

    fn ids(tracks: &[SearchTrack]) -> Vec<&str> {
        tracks.iter().map(|t| t.id.trim_end_matches('_')).collect()
    }

    #[test]
    fn ids_are_validated_deduplicated_and_capped() {
        let raw = [
            "XqLsUne19Gs",
            " 9bZkp7q19f0 ",
            "XqLsUne19Gs",
            "short",
            "",
            "dQw4w9WgXcQ",
        ];
        assert_eq!(
            clean_ids(raw, 5),
            ["XqLsUne19Gs", "9bZkp7q19f0", "dQw4w9WgXcQ"]
        );
        assert_eq!(clean_ids(raw, 2), ["XqLsUne19Gs", "9bZkp7q19f0"]);
    }

    #[test]
    fn labels_are_cleaned_and_compared_without_case() {
        let raw = [
            "  Sơn   Tùng\tM-TP ",
            "sơn tùng m-tp",
            "\u{7}",
            "Đ\u{7}en",
            "A very long name indeed",
        ];
        // Cut to ten characters, the first two are the same name.
        assert_eq!(
            clean_labels(raw, 5, 10),
            ["Sơn Tùng M", "Đen", "A very lon"]
        );
        assert_eq!(
            clean_labels(["Sơn Tùng M-TP", "SƠN TÙNG M-TP", "Đen"], 5, 60),
            ["Sơn Tùng M-TP", "Đen"]
        );
        assert_eq!(clean_labels(["a", "b", "c"], 2, 60), ["a", "b"]);
    }

    #[test]
    fn the_plan_takes_three_seeds_one_artist_and_one_genre() {
        let taste = Taste {
            seeds: vec!["a".into(), "b".into(), "c".into(), "d".into()],
            artists: vec!["Đen".into(), "MIN".into()],
            genres: vec!["K-Pop".into(), "Nhạc Trịnh".into()],
            ..taste(14)
        };
        assert_eq!(
            plan(&taste),
            Plan {
                seeds: vec!["a".into(), "b".into(), "c".into()],
                artist: Some("Đen".into()),
                genre_query: Some("K-Pop Top Hits".into()),
            }
        );
        // A refresh turns to the next of each; an unlisted genre still gets a search.
        let again = plan(&Taste {
            shuffle_seed: 1,
            ..taste
        });
        assert_eq!(again.seeds, ["b", "c", "d"]);
        assert_eq!(again.artist.as_deref(), Some("MIN"));
        assert_eq!(again.genre_query.as_deref(), Some("Nhạc Trịnh Top Hits"));
    }

    #[test]
    fn with_nothing_to_go_on_the_plan_is_popular_local_music() {
        assert_eq!(
            plan(&taste(14)).genre_query.as_deref(),
            Some("V-Pop Top Hits")
        );
        // One seed is something to go on: no genre is guessed.
        let seeded = Taste {
            seeds: vec!["a".into()],
            ..taste(14)
        };
        assert_eq!(plan(&seeded).genre_query, None);
    }

    #[test]
    fn clips_mixes_and_anonymous_tracks_are_not_songs() {
        let good = track("a", "Lạc Trôi", "Sơn Tùng M-TP");
        assert!(is_reasonable(&good));
        assert!(is_reasonable(&SearchTrack {
            duration: 0,
            ..good.clone()
        }));
        for bad in [
            SearchTrack {
                duration: 15,
                ..good.clone()
            },
            SearchTrack {
                duration: 3600,
                ..good.clone()
            },
            SearchTrack {
                artist: UNKNOWN_ARTIST.into(),
                ..good.clone()
            },
            SearchTrack {
                title: " ".into(),
                ..good.clone()
            },
            SearchTrack {
                id: "not-an-id".into(),
                ..good.clone()
            },
        ] {
            assert!(!is_reasonable(&bad), "{bad:?}");
        }
    }

    #[test]
    fn two_uploads_of_one_recording_share_a_key() {
        assert_eq!(
            recording_key("Lạc Trôi (Official Music Video)", "Sơn Tùng M-TP"),
            recording_key("LẠC TRÔI [4K]", "Sơn Tùng M-TP, ILLSLICK")
        );
        assert_ne!(
            recording_key("Lạc Trôi", "Sơn Tùng M-TP"),
            recording_key("Lạc Trôi", "Hoàng Dũng")
        );
        assert_eq!(primary_artist("Đen ft. MIN"), "đen");
        assert_eq!(primary_artist("B Ray x Masew"), "b ray");
        // An "x" inside a name is not a separator.
        assert_eq!(primary_artist("Alex & Sierra"), "alex");
        assert_eq!(primary_artist(""), "unknown");
    }

    #[test]
    fn the_tie_breaker_is_stable_and_changes_with_the_seed() {
        let first = tie_breaker("XqLsUne19Gs", 0);
        assert!((0.0..1.0).contains(&first));
        assert_eq!(first, tie_breaker("XqLsUne19Gs", 0));
        assert_ne!(first, tie_breaker("XqLsUne19Gs", 7));
        // The values the JavaScript version gives for the same input.
        assert_eq!(tie_breaker("abc", 0), 0.331);
        assert_eq!(first, 0.535);
        assert_eq!(tie_breaker("XqLsUne19Gs", 7), 0.226);
    }

    #[test]
    fn radio_finds_outrank_genre_finds() {
        let pools = vec![
            (Origin::Genre, vec![track("g1", "Genre one", "G1")]),
            (Origin::Radio, vec![track("r1", "Radio one", "R1")]),
        ];
        assert_eq!(ids(&blend(pools, &taste(4))), ["r1", "g1"]);
    }

    #[test]
    fn a_track_found_by_two_leads_comes_first() {
        let pools = vec![
            (
                Origin::Radio,
                vec![track("r1", "One", "A"), track("both", "Shared", "B")],
            ),
            (
                Origin::Genre,
                vec![track("g1", "Two", "C"), track("both", "Shared", "B")],
            ),
        ];
        assert_eq!(ids(&blend(pools, &taste(4)))[0], "both");
    }

    #[test]
    fn the_same_recording_is_offered_once() {
        let pools = vec![(
            Origin::Radio,
            vec![
                track("a", "Lạc Trôi", "Sơn Tùng M-TP"),
                track("b", "Lạc Trôi (Official Video)", "Sơn Tùng M-TP"),
                track("c", "Nơi Này Có Anh", "Sơn Tùng M-TP"),
            ],
        )];
        let blended = blend(pools, &taste(4));
        let mut kept = ids(&blended);
        kept.sort_unstable();
        assert_eq!(kept, ["a", "c"]);
    }

    #[test]
    fn what_the_listener_knows_comes_only_after_everything_new() {
        let pools = vec![(
            Origin::Radio,
            vec![
                track("heard", "Known", "A"),
                track("seed", "Seed", "B"),
                track("new1", "New one", "C"),
                track("new2", "New two", "D"),
            ],
        )];
        let taste = Taste {
            seeds: vec![format!("{:_<11}", "seed")],
            exclude: vec![format!("{:_<11}", "heard")],
            ..taste(4)
        };
        let blended = blend(pools, &taste);
        let mut first_two = ids(&blended)[..2].to_vec();
        first_two.sort_unstable();
        assert_eq!(first_two, ["new1", "new2"]);
        assert_eq!(blended.len(), 4);
    }

    #[test]
    fn no_artist_crowds_the_list_or_plays_twice_in_a_row() {
        let mut by_one: Vec<SearchTrack> = (0..6)
            .map(|n| track(&format!("a{n}"), &format!("Song {n}"), "Same Artist"))
            .collect();
        by_one.extend([
            track("b0", "Other", "B"),
            track("c0", "Another", "C"),
            track("d0", "Third", "D"),
        ]);
        let blended = blend(vec![(Origin::Radio, by_one)], &taste(5));
        let same = blended.iter().filter(|t| t.artist == "Same Artist").count();
        assert_eq!(same, 2);
        assert!(
            blended
                .windows(2)
                .all(|pair| pair[0].artist != pair[1].artist)
        );
    }

    #[test]
    fn a_short_list_is_filled_from_one_artist_rather_than_left_short() {
        let by_one: Vec<SearchTrack> = (0..6)
            .map(|n| track(&format!("a{n}"), &format!("Song {n}"), "Same Artist"))
            .collect();
        let blended = blend(vec![(Origin::Radio, by_one)], &taste(4));
        // Four by one artist, each once.
        assert_eq!(blended.len(), 4);
        let unique: HashSet<&str> = blended.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(unique.len(), 4);
    }

    #[test]
    fn a_favourite_artist_counts_for_less_than_a_discovery() {
        let pools = vec![(
            Origin::Radio,
            vec![
                track("fav", "By favourite", "Đen"),
                track("new", "By someone new", "MIN"),
            ],
        )];
        let taste = Taste {
            artists: vec!["Đen".into()],
            ..taste(4)
        };
        // Ranked second by the source, first once novelty is counted.
        assert_eq!(ids(&blend(pools, &taste)), ["new", "fav"]);
    }

    #[test]
    fn the_list_is_never_longer_than_asked_or_allowed() {
        let many: Vec<SearchTrack> = (0..60)
            .map(|n| {
                track(
                    &format!("t{n}"),
                    &format!("Song {n}"),
                    &format!("Artist {n}"),
                )
            })
            .collect();
        assert_eq!(
            blend(vec![(Origin::Radio, many.clone())], &taste(6)).len(),
            6
        );
        assert_eq!(
            blend(vec![(Origin::Radio, many.clone())], &taste(500)).len(),
            MAX_LIMIT
        );
        assert_eq!(
            blend(vec![(Origin::Radio, many)], &taste(0)).len(),
            MIN_LIMIT
        );
    }
}
