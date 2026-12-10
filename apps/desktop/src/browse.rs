//! Home and charts data (`apps/web/src/features/home`, `features/charts`): the
//! loads behind both pages, the listener-taste inputs they are built from, and
//! the pure logic (mixes, the week in numbers, greeting, text matching) ported
//! from `mixes.ts`, `mixMemory.ts`, `library/stats.ts` and `lib/format.ts`.
//!
//! Taste-dependent sections (recently played, mixes, personalised suggestions,
//! "because you listened", the stats strip, the Conclude shelf) read everything
//! through `taste()`. The library module is being ported separately; until it
//! lands `taste()` returns empty, which hides exactly the sections the web app
//! hides for a listener with no history. Nothing here invents plays.

use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

use rune::{Color, Latest, LocalTime, TextEdit, Waker};

use crate::api::{
    Api, ApiError, Chart, ChartsOverview, Collection, Genres, Recommendations, Track,
};
use crate::app::{Load, State};
use crate::art::Size;

pub const DAY_MS: i64 = 86_400_000;

/// The chart regions, in the web app's order (`CHART_REGIONS` in `lib/api.ts`).
pub const CHART_REGIONS: &[(&str, &str)] = &[
    ("vn", "Việt Nam"),
    ("global", "Toàn cầu"),
    ("usuk", "US-UK"),
    ("kr", "Hàn Quốc"),
    ("cn", "Hoa Ngữ"),
    ("jp", "Nhật Bản"),
];

/// More of the world further down the home page (`MORE_REGIONS` in HomePage.tsx).
pub const MORE_REGIONS: &[(&str, &str)] = &[
    ("global", "Toàn cầu"),
    ("usuk", "US-UK"),
    ("kr", "Hàn Quốc"),
];

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn local_now() -> LocalTime {
    LocalTime::at(now_ms())
}

// ------------------------------------------------------------------- taste

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlayStat {
    pub track: Track,
    pub count: u32,
    pub first_played_at: i64,
    pub last_played_at: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TimedPlay {
    pub track: Track,
    pub at: i64,
}

/// What the listener's library says they like, in the shape the home page's
/// personalised sections consume. Mirrors `library/taste.ts` plus the library
/// lists the mixes are made from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Taste {
    pub seeds: Vec<String>,
    pub artists: Vec<String>,
    pub genres: Vec<String>,
    pub exclude: Vec<String>,
    pub signature: String,
    pub recent: Vec<Track>,
    pub favorites: Vec<Track>,
    pub stats: Vec<PlayStat>,
    pub plays: Vec<TimedPlay>,
}

impl Taste {
    pub fn empty() -> Self {
        Self::default()
    }

    /// The web app's taste is null (no shelf at all) while there are no seeds.
    pub fn present(&self) -> bool {
        !self.seeds.is_empty()
    }
}

/// The one place taste-based home sections get their inputs.
///
/// TODO(library port): fill this from the device library (history, favourites,
/// play stats and the play log) the way `buildTaste` does on the web. Until
/// then it returns empty and those sections stay hidden, as they are on the
/// web for a listener with no history.
pub fn taste(_s: &State) -> Taste {
    Taste::empty()
}

/// "Den, Son Tung M-TP · Rap / Hip-Hop": what a suggestions shelf is based on
/// (`describeTaste` in `library/taste.ts`).
pub fn describe_taste(artists: &[String], genres: &[String]) -> String {
    const BROAD: &[&str] = &["V-Pop", "US-UK Pop"];
    let who = artists
        .iter()
        .take(2)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    let genre = genres
        .iter()
        .find(|g| !BROAD.contains(&g.as_str()))
        .or(genres.first())
        .cloned()
        .unwrap_or_default();
    [who, genre]
        .into_iter()
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}

// ------------------------------------------------------------------- mixes

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MixKind {
    Discover,
    Repeat,
    Favorites,
    Throwback,
    Artist,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MixCard {
    pub id: String,
    pub kind: MixKind,
    pub title: String,
    pub subtitle: String,
    /// Known before anything is fetched: the cover, and local mixes in full.
    pub tracks: Vec<Track>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FavouriteArtist {
    pub name: String,
    pub seed: Track,
    pub tracks: Vec<Track>,
}

/// Shuffles the same way all day, so a mix does not change under the listener.
pub fn daily_shuffle<T: Clone>(items: &[T], now: i64, salt: u32) -> Vec<T> {
    let day = now.div_euclid(DAY_MS) as u32;
    let mut seed = day
        .wrapping_mul(2_654_435_761)
        .wrapping_add(salt.wrapping_mul(40_503));
    let mut random = move || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f64::from(seed) / 4_294_967_296.0
    };
    let mut copy = items.to_vec();
    for index in (1..copy.len()).rev() {
        let other = (random() * (index + 1) as f64) as usize;
        copy.swap(index, other);
    }
    copy
}

/// Played most in the last 30 days: what the listener has on repeat.
pub fn on_repeat(stats: &[PlayStat], now: i64, limit: usize) -> Vec<Track> {
    let mut kept: Vec<&PlayStat> = stats
        .iter()
        .filter(|s| s.count >= 2 && now - s.last_played_at <= 30 * DAY_MS)
        .collect();
    kept.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then(b.last_played_at.cmp(&a.last_played_at))
    });
    kept.into_iter()
        .take(limit)
        .map(|s| s.track.clone())
        .collect()
}

/// Loved once (played three times or more) but not heard for a month.
pub fn throwback(stats: &[PlayStat], now: i64, limit: usize) -> Vec<Track> {
    let mut kept: Vec<&PlayStat> = stats
        .iter()
        .filter(|s| s.count >= 3 && now - s.last_played_at > 30 * DAY_MS)
        .collect();
    kept.sort_by_key(|a| std::cmp::Reverse(a.count));
    kept.into_iter()
        .take(limit)
        .map(|s| s.track.clone())
        .collect()
}

