//! What a listener likes, from what they play and keep (`apps/web/src/library/taste.ts`): the
//! seed tracks, top artists and genres that `/recommendations/personalized` builds a shelf from.
//! Everything here is pure; the device's library is the only input.
//!
//! The web matches its word lists with Unicode regular expressions and a lookbehind; the
//! `regex` crate has no lookbehind (and is not a dependency), so the same rules are matched by
//! hand: a word counts when the character before it and the one after it are not letters or
//! digits, case ignored.

use std::collections::HashMap;
use std::sync::OnceLock;

use super::model::{HistoryEntry, Saved};

/// A genre the server knows a search for (`genre_query` in the Rust server).
pub type Genre = &'static str;

enum Pattern {
    /// Any character of a script, by its range.
    Range(char, char),
    /// Any of these letters, case ignored.
    Letters(&'static str),
    /// Any of these as a whole word, case ignored.
    Words(&'static [&'static str]),
}

struct Rule {
    genre: Genre,
    patterns: &'static [Pattern],
}

/// In rule order: the first that matches is a track's main genre.
const GENRE_RULES: &[Rule] = &[
    Rule {
        genre: "K-Pop",
        patterns: &[
            Pattern::Range('\u{ac00}', '\u{d7af}'),
            Pattern::Words(&["k-pop", "kpop", "korean pop"]),
            Pattern::Words(&[
                "bts",
                "blackpink",
                "newjeans",
                "aespa",
                "ive",
                "twice",
                "seventeen",
                "stray kids",
                "le sserafim",
                "iu",
                "bigbang",
                "g-dragon",
                "jungkook",
                "jennie",
                "rosé",
                "rose",
                "jisoo",
                "exo",
                "txt",
                "enhypen",
                "babymonster",
                "illit",
                "red velvet",
                "itzy",
                "nct",
                "ateez",
                "taeyeon",
                "psy",
                "zico",
                "jay park",
            ]),
        ],
    },
    Rule {
        genre: "J-Pop / Anime",
        patterns: &[
            Pattern::Range('\u{3040}', '\u{30ff}'),
            Pattern::Words(&["j-pop", "jpop", "anime", "opening", "ending", "vocaloid"]),
            Pattern::Words(&[
                "yoasobi",
                "kenshi yonezu",
                "fujii kaze",
                "ado",
                "radwimps",
                "aimyon",
                "king gnu",
                "eve",
                "official hige dandism",
                "vaundy",
                "yorushika",
                "zutomayo",
                "milet",
                "aimer",
                "imase",
                "creepy nuts",
            ]),
        ],
    },
    Rule {
        genre: "C-Pop / Hoa ngữ",
        patterns: &[
            Pattern::Range('\u{4e00}', '\u{9fff}'),
            Pattern::Words(&[
                "c-pop",
                "cpop",
                "douyin",
                "nhạc hoa",
                "nhac hoa",
                "cổ trang",
                "co trang",
                "hoa ngữ",
                "hoa ngu",
            ]),
            Pattern::Words(&[
                "jay chou",
                "châu kiệt luân",
                "jj lin",
                "g.e.m.",
                "tiết chi khiêm",
                "mao bất dịch",
                "eric chou",
                "zhou shen",
            ]),
        ],
    },
    Rule {
        genre: "Rap / Hip-Hop",
        patterns: &[
            Pattern::Words(&[
                "rap",
                "hip hop",
                "hip-hop",
                "hiphop",
                "cypher",
                "freestyle",
                "drill",
                "trap",
                "diss",
                "rapper",
                "rap việt",
                "rap viet",
            ]),
            Pattern::Words(&[
                "đen vâu",
                "den vau",
                "đen",
                "binz",
                "karik",
                "suboi",
                "wowy",
                "justatee",
                "rhymastic",
                "andree",
                "b ray",
                "obito",
                "low g",
                "mck",
                "rpt mck",
                "tlinh",
                "hieuthuhai",
                "double2t",
                "24k.right",
                "hurrykng",
                "negav",
                "wxrdie",
                "gill",
                "tey",
                "young milo",
                "eminem",
                "kendrick lamar",
                "drake",
                "travis scott",
                "snoop dogg",
                "tyga",
                "kanye west",
                "playboi carti",
                "central cee",
                "21 savage",
                "metro boomin",
                "j. cole",
                "j cole",
                "nicki minaj",
                "cardi b",
                "lil baby",
                "lil uzi vert",
            ]),
        ],
    },
    Rule {
        genre: "Lo-Fi / Chill",
        patterns: &[Pattern::Words(&[
            "lofi",
            "lo-fi",
            "chill",
            "study",
            "relax",
            "ambient",
            "instrumental",
            "piano",
            "rain",
            "sleep",
            "coffee",
            "cafe",
            "slowed",
            "reverb",
            "beats to",
            "nhạc ngủ",
            "nhac ngu",
            "nhạc nhẹ",
            "nhac nhe",
            "thư giãn",
            "thu gian",
        ])],
    },
    Rule {
        genre: "EDM / Remix",
        patterns: &[
            Pattern::Words(&[
                "remix",
                "vinahouse",
                "edm",
                "nonstop",
                "mashup",
                "house",
                "techno",
                "dubstep",
                "trance",
                "club mix",
                "sped up",
                "nightcore",
                "dj",
                "electronic",
            ]),
            Pattern::Words(&[
                "alan walker",
                "martin garrix",
                "avicii",
                "calvin harris",
                "marshmello",
                "kygo",
                "illenium",
                "the chainsmokers",
                "david guetta",
                "skrillex",
                "tiësto",
                "tiesto",
                "zedd",
                "masew",
                "hoaprox",
                "k-icm",
                "k391",
                "tobu",
                "thefatrat",
            ]),
        ],
    },
    Rule {
        genre: "Indie / Acoustic",
        patterns: &[
            Pattern::Words(&[
                "indie",
                "acoustic",
                "unplugged",
                "live session",
                "mộc",
                "guitar cover",
            ]),
            Pattern::Words(&[
                "vũ.",
                "ngọt",
                "ngot",
                "cá hồi hoang",
                "ca hoi hoang",
                "chillies",
                "da lab",
                "hoàng dũng",
                "hoang dung",
                "thịnh suy",
                "thinh suy",
                "nguyên hà",
                "nguyen ha",
                "vũ cát tường",
                "vu cat tuong",
                "thái đinh",
                "thai dinh",
                "madihu",
                "phùng khánh linh",
                "phung khanh linh",
                "buitruonglinh",
                "tráng",
                "minh tốc",
                "cigarettes after sex",
                "laufey",
                "phoebe bridgers",
                "clairo",
                "beabadoobee",
                "mac demarco",
                "men i trust",
            ]),
        ],
    },
    Rule {
        genre: "R&B / Soul",
        patterns: &[
            Pattern::Words(&["r&b", "rnb", "neo-soul", "neo soul", "soul"]),
            Pattern::Words(&[
                "the weeknd",
                "frank ocean",
                "sza",
                "daniel caesar",
                "bruno mars",
                "khalid",
                "giveon",
                "keshi",
                "joji",
                "soobin",
                "mỹ anh",
                "my anh",
                "wren evans",
                "tóc tiên",
                "toc tien",
                "hứa kim tuyền",
                "hua kim tuyen",
                "summer walker",
                "brent faiyaz",
                "h.e.r.",
                "alicia keys",
            ]),
        ],
    },
    Rule {
        genre: "Ballad",
        patterns: &[
            Pattern::Words(&[
                "ballad",
                "nhạc buồn",
                "nhac buon",
                "tâm trạng",
                "tam trang",
                "ost",
                "nhạc phim",
                "nhac phim",
            ]),
            Pattern::Words(&[
                "trung quân",
                "trung quan",
                "bùi anh tuấn",
                "bui anh tuan",
                "hà anh tuấn",
                "ha anh tuan",
                "phan mạnh quỳnh",
                "phan manh quynh",
                "lê bảo bình",
                "le bao binh",
                "quân a.p",
                "quan ap",
                "khắc việt",
                "khac viet",
                "mr. siro",
                "mr siro",
                "bảo anh",
                "bao anh",
                "hương tràm",
                "huong tram",
                "anh tú",
                "anh tu",
                "tăng phúc",
                "tang phuc",
                "noo phước thịnh",
                "noo phuoc thinh",
                "văn mai hương",
                "van mai huong",
                "adele",
                "sam smith",
                "lewis capaldi",
                "john legend",
            ]),
        ],
    },
    Rule {
        genre: "Rock",
        patterns: &[
            Pattern::Words(&["rock", "metal", "punk", "grunge", "alternative"]),
            Pattern::Words(&[
                "linkin park",
                "queen",
                "nirvana",
                "coldplay",
                "onerepublic",
                "imagine dragons",
                "arctic monkeys",
                "radiohead",
                "green day",
                "maroon 5",
                "bức tường",
                "buc tuong",
                "microwave",
                "the beatles",
                "ac/dc",
                "metallica",
                "bon jovi",
                "oasis",
            ]),
        ],
    },
    Rule {
        genre: "V-Pop",
        patterns: &[
            // Any Vietnamese letter: the broad fallback for local music.
            Pattern::Letters("ăâđêôơưàáảãạằắẳẵặầấẩẫậèéẻẽẹềếểễệìíỉĩịòóỏõọồốổỗộờớởỡợùúủũụừứửữựỳýỷỹỵ"),
            Pattern::Words(&[
                "v-pop",
                "vpop",
                "nhạc việt",
                "nhac viet",
                "nhạc trẻ",
                "nhac tre",
                "anh trai say hi",
                "em xinh say hi",
                "tinh hà",
                "say hi",
            ]),
            Pattern::Words(&[
                "sơn tùng",
                "son tung",
                "m-tp",
                "hoàng thùy linh",
                "hoang thuy linh",
                "amee",
                "erik",
                "đức phúc",
                "duc phuc",
                "bích phương",
                "bich phuong",
                "mỹ tâm",
                "my tam",
                "hòa minzy",
                "hoa minzy",
                "jack",
                "j97",
                "mono",
                "grey d",
                "trúc nhân",
                "truc nhan",
                "isaac",
                "chi pu",
                "đông nhi",
                "dong nhi",
                "min",
                "tăng duy tân",
                "tang duy tan",
                "phương ly",
                "phuong ly",
                "lyly",
                "jaysonlei",
                "rhyder",
                "quang hùng masterd",
                "quang hung",
                "dương domic",
                "duong domic",
                "captain boy",
                "wean",
                "lou hoàng",
            ]),
        ],
    },
    Rule {
        genre: "US-UK Pop",
        patterns: &[
            Pattern::Words(&["us-uk", "usuk", "us uk"]),
            Pattern::Words(&[
                "taylor swift",
                "ed sheeran",
                "justin bieber",
                "ariana grande",
                "billie eilish",
                "dua lipa",
                "olivia rodrigo",
                "sabrina carpenter",
                "charlie puth",
                "shawn mendes",
                "lana del rey",
                "post malone",
                "miley cyrus",
                "lady gaga",
                "katy perry",
                "rihanna",
                "beyoncé",
                "beyonce",
                "selena gomez",
                "harry styles",
                "camila cabello",
                "troye sivan",
                "benson boone",
                "chappell roan",
                "gracie abrams",
                "tate mcrae",
            ]),
        ],
    },
];

