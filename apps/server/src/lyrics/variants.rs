//! Turns messy YouTube titles and channel names into search terms a lyrics
//! database will recognise.
//!
//! Uploads are titled things like `Artist - Song (Official MV) | Label` or
//! `Opening FULL "Ao No Sumika" by Tatsuya Kitani`. The real song title is in
//! there somewhere; these functions produce the plausible candidates, best first.

use std::sync::LazyLock;

use regex::Regex;

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("static pattern is valid")
}

/// `[…]` blocks that only describe the upload (subtitles, quality, version).
static NOISE_BRACKETS: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)\[[^\]]*(?:vietsub|engsub|pinyin|romaji|lyrics?|official|mv|m/v|video|audio|hd|4k|karaoke|ver\.?|version|full|cover|live|remaster(?:ed)?|sped\s*up|slowed|reverb|nightcore|remix)[^\]]*\]",
    )
});
/// `(…)` blocks of the same kind, plus featuring and producer credits.
static NOISE_PARENS: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)\([^)]*(?:official|mv|m/v|music video|lyric video|lyrics?|audio|visualizer|live|remaster(?:ed)?|hd|4k|cover|acoustic|piano|instrumental|sped\s*up|slowed|reverb|nightcore|remix|tv\s*size|full|ver\.?|version|feat\.?|ft\.?|prod\.?)[^)]*\)",
    )
});
static AFTER_PIPE: LazyLock<Regex> = LazyLock::new(|| re(r"\s*\|\s*.*$"));
static SPACES: LazyLock<Regex> = LazyLock::new(|| re(r"\s+"));
static ANY_SQUARE: LazyLock<Regex> = LazyLock::new(|| re(r"\[[^\]]*\]"));
static ANY_ROUND: LazyLock<Regex> = LazyLock::new(|| re(r"\([^)]*\)"));
static ANY_LENTICULAR: LazyLock<Regex> = LazyLock::new(|| re(r"【[^】]*】"));

static TOPIC_SUFFIX: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\s*-\s*topic(?-u:\b)"));
static CHANNEL_WORDS: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)(?-u:\b)(?:official\s+youtube\s+channel|official\s+channel|official\s+music|official\s+artist|official|vevo|records?)(?-u:\b)",
    )
});
/// Separators between credited artists; only the first artist is kept.
static ARTIST_SPLIT: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i),|&|(?-u:\b)feat\.?(?-u:\b)|(?-u:\b)ft\.?(?-u:\b)|(?-u:\b)x(?-u:\b)")
});