/// The listener's most played artists, by plays, best track as the seed.
pub fn favourite_artists(stats: &[PlayStat], limit: usize) -> Vec<FavouriteArtist> {
    struct Entry {
        name: String,
        plays: u32,
        tracks: Vec<PlayStat>,
    }
    let mut by_key: HashMap<String, Entry> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    for stat in stats {
        let Some(lead) = credited_artists(&stat.track.artist).first().cloned() else {
            continue;
        };
        let key = artist_key(&lead);
        if !by_key.contains_key(&key) {
            order.push(key.clone());
            by_key.insert(
                key.clone(),
                Entry {
                    name: lead,
                    plays: 0,
                    tracks: Vec::new(),
                },
            );
        }
        let entry = by_key.get_mut(&key).expect("just inserted");
        entry.plays += stat.count;
        entry.tracks.push(stat.clone());
    }
    let mut entries: Vec<Entry> = order
        .into_iter()
        .filter_map(|k| by_key.remove(&k))
        .filter(|e| e.plays >= 3)
        .collect();
    entries.sort_by_key(|a| std::cmp::Reverse(a.plays));
    entries.truncate(limit);
    entries
        .into_iter()
        .filter_map(|mut e| {
            e.tracks.sort_by_key(|a| std::cmp::Reverse(a.count));
            let seed = e.tracks.first()?.track.clone();
            Some(FavouriteArtist {
                name: e.name,
                seed,
                tracks: e.tracks.into_iter().map(|s| s.track).collect(),
            })
        })
        .collect()
}

fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The mixes worth offering, best first. Mixes with too little in them are left out.
pub fn mix_cards(
    favorites: &[Track],
    stats: &[PlayStat],
    personal_seeds: &[Track],
    now: i64,
) -> Vec<MixCard> {
    let mut cards = Vec::new();
    if !personal_seeds.is_empty() {
        cards.push(MixCard {
            id: "discover".into(),
            kind: MixKind::Discover,
            title: "Mix khám phá".into(),
            subtitle: "Bài mới hợp gu của bạn".into(),
            tracks: personal_seeds.to_vec(),
        });
    }
    let repeat = on_repeat(stats, now, 40);
    if repeat.len() >= 4 {
        cards.push(MixCard {
            id: "repeat".into(),
            kind: MixKind::Repeat,
            title: "Nghe lại".into(),
            subtitle: "Những bài bạn nghe nhiều nhất tháng này".into(),
            tracks: repeat,
        });
    }
    if favorites.len() >= 4 {
        cards.push(MixCard {
            id: "favorites".into(),
            kind: MixKind::Favorites,
            title: "Mix yêu thích".into(),
            subtitle: "Bài bạn yêu thích, xếp lại mỗi ngày".into(),
            tracks: daily_shuffle(favorites, now, 0)
                .into_iter()
                .take(60)
                .collect(),
        });
    }
    for artist in favourite_artists(stats, 2) {
        cards.push(MixCard {
            id: format!("artist-{}", percent_encode(&artist.name)),
            kind: MixKind::Artist,
            title: format!("Mix {}", artist.name),
            subtitle: format!("{} và những nghệ sĩ tương tự", artist.name),
            tracks: artist.tracks,
        });
    }
    let old = throwback(stats, now, 40);
    if old.len() >= 4 {
        cards.push(MixCard {
            id: "throwback".into(),
            kind: MixKind::Throwback,
            title: "Hoài niệm".into(),
            subtitle: "Những bài bạn từng nghe mãi, lâu rồi chưa mở lại".into(),
            tracks: old,
        });
    }
    cards
}

/// Today's mixes from what was stored; anything from another day, or damaged, is dropped
/// (`parseKept` in `mixMemory.ts`).
#[allow(dead_code)] // the mix page (collection port) keeps the day's mixes through this
pub fn parse_kept(raw: Option<&str>, day: i64) -> HashMap<String, Vec<Track>> {
    let mut mixes = HashMap::new();
    let Some(raw) = raw else { return mixes };
    let Ok(stored) = serde_json::from_str::<serde_json::Value>(raw) else {
        return mixes;
    };
    if stored.get("day").and_then(serde_json::Value::as_i64) != Some(day) {
        return mixes;
    }
    let Some(obj) = stored.get("mixes").and_then(serde_json::Value::as_object) else {
        return mixes;
    };
    let is_track = |v: &serde_json::Value| {
        v.get("id").is_some_and(|x| x.is_string()) && v.get("title").is_some_and(|x| x.is_string())
    };
    for (id, tracks) in obj {
        let Some(list) = tracks.as_array() else {
            continue;
        };
        if list.is_empty() || !list.iter().all(is_track) {
            continue;
        }
        let parsed: Vec<Track> = list
            .iter()
            .filter_map(|v| serde_json::from_value(v.clone()).ok())
            .collect();
        if parsed.len() == list.len() {
            mixes.insert(id.clone(), parsed);
        }
    }
    mixes
}

/// The tracks heard most often in a list of timed plays, most first; ties to the latest.
pub fn most_played(plays: &[TimedPlay], limit: usize) -> Vec<Track> {
    struct Tally {
        track: Track,
        count: usize,
        last: i64,
    }
    let mut tallies: Vec<Tally> = Vec::new();
    for play in plays {
        match tallies.iter_mut().find(|t| t.track.id == play.track.id) {
            Some(t) => {
                t.count += 1;
                if play.at >= t.last {
                    t.track = play.track.clone();
                    t.last = play.at;
                }
            }
            None => tallies.push(Tally {
                track: play.track.clone(),
                count: 1,
                last: play.at,
            }),
        }
    }
    tallies.sort_by(|a, b| b.count.cmp(&a.count).then(b.last.cmp(&a.last)));
    tallies.into_iter().take(limit).map(|t| t.track).collect()
}