/// Genres every listener shares too much of to say much on their own.
const BROAD: &[Genre] = &["V-Pop", "US-UK Pop"];

/// A character as JavaScript's case-insensitive Unicode matching compares it (simple case
/// folding): its one-letter lower case, letters whose lower case is longer (such as "İ") as
/// they are, and the few lower-case letters that fold to another ("ſ" is an "s").
fn fold(c: char) -> char {
    match c {
        'ſ' => return 's',
        'µ' => return 'μ',
        'ς' => return 'σ',
        'ϐ' => return 'β',
        'ϑ' => return 'θ',
        'ϕ' => return 'φ',
        'ϖ' => return 'π',
        'ϰ' => return 'κ',
        'ϱ' => return 'ρ',
        'ϵ' => return 'ε',
        'ẛ' => return 'ṡ',
        '\u{1fbe}' => return 'ι',
        _ => {}
    }
    let mut lower = c.to_lowercase();
    match (lower.next(), lower.next()) {
        (Some(l), None) => l,
        _ => c,
    }
}

/// `[\p{L}\p{N}]`: what a whole word may not touch. Rust's alphabetic adds a few combining
/// marks to the letters, which no word list here is next to.
fn is_word_char(c: char) -> bool {
    c.is_alphabetic() || c.is_numeric()
}

