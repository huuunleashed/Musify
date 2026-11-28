//! Search relevance: text folding, artist matching, and track scoring.
//!
//! YouTube Music's own order is popularity-biased: search a song title and a
//! karaoke or sped-up upload can outrank the original. These rules put the
//! exact title and the real artist first, push unrequested variants down, and
//! collapse duplicate uploads of the same recording.

use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

use regex::Regex;
use unicode_normalization::UnicodeNormalization;

use super::{ArtistCard, SearchTrack};

/// Title words that mark a version other than the studio recording.
const VARIANT_KEYWORDS: [&str; 34] = [
    "remix",
    "karaoke",
    "cover",
    "slowed",
    "sped up",
    "speed up",
    "nightcore",
    "lofi",
    "lo-fi",
    "instrumental",
    "beat",
    "1 hour",
    "10 hours",
    "reaction",
    "mashup",
    "tiktok",
    "tik tok",
    "piano",
    "guitar",
    "acoustic",
    "live",
    "concert",
    "fancam",
    "ringtone",
    "nhac chuong",
    "lyrics video",
    "lyric video",
    "vietsub",
    "parody",
    "che",
    "8-bit",
    "8 bit",
    "emulation",
    "tribute",
];
/// Variants that are almost never what someone searching a song wants.
const STRONG_NOISE_KEYWORDS: [&str; 14] = [
    "karaoke",
    "instrumental",
    "beat",
    "reaction",
    "1 hour",
    "10 hours",
    "ringtone",
    "nhac chuong",
    "parody",
    "fancam",
    "8-bit",
    "8 bit",
    "emulation",
    "tribute",
];
/// Variants that count as a different track when removing duplicates.
const PRESERVED_VARIANTS: [&str; 13] = [
    "remix",
    "karaoke",
    "cover",
    "slowed",
    "sped up",
    "speed up",
    "nightcore",
    "lofi",
    "lo-fi",
    "instrumental",
    "acoustic",
    "live",
    "mashup",
];

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("static pattern is valid")
}

static UPLOAD_TAGS: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"\(official[^)]*\)|\[official[^\]]*\]|\(m/v\)|\(mv\)|\[mv\]|\(audio\)|\[audio\]|\(lyric[^)]*\)|\[lyric[^\]]*\]",
    )
});
static NOT_WORD: LazyLock<Regex> = LazyLock::new(|| re(r"[^a-z0-9\s]"));
static NOT_WORD_OR_DASH: LazyLock<Regex> = LazyLock::new(|| re(r"[^a-z0-9\s-]"));
static TOPIC_SUFFIX: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\s*-\s*Topic$"));
static ARTIST_SEPARATOR: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)\s*(?:,|&|(?-u:\b)feat\.?(?-u:\b)|(?-u:\b)ft\.?(?-u:\b)|(?-u:\b)x(?-u:\b))\s*")
});

/// Lower-case ASCII with Vietnamese marks removed (đ → d).
fn fold(text: &str) -> String {
    text.nfd()
        .filter(|c| !('\u{0300}'..='\u{036f}').contains(c))
        .map(|c| if c == 'đ' || c == 'Đ' { 'd' } else { c })
        .collect::<String>()
        .to_lowercase()
}

fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// For comparing titles and names: folded, upload tags and punctuation removed.
pub fn normalize_search_text(text: &str) -> String {
    let folded = fold(text);
    let without_tags = UPLOAD_TAGS.replace_all(&folded, " ");
    collapse(&NOT_WORD.replace_all(&without_tags, " "))
}

/// For spotting variant keywords: folded, hyphens kept ("lo-fi", "8-bit").
pub fn normalize_raw_lower(text: &str) -> String {
    collapse(&NOT_WORD_OR_DASH.replace_all(&fold(text), " "))
}

fn compact(text: &str) -> String {
    text.replace(' ', "")
}

pub fn canonical_artist_key(name: &str) -> String {
    compact(&normalize_search_text(&TOPIC_SUFFIX.replace(name, "")))
}

