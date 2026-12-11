//! Musify Conclude: a month or a year of listening, in numbers
//! (`apps/web/src/features/conclude/report.ts`). Pure.
//!
//! Built from timed plays: the device's play log, or the server's record of a signed-in
//! listener's plays, which covers every device. Days and hours are local time: a play at 1 a.m.
//! belongs to the night it was heard in, not to the UTC day before.

use std::collections::{HashMap, HashSet};

use super::periods::{self, Period, Zone};
use crate::api::Track;
use crate::browse::{artist_key, credited_artists, days_from_civil, fold_text};
pub use crate::library::play_log::LoggedPlay as Play;

/// Tracks and artists listed (`TOP_COUNT`).
pub const TOP_COUNT: usize = 5;
/// Below this many plays a persona says more about chance than about the listener.
pub const PERSONA_MIN_PLAYS: u64 = 10;
/// A pause longer than this between one track ending and the next starting ends a session.
pub const SESSION_GAP_MS: i64 = 20 * 60 * 1000;
/// Fewer plays of one track in a day than this is not "on repeat".
pub const REPEAT_MIN_PLAYS: u64 = 3;
/// Plays of unknown length count as this long when telling sessions apart.
const ASSUMED_SECONDS: f64 = 180.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DayPartId {
    Morning,
    Afternoon,
    Evening,
    Night,
}

impl DayPartId {
    const ALL: [DayPartId; 4] = [
        DayPartId::Morning,
        DayPartId::Afternoon,
        DayPartId::Evening,
        DayPartId::Night,
    ];

    fn label(self) -> &'static str {
        match self {
            DayPartId::Morning => "Buổi sáng",
            DayPartId::Afternoon => "Buổi chiều",
            DayPartId::Evening => "Buổi tối",
            DayPartId::Night => "Đêm khuya",
        }
    }

    fn range(self) -> &'static str {
        match self {
            DayPartId::Morning => "5h – 11h",
            DayPartId::Afternoon => "11h – 17h",
            DayPartId::Evening => "17h – 22h",
            DayPartId::Night => "22h – 5h",
        }
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|id| *id == self).unwrap_or(0)
    }
}