/// Words by their first character: the rule each belongs to, and its characters.
type WordIndex = HashMap<char, Vec<(usize, Vec<char>)>>;

/// Every listed word, folded, by its first character, with the rule it belongs to: a text is
/// then checked at the few places a word can start, not once per word.
fn word_index() -> &'static WordIndex {
    static INDEX: OnceLock<WordIndex> = OnceLock::new();
    INDEX.get_or_init(|| {
        let mut index = WordIndex::new();
        for (rule, r) in GENRE_RULES.iter().enumerate() {
            for pattern in r.patterns {
                if let Pattern::Words(words) = pattern {
                    for word in *words {
                        let folded: Vec<char> = word.chars().map(fold).collect();
                        if let Some(&first) = folded.first() {
                            index.entry(first).or_default().push((rule, folded));
                        }
                    }
                }
            }
        }
        index
    })
}

/// The genres a track's title and credits suggest, main genre first (`detectGenres`).
pub fn detect_genres(title: &str, artist: &str) -> Vec<Genre> {
    let joined = format!("{title} {artist}");
    let text: Vec<char> = joined.trim().chars().map(fold).collect();
    if text.is_empty() {
        return Vec::new();
    }
    let mut matched = [false; GENRE_RULES.len()];
    for (rule, r) in GENRE_RULES.iter().enumerate() {
        for pattern in r.patterns {
            matched[rule] |= match pattern {
                Pattern::Range(from, to) => text.iter().any(|c| (*from..=*to).contains(c)),
                Pattern::Letters(letters) => text.iter().any(|c| letters.contains(*c)),
                Pattern::Words(_) => false,
            };
        }
    }
    let index = word_index();
    for start in 0..text.len() {
        if start > 0 && is_word_char(text[start - 1]) {
            continue;
        }
        let Some(candidates) = index.get(&text[start]) else {
            continue;
        };
        for (rule, word) in candidates {
            if matched[*rule] {
                continue;
            }
            let end = start + word.len();
            if end <= text.len()
                && text[start..end] == word[..]
                && text.get(end).is_none_or(|c| !is_word_char(*c))
            {
                matched[*rule] = true;
            }
        }
    }
    GENRE_RULES
        .iter()
        .zip(matched)
        .filter(|(_, hit)| *hit)
        .map(|(rule, _)| rule.genre)
        .collect()
}

