//! Where Conclude's plays come from: the server for a signed-in listener, else this device
//! (`features/conclude/data.ts`); and the admin's preview, read from the server's own summary
//! (`fromServerReport` in `report.ts`). The routes are `docs/api-contract.md`, "Play statistics"
//! and "Admin".

use serde_json::Value;

use super::periods::Period;
use super::report::{
    ArtistRank, Earlier, Play, Report, TrackRank, busiest, day_part_of, persona_for, shares_of,
};
use crate::api::{Api, ApiError, Track};
use crate::browse::{artist_key, credited_artists};

/// What `GET /me/plays` answers: the plays of a span, and what was heard before it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ServerPlays {
    pub plays: Vec<Play>,
    pub earlier: Earlier,
}

const UNNAMED_TRACK: &str = "Bài hát chưa rõ tên";
const UNKNOWN_ARTIST: &str = "Không rõ nghệ sĩ";

fn text(value: Option<&Value>) -> &str {
    value.and_then(Value::as_str).unwrap_or("")
}

/// Reads `GET /api/me/plays`: rows without an id or a time are skipped (`readServerPlays`).
pub fn read_server_plays(raw: &Value) -> ServerPlays {
    let rows = raw.get("plays").and_then(Value::as_array);
    let plays = rows
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let id = text(row.get("trackId"));
            let at = row.get("at").and_then(Value::as_f64)?;
            if id.is_empty() || !at.is_finite() {
                return None;
            }
            let title = text(row.get("title"));
            let artist = text(row.get("artist"));
            let thumbnail = text(row.get("thumbnail"));
            let duration = row
                .get("duration")
                .and_then(Value::as_f64)
                .filter(|d| *d > 0.0 && d.is_finite())
                .unwrap_or(0.0);
            Some(Play {
                at: at as i64,
                track: Track {
                    id: id.to_owned(),
                    // Plays logged before names were sent have the id as their title.
                    title: if !title.is_empty() && title != id {
                        title.to_owned()
                    } else {
                        UNNAMED_TRACK.to_owned()
                    },
                    artist: if artist.is_empty() {
                        UNKNOWN_ARTIST.to_owned()
                    } else {
                        artist.to_owned()
                    },
                    thumbnail: (!thumbnail.is_empty()).then(|| thumbnail.to_owned()),
                    duration,
                    rank: None,
                },
            })
        })
        .collect();
    let strings = |value: Option<&Value>| -> Vec<String> {
        value
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect()
    };
    let earlier = raw.get("earlier");
    let mut out = Earlier::default();
    out.tracks
        .extend(strings(earlier.and_then(|e| e.get("tracks"))));
    for credit in strings(earlier.and_then(|e| e.get("artists"))) {
        for name in credited_artists(&credit) {
            out.artists.insert(artist_key(&name));
        }
    }
    ServerPlays {
        plays,
        earlier: out,
    }
}

impl Api {
    /// The caller's own plays from `from` (inclusive) to `to` (exclusive), in milliseconds.
    pub fn me_plays(&self, from: i64, to: i64) -> Result<ServerPlays, ApiError> {
        let (from, to) = (from.to_string(), to.to_string());
        let raw: Value = self.get("/me/plays", &[("from", &from), ("to", &to)])?;
        Ok(read_server_plays(&raw))
    }

    /// An admin's preview of one account's year, the server's own summary (`report` of the
    /// answer).
    pub fn admin_conclude_preview(&self, year: i32, user_id: &str) -> Result<Value, ApiError> {
        let year = year.to_string();
        let raw: Value = self.get(
            "/admin/conclude/preview",
            &[("year", year.as_str()), ("userId", user_id)],
        )?;
        Ok(raw.get("report").cloned().unwrap_or(Value::Null))
    }
}

// ---- the server's report (admin preview) --------------------------------------------

fn number(value: Option<&Value>) -> f64 {
    value
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite())
        .unwrap_or(0.0)
}

fn counts(value: Option<&Value>, length: usize) -> Vec<u64> {
    let list = value.and_then(Value::as_array);
    (0..length)
        .map(|i| number(list.and_then(|l| l.get(i))).max(0.0) as u64)
        .collect()
}