// ------------------------------------------------------------ the week strip

#[derive(Clone, Debug, PartialEq)]
pub struct WeekStats {
    pub seconds: f64,
    pub plays: usize,
    pub change: Option<f64>,
    pub top_artist: Option<String>,
    pub top_track: Option<Track>,
    pub streak: usize,
}

fn local_day(at: i64) -> i64 {
    let lt = LocalTime::at(at);
    (at.div_euclid(1000) + i64::from(lt.offset)).div_euclid(86_400)
}

/// A track of unknown length counts as three and a half minutes.
fn length_of(track: &Track) -> f64 {
    if track.duration > 0.0 {
        track.duration
    } else {
        210.0
    }
}

pub fn week_stats(plays: &[TimedPlay], now: i64) -> WeekStats {
    let week_start = now - 7 * DAY_MS;
    let this_week: Vec<&TimedPlay> = plays
        .iter()
        .filter(|p| p.at > week_start && p.at <= now)
        .collect();
    let last_week: Vec<&TimedPlay> = plays
        .iter()
        .filter(|p| p.at > week_start - 7 * DAY_MS && p.at <= week_start)
        .collect();
    let seconds = this_week.iter().map(|p| length_of(&p.track)).sum::<f64>();
    let before = last_week.iter().map(|p| length_of(&p.track)).sum::<f64>();

    // First-heard order is kept so ties go to whoever was heard first, as on the web.
    let mut artists: Vec<(String, String, usize)> = Vec::new();
    let mut tracks: Vec<(String, Track, usize)> = Vec::new();
    for play in &this_week {
        for name in credited_artists(&play.track.artist) {
            let key = artist_key(&name);
            match artists.iter_mut().find(|(k, _, _)| *k == key) {
                Some((_, _, count)) => *count += 1,
                None => artists.push((key, name, 1)),
            }
        }
        match tracks.iter_mut().find(|(id, _, _)| *id == play.track.id) {
            Some((_, _, count)) => *count += 1,
            None => tracks.push((play.track.id.clone(), play.track.clone(), 1)),
        }
    }
    artists.sort_by_key(|a| std::cmp::Reverse(a.2));
    tracks.sort_by_key(|a| std::cmp::Reverse(a.2));

    let days: HashSet<i64> = plays.iter().map(|p| local_day(p.at)).collect();
    let today = local_day(now);
    let mut day = if days.contains(&today) {
        today
    } else {
        today - 1
    };
    let mut streak = 0;
    while days.contains(&day) {
        streak += 1;
        day -= 1;
    }

    WeekStats {
        seconds,
        plays: this_week.len(),
        change: if before > 0.0 {
            Some((seconds - before) / before)
        } else {
            None
        },
        top_artist: artists.first().map(|(_, name, _)| name.clone()),
        top_track: tracks.first().map(|(_, track, _)| track.clone()),
        streak,
    }
}

/// "45 phút", "3 giờ 20 phút", "2 ngày 4 giờ" (`formatListening` in stats.ts).
pub fn format_listening(seconds: f64) -> String {
    let minutes = (seconds.max(0.0) / 60.0).floor() as i64;
    if minutes < 60 {
        return format!("{minutes} phút");
    }
    let hours = minutes / 60;
    if hours < 24 {
        return if minutes % 60 == 0 {
            format!("{hours} giờ")
        } else {
            format!("{hours} giờ {} phút", minutes % 60)
        };
    }
    let days = hours / 24;
    if hours % 24 == 0 {
        format!("{days} ngày")
    } else {
        format!("{days} ngày {} giờ", hours % 24)
    }
}

// ------------------------------------------------------------- text helpers

/// Everyone credited on a track: "MIN, Trúc Nhân" and "A ft. B" are two artists each.
pub fn credited_artists(credit: &str) -> Vec<String> {
    let mut out = Vec::new();
    for part in credit.split([',', '&']) {
        let mut current = String::new();
        for token in part.split_whitespace() {
            let folded = token.trim_matches('.').to_lowercase();
            if matches!(folded.as_str(), "ft" | "feat" | "x" | "×")
                && token
                    .chars()
                    .all(|c| !c.is_alphanumeric() || c.is_alphabetic())
            {
                if !current.trim().is_empty() {
                    out.push(current.trim().to_owned());
                    current = String::new();
                }
                continue;
            }
            if !current.is_empty() {
                current.push(' ');
            }
            current.push_str(token);
        }
        if !current.trim().is_empty() {
            out.push(current.trim().to_owned());
        }
    }
    out
}

/// Lower-cased with Vietnamese tone and vowel marks removed: "Sơn Tùng" -> "son tung".
/// NFC text is folded by table; combining marks (U+0300..U+036F) are dropped.
pub fn fold_text(text: &str) -> String {
    const A: &str = "àáảãạăằắẳẵặâầấẩẫậäåāạảấầẩẫậắằẳẵặ";
    const E: &str = "èéẻẽẹêềếểễệëēẹẻẽếềểễệ";
    const I: &str = "ìíỉĩịïīìíỉĩị";
    const O: &str = "òóỏõọôồốổỗộơờớởỡọöōọỏốồổỗộớờởỡợ";
    const U: &str = "ùúủũụưừứửữựüūụủứừửữự";
    const Y: &str = "ỳýỷỹỵÿỳýỷỹỵ";
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if ('\u{0300}'..='\u{036f}').contains(&c) {
            continue;
        }
        for lower in c.to_lowercase() {
            if ('\u{0300}'..='\u{036f}').contains(&lower) {
                continue;
            }
            let mapped = if A.contains(lower) {
                'a'
            } else if E.contains(lower) {
                'e'
            } else if I.contains(lower) {
                'i'
            } else if O.contains(lower) {
                'o'
            } else if U.contains(lower) {
                'u'
            } else if Y.contains(lower) {
                'y'
            } else if lower == 'đ' || lower == 'ð' {
                'd'
            } else if lower == 'ñ' {
                'n'
            } else if lower == 'ç' {
                'c'
            } else if lower == 'ş' {
                's'
            } else {
                lower
            };
            out.push(mapped);
        }
    }
    out
}