const NOT_ARTISTS: &[&str] = &[
    "unknown",
    "unknown artist",
    "various artists",
    "topic",
    "official",
    "lyrics",
    "music",
    "vpop",
    "kpop",
    "youtube",
];

/// Where a credit separator that starts exactly at `at` ends, if one does: the web's
/// `\s*(?:,|&|\+|\/|\||(?<![\p{L}\p{N}])(?:feat\.?|ft\.?|with|x)(?![\p{L}\p{N}]))\s*`.
fn separator_at(text: &[char], at: usize) -> Option<usize> {
    let skip_spaces = |mut i: usize| {
        while text.get(i).is_some_and(|c| c.is_whitespace()) {
            i += 1;
        }
        i
    };
    // No alternative starts with a space, so the leading spaces are all taken.
    let i = skip_spaces(at);
    let c = *text.get(i)?;
    if matches!(c, ',' | '&' | '+' | '/' | '|') {
        return Some(skip_spaces(i + 1));
    }
    if i > 0 && is_word_char(text[i - 1]) {
        return None;
    }
    let free = |end: usize| text.get(end).is_none_or(|c| !is_word_char(*c));
    for (word, dot) in [("feat", true), ("ft", true), ("with", false), ("x", false)] {
        let end = i + word.chars().count();
        if end > text.len() || !text[i..end].iter().map(|c| fold(*c)).eq(word.chars()) {
            continue;
        }
        // `\.?` is greedy: with the dot first, then without it.
        if dot && text.get(end) == Some(&'.') && free(end + 1) {
            return Some(skip_spaces(end + 1));
        }
        if free(end) {
            return Some(skip_spaces(end));
        }
    }
    None
}

/// `String.prototype.split` with the separator above.
fn split_credit(credit: &str) -> Vec<String> {
    let text: Vec<char> = credit.chars().collect();
    let mut parts = Vec::new();
    let (mut p, mut q) = (0, 0);
    while q < text.len() {
        match separator_at(&text, q) {
            Some(end) if end > p => {
                parts.push(text[p..q].iter().collect());
                p = end;
                q = p;
            }
            _ => q += 1,
        }
    }
    parts.push(text[p..].iter().collect());
    parts
}