static EMBEDDED_BY: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?i)(?-u:\b)by\s+([^(\[\]|–—\-]+?)(?:\s*[(\[\]|]|$)"));
static QUOTED: LazyLock<[Regex; 3]> = LazyLock::new(|| {
    [
        re(r#""([^"]{2,100})""#),
        re(r"「([^」]{2,100})」"),
        re(r"『([^』]{2,100})』"),
    ]
});
static PART_SPLIT: LazyLock<Regex> = LazyLock::new(|| re(r"\s+[-–—/]\s+"));
static TRAILING_BY: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)(?-u:\b)by\s+.+$"));

const OPENING_QUOTES: [char; 4] = ['"', '\'', '「', '『'];
const CLOSING_QUOTES: [char; 4] = ['"', '\'', '」', '』'];

fn collapse(text: &str) -> String {
    SPACES.replace_all(text, " ").trim().to_owned()
}

/// Removes upload noise but keeps brackets that may be part of the title.
pub fn clean_track_title(raw: &str) -> String {
    let text = NOISE_BRACKETS.replace_all(raw, " ");
    let text = NOISE_PARENS.replace_all(&text, " ");
    let text = AFTER_PIPE.replace(&text, "");
    collapse(&text)
}

/// Removes every bracketed block.
pub fn strip_all_brackets(raw: &str) -> String {
    let text = ANY_SQUARE.replace_all(raw, " ");
    let text = ANY_ROUND.replace_all(&text, " ");
    let text = ANY_LENTICULAR.replace_all(&text, " ");
    let text = AFTER_PIPE.replace(&text, "");
    collapse(&text)
}

/// The lead artist of a channel name or credit line.
pub fn clean_artist_name(raw: &str) -> String {
    let text = TOPIC_SUFFIX.replace_all(raw, "");
    let text = CHANNEL_WORDS.replace_all(&text, "");
    let lead = ARTIST_SPLIT.split(&text).next().unwrap_or_default();
    collapse(lead)
}

#[derive(Debug, PartialEq, Eq)]
pub struct SearchVariants {
    /// Candidate song titles, most likely first.
    pub titles: Vec<String>,
    /// Candidate artist names, most likely first.
    pub artists: Vec<String>,
    pub clean_title: String,
    pub clean_artist: String,
}

/// Appends `value` unless an equal entry (ignoring case) is already present.
fn push_unique(list: &mut Vec<String>, value: &str) {
    let key = value.to_lowercase();
    if !list.iter().any(|existing| existing.to_lowercase() == key) {
        list.push(value.to_owned());
    }
}

fn push_title(titles: &mut Vec<String>, value: &str) {
    let value = value
        .trim_start_matches(OPENING_QUOTES)
        .trim_end_matches(CLOSING_QUOTES)
        .trim();
    if value.chars().count() >= 2 {
        push_unique(titles, value);
    }
}

pub fn extract_search_variants(raw_title: &str, raw_artist: &str) -> SearchVariants {
    let title = raw_title.trim();
    let cleaned = clean_track_title(title);
    let clean_title = if cleaned.is_empty() {
        title.to_owned()
    } else {
        cleaned
    };
    let bare_title = strip_all_brackets(&clean_title);
    let clean_artist = clean_artist_name(raw_artist);

    let mut titles = Vec::new();

    // 1. Quoted text is a very strong signal on anime and cover uploads.
    for pattern in QUOTED.iter() {
        for found in pattern.captures_iter(title) {
            push_title(&mut titles, &found[1]);
        }
    }

    // 2. The cleaned title, then with every bracket removed.
    push_title(&mut titles, &clean_title);
    push_title(&mut titles, &bare_title);

    // 3. "Artist - Song" and "原題 - Translation": try each side, right-hand first,
    //    since that is usually the song in "Artist - Title".
    let parts: Vec<String> = PART_SPLIT
        .split(&bare_title)
        .map(|part| TRAILING_BY.replace(part, "").trim().to_owned())
        .filter(|part| part.chars().count() >= 2)
        .collect();
    if parts.len() >= 2 {
        for part in parts.iter().rev() {
            if !clean_artist.is_empty() && part.to_lowercase() == clean_artist.to_lowercase() {
                continue; // that side is just the artist's name
            }
            push_title(&mut titles, part);
        }
    }

    let embedded_artist = EMBEDDED_BY
        .captures(title)
        .map(|found| clean_artist_name(&found[1]))
        .unwrap_or_default();

    let mut artists = Vec::new();
    for artist in [&clean_artist, &embedded_artist] {
        if !artist.is_empty() {
            push_unique(&mut artists, artist);
        }
    }

    SearchVariants {
        titles,
        artists,
        clean_title,
        clean_artist,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upload_noise_is_removed_from_titles() {
        assert_eq!(
            clean_track_title("Nơi Này Có Anh (Official Music Video) [4K] | M-TP Entertainment"),
            "Nơi Này Có Anh"
        );
        assert_eq!(clean_track_title("Song (feat. Someone) [Lyrics]"), "Song");
        // Brackets that are not noise stay.
        assert_eq!(clean_track_title("Song (Part 2)"), "Song (Part 2)");
    }

    #[test]
    fn stripping_all_brackets_handles_every_bracket_style() {
        assert_eq!(strip_all_brackets("【MV】Song (Part 2) [x]"), "Song");
    }

    #[test]
    fn channel_names_reduce_to_the_lead_artist() {
        assert_eq!(clean_artist_name("Sơn Tùng M-TP Official"), "Sơn Tùng M-TP");
        assert_eq!(clean_artist_name("Đen - Topic"), "Đen");
        assert_eq!(clean_artist_name("MIN, Trúc Nhân"), "MIN");
        assert_eq!(clean_artist_name("A ft. B"), "A");
        assert_eq!(clean_artist_name("TaylorSwiftVEVO"), "TaylorSwiftVEVO"); // no word boundary
        assert_eq!(clean_artist_name("Alex x Sam"), "Alex");
        assert_eq!(clean_artist_name("Alexx"), "Alexx");
    }

    #[test]
    fn quoted_titles_and_embedded_artists_are_found() {
        let found = extract_search_variants(
            r#"Jujutsu Kaisen Opening FULL "Ao No Sumika" by Tatsuya Kitani"#,
            "AnimeSongs Channel",
        );
        assert_eq!(found.titles[0], "Ao No Sumika");
        assert_eq!(found.artists, vec!["AnimeSongs Channel", "Tatsuya Kitani"]);
    }

    #[test]
    fn dash_separated_titles_yield_both_sides_song_first() {
        let found = extract_search_variants("Đen - Đi Về Nhà (Official MV)", "Đen");
        assert_eq!(found.clean_title, "Đen - Đi Về Nhà");
        // The side equal to the artist is skipped.
        assert_eq!(found.titles, vec!["Đen - Đi Về Nhà", "Đi Về Nhà"]);

        let bilingual = extract_search_variants("インフェルノ - Inferno", "Mrs. GREEN APPLE");
        assert_eq!(
            bilingual.titles,
            vec!["インフェルノ - Inferno", "Inferno", "インフェルノ"]
        );
    }

    #[test]
    fn variants_are_unique_ignoring_case_and_never_single_characters() {
        let found = extract_search_variants(r#""Hello" hello - X"#, "");
        // The opening quote of the whole title is trimmed, as the Express version did.
        assert_eq!(found.titles, vec!["Hello", r#"Hello" hello - X"#]);
        assert!(found.artists.is_empty());
    }

    #[test]
    fn a_title_that_is_all_noise_falls_back_to_the_raw_text() {
        let found = extract_search_variants("[Official MV]", "Someone");
        assert_eq!(found.clean_title, "[Official MV]");
    }
}