/// One key per artist however the credit is spelled (`artistKey` in stats.ts).
pub fn artist_key(name: &str) -> String {
    fold_text(name)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether `haystack` contains `needle`, ignoring case and diacritics. An empty needle matches.
pub fn matches_text(haystack: &str, needle: &str) -> bool {
    let folded = fold_text(needle.trim());
    folded.is_empty() || fold_text(haystack).contains(&folded)
}

/// "Chào buổi sáng" and so on, by the listener's clock (`greeting` in mixes.ts).
pub fn greeting(hour: u32) -> &'static str {
    if hour < 5 {
        "Khuya rồi"
    } else if hour < 11 {
        "Chào buổi sáng"
    } else if hour < 14 {
        "Chào buổi trưa"
    } else if hour < 18 {
        "Chào buổi chiều"
    } else {
        "Chào buổi tối"
    }
}

/// The whole list shuffled, as the charts page's "Trộn bài" shuffles it
/// (`shuffleUpcoming(tracks, null)` in the web player queue).
pub fn shuffle_upcoming(tracks: &[Track], seed: u64) -> Vec<Track> {
    let mut state = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
    let mut next = move || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 33) as usize
    };
    let mut copy = tracks.to_vec();
    for index in (1..copy.len()).rev() {
        let other = next() % (index + 1);
        copy.swap(index, other);
    }
    copy
}

/// "Album · 2024", "Danh sách phát · 50 bài" (`collectionLine` in CollectionCard.tsx).
pub fn collection_line(collection: &Collection) -> String {
    let mut parts = vec![if collection.kind == "album" {
        "Album".to_owned()
    } else {
        "Danh sách phát".to_owned()
    }];
    if let Some(year) = collection.year {
        parts.push(year.to_string());
    }
    if let Some(count) = collection.track_count
        && count != 0
    {
        parts.push(format!("{count} bài"));
    }
    if !collection.subtitle.trim().is_empty() {
        parts.push(collection.subtitle.trim().to_owned());
    }
    parts.join(" · ")
}

