//! Conclude from the plays the server recorded: the report the admin previews
//! (`report`) and the message each listener is sent (`summary`). Pure.
//!
//! Ported from Express with two changes: days, months and hours are read in
//! Vietnam's zone (see `clock`), and the persona and day-part buckets are left
//! to the web app, which works them out from `hourCounts` for every report.

use std::collections::{BTreeMap, HashMap};

use serde_json::{Value, json};

use super::{
    clock::{self, Local},
    store::Play,
};

/// Seconds counted for a play whose length was not recorded: three and a half minutes.
const UNKNOWN_LENGTH: f64 = 210.0;
const UNKNOWN_ARTIST: &str = "Không rõ nghệ sĩ";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Period {
    Year(i32),
    All,
}

impl Period {
    /// `"all"`, a year, or (anything else) this year.
    pub fn parse(raw: Option<&str>) -> Self {
        match raw.map(str::trim) {
            Some("all") => Self::All,
            Some(text) => text
                .parse::<i32>()
                .ok()
                .filter(|year| (2000..=9999).contains(year))
                .map_or_else(|| Self::Year(clock::current_year()), Self::Year),
            None => Self::Year(clock::current_year()),
        }
    }

    pub fn from_json(value: &Value) -> Self {
        match value {
            Value::String(text) => Self::parse(Some(text)),
            Value::Number(number) => Self::parse(Some(&number.to_string())),
            _ => Self::parse(None),
        }
    }

    fn includes(self, at: Option<Local>) -> bool {
        match (self, at) {
            (Self::All, _) | (_, None) => true,
            (Self::Year(year), Some(local)) => local.year == year,
        }
    }

    pub fn to_json(self) -> Value {
        match self {
            Self::Year(year) => json!(year),
            Self::All => json!("all"),
        }
    }
}

/// Who a report is about.
pub struct Listener<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub email: &'a str,
    pub avatar_url: Option<&'a str>,
}

/// "1.234": Vietnamese digit grouping.
pub fn vi_number(value: usize) -> String {
    let digits = value.to_string();
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push('.');
        }
        grouped.push(digit);
    }
    grouped
}

fn duration_label(seconds: f64) -> String {
    let minutes = (seconds.max(0.0).round() / 60.0).round() as i64;
    if minutes < 60 {
        return format!("{} phút", minutes.max(1));
    }
    let (hours, rest) = (minutes / 60, minutes % 60);
    if rest > 0 {
        format!("{hours} giờ {rest} phút")
    } else {
        format!("{hours} giờ")
    }
}

struct TrackTally {
    id: String,
    title: String,
    artist: String,
    thumbnail: String,
    duration: f64,
    count: usize,
    seconds: f64,
    first_played: Option<i64>,
    /// Order of first appearance, so ties keep the order Express produced.
    order: usize,
}

struct ArtistTally {
    name: String,
    count: usize,
    seconds: f64,
    thumbnail: String,
    tracks: Vec<(String, usize)>,
    order: usize,
}

struct Tallies {
    plays: usize,
    seconds: f64,
    tracks: Vec<TrackTally>,
    artists: Vec<ArtistTally>,
    day_counts: BTreeMap<String, usize>,
    hours: [usize; 24],
    months: [usize; 12],
    first_listen: Option<i64>,
}

