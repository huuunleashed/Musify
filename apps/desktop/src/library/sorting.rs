//! Sorting and filtering a list of tracks for the library's views (`apps/web/src/library/
//! sorting.ts`), with the web's `Intl.Collator('vi', { sensitivity: 'base', numeric: true })`
//! and `foldText` done by hand: Rust's standard library has neither, and Vietnamese needs only
//! a small table.

use std::cmp::Ordering;
use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::model::Saved;
use super::stats::PlayStat;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SortKey {
    Added,
    Title,
    Artist,
    Recent,
    Plays,
    Length,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    Asc,
    Desc,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ListView {
    Grid,
    List,
    Detail,
}

impl SortKey {
    pub const ALL: [SortKey; 6] = [
        SortKey::Added,
        SortKey::Title,
        SortKey::Artist,
        SortKey::Recent,
        SortKey::Plays,
        SortKey::Length,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SortKey::Added => "Ngày thêm",
            SortKey::Title => "Tên bài",
            SortKey::Artist => "Nghệ sĩ",
            SortKey::Recent => "Nghe gần nhất",
            SortKey::Plays => "Số lần nghe",
            SortKey::Length => "Thời lượng",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            SortKey::Added => "added",
            SortKey::Title => "title",
            SortKey::Artist => "artist",
            SortKey::Recent => "recent",
            SortKey::Plays => "plays",
            SortKey::Length => "length",
        }
    }

    pub fn from_id(id: &str) -> Option<SortKey> {
        SortKey::ALL.into_iter().find(|k| k.id() == id)
    }

    /// Which way each key reads naturally first: newest, A–Z, most.
    pub fn natural(self) -> Direction {
        match self {
            SortKey::Title | SortKey::Artist | SortKey::Length => Direction::Asc,
            SortKey::Added | SortKey::Recent | SortKey::Plays => Direction::Desc,
        }
    }
}

impl Direction {
    pub fn flipped(self) -> Direction {
        match self {
            Direction::Asc => Direction::Desc,
            Direction::Desc => Direction::Asc,
        }
    }
}

/// Sorted copy of the list. "Date added" is the stored order (favourites keep the newest first,
/// playlists the oldest first); ties in every other key fall back to it, so equal entries never
/// jump around.
pub fn sort_tracks(
    tracks: &[Saved],
    stats: &HashMap<String, PlayStat>,
    stored_newest_first: bool,
    key: SortKey,
    direction: Direction,
) -> Vec<Saved> {
    let len = tracks.len() as i64;
    let rank: HashMap<&str, i64> = tracks
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let i = i as i64;
            (t.id.as_str(), if stored_newest_first { len - i } else { i })
        })
        .collect();
    let added = |t: &Saved| rank.get(t.id.as_str()).copied().unwrap_or(0);
    let count = |t: &Saved| stats.get(&t.id).map_or(0, |s| s.count);
    let last = |t: &Saved| stats.get(&t.id).map_or(0.0, |s| s.last_played_at);
    let compare = |a: &Saved, b: &Saved| -> Ordering {
        match key {
            SortKey::Added => added(a).cmp(&added(b)),
            SortKey::Title => collate(&a.title, &b.title),
            SortKey::Artist => {
                collate(&a.artist, &b.artist).then_with(|| collate(&a.title, &b.title))
            }
            SortKey::Recent => last(a).total_cmp(&last(b)),
            SortKey::Plays => count(a).cmp(&count(b)),
            SortKey::Length => a
                .duration
                .unwrap_or(0.0)
                .total_cmp(&b.duration.unwrap_or(0.0)),
        }
    };
    let mut out = tracks.to_vec();
    out.sort_by(|a, b| {
        let primary = compare(a, b);
        let primary = if direction == Direction::Asc {
            primary
        } else {
            primary.reverse()
        };
        primary.then_with(|| {
            if key == SortKey::Added {
                Ordering::Equal
            } else {
                added(b).cmp(&added(a))
            }
        })
    });
    out
}

/// Tracks whose title or artist contain the text, accents and case aside.
pub fn filter_tracks(tracks: &[Saved], text: &str) -> Vec<Saved> {
    let query = fold_text(text.trim());
    if query.is_empty() {
        return tracks.to_vec();
    }
    tracks
        .iter()
        .filter(|t| fold_text(&format!("{} {}", t.title, t.artist)).contains(&query))
        .cloned()
        .collect()
}