/// A "#rrggbb" colour (a genre tile's) as a Rune colour, for its lit glow behind glass.
pub fn parse_hex_color(hex: &str) -> Color {
    let digits = hex.strip_prefix('#').unwrap_or(hex);
    if digits.len() != 6 {
        return Color::TRANSPARENT;
    }
    let byte = |at: usize| u8::from_str_radix(&digits[at..at + 2], 16).unwrap_or(0);
    let linear = |v: u8| -> f32 {
        let c = f32::from(v) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    Color {
        r: linear(byte(0)),
        g: linear(byte(2)),
        b: linear(byte(4)),
        a: 1.0,
    }
}

pub fn with_alpha(mut c: Color, a: f32) -> Color {
    c.a = a;
    c
}

// ------------------------------------------------------------------- periods

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Period {
    Year(i32),
    Month { year: i32, month: u32 },
}

impl Period {
    pub fn label(self) -> String {
        match self {
            Period::Year(y) => format!("Năm {y}"),
            Period::Month { month, .. } => format!("Tháng {month}"),
        }
    }
}

fn days_from_civil(y_in: i64, m: u32, d: u32) -> i64 {
    let y_adj = if m <= 2 { y_in - 1 } else { y_in };
    let era = y_adj.div_euclid(400);
    let yoe = y_adj.rem_euclid(400);
    let mp = if m > 2 {
        i64::from(m) - 3
    } else {
        i64::from(m) + 9
    };
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn period_range_ms(period: Period) -> (i64, i64) {
    let (from_y, from_m, to_y, to_m) = match period {
        Period::Year(y) => (i64::from(y), 1, i64::from(y) + 1, 1),
        Period::Month { year, month } => {
            let y = i64::from(year);
            if month == 12 {
                (y, 12, y + 1, 1)
            } else {
                (y, month, y, month + 1)
            }
        }
    };
    let from_days = days_from_civil(from_y, from_m, 1);
    let to_days = days_from_civil(to_y, to_m, 1);
    // The offset at midday of the first day; a change inside the period is ignored.
    let offset_at =
        |days: i64| -> i64 { i64::from(LocalTime::at(days * DAY_MS + DAY_MS / 2).offset) * 1000 };
    (
        from_days * DAY_MS - offset_at(from_days),
        to_days * DAY_MS - offset_at(to_days),
    )
}

/// When the home page offers a Conclude (`concludeSeason` in periods.ts).
pub fn conclude_season(local: LocalTime) -> Option<Period> {
    if local.month == 12 {
        Some(Period::Year(local.year))
    } else if local.month == 1 {
        Some(Period::Year(local.year - 1))
    } else if local.day <= 7 {
        if local.month == 1 {
            Some(Period::Month {
                year: local.year - 1,
                month: 12,
            })
        } else {
            Some(Period::Month {
                year: local.year,
                month: local.month - 1,
            })
        }
    } else {
        None
    }
}

/// The most played tracks of a Conclude period, for the home shelf.
pub fn conclude_tracks(plays: &[TimedPlay], period: Period, limit: usize) -> Vec<Track> {
    let (from, to) = period_range_ms(period);
    let in_period: Vec<TimedPlay> = plays
        .iter()
        .filter(|p| p.at >= from && p.at < to)
        .cloned()
        .collect();
    most_played(&in_period, limit)
}

// ------------------------------------------------------------------ countries

/// A country code in Vietnamese (`Intl.DisplayNames(['vi'], region)` on the web;
/// there is no ICU here, so the codes YouTube Music offers are listed by hand).
pub fn country_name(code: &str) -> String {
    let name = match code.to_ascii_uppercase().as_str() {
        "AE" => "Các Tiểu Vương quốc Ả Rập Thống nhất",
        "AR" => "Argentina",
        "AT" => "Áo",
        "AU" => "Úc",
        "BE" => "Bỉ",
        "BO" => "Bolivia",
        "BR" => "Brazil",
        "CA" => "Canada",
        "CH" => "Thụy Sĩ",
        "CL" => "Chile",
        "CN" => "Trung Quốc",
        "CO" => "Colombia",
        "CR" => "Costa Rica",
        "CZ" => "Séc",
        "DE" => "Đức",
        "DK" => "Đan Mạch",
        "DO" => "Cộng hòa Dominica",
        "EC" => "Ecuador",
        "EE" => "Estonia",
        "EG" => "Ai Cập",
        "ES" => "Tây Ban Nha",
        "FI" => "Phần Lan",
        "FR" => "Pháp",
        "GB" => "Vương quốc Anh",
        "GT" => "Guatemala",
        "HK" => "Hồng Kông",
        "HN" => "Honduras",
        "HU" => "Hungary",
        "ID" => "Indonesia",
        "IE" => "Ireland",
        "IL" => "Israel",
        "IN" => "Ấn Độ",
        "IS" => "Iceland",
        "IT" => "Ý",
        "JP" => "Nhật Bản",
        "KE" => "Kenya",
        "KR" => "Hàn Quốc",
        "LU" => "Luxembourg",
        "MX" => "Mexico",
        "MY" => "Malaysia",
        "NG" => "Nigeria",
        "NI" => "Nicaragua",
        "NL" => "Hà Lan",
        "NO" => "Na Uy",
        "NZ" => "New Zealand",
        "PA" => "Panama",
        "PE" => "Peru",
        "PH" => "Philippines",
        "PL" => "Ba Lan",
        "PT" => "Bồ Đào Nha",
        "PY" => "Paraguay",
        "RO" => "Romania",
        "RS" => "Serbia",
        "RU" => "Nga",
        "SA" => "Ả Rập Xê Út",
        "SE" => "Thụy Điển",
        "SG" => "Singapore",
        "SV" => "El Salvador",
        "TH" => "Thái Lan",
        "TR" => "Thổ Nhĩ Kỳ",
        "TW" => "Đài Loan",
        "TZ" => "Tanzania",
        "UA" => "Ukraine",
        "UG" => "Uganda",
        "US" => "Hoa Kỳ",
        "UY" => "Uruguay",
        "VN" => "Việt Nam",
        "ZA" => "Nam Phi",
        "ZW" => "Zimbabwe",
        _ => return code.to_owned(),
    };
    name.to_owned()
}

/// Country codes sorted by their Vietnamese name, as the web sorts them.
pub fn sorted_countries(countries: &[String]) -> Vec<String> {
    let mut codes = countries.to_vec();
    codes.sort_by(|a, b| {
        fold_text(&country_name(a))
            .cmp(&fold_text(&country_name(b)))
            .then(a.cmp(b))
    });
    codes
}

// ---------------------------------------------------------------------- state

pub struct Browse {
    pub genres: Load<Genres>,
    pub new_releases: Load<Vec<Collection>>,
    /// The home page's further regions, in MORE_REGIONS order.
    pub more: [Load<Chart>; 3],
    /// The charts page's own chart (100 tracks; the page slices it).
    pub chart: Load<Chart>,
    pub chart_region: String,
    pub chart_limit: usize,
    pub chart_filter: TextEdit,
    pub overview: Load<ChartsOverview>,
    pub country: String,
    pub country_open: bool,
    pub personal: Load<Recommendations>,
    pub personal_key: String,
    pub personal_mix: u32,
    pub for_you: Load<Recommendations>,
    pub for_you_key: String,
    /// When the window opened: the greeting and the daily mixes are judged from then.
    pub opened_at_ms: i64,
    genres_w: Latest<Result<Genres, ApiError>>,
    new_w: Latest<Result<Vec<Collection>, ApiError>>,
    more_w: [Latest<Result<Chart, ApiError>>; 3],
    chart_w: Latest<Result<Chart, ApiError>>,
    overview_w: Latest<Result<ChartsOverview, ApiError>>,
    personal_w: Latest<Result<Recommendations, ApiError>>,
    foryou_w: Latest<Result<Recommendations, ApiError>>,
}

impl Default for Browse {
    fn default() -> Self {
        Self {
            genres: Load::Idle,
            new_releases: Load::Idle,
            more: std::array::from_fn(|_| Load::Idle),
            chart: Load::Idle,
            chart_region: "vn".into(),
            chart_limit: 50,
            chart_filter: TextEdit::default(),
            overview: Load::Idle,
            country: "VN".into(),
            country_open: false,
            personal: Load::Idle,
            personal_key: String::new(),
            personal_mix: 0,
            for_you: Load::Idle,
            for_you_key: String::new(),
            opened_at_ms: now_ms(),
            genres_w: Latest::default(),
            new_w: Latest::default(),
            more_w: std::array::from_fn(|_| Latest::default()),
            chart_w: Latest::default(),
            overview_w: Latest::default(),
            personal_w: Latest::default(),
            foryou_w: Latest::default(),
        }
    }
}

impl Browse {
    pub fn setup(&mut self, waker: Waker) {
        self.genres_w.set_waker(waker.clone());
        self.new_w.set_waker(waker.clone());
        for worker in &mut self.more_w {
            worker.set_waker(waker.clone());
        }
        self.chart_w.set_waker(waker.clone());
        self.overview_w.set_waker(waker.clone());
        self.personal_w.set_waker(waker.clone());
        self.foryou_w.set_waker(waker);
    }

    /// Everything both pages show, asked for once at launch.
    pub fn load_all(&mut self, api: &Api) {
        self.load_genres(api);
        self.load_new(api);
        for i in 0..self.more_w.len() {
            self.load_more(api, i);
        }
        self.load_chart(api);
        self.load_overview(api);
    }

    pub fn load_genres(&mut self, api: &Api) {
        self.genres = Load::Loading;
        let api = api.clone();
        self.genres_w.request((), move |()| api.genres());
    }

    pub fn load_new(&mut self, api: &Api) {
        self.new_releases = Load::Loading;
        let api = api.clone();
        self.new_w.request((), move |()| api.new_releases());
    }

    pub fn load_more(&mut self, api: &Api, index: usize) {
        self.more[index] = Load::Loading;
        let region = MORE_REGIONS[index].0.to_owned();
        let api = api.clone();
        self.more_w[index].request((), move |()| api.chart_n(&region, 100));
    }

    pub fn load_chart(&mut self, api: &Api) {
        self.chart = Load::Loading;
        let region = self.chart_region.clone();
        let api = api.clone();
        self.chart_w
            .request((), move |()| api.chart_n(&region, 100));
    }

    pub fn set_chart_region(&mut self, api: &Api, region: &str) {
        if region == self.chart_region && self.chart.ready().is_some() {
            return;
        }
        self.chart_region = region.to_owned();
        self.load_chart(api);
    }

    pub fn load_overview(&mut self, api: &Api) {
        self.overview = Load::Loading;
        let country = self.country.clone();
        let api = api.clone();
        self.overview_w
            .request((), move |()| api.charts_overview(&country));
    }

    pub fn set_country(&mut self, api: &Api, country: &str) {
        self.country = country.to_owned();
        self.country_open = false;
        self.load_overview(api);
    }

    /// "Làm mới": another shuffle of the same taste.
    pub fn refresh_personal(&mut self) {
        self.personal_mix += 1;
    }

    fn ensure_personal(&mut self, api: &Api, t: &Taste) -> bool {
        if !t.present() {
            return false;
        }
        let key = format!("{}|{}", t.signature, self.personal_mix);
        if key == self.personal_key {
            return false;
        }
        self.personal_key = key;
        self.personal = Load::Loading;
        let (seeds, artists, genres, exclude, mix) = (
            t.seeds.clone(),
            t.artists.clone(),
            t.genres.clone(),
            t.exclude.clone(),
            self.personal_mix,
        );
        let api = api.clone();
        self.personal_w.request((), move |()| {
            api.personalized(&seeds, &artists, &genres, &exclude, 20, mix)
        });
        true
    }

    fn ensure_for_you(&mut self, api: &Api, t: &Taste) -> bool {
        let Some(seed) = t.recent.first() else {
            return false;
        };
        if seed.id == self.for_you_key {
            return false;
        }
        self.for_you_key = seed.id.clone();
        self.for_you = Load::Loading;
        let track_id = seed.id.clone();
        let api = api.clone();
        self.foryou_w
            .request((), move |()| api.recommendations(&track_id, 20));
        true
    }
}

/// The playback lists the home and charts pages play from, by key.
pub fn list_for(s: &State, key: &str) -> Option<Vec<Track>> {
    let b = &s.browse;
    match key {
        "charts" => b
            .chart
            .ready()
            .map(|c| c.results.iter().take(b.chart_limit).cloned().collect()),
        "overview-top" => b
            .overview
            .ready()
            .map(|o| o.top.iter().take(20).cloned().collect()),
        "overview-trending" => b.overview.ready().map(|o| o.trending.clone()),
        "personal" => b.personal.ready().map(|r| r.results.clone()),
        "foryou" => b.for_you.ready().map(|r| r.results.clone()),
        "recent" => {
            let t = taste(s);
            (!t.recent.is_empty()).then_some(t.recent)
        }
        "conclude" => {
            let t = taste(s);
            let period = conclude_season(local_now())?;
            let tracks = conclude_tracks(&t.plays, period, 12);
            (!tracks.is_empty()).then_some(tracks)
        }
        _ => {
            let index = MORE_REGIONS
                .iter()
                .position(|(r, _)| matches!(key, k if k == format!("home-{r}")))?;
            b.more[index]
                .ready()
                .map(|c| c.results.iter().take(20).cloned().collect())
        }
    }
}

fn want_tracks(s: &mut State, tracks: &[Track]) {
    let api = s.api.clone();
    for t in tracks {
        s.art.want(&api, t.thumbnail.as_deref(), Size::Thumb);
    }
}

/// Takes what the browse workers finished. True when anything shown changed.
pub fn poll(s: &mut State) -> bool {
    let mut changed = false;
    let t = taste(s);
    let api = s.api.clone();
    changed |= s.browse.ensure_personal(&api, &t);
    changed |= s.browse.ensure_for_you(&api, &t);

    if let Some(result) = s.browse.genres_w.take() {
        s.browse.genres = match result {
            Ok(g) => Load::Ready(g),
            Err(e) => Load::Failed(e.message),
        };
        changed = true;
    }
    if let Some(result) = s.browse.new_w.take() {
        s.browse.new_releases = match result {
            Ok(albums) => {
                let api = s.api.clone();
                for a in albums.iter().take(20) {
                    s.art.want(&api, a.thumbnail.as_deref(), Size::Tile);
                }
                Load::Ready(albums)
            }
            Err(e) => Load::Failed(e.message),
        };
        changed = true;
    }
    for i in 0..s.browse.more_w.len() {
        if let Some(result) = s.browse.more_w[i].take() {
            s.browse.more[i] = match result {
                Ok(chart) => {
                    let api = s.api.clone();
                    for (j, track) in chart.results.iter().enumerate() {
                        s.art.want(
                            &api,
                            track.thumbnail.as_deref(),
                            if j < 20 { Size::Tile } else { Size::Thumb },
                        );
                    }
                    Load::Ready(chart)
                }
                Err(e) => Load::Failed(e.message),
            };
            changed = true;
        }
    }
    if let Some(result) = s.browse.chart_w.take() {
        s.browse.chart = match result {
            Ok(chart) => {
                let api = s.api.clone();
                if let Some(lead) = chart.results.first() {
                    s.art.want(&api, lead.thumbnail.as_deref(), Size::Cover);
                }
                for track in &chart.results {
                    s.art.want(&api, track.thumbnail.as_deref(), Size::Thumb);
                }
                Load::Ready(chart)
            }
            Err(e) => Load::Failed(e.message),
        };
        changed = true;
    }
    if let Some(result) = s.browse.overview_w.take() {
        s.browse.overview = match result {
            Ok(overview) => {
                let api = s.api.clone();
                for track in overview.top.iter().chain(overview.trending.iter()) {
                    s.art.want(&api, track.thumbnail.as_deref(), Size::Thumb);
                }
                for artist in &overview.artists {
                    s.art.want(&api, artist.thumbnail.as_deref(), Size::Tile);
                }
                for playlist in &overview.playlists {
                    s.art.want(&api, playlist.thumbnail.as_deref(), Size::Tile);
                }
                Load::Ready(overview)
            }
            Err(e) => Load::Failed(e.message),
        };
        changed = true;
    }
    if let Some(result) = s.browse.personal_w.take() {
        s.browse.personal = match result {
            Ok(r) => {
                want_tracks(s, &r.results);
                Load::Ready(r)
            }
            Err(e) => Load::Failed(e.message),
        };
        changed = true;
    }
    if let Some(result) = s.browse.foryou_w.take() {
        s.browse.for_you = match result {
            Ok(r) => {
                want_tracks(s, &r.results);
                Load::Ready(r)
            }
            Err(e) => Load::Failed(e.message),
        };
        changed = true;
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: &str, artist: &str, duration: f64) -> Track {
        Track {
            id: id.to_owned(),
            title: format!("Bài {id}"),
            artist: artist.to_owned(),
            duration,
            ..Track::default()
        }
    }

    fn stat(id: &str, count: u32, days_ago: i64, artist: &str) -> PlayStat {
        PlayStat {
            track: track(id, artist, 200.0),
            count,
            first_played_at: NOW - 90 * DAY_MS,
            last_played_at: NOW - days_ago * DAY_MS,
        }
    }

    const NOW: i64 = 19_800_000_000_000;

    #[test]
    fn shuffles_the_same_within_a_day_and_differently_the_next() {
        let items: Vec<i32> = (0..20).collect();
        assert_eq!(
            daily_shuffle(&items, NOW, 0),
            daily_shuffle(&items, NOW + 60_000, 0)
        );
        assert_ne!(
            daily_shuffle(&items, NOW, 0),
            daily_shuffle(&items, NOW + DAY_MS, 0)
        );
        let mut sorted = daily_shuffle(&items, NOW, 0);
        sorted.sort_unstable();
        assert_eq!(sorted, items);
    }

    #[test]
    fn recent_plays_repeat_and_old_ones_throw_back() {
        let stats = vec![
            stat("a", 9, 1, "Đen"),
            stat("b", 2, 3, "Đen"),
            stat("c", 1, 1, "Đen"),
            stat("d", 6, 60, "Đen"),
        ];
        let repeated = on_repeat(&stats, NOW, 40);
        let repeat: Vec<&str> = repeated.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(repeat, ["a", "b"]);
        let old = throwback(&stats, NOW, 40);
        let back: Vec<&str> = old.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(back, ["d"]);
    }

    #[test]
    fn favourite_artists_rank_by_plays_with_the_best_track_as_seed() {
        let stats = vec![
            stat("a", 5, 1, "Đen, JustaTee"),
            stat("b", 2, 1, "MIN"),
            stat("c", 4, 2, "MIN"),
        ];
        let artists = favourite_artists(&stats, 2);
        let names: Vec<&str> = artists.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["MIN", "Đen"]);
        assert_eq!(artists[0].seed.id, "c");
    }

    #[test]
    fn only_full_enough_mixes_are_offered() {
        let favorites: Vec<Track> = ["a", "b", "c"]
            .iter()
            .map(|id| track(id, "X", 100.0))
            .collect();
        assert!(mix_cards(&favorites, &[], &[], NOW).is_empty());
        let mut four = favorites.clone();
        four.push(track("d", "X", 100.0));
        let cards = mix_cards(&four, &[], &[track("s", "X", 100.0)], NOW);
        let ids: Vec<&str> = cards.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["discover", "favorites"]);
        assert_eq!(cards[0].title, "Mix khám phá");
    }

    #[test]
    fn the_week_adds_up_and_counts_the_streak() {
        let plays = vec![
            TimedPlay {
                track: track("a", "Đen, MIN", 300.0),
                at: NOW - 60_000,
            },
            TimedPlay {
                track: track("a", "Đen, MIN", 300.0),
                at: NOW - DAY_MS,
            },
            TimedPlay {
                track: track("b", "MIN", 0.0),
                at: NOW - 2 * DAY_MS,
            },
            TimedPlay {
                track: track("c", "Vũ", 120.0),
                at: NOW - 9 * DAY_MS,
            },
        ];
        let week = week_stats(&plays, NOW);
        assert_eq!(week.plays, 3);
        assert_eq!(week.seconds, 810.0);
        assert_eq!(week.change, Some((810.0 - 120.0) / 120.0));
        assert_eq!(week.top_artist.as_deref(), Some("MIN"));
        assert_eq!(week.top_track.as_ref().map(|t| t.id.as_str()), Some("a"));
        assert_eq!(week.streak, 3);
    }

    #[test]
    fn a_streak_ended_yesterday_still_counts() {
        let plays = vec![TimedPlay {
            track: track("a", "Đen", 200.0),
            at: NOW - DAY_MS,
        }];
        assert_eq!(week_stats(&plays, NOW).streak, 1);
        let empty = week_stats(&[], NOW);
        assert_eq!(empty.streak, 0);
        assert_eq!(empty.change, None);
        assert_eq!(empty.top_artist, None);
    }

    #[test]
    fn listening_time_reads_like_the_web() {
        assert_eq!(format_listening(45.0 * 60.0), "45 phút");
        assert_eq!(format_listening(3.0 * 3600.0), "3 giờ");
        assert_eq!(
            format_listening(3.0 * 3600.0 + 20.0 * 60.0),
            "3 giờ 20 phút"
        );
        assert_eq!(format_listening(26.0 * 3600.0), "1 ngày 2 giờ");
    }

    #[test]
    fn kept_mixes_survive_only_their_day() {
        let raw = r#"{"day":20425,"mixes":{"discover":[{"id":"a","title":"Bài a"},{"id":"b","title":"Bài b"}]}}"#;
        let kept = parse_kept(Some(raw), 20425);
        let ids: Vec<&str> = kept["discover"].iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["a", "b"]);
        assert!(parse_kept(Some(raw), 20424).is_empty());
        assert!(parse_kept(Some("not json"), 1).is_empty());
        assert!(parse_kept(None, 1).is_empty());
        let damaged = r#"{"day":1,"mixes":{"discover":[{"id":3}],"repeat":[],"ok":[{"id":"c","title":"Bài c"}]}}"#;
        let kept_damaged = parse_kept(Some(damaged), 1);
        let keys: Vec<&String> = kept_damaged.keys().collect();
        assert_eq!(keys, [&"ok".to_owned()]);
    }

    #[test]
    fn text_matches_without_tones() {
        assert!(matches_text("Sơn Tùng M-TP", "son tung"));
        assert!(matches_text("Đen", "den"));
        assert!(matches_text("anything", ""));
        assert!(!matches_text("Đen", "min"));
        assert_eq!(fold_text("ĐẶNG"), "dang");
        assert_eq!(artist_key("  Sơn   Tùng "), "son tung");
    }

    #[test]
    fn credits_split_into_artists() {
        assert_eq!(credited_artists("Đen, JustaTee"), ["Đen", "JustaTee"]);
        assert_eq!(credited_artists("MIN ft. Trúc Nhân"), ["MIN", "Trúc Nhân"]);
        assert_eq!(credited_artists("A x B"), ["A", "B"]);
        assert_eq!(credited_artists(""), Vec::<String>::new());
    }

    #[test]
    fn the_greeting_follows_the_hour_and_countries_read_in_vietnamese() {
        assert_eq!(greeting(7), "Chào buổi sáng");
        assert_eq!(greeting(21), "Chào buổi tối");
        assert_eq!(greeting(2), "Khuya rồi");
        assert_eq!(country_name("VN"), "Việt Nam");
        assert_eq!(country_name("US"), "Hoa Kỳ");
        assert_eq!(country_name("ZZ"), "ZZ");
        let sorted = sorted_countries(&["US".into(), "VN".into(), "DE".into()]);
        assert_eq!(sorted, ["DE", "US", "VN"]);
    }

    #[test]
    fn shuffling_for_the_charts_keeps_every_track() {
        let tracks: Vec<Track> = (0..10).map(|i| track(&i.to_string(), "X", 100.0)).collect();
        let shuffled = shuffle_upcoming(&tracks, 42);
        assert_eq!(shuffled.len(), tracks.len());
        let mut ids: Vec<&str> = shuffled.iter().map(|t| t.id.as_str()).collect();
        ids.sort_unstable();
        assert_eq!(ids.len(), 10);
        assert_eq!(shuffle_upcoming(&tracks, 42), shuffled);
    }

    #[test]
    fn collection_lines_read_like_the_web() {
        let album = Collection {
            kind: "album".into(),
            year: Some(2024),
            ..Collection::default()
        };
        assert_eq!(collection_line(&album), "Album · 2024");
        let list = Collection {
            kind: "playlist".into(),
            track_count: Some(50),
            subtitle: "YouTube Charts".into(),
            ..Collection::default()
        };
        assert_eq!(
            collection_line(&list),
            "Danh sách phát · 50 bài · YouTube Charts"
        );
        let describe = describe_taste(
            &["Đen".into(), "Sơn Tùng M-TP".into(), "MIN".into()],
            &["V-Pop".into(), "Rap / Hip-Hop".into()],
        );
        assert_eq!(describe, "Đen, Sơn Tùng M-TP · Rap / Hip-Hop");
    }

    #[test]
    fn seasons_match_the_web_rule() {
        // LocalTime is non-exhaustive to build, so fabricate instants at +07:00.
        let at = |y: i64, m: u32, d: u32| {
            LocalTime::at_offset(
                days_from_civil(y, m, d) * DAY_MS + 9 * 3_600_000 - 25_200_000,
                7 * 3600,
            )
        };
        assert_eq!(conclude_season(at(2026, 12, 10)), Some(Period::Year(2026)));
        assert_eq!(conclude_season(at(2026, 1, 3)), Some(Period::Year(2025)));
        assert_eq!(
            conclude_season(at(2026, 6, 5)),
            Some(Period::Month {
                year: 2026,
                month: 5
            })
        );
        assert_eq!(conclude_season(at(2026, 6, 20)), None);
    }

    #[test]
    fn hex_colours_become_rune_colours() {
        let c = parse_hex_color("#337dff");
        assert!(c.b > c.r && c.r > 0.0);
        assert_eq!(parse_hex_color("nope"), Color::TRANSPARENT);
        assert_eq!(with_alpha(c, 0.5).a, 0.5);
    }
}