fn tally(plays: &[Play], period: Period) -> Tallies {
    let mut result = Tallies {
        plays: 0,
        seconds: 0.0,
        tracks: Vec::new(),
        artists: Vec::new(),
        day_counts: BTreeMap::new(),
        hours: [0; 24],
        months: [0; 12],
        first_listen: None,
    };
    let mut track_index: HashMap<String, usize> = HashMap::new();
    let mut artist_index: HashMap<String, usize> = HashMap::new();

    for play in plays {
        let local = clock::local(play.played_at);
        if !period.includes(local) {
            continue;
        }
        result.plays += 1;
        let duration = if play.duration > 0.0 {
            play.duration
        } else {
            0.0
        };
        let counted = if duration > 0.0 {
            duration
        } else {
            UNKNOWN_LENGTH
        };
        result.seconds += counted;

        if let Some(local) = local {
            result.first_listen = Some(
                result
                    .first_listen
                    .map_or(play.played_at, |first| first.min(play.played_at)),
            );
            *result.day_counts.entry(local.day_key()).or_default() += 1;
            result.hours[usize::from(local.hour)] += 1;
            result.months[usize::from(local.month - 1)] += 1;
        }

        let track_id = play.track_id.trim();
        let title = play.title.trim();
        let artist = play.artist.trim();
        let thumbnail = play.thumbnail.trim();
        let key = if track_id.is_empty() { title } else { track_id };
        if !key.is_empty() {
            let order = result.tracks.len();
            let index = *track_index.entry(key.to_owned()).or_insert_with(|| {
                result.tracks.push(TrackTally {
                    id: key.to_owned(),
                    title: if title.is_empty() { track_id } else { title }.to_owned(),
                    artist: if artist.is_empty() {
                        UNKNOWN_ARTIST
                    } else {
                        artist
                    }
                    .to_owned(),
                    thumbnail: thumbnail.to_owned(),
                    duration: if duration > 0.0 {
                        duration
                    } else {
                        UNKNOWN_LENGTH
                    },
                    count: 0,
                    seconds: 0.0,
                    first_played: local.map(|_| play.played_at),
                    order,
                });
                order
            });
            let entry = &mut result.tracks[index];
            entry.count += 1;
            entry.seconds += counted;
            if !title.is_empty() && entry.title == entry.id {
                title.clone_into(&mut entry.title);
            }
            if !artist.is_empty() && entry.artist == UNKNOWN_ARTIST {
                artist.clone_into(&mut entry.artist);
            }
            if !thumbnail.is_empty() && entry.thumbnail.is_empty() {
                thumbnail.clone_into(&mut entry.thumbnail);
            }
            if local.is_some() {
                entry.first_played = Some(
                    entry
                        .first_played
                        .map_or(play.played_at, |first| first.min(play.played_at)),
                );
            }
        }

        if !artist.is_empty() {
            let order = result.artists.len();
            let index = *artist_index.entry(artist.to_owned()).or_insert_with(|| {
                result.artists.push(ArtistTally {
                    name: artist.to_owned(),
                    count: 0,
                    seconds: 0.0,
                    thumbnail: thumbnail.to_owned(),
                    tracks: Vec::new(),
                    order,
                });
                order
            });
            let entry = &mut result.artists[index];
            entry.count += 1;
            entry.seconds += counted;
            if !thumbnail.is_empty() && entry.thumbnail.is_empty() {
                thumbnail.clone_into(&mut entry.thumbnail);
            }
            if !title.is_empty() {
                match entry.tracks.iter_mut().find(|(name, _)| name == title) {
                    Some((_, count)) => *count += 1,
                    None => entry.tracks.push((title.to_owned(), 1)),
                }
            }
        }
    }
    result
}

fn longest_streak(days: &BTreeMap<String, usize>) -> usize {
    let mut best = 0;
    let mut current = 0;
    let mut previous: Option<&str> = None;
    for day in days.keys() {
        current = match previous.and_then(|before| clock::days_between(before, day)) {
            Some(1) => current + 1,
            _ => 1,
        };
        best = best.max(current);
        previous = Some(day);
    }
    best
}

fn share(count: usize, total: usize) -> usize {
    if total == 0 {
        return 0;
    }
    ((count as f64 / total as f64) * 100.0).round().max(1.0) as usize
}

fn whole_minutes(seconds: f64) -> i64 {
    ((seconds / 60.0).round() as i64).max(1)
}