/// Reads `GET /api/admin/conclude/preview`'s `report`. Rows the server logged before plays
/// carried names have the video id as their title; they show as an unnamed track. The persona is
/// worked out here, as for the device's own. What the summary does not carry is `None`.
pub fn from_server_report(raw: &Value) -> Option<Report> {
    let overview = raw.get("overview").filter(|v| v.is_object())?;
    // The admin preview is of a year; the server's "whole journey" has no place here.
    let year = raw.get("year").and_then(Value::as_i64)?;
    let period = Period::Year(i32::try_from(year).ok()?);

    let list = |key: &str| {
        raw.get(key)
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice)
    };
    let top_tracks: Vec<TrackRank> = list("topTracks")
        .iter()
        .filter_map(|row| {
            let id = text(row.get("id"));
            if id.is_empty() {
                return None;
            }
            let title = text(row.get("title"));
            let artist = text(row.get("artist"));
            let thumbnail = text(row.get("thumbnail"));
            let duration = number(row.get("duration"));
            Some(TrackRank {
                track: Track {
                    id: id.to_owned(),
                    title: if !title.is_empty() && title != id {
                        title.to_owned()
                    } else {
                        UNNAMED_TRACK.to_owned()
                    },
                    artist: if artist.is_empty() {
                        UNKNOWN_ARTIST.to_owned()
                    } else {
                        artist.to_owned()
                    },
                    thumbnail: (!thumbnail.is_empty()).then(|| thumbnail.to_owned()),
                    duration: if duration > 0.0 { duration } else { 0.0 },
                    rank: None,
                },
                plays: number(row.get("count")) as u64,
                seconds: number(row.get("totalMinutes")) * 60.0,
            })
        })
        .collect();
    let top_artists: Vec<ArtistRank> = list("topArtists")
        .iter()
        .filter_map(|row| {
            let name = text(row.get("name"));
            if name.is_empty() {
                return None;
            }
            let thumbnail = text(row.get("thumbnail"));
            let top = text(row.get("topTrackTitle"));
            Some(ArtistRank {
                name: name.to_owned(),
                plays: number(row.get("count")) as u64,
                seconds: number(row.get("totalMinutes")) * 60.0,
                thumbnail: (!thumbnail.is_empty()).then(|| thumbnail.to_owned()),
                top_track: (!top.is_empty()).then(|| top.to_owned()),
            })
        })
        .collect();

    let hours = counts(raw.get("hourCounts"), 24);
    let months = counts(raw.get("monthCounts"), 12);
    let plays = number(overview.get("totalPlays")) as u64;
    let mut parts = [0_u64; 4];
    for (hour, count) in hours.iter().enumerate() {
        parts[day_part_of(hour as u32).index()] += count;
    }
    let day_parts = shares_of(parts, plays);
    let peak_day = overview
        .get("peakDay")
        .filter(|v| v.is_object())
        .and_then(|d| {
            let date = text(d.get("date"));
            (!date.is_empty()).then(|| (date.to_owned(), number(d.get("plays")) as u64))
        });
    let peak_month = overview
        .get("peakMonth")
        .filter(|v| v.is_object())
        .and_then(|m| {
            let month = number(m.get("month"));
            (month >= 1.0).then(|| (month as u32, number(m.get("plays")) as u64))
        });
    let first = crate::account::model::parse_iso_ms(text(overview.get("firstListenAt")));
    let tracks = number(overview.get("distinctSongs")) as usize;
    let artists = number(overview.get("distinctArtists")) as usize;
    let persona = persona_for(
        plays,
        tracks,
        artists,
        top_tracks.first().map_or(0, |t| t.plays),
        &day_parts,
    );

    Some(Report {
        period,
        plays,
        seconds: number(overview.get("totalSeconds")),
        tracks,
        artists,
        active_days: number(overview.get("activeDays")) as usize,
        longest_streak: number(overview.get("longestStreakDays")) as usize,
        first_play_at: first,
        top_tracks,
        top_artists,
        hours,
        timeline: months,
        weekdays: None,
        peak_part: busiest(&day_parts),
        day_parts,
        peak_day,
        peak_month,
        discoveries: None,
        previous: None,
        opener: None,
        closer: None,
        longest_session: None,
        on_repeat: None,
        persona,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conclude::report::DayPartId;
    use serde_json::json;

    #[test]
    fn rows_with_an_id_and_a_time_are_kept_and_what_came_before_is_keyed() {
        let read = read_server_plays(&json!({
            "plays": [
                { "trackId": "aaaaaaaaaaa", "title": "aaaaaaaaaaa", "artist": "", "duration": 0, "at": 5 },
                { "trackId": "bbbbbbbbbbb", "title": "Payphone", "artist": "Maroon 5", "duration": 231, "at": 9 },
                { "trackId": "", "at": 1 },
                { "trackId": "ccccccccccc" },
                "junk"
            ],
            "earlier": { "tracks": ["zzzzzzzzzzz", 4], "artists": ["Đen, JustaTee"] }
        }));
        assert_eq!(read.plays.len(), 2);
        let unnamed = &read.plays[0].track;
        assert_eq!(unnamed.title, UNNAMED_TRACK);
        assert_eq!(unnamed.artist, UNKNOWN_ARTIST);
        assert_eq!(unnamed.duration, 0.0);
        assert_eq!(read.plays[1].track.duration, 231.0);
        assert_eq!(read.plays[1].at, 9);
        assert_eq!(
            read.earlier.tracks.iter().collect::<Vec<_>>(),
            ["zzzzzzzzzzz"]
        );
        assert_eq!(read.earlier.artists.len(), 2);
        assert!(read.earlier.artists.contains("den"));
    }

    #[test]
    fn an_empty_answer_is_read_as_no_plays() {
        assert!(read_server_plays(&json!({})).plays.is_empty());
        assert!(read_server_plays(&Value::Null).plays.is_empty());
    }

    #[test]
    fn the_servers_report_is_read_and_what_it_cannot_say_is_named() {
        let report = from_server_report(&json!({
            "year": 2026,
            "overview": {
                "totalPlays": 4, "totalSeconds": 840, "distinctSongs": 2, "distinctArtists": 1,
                "activeDays": 2, "longestStreakDays": 2,
                "firstListenAt": "2026-01-01T03:00:00.000Z",
                "peakDay": { "date": "2026-01-02", "plays": 3 },
                "peakMonth": { "month": 1, "plays": 4 }
            },
            "topTracks": [
                { "id": "aaaaaaaaaaa", "title": "aaaaaaaaaaa", "artist": "Không rõ nghệ sĩ", "count": 3, "totalMinutes": 11 },
                { "id": "bbbbbbbbbbb", "title": "Payphone", "artist": "Maroon 5", "count": 1, "totalMinutes": 4 }
            ],
            "topArtists": [{ "name": "Maroon 5", "count": 1, "totalMinutes": 4, "topTrackTitle": "Payphone" }],
            "hourCounts": [0, 1, 0, 0, 0, 0, 0, 0, 0, 3],
            "monthCounts": [4]
        }))
        .expect("a report");
        assert_eq!(report.period, Period::Year(2026));
        assert_eq!(report.weekdays, None);
        assert_eq!(report.top_tracks[0].track.title, UNNAMED_TRACK);
        assert_eq!(report.top_tracks[1].seconds, 240.0);
        assert_eq!(report.hours.len(), 24);
        assert_eq!(report.timeline, [4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        let morning = report
            .day_parts
            .iter()
            .find(|p| p.id == DayPartId::Morning)
            .map(|p| p.plays);
        assert_eq!(morning, Some(3));
        assert_eq!(report.peak_month, Some((1, 4)));
        assert_eq!(report.first_play_at, Some(1_767_236_400_000));
        assert!(report.discoveries.is_none() && report.opener.is_none());
    }

    #[test]
    fn what_is_not_a_report_is_refused() {
        assert!(from_server_report(&Value::Null).is_none());
        assert!(from_server_report(&json!({ "year": 2026 })).is_none());
        assert!(from_server_report(&json!({ "year": "all", "overview": {} })).is_none());
    }
}