/// Each Vietnamese vowel with its five tones, the plain letter it folds to, and its place in
/// the Vietnamese alphabet: a ă â b c d đ e ê f g h i j k l m n o ô ơ p q r s t u ư v w x y z.
const VOWELS: [(&str, char, u32); 12] = [
    ("aàáảãạ", 'a', 0),
    ("ăằắẳẵặ", 'a', 1),
    ("âầấẩẫậ", 'a', 2),
    ("eèéẻẽẹ", 'e', 7),
    ("êềếểễệ", 'e', 8),
    ("iìíỉĩị", 'i', 12),
    ("oòóỏõọ", 'o', 18),
    ("ôồốổỗộ", 'o', 19),
    ("ơờớởỡợ", 'o', 20),
    ("uùúủũụ", 'u', 26),
    ("ưừứửữự", 'u', 27),
    ("yỳýỷỹỵ", 'y', 31),
];

/// The places of the plain Latin letters a to z in that alphabet.
const LATIN_PLACES: [u32; 26] = [
    0, 3, 4, 5, 7, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 21, 22, 23, 24, 25, 26, 28, 29, 30, 31,
    32,
];

/// Other Latin letters with marks that turn up in titles: folded to their plain letter.
const OTHER_MARKED: [(&str, char); 8] = [
    ("äåāąǎ", 'a'),
    ("çćč", 'c'),
    ("ëēęě", 'e'),
    ("îïīǐ", 'i'),
    ("ñńň", 'n'),
    ("öøōǒ", 'o'),
    ("ûüūůǔ", 'u'),
    ("ÿ", 'y'),
];

/// The plain letter a lower-case letter folds to, and its alphabet place for sorting.
fn letter(c: char) -> Option<(char, u32)> {
    if c == 'đ' {
        return Some(('d', 6));
    }
    if let Some((_, plain, place)) = VOWELS.iter().find(|(set, _, _)| set.contains(c)) {
        return Some((*plain, *place));
    }
    let plain = OTHER_MARKED
        .iter()
        .find(|(set, _)| set.contains(c))
        .map_or(c, |(_, p)| *p);
    plain
        .is_ascii_lowercase()
        .then(|| (plain, LATIN_PLACES[(plain as u8 - b'a') as usize]))
}

/// Lower case, without tones or vowel marks, đ as d: "Sơn Tùng" → "son tung" (`foldText`).
pub fn fold_text(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| letter(c).map_or(c, |(plain, _)| plain))
        .collect()
}

/// One unit of a sort key, in the order the collator ranks them: spaces, punctuation and
/// symbols, numbers by value, letters by the Vietnamese alphabet, then other scripts.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Unit {
    Space,
    Mark(char),
    /// Digits without leading zeros, longest is largest.
    Number(usize, String),
    Letter(u32),
    Other(char),
}

fn units(text: &str) -> Vec<Unit> {
    let mut out = Vec::new();
    let mut chars = text.chars().flat_map(char::to_lowercase).peekable();
    while let Some(c) = chars.next() {
        if c.is_ascii_digit() {
            let mut digits = String::from(c);
            while let Some(d) = chars.next_if(char::is_ascii_digit) {
                digits.push(d);
            }
            let trimmed = digits.trim_start_matches('0').to_owned();
            out.push(Unit::Number(trimmed.len(), trimmed));
        } else if c.is_whitespace() {
            out.push(Unit::Space);
        } else if let Some((_, place)) = letter(c) {
            out.push(Unit::Letter(place));
        } else if c.is_alphanumeric() {
            out.push(Unit::Other(c));
        } else {
            out.push(Unit::Mark(c));
        }
    }
    out
}