/// Same recording ⇒ same key, whatever the upload calls itself.
pub fn canonical_track_key(track: &SearchTrack) -> String {
    let title = normalize_search_text(&track.title);
    if title.is_empty() {
        return String::new();
    }
    let raw_title = normalize_raw_lower(&track.title);
    let lead_artist = ARTIST_SEPARATOR
        .split(&track.artist)
        .next()
        .unwrap_or_default();
    let artist = normalize_search_text(&TOPIC_SUFFIX.replace(lead_artist, ""));
    let variant = PRESERVED_VARIANTS
        .iter()
        .find(|keyword| raw_title.contains(**keyword))
        .copied()
        .unwrap_or_default();
    format!("{}|{}|{}", compact(&title), compact(&artist), variant)
}

/// Whether the query is plausibly this artist's name, not just a mention of it.
pub fn is_strong_artist_match(artist_name: &str, query: &str) -> bool {
    let q = normalize_search_text(query);
    let a = normalize_search_text(artist_name);
    if q.is_empty() || a.is_empty() {
        return false;
    }
    if a == q || compact(&a) == compact(&q) {
        return true;
    }
    let ratio = |part: &str, whole: &str| part.len() as f64 / whole.len() as f64;
    if a.starts_with(&q) && q.len() >= 2 && ratio(&q, &a) >= 0.45 {
        return true;
    }
    if a.contains(&q) && q.len() >= 3 && ratio(&q, &a) >= 0.6 {
        return true;
    }
    if q.contains(&a) && a.len() >= 3 && ratio(&a, &q) >= 0.7 {
        return true;
    }
    let artist_tokens: HashSet<&str> = a.split(' ').collect();
    q.split(' ').all(|token| artist_tokens.contains(token))
}

/// One entry per artist (the richer profile wins), best match for the query first.
pub fn rank_and_dedupe_artists(artists: Vec<ArtistCard>, query: &str) -> Vec<ArtistCard> {
    let richness = |artist: &ArtistCard| {
        2 * usize::from(artist.thumbnail.is_some())
            + 2 * usize::from(!artist.subscribers.is_empty())
    };

    let mut order: Vec<String> = Vec::new();
    let mut by_key: HashMap<String, ArtistCard> = HashMap::new();
    for artist in artists {
        if artist.id.is_empty() || artist.name.is_empty() {
            continue;
        }
        let mut key = canonical_artist_key(&artist.name);
        if key.is_empty() {
            key = artist.id.clone();
        }
        match by_key.get_mut(&key) {
            None => {
                order.push(key.clone());
                by_key.insert(key, artist);
            }
            Some(existing) if richness(&artist) > richness(existing) => {
                let thumbnail = artist.thumbnail.clone().or(existing.thumbnail.take());
                let subscribers = if artist.subscribers.is_empty() {
                    std::mem::take(&mut existing.subscribers)
                } else {
                    artist.subscribers.clone()
                };
                *existing = ArtistCard {
                    thumbnail,
                    subscribers,
                    ..artist
                };
            }
            Some(_) => {}
        }
    }
    let deduped: Vec<ArtistCard> = order.iter().filter_map(|key| by_key.remove(key)).collect();

    let q = normalize_search_text(query);
    if q.is_empty() {
        return deduped;
    }
    let compact_q = compact(&q);
    let mut scored: Vec<(f64, ArtistCard)> = deduped
        .into_iter()
        .enumerate()
        .map(|(index, artist)| {
            let a = normalize_search_text(&artist.name);
            let compact_a = compact(&a);
            let mut score = 0.0;
            if a == q || compact_a == compact_q {
                score += 220.0;
            } else if a.starts_with(&q) || compact_a.starts_with(&compact_q) {
                score += 140.0;
            } else if a.contains(&q) {
                score += 75.0;
            }
            if artist.thumbnail.is_some() {
                score += 10.0;
            }
            if !artist.subscribers.is_empty() {
                score += 10.0;
            }
            (score - index as f64 * 1.5, artist)
        })
        .collect();
    // Stable, so equal scores keep the source's order.
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    scored.into_iter().map(|(_, artist)| artist).collect()
}