fn one_decimal(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

/// Busiest month (1–12) and its plays; the earliest wins a tie.
fn peak_month(months: &[usize; 12]) -> Option<(usize, usize)> {
    months
        .iter()
        .enumerate()
        .filter(|(_, count)| **count > 0)
        .fold(
            None,
            |best: Option<(usize, usize)>, (index, count)| match best {
                Some((_, top)) if top >= *count => best,
                _ => Some((index + 1, *count)),
            },
        )
}

/// The report the admin previews, read by the web app's Conclude page.
pub fn report(listener: &Listener<'_>, plays: &[Play], period: Period) -> Value {
    let mut tallies = tally(plays, period);
    let total = tallies.plays;

    tallies.tracks.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then(b.seconds.total_cmp(&a.seconds))
            .then(a.order.cmp(&b.order))
    });
    let top_tracks: Vec<Value> = tallies
        .tracks
        .iter()
        .take(5)
        .map(|track| {
            json!({
                "id": track.id,
                "title": track.title,
                "artist": track.artist,
                "thumbnail": track.thumbnail,
                "duration": track.duration,
                "count": track.count,
                "totalMinutes": whole_minutes(track.seconds),
                "sharePct": share(track.count, total),
                "firstPlayedAt": clock::iso_opt(track.first_played),
            })
        })
        .collect();

    tallies.artists.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then(b.seconds.total_cmp(&a.seconds))
            .then(a.order.cmp(&b.order))
    });
    let top_artists: Vec<Value> = tallies
        .artists
        .iter()
        .take(5)
        .map(|artist| {
            let top_track = artist
                .tracks
                .iter()
                .fold(None, |best: Option<&(String, usize)>, item| match best {
                    Some(top) if top.1 >= item.1 => best,
                    _ => Some(item),
                })
                .map_or("", |(title, _)| title.as_str());
            let fan_percentile = match artist.count {
                40.. => 1,
                24.. => 2,
                14.. => 5,
                7.. => 10,
                _ => 15,
            };
            json!({
                "name": artist.name,
                "count": artist.count,
                "totalMinutes": whole_minutes(artist.seconds),
                "thumbnail": artist.thumbnail,
                "topTrackTitle": top_track,
                "sharePct": share(artist.count, total),
                "fanPercentile": fan_percentile,
            })
        })
        .collect();

    let peak_day =
        tallies
            .day_counts
            .iter()
            .fold(
                None,
                |best: Option<(&String, usize)>, (day, count)| match best {
                    Some((_, top)) if top >= *count => best,
                    _ => Some((day, *count)),
                },
            );
    let active_days = tallies.day_counts.len();
    let display_name = if listener.name.is_empty() {
        listener.email.split('@').next().unwrap_or("Bạn")
    } else {
        listener.name
    };

    json!({
        "year": period.to_json(),
        "periodLabel": match period {
            Period::All => "Toàn hành trình".to_owned(),
            Period::Year(year) => format!("Năm {year}"),
        },
        "isEmpty": total == 0,
        "user": {
            "id": listener.id,
            "fullName": display_name,
            "email": listener.email,
            "avatarUrl": listener.avatar_url,
        },
        "overview": {
            "totalPlays": total,
            "totalSeconds": tallies.seconds,
            "totalMinutes": if total > 0 { whole_minutes(tallies.seconds) } else { 0 },
            "totalHours": one_decimal(tallies.seconds / 3600.0),
            "distinctSongs": tallies.tracks.len(),
            "distinctArtists": tallies.artists.len(),
            "activeDays": active_days,
            "longestStreakDays": longest_streak(&tallies.day_counts),
            "avgPlaysPerActiveDay": if active_days > 0 { one_decimal(total as f64 / active_days as f64) } else { 0.0 },
            "firstListenAt": clock::iso_opt(tallies.first_listen),
            "peakDay": peak_day.map(|(date, plays)| json!({ "date": date, "plays": plays })),
            "peakMonth": peak_month(&tallies.months).map(|(month, plays)| json!({ "month": month, "plays": plays })),
        },
        "topTracks": top_tracks,
        "topArtists": top_artists,
        "hourCounts": tallies.hours,
        "monthCounts": tallies.months,
    })
}

/// The announcement a listener is sent.
pub struct Summary {
    pub title: String,
    pub message: String,
    pub total_plays: usize,
    pub total_hours: f64,
    pub top_track: Option<String>,
}

fn peak_part(hours: &[usize; 24]) -> Option<&'static str> {
    let mut parts = [
        ("Buổi sáng (5h–11h)", 0usize),
        ("Buổi chiều (11h–17h)", 0),
        ("Buổi tối (17h–22h)", 0),
        ("Cú đêm (22h–5h)", 0),
    ];
    for (hour, count) in hours.iter().enumerate() {
        let slot = match hour {
            5..=10 => 0,
            11..=16 => 1,
            17..=21 => 2,
            _ => 3,
        };
        parts[slot].1 += count;
    }
    parts
        .iter()
        .fold(
            None,
            |best: Option<(&str, usize)>, (label, count)| match best {
                Some((_, top)) if top >= *count => best,
                _ => Some((label, *count)),
            },
        )
        .filter(|(_, count)| *count > 0)
        .map(|(label, _)| label)
}