/// `part.replace(/\s*-\s*Topic$/i, '')`: the "- Topic" YouTube puts after a channel's name.
fn without_topic(part: &str) -> &str {
    let len = part.len();
    if len < 5 || !part.is_char_boundary(len - 5) || !part[len - 5..].eq_ignore_ascii_case("topic")
    {
        return part;
    }
    match part[..len - 5].trim_end().strip_suffix('-') {
        Some(rest) => rest,
        None => part,
    }
}

/// The people in a credit line: "Đen ft. MIN, JustaTee" → Đen, MIN, JustaTee (`splitArtists`).
pub fn split_artists(credit: &str) -> Vec<String> {
    split_credit(credit)
        .iter()
        .map(|part| without_topic(part).trim().to_owned())
        .filter(|name| {
            // JavaScript counts a name's length in UTF-16 units.
            let length = name.encode_utf16().count();
            (2..=50).contains(&length) && !NOT_ARTISTS.contains(&name.to_lowercase().as_str())
        })
        .collect()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Taste {
    /// Tracks to find more like: the strongest per artist first.
    pub seeds: Vec<String>,
    pub artists: Vec<String>,
    pub genres: Vec<String>,
    /// Recently played and liked tracks, which suggestions should not repeat.
    pub exclude: Vec<String>,
    /// Changes only when the taste does, for caching the shelf.
    pub signature: String,
}

const DAY: f64 = 24.0 * 60.0 * 60.0 * 1000.0;
const HISTORY_SIGNALS: usize = 150;
const FAVORITE_SIGNALS: usize = 50;
const MAX_SEEDS: usize = 4;
const MAX_ARTISTS: usize = 4;
const MAX_GENRES: usize = 3;
const MAX_EXCLUDED: usize = 40;

/// Weight of a play by how long ago it was.
fn recency(played_at: f64, now: f64) -> f64 {
    let age = (now - played_at).max(0.0);
    if age <= 3.0 * DAY {
        2.2
    } else if age <= 14.0 * DAY {
        1.5
    } else {
        1.0
    }
}

/// `/^[A-Za-z0-9_-]{11}$/`: a YouTube video id, the only kind the server can find more like.
fn is_youtube_id(id: &str) -> bool {
    id.len() == 11
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// A map that remembers the order keys arrived in, as a JavaScript `Map` does: ties in the
/// web's sorts go to the earlier key.
struct Ordered<V> {
    keys: HashMap<String, usize>,
    entries: Vec<(String, V)>,
}

impl<V> Ordered<V> {
    fn new() -> Self {
        Self {
            keys: HashMap::new(),
            entries: Vec::new(),
        }
    }

    fn entry(&mut self, key: &str, make: impl FnOnce() -> V) -> &mut V {
        let at = match self.keys.get(key) {
            Some(&at) => at,
            None => {
                self.keys.insert(key.to_owned(), self.entries.len());
                self.entries.push((key.to_owned(), make()));
                self.entries.len() - 1
            }
        };
        &mut self.entries[at].1
    }
}

/// `Array.prototype.sort` as V8 runs it on short arrays (a run, then binary insertion), which
/// is also a stable sort for longer ones. The web ranks tracks with a comparator that is not a
/// strict order (near-equal scores fall back to recency), which Rust's own sorts may reject.
fn js_sort<T>(items: &mut [T], compare: impl Fn(&T, &T) -> f64) {
    let n = items.len();
    if n < 2 {
        return;
    }
    let descending = compare(&items[1], &items[0]) < 0.0;
    let mut run = 2;
    while run < n {
        let order = compare(&items[run], &items[run - 1]);
        if (descending && order >= 0.0) || (!descending && order < 0.0) {
            break;
        }
        run += 1;
    }
    if descending {
        items[..run].reverse();
    }
    for start in run..n {
        let (mut left, mut right) = (0, start);
        while left < right {
            let mid = left + (right - left) / 2;
            if compare(&items[start], &items[mid]) < 0.0 {
                right = mid;
            } else {
                left = mid + 1;
            }
        }
        items[left..=start].rotate_right(1);
    }
}

struct TrackScore {
    score: f64,
    artist: String,
    latest: f64,
}

struct ArtistScore {
    score: f64,
    names: Ordered<u32>,
}

/// The listener's taste, or `None` when there is nothing to go on yet (`buildTaste`). History
/// is newest first, as the library keeps it.
pub fn build_taste(history: &[HistoryEntry], favorites: &[Saved], now: f64) -> Option<Taste> {
    let mut artist_scores: Ordered<ArtistScore> = Ordered::new();
    let mut genre_scores: Ordered<f64> = Ordered::new();
    let mut tracks: Ordered<TrackScore> = Ordered::new();
    let mut exclude: Vec<String> = Vec::new();

    let mut signal = |track: &Saved, weight: f64, at: f64, excluded: bool| {
        if !is_youtube_id(&track.id) {
            return;
        }
        if excluded && exclude.len() < MAX_EXCLUDED && !exclude.contains(&track.id) {
            exclude.push(track.id.clone());
        }
        let artists = split_artists(&track.artist);
        let entry = tracks.entry(&track.id, || TrackScore {
            score: 0.0,
            artist: artists
                .first()
                .map_or_else(|| format!("track:{}", track.id), |a| a.to_lowercase()),
            latest: 0.0,
        });
        entry.score += weight;
        entry.latest = entry.latest.max(at);

        for (index, name) in artists.iter().enumerate() {
            let artist = artist_scores.entry(&name.to_lowercase(), || ArtistScore {
                score: 0.0,
                names: Ordered::new(),
            });
            // The lead artist counts fully, featured ones a little over half.
            artist.score += if index == 0 { weight } else { weight * 0.6 };
            *artist.names.entry(name, || 0) += 1;
        }

        let genres = detect_genres(&track.title, &track.artist);
        for (index, genre) in genres.iter().enumerate() {
            let specificity = if *genre == "V-Pop" && genres.len() > 1 {
                0.75
            } else if index == 0 {
                1.0
            } else {
                0.85
            };
            *genre_scores.entry(genre, || 0.0) += weight * specificity;
        }
    };

    for (index, entry) in history.iter().take(HISTORY_SIGNALS).enumerate() {
        signal(
            &entry.track,
            recency(entry.played_at, now),
            entry.played_at,
            index < 30,
        );
    }
    // A like says more than a play.
    for (index, track) in favorites.iter().take(FAVORITE_SIGNALS).enumerate() {
        signal(track, 3.0, 0.0, index < 15);
    }

    let mut ranked = tracks.entries;
    js_sort(&mut ranked, |(_, a), (_, b)| {
        if (b.score - a.score).abs() > 0.25 {
            b.score - a.score
        } else {
            b.latest - a.latest
        }
    });
    // One seed per artist first, so a listener of several gets a blend.
    let mut seeds: Vec<String> = Vec::new();
    let mut seeded_artists: Vec<&str> = Vec::new();
    for (id, entry) in &ranked {
        if seeds.len() >= MAX_SEEDS {
            break;
        }
        if !seeded_artists.contains(&entry.artist.as_str()) {
            seeded_artists.push(&entry.artist);
            seeds.push(id.clone());
        }
    }
    for (id, _) in &ranked {
        if seeds.len() >= MAX_SEEDS {
            break;
        }
        if !seeds.contains(id) {
            seeds.push(id.clone());
        }
    }
    if seeds.is_empty() {
        return None;
    }

    let mut artists = artist_scores.entries;
    artists.sort_by(|(_, a), (_, b)| b.score.total_cmp(&a.score));
    let artists: Vec<String> = artists
        .into_iter()
        .take(MAX_ARTISTS)
        .filter_map(|(_, artist)| {
            // The spelling seen most often.
            let mut names = artist.names.entries;
            names.sort_by_key(|a| std::cmp::Reverse(a.1));
            names.into_iter().next().map(|(name, _)| name)
        })
        .filter(|name| !name.is_empty())
        .collect();
    let mut genres = genre_scores.entries;
    genres.sort_by(|a, b| b.1.total_cmp(&a.1));
    let genres: Vec<String> = genres
        .into_iter()
        .take(MAX_GENRES)
        .map(|(genre, _)| genre)
        .collect();

    let signature = [
        seeds.iter().take(3).cloned().collect::<Vec<_>>().join(","),
        artists
            .iter()
            .take(3)
            .cloned()
            .collect::<Vec<_>>()
            .join(",")
            .to_lowercase(),
        genres.iter().take(2).cloned().collect::<Vec<_>>().join(","),
    ]
    .join("|");
    Some(Taste {
        seeds,
        artists,
        genres,
        exclude,
        signature,
    })
}

/// "Đen, Sơn Tùng M-TP · Rap / Hip-Hop": what a shelf of suggestions is based on
/// (`describeTaste`).
pub fn describe_taste(taste: &Taste) -> String {
    let who = taste
        .artists
        .iter()
        .take(2)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    let genre = taste
        .genres
        .iter()
        .find(|g| !BROAD.contains(&g.as_str()))
        .or(taste.genres.first())
        .cloned()
        .unwrap_or_default();
    [who, genre]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `Date.UTC(2026, 10, 28)`.
    const NOW: f64 = 1_795_824_000_000.0;

    fn track(id: &str, title: &str, artist: &str) -> Saved {
        Saved {
            id: format!("{id:_<11}"),
            title: title.into(),
            artist: artist.into(),
            thumbnail: None,
            duration: Some(200.0),
        }
    }

    fn played(t: Saved, played_at: f64) -> HistoryEntry {
        HistoryEntry {
            track: t,
            played_at,
        }
    }

    #[test]
    fn finds_names_that_start_with_a_vietnamese_letter() {
        // The old rules used ASCII-only \b and never matched "Đen".
        assert!(detect_genres("Bài Này Chill Phết", "Đen, MIN").contains(&"Rap / Hip-Hop"));
    }

    #[test]
    fn puts_the_specific_genre_before_the_broad_one() {
        assert_eq!(
            detect_genres("Hai Triệu Năm", "Đen, Biên"),
            ["Rap / Hip-Hop", "V-Pop"]
        );
        assert_eq!(detect_genres("Seven", "Jungkook"), ["K-Pop"]);
    }

    #[test]
    fn does_not_match_names_inside_other_words() {
        // "iu" inside "Liu", "min" inside "Minh", "ive" inside "Alive".
        assert!(detect_genres("Alive", "Liu Grace").is_empty());
        assert!(detect_genres("Remember", "Minh").is_empty());
    }

    #[test]
    fn matches_scripts_case_and_words_with_punctuation() {
        assert_eq!(detect_genres("사랑", ""), ["K-Pop"]);
        assert_eq!(
            detect_genres("夜に駆ける", "YOASOBI"),
            ["J-Pop / Anime", "C-Pop / Hoa ngữ"]
        );
        assert_eq!(detect_genres("Thunderstruck", "AC/DC"), ["Rock"]);
        assert_eq!(
            detect_genres("Lời Yêu Ngây Dại", "Vũ."),
            ["Indie / Acoustic", "V-Pop"]
        );
        assert!(detect_genres("ĐEN", "").contains(&"Rap / Hip-Hop"));
        assert!(detect_genres("  ", " ").is_empty());
    }

    #[test]
    fn splits_a_credit_line_and_drops_channel_boilerplate() {
        assert_eq!(
            split_artists("Đen ft. MIN, JustaTee"),
            ["Đen", "MIN", "JustaTee"]
        );
        assert_eq!(
            split_artists("B Ray x Masew & Amee"),
            ["B Ray", "Masew", "Amee"]
        );
        assert_eq!(split_artists("Sơn Tùng M-TP - Topic"), ["Sơn Tùng M-TP"]);
        assert!(split_artists("Various Artists").is_empty());
        // "x" and "with" only between names, never inside one.
        assert_eq!(split_artists("Alex Withers"), ["Alex Withers"]);
    }

    #[test]
    fn splits_on_every_separator_the_web_knows() {
        assert_eq!(split_artists("A1 feat. B2 with C3"), ["A1", "B2", "C3"]);
        assert_eq!(split_artists("A1+B2/C3|D4"), ["A1", "B2", "C3", "D4"]);
        assert_eq!(split_artists("Max FT B2"), ["Max", "B2"]);
        // A dot right before a name stays with it, as the regular expression leaves it.
        assert_eq!(split_artists("Ab ft.Cd"), ["Ab", ".Cd"]);
        assert_eq!(split_artists("Lyrics, Q"), Vec::<String>::new());
        assert_eq!(split_artists("A-Topic"), Vec::<String>::new());
    }

    #[test]
    fn folds_case_as_javascript_does() {
        // Simple case folding: the long s is an s; a dotted capital I has no one-letter fold.
        assert_eq!(detect_genres("ſoul", ""), ["R&B / Soul"]);
        assert_eq!(fold('İ'), 'İ');
        assert_eq!(fold('Đ'), 'đ');
    }

    #[test]
    fn has_nothing_to_say_about_an_empty_library() {
        assert_eq!(build_taste(&[], &[], NOW), None);
    }

    #[test]
    fn seeds_from_one_track_per_artist_first_then_by_strength() {
        let history = [
            played(track("a1", "Lạc Trôi", "Sơn Tùng M-TP"), NOW - DAY),
            played(track("a2", "Nơi Này Có Anh", "Sơn Tùng M-TP"), NOW - DAY),
            played(track("b1", "Đi Về Nhà", "Đen, JustaTee"), NOW - 20.0 * DAY),
        ];
        let favorites = [track("a1", "Lạc Trôi", "Sơn Tùng M-TP")];
        let taste = build_taste(&history, &favorites, NOW).expect("a taste");
        let seeds: Vec<&str> = taste
            .seeds
            .iter()
            .map(|id| id.trim_end_matches('_'))
            .collect();
        assert_eq!(seeds, ["a1", "b1", "a2"]);
        assert_eq!(taste.artists[0], "Sơn Tùng M-TP");
        assert!(taste.genres.iter().any(|g| g == "V-Pop"));
        assert_eq!(taste.exclude.len(), 3);
    }

    #[test]
    fn caps_what_it_sends_and_changes_its_signature_only_with_the_taste() {
        let history: Vec<HistoryEntry> = (0..60)
            .map(|n| {
                played(
                    track(
                        &format!("t{n}"),
                        &format!("Song {n}"),
                        &format!("Artist {n}"),
                    ),
                    NOW - f64::from(n) * 1000.0,
                )
            })
            .collect();
        let taste = build_taste(&history, &[], NOW).expect("a taste");
        assert_eq!(taste.seeds.len(), 4);
        assert_eq!(taste.artists.len(), 4);
        assert_eq!(taste.exclude.len(), 30);
        assert_eq!(
            build_taste(&history, &[], NOW + 1000.0).map(|t| t.signature),
            Some(taste.signature)
        );
    }

    #[test]
    fn ignores_entries_that_are_not_youtube_tracks() {
        let mut odd = track("x", "Odd", "A");
        odd.id = "local-file".into();
        assert_eq!(build_taste(&[played(odd, NOW)], &[], NOW), None);
    }

    #[test]
    fn the_most_seen_spelling_names_an_artist_and_ties_go_to_the_newer_play() {
        let history = [
            played(track("a", "X", "Đen"), NOW - 1000.0),
            played(track("b", "Y", "ĐEN"), NOW - 2000.0),
            played(track("c", "Z", "Đen"), NOW - 3000.0),
        ];
        let taste = build_taste(&history, &[], NOW).expect("a taste");
        assert_eq!(taste.artists, ["Đen"]);
        // One artist: the first seed is the newest of equals, the rest follow by recency.
        let seeds: Vec<&str> = taste
            .seeds
            .iter()
            .map(|id| id.trim_end_matches('_'))
            .collect();
        assert_eq!(seeds, ["a", "b", "c"]);
        assert_eq!(
            taste.signature,
            "a__________,b__________,c__________|đen|Rap / Hip-Hop,V-Pop"
        );
    }

    #[test]
    fn sorts_as_javascript_does() {
        let mut items = vec![3, 1, 2, 5, 4, 1];
        js_sort(&mut items, |a, b| f64::from(*a) - f64::from(*b));
        assert_eq!(items, [1, 1, 2, 3, 4, 5]);
        let mut descending: Vec<(u8, char)> = vec![(3, 'a'), (2, 'b'), (2, 'c'), (1, 'd')];
        js_sort(&mut descending, |a, b| f64::from(a.0) - f64::from(b.0));
        assert_eq!(descending, [(1, 'd'), (2, 'b'), (2, 'c'), (3, 'a')]);
    }

    #[test]
    fn names_two_artists_and_the_most_telling_genre() {
        let taste = |artists: &[&str], genres: &[&str]| Taste {
            artists: artists.iter().map(|a| (*a).to_owned()).collect(),
            genres: genres.iter().map(|g| (*g).to_owned()).collect(),
            ..Taste::default()
        };
        assert_eq!(
            describe_taste(&taste(&["Đen", "MIN", "Binz"], &["V-Pop", "Rap / Hip-Hop"])),
            "Đen, MIN · Rap / Hip-Hop"
        );
        assert_eq!(describe_taste(&taste(&[], &["V-Pop"])), "V-Pop");
    }
}