#[derive(Debug, Default, Clone, Copy)]
pub struct ScoreContext<'a> {
    /// Position in the source's own order.
    pub index: usize,
    /// The track the source itself put in its top-result card, if any.
    pub top_track_id: Option<&'a str>,
    /// The artist in the top-result slot, if any.
    pub top_artist_name: Option<&'a str>,
    /// Whether this track came from that artist's own profile.
    pub from_artist_profile: bool,
}

pub fn score_track_for_query(track: &SearchTrack, query: &str, context: ScoreContext) -> f64 {
    let q = normalize_search_text(query);
    let raw_q = normalize_raw_lower(query);
    let title = normalize_search_text(&track.title);
    let raw_title = normalize_raw_lower(&track.title);
    let artist = normalize_search_text(&track.artist);

    let tokens = |text: &str| -> Vec<String> {
        text.split(' ')
            .filter(|t| !t.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let q_tokens = tokens(&q);
    let title_tokens = tokens(&title);
    let artist_tokens = tokens(&artist);
    let combined: HashSet<&str> = title_tokens
        .iter()
        .chain(artist_tokens.iter())
        .map(String::as_str)
        .collect();
    let mut score = 0.0;

    // 1. Title against the whole query.
    if !q.is_empty() {
        if title == q {
            score += 180.0;
        } else if title.starts_with(&q) {
            score += 120.0;
        } else if title.contains(&q) {
            score += 90.0;
        } else if !title.is_empty() && q.contains(&title) && title.len() >= 4 {
            // "Nơi Này Có Anh Sơn Tùng" → title "Nơi Này Có Anh"
            score += 80.0;
        }
    }

    // 2. How many query words the title, and title plus artist, account for.
    if !q_tokens.is_empty() {
        let count = q_tokens.len() as f64;
        let in_title = q_tokens.iter().filter(|t| title_tokens.contains(t)).count() as f64;
        let in_either = q_tokens
            .iter()
            .filter(|t| combined.contains(t.as_str()))
            .count() as f64;
        score += if in_title == count {
            65.0
        } else {
            in_title / count * 40.0
        };
        score += if in_either == count {
            50.0
        } else {
            in_either / count * 25.0
        };
    }

    // 3. The artist.
    let direct_artist_search = context
        .top_artist_name
        .is_some_and(|name| is_strong_artist_match(name, query));
    if let Some(top_artist) = context.top_artist_name {
        let top = normalize_search_text(top_artist);
        let by_top_artist = !top.is_empty() && (artist == top || artist.contains(&top));
        if by_top_artist {
            score += if direct_artist_search { 150.0 } else { 75.0 };
        } else if direct_artist_search && !context.from_artist_profile {
            // Someone else's upload that only mentions the searched artist.
            score -= 85.0;
        }
    } else if !q.is_empty() && !artist.is_empty() {
        if artist == q {
            score += 85.0;
        } else if artist.starts_with(&q) && q.len() >= 2 {
            score += 65.0;
        } else if artist.contains(&q) && q.len() >= 3 {
            score += 45.0;
        }
    }
    if context.from_artist_profile {
        score += if direct_artist_search { 70.0 } else { 40.0 };
    }

    // 4. The source's own top pick.
    if context.top_track_id == Some(track.id.as_str()) {
        score += 55.0;
    }

    // 5. Variants: boosted when asked for, penalised when not. Once the query has
    //    asked for one variant, other variants are penalised less.
    let mut asked_for_a_variant = false;
    for keyword in VARIANT_KEYWORDS {
        let asked = raw_q.contains(keyword);
        let in_title = raw_title.contains(keyword);
        if asked {
            asked_for_a_variant = true;
            if in_title {
                score += 95.0;
            }
        } else if in_title {
            let penalty: f64 = if STRONG_NOISE_KEYWORDS.contains(&keyword) {
                95.0
            } else {
                55.0
            };
            score -= if asked_for_a_variant {
                (penalty * 0.35).round()
            } else {
                penalty
            };
        }
    }

    // 6. Lengths outside a normal song.
    if track.duration > 0 {
        if track.duration < 45 {
            score -= 35.0;
        } else if track.duration > 720 {
            score -= 45.0;
        }
    }

    // 7. Tie-breaker that keeps the source's order.
    score - context.index as f64 * 0.6
}

#[derive(Debug, Default)]
pub struct RankContext<'a> {
    pub top_track_id: Option<&'a str>,
    pub top_artist_name: Option<&'a str>,
    pub artist_track_ids: Option<&'a HashSet<String>>,
}

/// Best match first, with repeat uploads of the same recording removed.
pub fn rank_search_tracks(
    tracks: Vec<SearchTrack>,
    query: &str,
    context: &RankContext,
) -> Vec<SearchTrack> {
    if tracks.len() <= 1 || query.is_empty() {
        return tracks;
    }
    let mut scored: Vec<(f64, SearchTrack)> = tracks
        .into_iter()
        .enumerate()
        .map(|(index, track)| {
            let score = score_track_for_query(
                &track,
                query,
                ScoreContext {
                    index,
                    top_track_id: context.top_track_id,
                    top_artist_name: context.top_artist_name,
                    from_artist_profile: context
                        .artist_track_ids
                        .is_some_and(|ids| ids.contains(&track.id)),
                },
            );
            (score, track)
        })
        .collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));

    let mut seen_ids = HashSet::new();
    let mut seen_keys = HashSet::new();
    let mut ranked = Vec::new();
    for (_, track) in scored {
        if track.id.is_empty() || seen_ids.contains(&track.id) {
            continue;
        }
        let key = canonical_track_key(&track);
        if !key.is_empty() && seen_keys.contains(&key) {
            continue;
        }
        seen_ids.insert(track.id.clone());
        if !key.is_empty() {
            seen_keys.insert(key);
        }
        ranked.push(track);
    }
    ranked
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: &str, title: &str, artist: &str, duration: u32) -> SearchTrack {
        SearchTrack {
            id: id.to_owned(),
            title: title.to_owned(),
            artist: artist.to_owned(),
            thumbnail: None,
            duration,
            duration_label: None,
        }
    }

    fn artist(id: &str, name: &str, rich: bool) -> ArtistCard {
        ArtistCard {
            id: id.to_owned(),
            name: name.to_owned(),
            subscribers: if rich {
                "1 Tr".to_owned()
            } else {
                String::new()
            },
            subtitle: "Nghệ sĩ".to_owned(),
            thumbnail: rich.then(|| "https://example.test/a.jpg".to_owned()),
            description: None,
            song_count: None,
        }
    }

    fn ids(tracks: &[SearchTrack]) -> Vec<&str> {
        tracks.iter().map(|t| t.id.as_str()).collect()
    }

    #[test]
    fn text_is_folded_and_stripped_of_upload_tags() {
        assert_eq!(
            normalize_search_text("Nơi Này Có Anh (Official Music Video)"),
            "noi nay co anh"
        );
        assert_eq!(
            normalize_search_text("Đừng Làm Trái Tim Anh Đau [MV]"),
            "dung lam trai tim anh dau"
        );
        assert_eq!(
            normalize_raw_lower("Lo-Fi Chill (8-bit)"),
            "lo-fi chill 8-bit"
        );
    }

    #[test]
    fn track_keys_collapse_uploads_but_keep_real_variants() {
        let official = track(
            "a",
            "Nơi Này Có Anh (Official MV)",
            "Sơn Tùng M-TP - Topic",
            260,
        );
        let audio = track("b", "noi nay co anh [Audio]", "Sơn Tùng M-TP, Someone", 260);
        let remix = track("c", "Nơi Này Có Anh (Remix)", "Sơn Tùng M-TP", 200);
        assert_eq!(canonical_track_key(&official), canonical_track_key(&audio));
        assert_ne!(canonical_track_key(&official), canonical_track_key(&remix));
        assert_eq!(canonical_track_key(&track("d", "!!!", "x", 1)), "");
    }

    #[test]
    fn strong_artist_matches_are_names_not_mentions() {
        assert!(is_strong_artist_match("Sơn Tùng M-TP", "son tung m-tp"));
        assert!(is_strong_artist_match("Sơn Tùng M-TP", "son tung"));
        assert!(is_strong_artist_match("Đen", "den"));
        assert!(is_strong_artist_match(
            "Taylor Swift Official",
            "taylor swift"
        )); // prefix, over 45%
        assert!(!is_strong_artist_match(
            "Taylor Swift",
            "taylor swift songs"
        )); // name is only 12 of 18
        assert!(!is_strong_artist_match("Đen", "den vau"));
        assert!(!is_strong_artist_match("Sơn Tùng M-TP", "noi nay co anh"));
        assert!(!is_strong_artist_match("", "x"));
    }

    #[test]
    fn artists_are_deduplicated_keeping_the_richer_profile_and_ranked_by_name_match() {
        let ranked = rank_and_dedupe_artists(
            vec![
                artist("1", "Sơn Tùng ATM", false),
                artist("2", "Sơn Tùng M-TP", false),
                artist("3", "Sơn Tùng M-TP - Topic", true),
            ],
            "son tung m-tp",
        );
        assert_eq!(ranked.len(), 2);
        assert_eq!(ranked[0].name, "Sơn Tùng M-TP - Topic"); // exact match, richer copy kept
        assert!(ranked[0].thumbnail.is_some());
        assert_eq!(ranked[1].id, "1");
    }

    #[test]
    fn the_original_outranks_unrequested_variants() {
        let ranked = rank_search_tracks(
            vec![
                track("karaoke", "Nơi Này Có Anh Karaoke", "Kênh Karaoke", 260),
                track("remix", "Nơi Này Có Anh (Remix)", "DJ Someone", 200),
                track("real", "Nơi Này Có Anh", "Sơn Tùng M-TP", 261),
            ],
            "nơi này có anh",
            &RankContext::default(),
        );
        assert_eq!(ids(&ranked), vec!["real", "remix", "karaoke"]);
    }

    #[test]
    fn a_requested_variant_is_boosted_instead() {
        let ranked = rank_search_tracks(
            vec![
                track("real", "Nơi Này Có Anh", "Sơn Tùng M-TP", 261),
                track("karaoke", "Nơi Này Có Anh Karaoke", "Kênh Karaoke", 260),
            ],
            "nơi này có anh karaoke",
            &RankContext::default(),
        );
        assert_eq!(ids(&ranked)[0], "karaoke");
    }

    #[test]
    fn searching_an_artist_prefers_their_own_tracks() {
        let own: HashSet<String> = ["own".to_owned()].into();
        let ranked = rank_search_tracks(
            vec![
                track("fan", "Sơn Tùng M-TP mashup tuyển tập", "Fan Channel", 300),
                track("own", "Chúng Ta Của Hiện Tại", "Sơn Tùng M-TP", 300),
            ],
            "sơn tùng m-tp",
            &RankContext {
                top_track_id: None,
                top_artist_name: Some("Sơn Tùng M-TP"),
                artist_track_ids: Some(&own),
            },
        );
        assert_eq!(ids(&ranked), vec!["own", "fan"]);
    }

    #[test]
    fn duplicate_uploads_and_repeated_ids_appear_once() {
        let ranked = rank_search_tracks(
            vec![
                track("a", "Song (Official MV)", "Artist", 200),
                track("b", "Song [Audio]", "Artist", 200),
                track("a", "Song (Official MV)", "Artist", 200),
                track("c", "Other", "Artist", 200),
            ],
            "song",
            &RankContext::default(),
        );
        assert_eq!(ids(&ranked), vec!["a", "c"]);
    }

    #[test]
    fn a_single_track_or_an_empty_query_is_returned_untouched() {
        let one = vec![track("a", "x", "y", 1)];
        assert_eq!(
            rank_search_tracks(one.clone(), "anything", &RankContext::default()),
            one
        );
        let two = vec![track("b", "x", "y", 1), track("a", "x", "y", 1)];
        assert_eq!(
            ids(&rank_search_tracks(two, "", &RankContext::default())),
            vec!["b", "a"]
        );
    }

    #[test]
    fn very_short_and_very_long_tracks_lose_points() {
        let context = ScoreContext::default();
        let normal = score_track_for_query(&track("a", "Song", "A", 200), "song", context);
        let short = score_track_for_query(&track("a", "Song", "A", 20), "song", context);
        let long = score_track_for_query(&track("a", "Song", "A", 3600), "song", context);
        assert_eq!(normal - short, 35.0);
        assert_eq!(normal - long, 45.0);
    }
}