/// Compares as the web's Vietnamese collator does at base strength: tones and case aside,
/// ă, â, đ, ê, ô, ơ and ư as letters of their own, numbers by value.
pub fn collate(a: &str, b: &str) -> Ordering {
    units(a).cmp(&units(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: &str, title: &str, artist: &str, duration: f64) -> Saved {
        Saved {
            id: id.into(),
            title: title.into(),
            artist: artist.into(),
            thumbnail: None,
            duration: Some(duration),
        }
    }

    /// The web's fixture: favourites, newest first.
    fn tracks() -> Vec<Saved> {
        vec![
            track("c", "Đi về nhà", "Đen", 205.0),
            track("b", "anh nhà ở đâu thế", "AMEE", 230.0),
            track("a", "Bánh mì không", "Đạt G", 180.0),
        ]
    }

    fn stats() -> HashMap<String, PlayStat> {
        let t = tracks();
        HashMap::from([
            (
                "a".to_owned(),
                PlayStat {
                    track: t[2].clone(),
                    count: 9,
                    first_played_at: 1.0,
                    last_played_at: 300.0,
                },
            ),
            (
                "b".to_owned(),
                PlayStat {
                    track: t[1].clone(),
                    count: 2,
                    first_played_at: 1.0,
                    last_played_at: 900.0,
                },
            ),
        ])
    }

    fn ids(sorted: &[Saved]) -> String {
        sorted.iter().map(|t| t.id.as_str()).collect()
    }

    #[test]
    fn date_added_keeps_the_stored_order_either_way_round() {
        let (t, st) = (tracks(), stats());
        assert_eq!(
            ids(&sort_tracks(&t, &st, true, SortKey::Added, Direction::Desc)),
            "cba"
        );
        assert_eq!(
            ids(&sort_tracks(&t, &st, true, SortKey::Added, Direction::Asc)),
            "abc"
        );
        let playlist: Vec<_> = t.iter().rev().cloned().collect();
        assert_eq!(
            ids(&sort_tracks(
                &playlist,
                &st,
                false,
                SortKey::Added,
                Direction::Desc
            )),
            "cba"
        );
    }

    #[test]
    fn titles_sort_the_vietnamese_way_case_and_accents_aside() {
        let (t, st) = (tracks(), stats());
        assert_eq!(
            ids(&sort_tracks(&t, &st, true, SortKey::Title, Direction::Asc)),
            "bac"
        );
    }

    #[test]
    fn plays_recency_and_length_sort() {
        let (t, st) = (tracks(), stats());
        assert_eq!(
            ids(&sort_tracks(&t, &st, true, SortKey::Plays, Direction::Desc)),
            "abc"
        );
        assert_eq!(
            ids(&sort_tracks(
                &t,
                &st,
                true,
                SortKey::Recent,
                Direction::Desc
            )),
            "bac"
        );
        assert_eq!(
            ids(&sort_tracks(&t, &st, true, SortKey::Length, Direction::Asc)),
            "acb"
        );
    }

    #[test]
    fn the_filter_ignores_accents_and_case() {
        let t = tracks();
        assert_eq!(ids(&filter_tracks(&t, "den")), "c");
        assert_eq!(ids(&filter_tracks(&t, "NHA")), "cb");
        assert_eq!(ids(&filter_tracks(&t, "  ")), "cba");
    }

    #[test]
    fn the_collator_knows_the_vietnamese_alphabet_and_numbers() {
        assert_eq!(collate("ăn", "az"), Ordering::Greater);
        assert_eq!(collate("đi", "dz"), Ordering::Greater);
        assert_eq!(collate("đi", "e"), Ordering::Less);
        assert_eq!(collate("Ơi", "ôi"), Ordering::Greater);
        assert_eq!(collate("Bài 2", "bài 10"), Ordering::Less);
        assert_eq!(collate("Mùa thu", "mua THU"), Ordering::Equal);
        assert_eq!(collate("a b", "ab"), Ordering::Less);
    }

    #[test]
    fn folding_drops_tones_and_marks() {
        assert_eq!(fold_text("Sơn Tùng M-TP"), "son tung m-tp");
        assert_eq!(fold_text("ĐẠT G"), "dat g");
        assert_eq!(fold_text("Beyoncé"), "beyonce");
    }

    #[test]
    fn sort_keys_read_as_the_web_names_them() {
        for key in SortKey::ALL {
            assert_eq!(SortKey::from_id(key.id()), Some(key));
        }
        assert_eq!(
            serde_json::to_string(&SortKey::Recent).unwrap(),
            "\"recent\""
        );
    }
}