pub fn summary(name: &str, plays: &[Play], period: Period) -> Summary {
    let mut tallies = tally(plays, period);
    let name = if name.trim().is_empty() {
        "Bạn"
    } else {
        name.trim()
    };
    let period_label = match period {
        Period::All => "Hành trình âm nhạc".to_owned(),
        Period::Year(year) => format!("Tổng kết năm {year}"),
    };
    let title = format!("Musify Conclude · {period_label} của {name}");

    if tallies.plays == 0 {
        let thanks = match period {
            Period::All => "Cảm ơn bạn đã đồng hành cùng Musify Music!".to_owned(),
            Period::Year(year) => {
                format!("Một năm {year} đã khép lại — cảm ơn bạn đã đồng hành cùng Musify Music!")
            }
        };
        return Summary {
            title,
            message: [
                format!("Chào {name},"),
                thanks,
                "Hiện hệ thống chưa ghi nhận lượt nghe nào trong giai đoạn này. Hãy bật một bản nhạc yêu thích để bắt đầu hành trình mới cùng Musify nhé!".to_owned(),
            ]
            .join("\n\n"),
            total_plays: 0,
            total_hours: 0.0,
            top_track: None,
        };
    }

    // Express ranked the message's lists by plays alone, keeping first-seen order on ties.
    tallies
        .tracks
        .sort_by(|a, b| b.count.cmp(&a.count).then(a.order.cmp(&b.order)));
    tallies
        .artists
        .sort_by(|a, b| b.count.cmp(&a.count).then(a.order.cmp(&b.order)));

    let span = match period {
        Period::All => "hành trình âm nhạc".to_owned(),
        Period::Year(year) => format!("năm {year}"),
    };
    let mut lines = vec![
        format!("Chào {name}, cùng nhìn lại {span} của bạn trên Musify Music:"),
        String::new(),
        format!(
            "• Tổng lượt phát: {} lượt ({} bài hát khác nhau)",
            vi_number(tallies.plays),
            vi_number(tallies.tracks.len())
        ),
        format!("• Tổng thời gian nghe: {}", duration_label(tallies.seconds)),
    ];
    if !tallies.day_counts.is_empty() {
        lines.push(format!(
            "• Số ngày đồng hành cùng âm nhạc: {} ngày",
            tallies.day_counts.len()
        ));
    }
    if let Some(part) = peak_part(&tallies.hours) {
        lines.push(format!("• Khung giờ nghe nhiều nhất: {part}"));
    }
    if let (Period::Year(_), Some((month, plays))) = (period, peak_month(&tallies.months)) {
        lines.push(format!(
            "• Tháng nghe sôi nổi nhất: Tháng {month} ({plays} lượt)"
        ));
    }
    if !tallies.tracks.is_empty() {
        lines.push(String::new());
        lines.push("Top bài hát bạn nghe nhiều nhất:".to_owned());
        for (index, track) in tallies.tracks.iter().take(5).enumerate() {
            lines.push(format!(
                "{}. {} — {} ({} lượt)",
                index + 1,
                track.title,
                track.artist,
                track.count
            ));
        }
    }
    if !tallies.artists.is_empty() {
        lines.push(String::new());
        lines.push("Nghệ sĩ gắn bó nhất:".to_owned());
        for (index, artist) in tallies.artists.iter().take(3).enumerate() {
            lines.push(format!(
                "{}. {} ({} lượt)",
                index + 1,
                artist.name,
                artist.count
            ));
        }
    }
    lines.push(String::new());
    lines.push(
        "Cảm ơn bạn đã nghe nhạc cùng Musify. Chúc bạn một năm mới tràn đầy giai điệu tuyệt vời!"
            .to_owned(),
    );

    Summary {
        title,
        message: lines.join("\n"),
        total_plays: tallies.plays,
        total_hours: tallies.seconds / 3600.0,
        top_track: tallies.tracks.first().map(|track| track.title.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play(track: &str, title: &str, artist: &str, iso: &str, duration: f64) -> Play {
        Play {
            user_id: "u1".into(),
            track_id: track.into(),
            title: title.into(),
            artist: artist.into(),
            thumbnail: String::new(),
            duration,
            played_at: clock::parse_iso(iso).unwrap(),
        }
    }

    fn listener() -> Listener<'static> {
        Listener {
            id: "u1",
            name: "Lan",
            email: "lan@example.vn",
            avatar_url: None,
        }
    }

    fn sample() -> Vec<Play> {
        vec![
            // 01:00 in Vietnam: night. 2026 there, though still 2025 in UTC.
            play(
                "a",
                "Lạc Trôi",
                "Sơn Tùng M-TP",
                "2025-12-31T18:00:00.000Z",
                240.0,
            ),
            play(
                "a",
                "Lạc Trôi",
                "Sơn Tùng M-TP",
                "2026-01-01T02:00:00.000Z",
                240.0,
            ),
            play(
                "b",
                "Hơn Cả Yêu",
                "Đức Phúc",
                "2026-01-02T02:00:00.000Z",
                0.0,
            ),
            play(
                "a",
                "Lạc Trôi",
                "Sơn Tùng M-TP",
                "2026-03-05T12:00:00.000Z",
                240.0,
            ),
            play("c", "", "", "2024-06-01T05:00:00.000Z", 100.0),
        ]
    }

    #[test]
    fn a_year_report_counts_in_vietnam_time() {
        let value = report(&listener(), &sample(), Period::Year(2026));
        let overview = &value["overview"];
        assert_eq!(overview["totalPlays"], 4);
        assert_eq!(overview["distinctSongs"], 2);
        assert_eq!(overview["distinctArtists"], 2);
        // 1, 2 January: two days in a row; 5 March alone.
        assert_eq!(overview["activeDays"], 3);
        assert_eq!(overview["longestStreakDays"], 2);
        assert_eq!(overview["peakMonth"], json!({ "month": 1, "plays": 3 }));
        assert_eq!(
            overview["peakDay"],
            json!({ "date": "2026-01-01", "plays": 2 })
        );
        // An unknown length counts as three and a half minutes.
        assert_eq!(overview["totalSeconds"], 240.0 * 3.0 + 210.0);
        assert_eq!(value["hourCounts"][1], 1);
        assert_eq!(value["hourCounts"][9], 2);
        assert_eq!(value["topTracks"][0]["id"], "a");
        assert_eq!(value["topTracks"][0]["count"], 3);
        assert_eq!(value["topTracks"][0]["sharePct"], 75);
        assert_eq!(value["topArtists"][0]["topTrackTitle"], "Lạc Trôi");
        assert_eq!(value["year"], 2026);
        assert_eq!(value["isEmpty"], false);
    }

    #[test]
    fn the_all_time_report_includes_unnamed_tracks() {
        let value = report(&listener(), &sample(), Period::All);
        assert_eq!(value["overview"]["totalPlays"], 5);
        assert_eq!(value["year"], "all");
        let unnamed = value["topTracks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|track| track["id"] == "c")
            .unwrap();
        assert_eq!(unnamed["title"], "c");
        assert_eq!(unnamed["artist"], UNKNOWN_ARTIST);
    }

    #[test]
    fn an_empty_period_says_so() {
        let value = report(&listener(), &sample(), Period::Year(2023));
        assert_eq!(value["isEmpty"], true);
        assert_eq!(value["overview"]["totalMinutes"], 0);
        let message = summary("Lan", &sample(), Period::Year(2023));
        assert!(message.message.contains("chưa ghi nhận lượt nghe nào"));
        assert_eq!(message.title, "Musify Conclude · Tổng kết năm 2023 của Lan");
    }

    #[test]
    fn the_message_lists_what_was_played_most() {
        let message = summary("Lan", &sample(), Period::Year(2026));
        assert!(
            message
                .message
                .contains("• Tổng lượt phát: 4 lượt (2 bài hát khác nhau)")
        );
        assert!(
            message
                .message
                .contains("1. Lạc Trôi — Sơn Tùng M-TP (3 lượt)")
        );
        assert!(
            message
                .message
                .contains("• Tháng nghe sôi nổi nhất: Tháng 1 (3 lượt)")
        );
        assert!(
            message
                .message
                .contains("• Khung giờ nghe nhiều nhất: Buổi sáng (5h–11h)")
        );
        assert_eq!(message.top_track.as_deref(), Some("Lạc Trôi"));
        assert_eq!(message.total_plays, 4);
    }

    #[test]
    fn numbers_and_durations_read_in_vietnamese() {
        assert_eq!(vi_number(1234567), "1.234.567");
        assert_eq!(vi_number(999), "999");
        assert_eq!(duration_label(20.0), "1 phút");
        assert_eq!(duration_label(3600.0), "1 giờ");
        assert_eq!(duration_label(5_460.0), "1 giờ 31 phút");
    }

    #[test]
    fn periods_parse_like_express() {
        assert_eq!(Period::parse(Some("all")), Period::All);
        assert_eq!(Period::parse(Some("2025")), Period::Year(2025));
        assert_eq!(Period::from_json(&json!(2024)), Period::Year(2024));
        assert_eq!(
            Period::parse(Some("soon")),
            Period::Year(clock::current_year())
        );
    }
}