pub fn day_part_of(hour: u32) -> DayPartId {
    match hour {
        5..=10 => DayPartId::Morning,
        11..=16 => DayPartId::Afternoon,
        17..=21 => DayPartId::Evening,
        _ => DayPartId::Night,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DayPart {
    pub id: DayPartId,
    pub label: &'static str,
    pub range: &'static str,
    pub plays: u64,
    /// Whole percent of the period's plays.
    pub share: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrackRank {
    pub track: Track,
    pub plays: u64,
    pub seconds: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ArtistRank {
    pub name: String,
    pub plays: u64,
    pub seconds: f64,
    /// The picture of their most played track; there are no artist photos in a play.
    pub thumbnail: Option<String>,
    pub top_track: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Trait {
    pub label: &'static str,
    /// 0–99.
    pub value: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Persona {
    pub id: &'static str,
    pub name: &'static str,
    pub subtitle: &'static str,
    pub description: &'static str,
    /// Two colours the persona's art is drawn in, as `#rrggbb`.
    pub colors: [&'static str; 2],
    pub traits: Vec<Trait>,
}

/// A stretch of plays with no long pause between them.
#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    pub start: i64,
    pub seconds: f64,
    pub plays: u64,
}

/// One track played again and again on one day.
#[derive(Clone, Debug, PartialEq)]
pub struct Repeat {
    pub track: Track,
    pub plays: u64,
    /// `YYYY-MM-DD`.
    pub date: String,
}

/// What came before the period: which tracks and artists (by key) were already heard.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Earlier {
    pub tracks: HashSet<String>,
    pub artists: HashSet<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Previous {
    pub plays: u64,
    pub seconds: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub period: Period,
    pub plays: u64,
    /// Plays multiplied by track length; tracks of unknown length add nothing.
    pub seconds: f64,
    pub tracks: usize,
    pub artists: usize,
    pub active_days: usize,
    pub longest_streak: usize,
    pub first_play_at: Option<i64>,
    pub top_tracks: Vec<TrackRank>,
    pub top_artists: Vec<ArtistRank>,
    /// Plays per hour of the day, 0–23.
    pub hours: Vec<u64>,
    /// Plays per month of the year (January first), or per day of the month.
    pub timeline: Vec<u64>,
    /// Plays per weekday, Monday first; `None` for a report that was not built from plays.
    pub weekdays: Option<Vec<u64>>,
    pub day_parts: Vec<DayPart>,
    pub peak_part: Option<DayPart>,
    /// The busiest day, as `YYYY-MM-DD`, and its plays.
    pub peak_day: Option<(String, u64)>,
    /// 1–12, and its plays; a year only.
    pub peak_month: Option<(u32, u64)>,
    /// Tracks and artists heard for the first time in this period.
    pub discoveries: Option<Discoveries>,
    /// The period before, to compare with; `None` when it had no plays.
    pub previous: Option<Previous>,
    /// The first and the last play of the period.
    pub opener: Option<Play>,
    pub closer: Option<Play>,
    pub longest_session: Option<Session>,
    pub on_repeat: Option<Repeat>,
    pub persona: Persona,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Discoveries {
    pub tracks: usize,
    pub artists: usize,
}

/// JavaScript's `Math.round`: halves go up, as they do for a negative change too.
pub fn js_round(value: f64) -> f64 {
    (value + 0.5).floor()
}

/// The local calendar day of a moment, as `YYYY-MM-DD` (`dayKey`).
pub fn day_key(at: i64, zone: Zone) -> String {
    let local = zone.at(at);
    format!("{:04}-{:02}-{:02}", local.year, local.month, local.day)
}

fn day_number(key: &str) -> i64 {
    let mut parts = key.split('-').map(|p| p.parse::<i64>().unwrap_or(0));
    let (year, month, day) = (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(1),
        parts.next().unwrap_or(1),
    );
    days_from_civil(year, month as u32, day as u32)
}

/// The most days in a row with at least one play (`longestStreak`).
pub fn longest_streak<'a>(days: impl IntoIterator<Item = &'a str>) -> usize {
    let mut numbers: Vec<i64> = days
        .into_iter()
        .map(day_number)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    numbers.sort_unstable();
    let (mut best, mut run, mut previous) = (0, 0, None::<i64>);
    for day in numbers {
        run = if previous.is_some_and(|p| day == p + 1) {
            run + 1
        } else {
            1
        };
        best = best.max(run);
        previous = Some(day);
    }
    best
}

/// Days in a period's month; twelve months for a year (`timelineLength`).
pub fn timeline_length(period: Period) -> usize {
    match period {
        Period::Year(_) => 12,
        Period::Month { year, month } => periods::days_in_month(year, month) as usize,
    }
}

fn clamp(value: f64, low: f64, high: f64) -> u32 {
    js_round(value).max(low).min(high) as u32
}

/// Who the listening says you are. Thresholds and words are the old app's; the first rule that
/// fits wins, in this order (`personaFor`).
pub fn persona_for(
    plays: u64,
    tracks: usize,
    artists: usize,
    top_track_plays: u64,
    day_parts: &[DayPart],
) -> Persona {
    let share = |id: DayPartId| {
        day_parts
            .iter()
            .find(|part| part.id == id)
            .map_or(0.0, |part| f64::from(part.share))
    };
    let (night, morning, evening) = (
        share(DayPartId::Night),
        share(DayPartId::Morning),
        share(DayPartId::Evening),
    );
    let discovery = if plays > 0 {
        tracks as f64 / plays as f64
    } else {
        0.5
    };
    let loyalty = if plays > 0 {
        top_track_plays as f64 / plays as f64
    } else {
        0.1
    };
    let loyalty_score = clamp(loyalty * 260.0 + 20.0, 18.0, 99.0);
    let discovery_score = clamp(discovery * 115.0 + 12.0, 18.0, 99.0);
    let vibe_score = clamp(night.max(evening).max(morning) * 1.15 + 18.0, 20.0, 99.0);
    let t = |label: &'static str, value: u32| Trait { label, value };

    if night >= 34.0 {
        return Persona {
            id: "midnight-dreamer",
            name: "Kẻ Mộng Mơ Đêm Khuya",
            subtitle: "Giai điệu lên ngôi khi thành phố chìm vào tĩnh lặng",
            description: "Bạn tìm thấy sự đồng cảm sâu sắc nhất trong những bản nhạc lúc đêm muộn, khi mọi âm thanh đều trở nên trong trẻo và chạm tới cảm xúc.",
            colors: ["#818cf8", "#f472b6"],
            traits: vec![
                t("Nhịp đêm khuya", clamp(night + 32.0, 45.0, 99.0)),
                t("Độ trung thành", loyalty_score),
                t("Độ khám phá", discovery_score),
            ],
        };
    }
    if loyalty >= 0.14 || top_track_plays >= 18 {
        return Persona {
            id: "replay-devotee",
            name: "Tín Đồ Replay",
            subtitle: "Khi đã chạm đúng tần số, một bài hát là cả thế giới",
            description: "Bạn không chạy theo số lượng mà gắn bó sâu đậm với những giai điệu thực sự khiến tim mình rung động — nghe đi nghe lại vẫn nguyên vẹn cảm xúc.",
            colors: ["#fb7185", "#f59e0b"],
            traits: vec![
                t("Độ trung thành", loyalty_score.max(76)),
                t("Độ khám phá", discovery_score),
                t("Độ cháy giai điệu", vibe_score),
            ],
        };
    }
    if discovery >= 0.62 || artists >= 28 {
        return Persona {
            id: "sonic-explorer",
            name: "Nhà Thám Hiểm Giai Điệu",
            subtitle: "Luôn mở rộng chân trời với hàng loạt sắc màu âm nhạc mới",
            description: "Danh sách nghe của bạn là một tấm bản đồ đa sắc — từ nghệ sĩ quen thuộc đến những khám phá bất ngờ không trùng lặp.",
            colors: ["#2dd4bf", "#38bdf8"],
            traits: vec![
                t("Độ khám phá", discovery_score.max(78)),
                t("Đa dạng nghệ sĩ", clamp(artists as f64 * 2.0, 55.0, 99.0)),
                t("Độ trung thành", loyalty_score),
            ],
        };
    }
    if morning >= 34.0 {
        return Persona {
            id: "dawn-alchemist",
            name: "Người Đánh Thức Bình Minh",
            subtitle: "Nạp năng lượng mỗi sớm mai bằng những giai điệu tươi mới",
            description: "Âm nhạc là tách cà phê đầu ngày của bạn — khởi động nhịp sống rạng rỡ và giữ tinh thần hứng khởi suốt buổi sáng.",
            colors: ["#f59e0b", "#fb923c"],
            traits: vec![
                t("Năng lượng sáng", clamp(morning + 34.0, 58.0, 99.0)),
                t("Độ khám phá", discovery_score),
                t("Độ trung thành", loyalty_score),
            ],
        };
    }
    if evening >= 34.0 {
        return Persona {
            id: "twilight-curator",
            name: "Người Giữ Nhịp Hoàng Hôn",
            subtitle: "Thả trôi mệt mỏi sau ngày dài trong không gian âm nhạc riêng",
            description: "Khung giờ chiều muộn và tối là khoảng lặng vàng để bạn cân bằng lại năng lượng với những giai điệu tinh tế nhất.",
            colors: ["#c084fc", "#fb7185"],
            traits: vec![
                t("Cảm xúc hoàng hôn", clamp(evening + 32.0, 58.0, 99.0)),
                t("Độ trung thành", loyalty_score),
                t("Độ khám phá", discovery_score),
            ],
        };
    }
    Persona {
        id: "harmonic-soul",
        name: "Tâm Hồn Đồng Điệu",
        subtitle: "Nhịp nghe hài hòa giữa khám phá mới mẻ và những bài tủ thân quen",
        description: "Bạn biết cách thưởng thức âm nhạc một cách cân bằng suốt cả ngày — luôn có một giai điệu vừa vặn cho từng khoảnh khắc.",
        colors: ["#38bdf8", "#a78bfa"],
        traits: vec![
            t("Độ cân bằng", 92),
            t("Độ khám phá", discovery_score),
            t("Độ trung thành", loyalty_score),
        ],
    }
}

/// The parts of the day with their plays and whole-percent shares of `total`.
pub fn shares_of(counts: [u64; 4], total: u64) -> Vec<DayPart> {
    DayPartId::ALL
        .iter()
        .map(|&id| {
            let plays = counts[id.index()];
            DayPart {
                id,
                label: id.label(),
                range: id.range(),
                plays,
                share: if total > 0 {
                    js_round(plays as f64 / total as f64 * 100.0) as u32
                } else {
                    0
                },
            }
        })
        .collect()
}

/// The part of the day with the most plays; the earlier one on a tie.
pub fn busiest(parts: &[DayPart]) -> Option<DayPart> {
    let mut best: Option<&DayPart> = None;
    for part in parts {
        if part.plays > 0 && best.is_none_or(|b| part.plays > b.plays) {
            best = Some(part);
        }
    }
    best.cloned()
}

/// The first index holding the largest count above zero; `None` when all are zero.
fn peak_index(counts: &[u64]) -> Option<usize> {
    let mut best: Option<usize> = None;
    for (index, &count) in counts.iter().enumerate() {
        if count > 0 && best.is_none_or(|b| count > counts[b]) {
            best = Some(index);
        }
    }
    best
}

/// The names of one artist as the credits wrote them, the most heard shown, accents winning a
/// tie (`Spellings`).
#[derive(Default)]
struct Spellings(Vec<(String, u64)>);

impl Spellings {
    fn add(&mut self, name: &str, plays: u64) {
        match self.0.iter_mut().find(|(n, _)| n == name) {
            Some((_, count)) => *count += plays,
            None => self.0.push((name.to_owned(), plays)),
        }
    }

    /// Letters outside printable ASCII: accents and đ.
    fn accents(name: &str) -> usize {
        name.chars().filter(|c| !(' '..='~').contains(c)).count()
    }

    fn best(&self) -> String {
        let mut best: Option<&(String, u64)> = None;
        for spelling in &self.0 {
            let better = best.is_none_or(|(name, count)| {
                spelling.1 > *count
                    || (spelling.1 == *count && Self::accents(&spelling.0) > Self::accents(name))
            });
            if better {
                best = Some(spelling);
            }
        }
        best.map(|(n, _)| n.clone()).unwrap_or_default()
    }
}

struct HeardTrack {
    id: String,
    title: String,
    thumbnail: Option<String>,
    plays: u64,
}

#[derive(Default)]
struct ArtistTally {
    spellings: Spellings,
    plays: u64,
    seconds: f64,
    by_track: Vec<HeardTrack>,
}

/// What was heard before a moment, from the plays themselves (`earlierFrom`).
pub fn earlier_from(plays: &[Play], before: i64) -> Earlier {
    let mut earlier = Earlier::default();
    for play in plays.iter().filter(|p| p.at < before) {
        earlier.tracks.insert(play.track.id.clone());
        for name in credited_artists(&play.track.artist) {
            earlier.artists.insert(artist_key(&name));
        }
    }
    earlier
}

fn length_of(track: &Track) -> f64 {
    if track.duration.is_finite() && track.duration > 0.0 {
        track.duration
    } else {
        0.0
    }
}

/// The longest run of plays without a long pause, in time order (`longestSession`).
pub fn longest_session<'a>(sorted: impl IntoIterator<Item = &'a Play>) -> Option<Session> {
    let mut best: Option<Session> = None;
    let mut current: Option<Session> = None;
    let mut ends_at = 0_i64;
    for Play { track, at } in sorted {
        let length = length_of(track);
        match current.as_mut() {
            Some(run) if at - ends_at <= SESSION_GAP_MS => {
                run.seconds += length;
                run.plays += 1;
            }
            _ => {
                current = Some(Session {
                    start: *at,
                    seconds: length,
                    plays: 1,
                });
            }
        }
        let played = if length > 0.0 {
            length
        } else {
            ASSUMED_SECONDS
        };
        ends_at = ends_at.max(at + (played * 1000.0) as i64);
        if let Some(run) = &current
            && best.as_ref().is_none_or(|b| run.seconds > b.seconds)
        {
            best = Some(run.clone());
        }
    }
    best.filter(|b| b.plays > 1)
}

/// Orders names as a Vietnamese reader would: accents set aside, then as written.
fn by_name(a: &str, b: &str) -> std::cmp::Ordering {
    fold_text(a).cmp(&fold_text(b)).then_with(|| a.cmp(b))
}

/// The period's numbers. `plays` may hold more than the period (the device's whole log): what
/// came before tells discoveries and the period before apart. Pass `earlier` when the plays
/// given do not reach back to the beginning (`buildReport`).
pub fn build_report(
    plays: &[Play],
    period: Period,
    earlier: Option<&Earlier>,
    zone: Zone,
) -> Report {
    let (from, _) = periods::range(period, zone);
    let mut chosen: Vec<&Play> = plays
        .iter()
        .filter(|p| periods::in_period(p.at, period, zone))
        .collect();
    // Stable, as the web's sort is: plays of one moment stay in the order they came.
    chosen.sort_by_key(|p| p.at);
    let made;
    let before = match earlier {
        Some(e) => e,
        None => {
            made = earlier_from(plays, from);
            &made
        }
    };
    let last = periods::previous(period);
    let previous_plays: Vec<&Play> = plays
        .iter()
        .filter(|p| periods::in_period(p.at, last, zone))
        .collect();

    // First-seen order is kept, so ties go to whoever was heard first, as on the web.
    let mut by_track: Vec<(TrackRank, i64)> = Vec::new();
    let mut track_at: HashMap<String, usize> = HashMap::new();
    let mut by_artist: Vec<ArtistTally> = Vec::new();
    let mut artist_at: HashMap<String, usize> = HashMap::new();
    let mut by_day: HashMap<String, u64> = HashMap::new();
    let mut by_day_track: Vec<Repeat> = Vec::new();
    let mut day_track_at: HashMap<(String, String), usize> = HashMap::new();
    let mut hours = vec![0_u64; 24];
    let mut timeline = vec![0_u64; timeline_length(period)];
    let mut weekdays = vec![0_u64; 7];
    let mut parts = [0_u64; 4];
    let mut new_tracks: HashSet<&str> = HashSet::new();
    let mut new_artists: HashSet<String> = HashSet::new();
    let mut seconds = 0.0;

    for Play { track, at } in chosen.iter().map(|p| &**p) {
        let length = length_of(track);
        seconds += length;
        let local = zone.at(*at);
        hours[local.hour as usize] += 1;
        let slot = match period {
            Period::Year(_) => local.month as usize - 1,
            Period::Month { .. } => local.day as usize - 1,
        };
        if let Some(count) = timeline.get_mut(slot) {
            *count += 1;
        }
        weekdays[periods::weekday(zone.day_number(*at))] += 1;
        parts[day_part_of(local.hour).index()] += 1;
        let day = day_key(*at, zone);
        *by_day.entry(day.clone()).or_default() += 1;
        if !before.tracks.contains(&track.id) {
            new_tracks.insert(&track.id);
        }

        match day_track_at.get(&(day.clone(), track.id.clone())) {
            Some(&i) => {
                by_day_track[i].plays += 1;
                by_day_track[i].track = track.clone();
            }
            None => {
                day_track_at.insert((day.clone(), track.id.clone()), by_day_track.len());
                by_day_track.push(Repeat {
                    track: track.clone(),
                    plays: 1,
                    date: day,
                });
            }
        }

        match track_at.get(&track.id) {
            Some(&i) => {
                let (known, last_at) = &mut by_track[i];
                known.plays += 1;
                known.seconds += length;
                // The latest name and picture win: titles get corrected, artwork improves.
                if *at >= *last_at {
                    known.track = track.clone();
                    *last_at = *at;
                }
            }
            None => {
                track_at.insert(track.id.clone(), by_track.len());
                by_track.push((
                    TrackRank {
                        track: track.clone(),
                        plays: 1,
                        seconds: length,
                    },
                    *at,
                ));
            }
        }

        for name in credited_artists(&track.artist) {
            let key = artist_key(&name);
            if !before.artists.contains(&key) {
                new_artists.insert(key.clone());
            }
            let i = *artist_at.entry(key).or_insert_with(|| {
                by_artist.push(ArtistTally::default());
                by_artist.len() - 1
            });
            let tally = &mut by_artist[i];
            tally.plays += 1;
            tally.seconds += length;
            tally.spellings.add(&name, 1);
            match tally.by_track.iter_mut().find(|h| h.id == track.id) {
                Some(heard) => heard.plays += 1,
                None => tally.by_track.push(HeardTrack {
                    id: track.id.clone(),
                    title: track.title.clone(),
                    thumbnail: track.thumbnail.clone(),
                    plays: 1,
                }),
            }
        }
    }

    let mut ranked: Vec<TrackRank> = by_track.into_iter().map(|(rank, _)| rank).collect();
    let distinct_tracks = ranked.len();
    ranked.sort_by(|a, b| {
        b.plays
            .cmp(&a.plays)
            .then(b.seconds.total_cmp(&a.seconds))
            .then_with(|| by_name(&a.track.title, &b.track.title))
    });
    ranked.truncate(TOP_COUNT);
    let top_tracks = ranked;

    let distinct_artists = by_artist.len();
    let mut named: Vec<(String, ArtistTally)> = by_artist
        .into_iter()
        .map(|tally| (tally.spellings.best(), tally))
        .collect();
    named.sort_by(|(a_name, a), (b_name, b)| {
        b.plays
            .cmp(&a.plays)
            .then(b.seconds.total_cmp(&a.seconds))
            .then_with(|| by_name(a_name, b_name))
    });
    let top_artists: Vec<ArtistRank> = named
        .into_iter()
        .take(TOP_COUNT)
        .map(|(name, tally)| {
            // The first of the most played, as a stable sort by plays leaves it.
            let mut favourite: Option<&HeardTrack> = None;
            for heard in &tally.by_track {
                if favourite.is_none_or(|f| heard.plays > f.plays) {
                    favourite = Some(heard);
                }
            }
            ArtistRank {
                name,
                plays: tally.plays,
                seconds: tally.seconds,
                thumbnail: favourite.and_then(|f| f.thumbnail.clone()),
                top_track: favourite.map(|f| f.title.clone()),
            }
        })
        .collect();

    let mut peak_day: Option<(String, u64)> = None;
    for (date, &count) in &by_day {
        let beats = peak_day
            .as_ref()
            .is_none_or(|(d, c)| count > *c || (count == *c && date < d));
        if beats {
            peak_day = Some((date.clone(), count));
        }
    }
    let mut on_repeat: Option<&Repeat> = None;
    for repeat in &by_day_track {
        if repeat.plays >= REPEAT_MIN_PLAYS && on_repeat.is_none_or(|r| repeat.plays > r.plays) {
            on_repeat = Some(repeat);
        }
    }
    let peak_month = match period {
        Period::Year(_) => peak_index(&timeline).map(|i| (i as u32 + 1, timeline[i])),
        Period::Month { .. } => None,
    };
    let total = chosen.len() as u64;
    let day_parts = shares_of(parts, total);
    let top_track_plays = top_tracks.first().map_or(0, |t| t.plays);
    let persona = persona_for(
        total,
        distinct_tracks,
        distinct_artists,
        top_track_plays,
        &day_parts,
    );
    let streak = longest_streak(by_day.keys().map(String::as_str));
    let previous = (!previous_plays.is_empty()).then(|| Previous {
        plays: previous_plays.len() as u64,
        seconds: previous_plays.iter().map(|p| length_of(&p.track)).sum(),
    });

    Report {
        period,
        plays: total,
        seconds,
        tracks: distinct_tracks,
        artists: distinct_artists,
        active_days: by_day.len(),
        longest_streak: streak,
        first_play_at: chosen.first().map(|p| p.at),
        top_tracks,
        top_artists,
        hours,
        timeline,
        weekdays: Some(weekdays),
        peak_part: busiest(&day_parts),
        day_parts,
        peak_day,
        peak_month,
        discoveries: Some(Discoveries {
            tracks: new_tracks.len(),
            artists: new_artists.len(),
        }),
        previous,
        opener: chosen.first().map(|p| (*p).clone()),
        closer: if chosen.len() > 1 {
            chosen.last().map(|p| (*p).clone())
        } else {
            None
        },
        longest_session: longest_session(chosen.iter().copied()),
        on_repeat: on_repeat.cloned(),
        persona,
    }
}

/// Percent change from the period before, rounded; `None` when there is nothing to compare
/// (`changeFrom`).
pub fn change_from(now: f64, before: Option<f64>) -> Option<i64> {
    let before = before.filter(|b| *b != 0.0)?;
    Some(js_round((now - before) / before * 100.0) as i64)
}

/// "45 phút", "3 giờ 20 phút", "2 giờ": a duration in the story's words (`duration` in
/// Slides.tsx).
pub fn duration_words(seconds: f64) -> String {
    let minutes = js_round(seconds / 60.0) as i64;
    if minutes < 60 {
        return format!("{minutes} phút");
    }
    let (hours, rest) = (minutes / 60, minutes % 60);
    if rest > 0 {
        format!("{hours} giờ {rest} phút")
    } else {
        format!("{hours} giờ")
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    const VN: Zone = Zone::Fixed(7 * 3600);
    const YEAR_2026: Period = Period::Year(2026);
    const JANUARY_2026: Period = Period::Month {
        year: 2026,
        month: 1,
    };

    pub fn track(id: &str, artist: &str, duration: f64) -> Track {
        Track {
            id: id.into(),
            title: format!("Bài {id}"),
            artist: artist.into(),
            thumbnail: Some(format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg")),
            duration,
            rank: None,
        }
    }

    /// A moment on Hà Nội's clock, so the tests hold wherever they run.
    pub fn at(year: i32, month: u32, day: u32, hour: i64) -> i64 {
        (days_from_civil(i64::from(year), month, day) * 86_400 + hour * 3600 - 7 * 3600) * 1000
    }

    pub fn play(track: &Track, at: i64) -> Play {
        Play {
            track: track.clone(),
            at,
        }
    }

    #[test]
    fn the_day_is_split_the_way_the_old_app_did() {
        let parts: Vec<DayPartId> = [4, 5, 10, 11, 16, 17, 21, 22, 0]
            .iter()
            .map(|h| day_part_of(*h))
            .collect();
        use DayPartId::*;
        assert_eq!(
            parts,
            [
                Night, Morning, Morning, Afternoon, Afternoon, Evening, Evening, Night, Night
            ]
        );
    }

    #[test]
    fn a_play_is_keyed_by_the_local_day_it_was_heard_on() {
        assert_eq!(day_key(at(2026, 3, 9, 1), VN), "2026-03-09");
    }

    #[test]
    fn the_longest_run_of_days_crosses_a_month_end_and_ignores_repeats() {
        assert_eq!(
            longest_streak([
                "2026-01-30",
                "2026-01-31",
                "2026-02-01",
                "2026-02-01",
                "2026-02-03"
            ]),
            3
        );
        assert_eq!(longest_streak([]), 0);
    }

    struct Fixture {
        plays: Vec<Play>,
    }

    fn fixture() -> Fixture {
        let den = track("aaaaaaaaaaa", "Đen, JustaTee", 200.0);
        let min = track("bbbbbbbbbbb", "MIN", 180.0);
        let odd = track("ccccccccccc", "Đen", 0.0);
        Fixture {
            plays: vec![
                play(&den, at(2025, 12, 31, 23)),
                play(&den, at(2026, 1, 1, 23)),
                play(&den, at(2026, 1, 2, 9)),
                play(&min, at(2026, 1, 2, 18)),
                play(&odd, at(2026, 1, 4, 14)),
            ],
        }
    }

    #[test]
    fn the_report_keeps_to_the_year_or_month_asked_for() {
        let f = fixture();
        let report = build_report(&f.plays, YEAR_2026, None, VN);
        assert_eq!(report.plays, 4);
        assert_eq!(report.seconds, 200.0 * 2.0 + 180.0);
        assert_eq!(report.tracks, 3);
        assert_eq!(report.active_days, 3);
        assert_eq!(report.longest_streak, 2);
        assert_eq!(report.first_play_at, Some(at(2026, 1, 1, 23)));
        assert_eq!(build_report(&f.plays, JANUARY_2026, None, VN).plays, 4);
        let december = Period::Month {
            year: 2025,
            month: 12,
        };
        assert_eq!(build_report(&f.plays, december, None, VN).plays, 1);
    }

    #[test]
    fn it_compares_with_the_period_before_and_counts_what_was_new() {
        let f = fixture();
        let report = build_report(&f.plays, JANUARY_2026, None, VN);
        assert_eq!(
            report.previous,
            Some(Previous {
                plays: 1,
                seconds: 200.0
            })
        );
        // Đen's track was heard in December; MIN's and the other are new, and so is MIN.
        assert_eq!(
            report.discoveries,
            Some(Discoveries {
                tracks: 2,
                artists: 1
            })
        );
        assert_eq!(report.opener.map(|p| p.at), Some(at(2026, 1, 1, 23)));
        assert_eq!(report.closer.map(|p| p.at), Some(at(2026, 1, 4, 14)));
        assert_eq!(change_from(150.0, Some(100.0)), Some(50));
        assert_eq!(change_from(150.0, Some(0.0)), None);
        assert_eq!(change_from(150.0, None), None);
        let december = Period::Month {
            year: 2025,
            month: 12,
        };
        assert_eq!(build_report(&f.plays, december, None, VN).previous, None);
    }

    #[test]
    fn a_fall_in_listening_rounds_as_the_web_does() {
        // Math.round(-12.5) is -12.
        assert_eq!(change_from(87.5, Some(100.0)), Some(-12));
        assert_eq!(change_from(50.0, Some(100.0)), Some(-50));
    }

    #[test]
    fn it_finds_the_longest_session_and_a_track_on_repeat() {
        let min = track("bbbbbbbbbbb", "MIN", 180.0);
        let night: Vec<Play> = [0, 4, 8, 30, 200]
            .iter()
            .map(|minute| play(&min, at(2026, 2, 1, 20) + minute * 60_000))
            .collect();
        assert_eq!(
            longest_session(&night),
            Some(Session {
                start: at(2026, 2, 1, 20),
                seconds: 180.0 * 4.0,
                plays: 4
            })
        );
        let february = Period::Month {
            year: 2026,
            month: 2,
        };
        let report = build_report(&night, february, None, VN);
        let repeat = report.on_repeat.expect("a track on repeat");
        assert_eq!((repeat.plays, repeat.date.as_str()), (5, "2026-02-01"));
        let f = fixture();
        assert_eq!(
            build_report(&f.plays, JANUARY_2026, None, VN).on_repeat,
            None
        );
    }

    #[test]
    fn a_lone_play_is_not_a_session() {
        let one = [play(&track("a", "A", 100.0), 0)];
        assert_eq!(longest_session(&one), None);
        assert_eq!(longest_session(&Vec::<Play>::new()), None);
    }

    #[test]
    fn tracks_rank_by_plays_and_each_credited_artist_gets_the_play() {
        let f = fixture();
        let report = build_report(&f.plays, YEAR_2026, None, VN);
        let tracks: Vec<(&str, u64)> = report
            .top_tracks
            .iter()
            .map(|r| (r.track.id.as_str(), r.plays))
            .collect();
        assert_eq!(
            tracks,
            [("aaaaaaaaaaa", 2), ("bbbbbbbbbbb", 1), ("ccccccccccc", 1)]
        );
        let artists: Vec<(&str, u64)> = report
            .top_artists
            .iter()
            .map(|a| (a.name.as_str(), a.plays))
            .collect();
        assert_eq!(artists, [("Đen", 3), ("JustaTee", 2), ("MIN", 1)]);
        assert_eq!(
            report.top_artists[0].top_track.as_deref(),
            Some("Bài aaaaaaaaaaa")
        );
        assert_eq!(report.artists, 3);
    }

    #[test]
    fn it_finds_when_the_listening_happens() {
        let f = fixture();
        let report = build_report(&f.plays, YEAR_2026, None, VN);
        assert_eq!(report.hours[23], 1);
        assert_eq!(report.timeline[0], 4);
        assert_eq!(report.timeline.len(), 12);
        let january = build_report(&f.plays, JANUARY_2026, None, VN);
        assert_eq!(january.timeline.len(), 31);
        assert_eq!(january.timeline[1], 2);
        // 1 Jan 2026 is a Thursday, 2 Jan a Friday, 4 Jan a Sunday.
        assert_eq!(report.weekdays, Some(vec![0, 0, 0, 1, 2, 0, 1]));
        assert_eq!(report.peak_month, Some((1, 4)));
        assert_eq!(report.peak_day, Some(("2026-01-02".to_owned(), 2)));
        let counts: Vec<u64> = report.day_parts.iter().map(|p| p.plays).collect();
        assert_eq!(counts, [1, 1, 1, 1]);
        assert!(report.day_parts.iter().all(|p| p.share == 25));
    }

    #[test]
    fn it_is_empty_not_broken_without_plays() {
        let report = build_report(&[], YEAR_2026, None, VN);
        assert_eq!(report.plays, 0);
        assert_eq!(report.peak_day, None);
        assert_eq!(report.peak_month, None);
        assert_eq!(report.peak_part, None);
        assert!(report.top_tracks.is_empty());
    }

    #[test]
    fn what_came_before_can_be_given_when_the_plays_do_not_reach_back() {
        let f = fixture();
        let mut earlier = Earlier::default();
        earlier.tracks.insert("bbbbbbbbbbb".into());
        earlier.artists.insert("min".into());
        let report = build_report(&f.plays[1..], JANUARY_2026, Some(&earlier), VN);
        // The Đen track and the unknown-length one are new; MIN was heard before.
        assert_eq!(
            report.discoveries,
            Some(Discoveries {
                tracks: 2,
                artists: 2
            })
        );
    }

    fn parts(night: u32, morning: u32, evening: u32) -> Vec<DayPart> {
        let share = [morning, 100 - night - morning - evening, evening, night];
        DayPartId::ALL
            .iter()
            .zip(share)
            .map(|(&id, share)| DayPart {
                id,
                label: id.label(),
                range: id.range(),
                plays: u64::from(share),
                share,
            })
            .collect()
    }

    #[test]
    fn a_night_listener_is_a_dreamer_before_anything_else() {
        let persona = persona_for(100, 90, 40, 30, &parts(40, 0, 0));
        assert_eq!(persona.id, "midnight-dreamer");
    }

    #[test]
    fn someone_who_replays_one_song_is_a_devotee() {
        let persona = persona_for(100, 20, 5, 20, &parts(10, 0, 0));
        assert_eq!(persona.id, "replay-devotee");
        assert!(persona.traits[0].value >= 76);
    }

    #[test]
    fn every_trait_stays_in_range() {
        let persona = persona_for(1000, 1000, 500, 1, &parts(0, 0, 0));
        assert_eq!(persona.id, "sonic-explorer");
        assert!(persona.traits.iter().all(|t| t.value <= 99));
    }

    #[test]
    fn the_rest_of_the_day_picks_the_remaining_personas() {
        assert_eq!(
            persona_for(100, 40, 10, 5, &parts(0, 40, 0)).id,
            "dawn-alchemist"
        );
        assert_eq!(
            persona_for(100, 40, 10, 5, &parts(0, 0, 40)).id,
            "twilight-curator"
        );
        assert_eq!(
            persona_for(100, 40, 10, 5, &parts(0, 0, 0)).id,
            "harmonic-soul"
        );
    }

    #[test]
    fn a_duration_is_said_in_minutes_then_hours() {
        assert_eq!(duration_words(0.0), "0 phút");
        assert_eq!(duration_words(59.0 * 60.0), "59 phút");
        assert_eq!(duration_words(120.0 * 60.0), "2 giờ");
        assert_eq!(duration_words(200.0 * 60.0), "3 giờ 20 phút");
    }

    #[test]
    fn an_artist_is_shown_in_the_spelling_heard_most_with_accents_winning_ties() {
        let mut s = Spellings::default();
        s.add("Den", 1);
        s.add("Đen", 1);
        assert_eq!(s.best(), "Đen");
        s.add("Den", 1);
        assert_eq!(s.best(), "Den");
    }
}
