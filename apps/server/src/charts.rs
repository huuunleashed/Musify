//! Regional charts.
//!
//! Each region lists the official "Top 100" playlists published by YouTube
//! Music's charts channel, in order of preference, plus a search query to fall
//! back on if none of them can be read.

use serde::Serialize;

use crate::ytmusic::{
    MusicSource, SourceTrack, UNKNOWN_ARTIST, artist_line, duration_label, is_video_id,
    upgrade_thumbnail_url,
};

const CHARTS_CHANNEL_ID: &str = "UCrKZcyOJVWnJ60zM1XWllNw";
const CHARTS_CHANNEL_NAME: &str = "YouTube Music Global Charts";
/// Playlists published by the charts channel share this prefix.
const OFFICIAL_PLAYLIST_PREFIX: &str = "PL4fGSI1pDJ";

/// A playlist with fewer usable tracks than this is treated as broken.
const MIN_USABLE_TRACKS: usize = 5;
/// Chart entries outside this length are intros, skits and full-album uploads.
const MIN_TRACK_SECONDS: u32 = 45;
const MAX_TRACK_SECONDS: u32 = 720;

pub const MIN_LIMIT: usize = 5;
pub const MAX_LIMIT: usize = 100;
pub const DEFAULT_LIMIT: usize = 30;

pub struct Region {
    pub id: &'static str,
    pub label: &'static str,
    pub title: &'static str,
    pub subtitle: &'static str,
    pub playlists: &'static [&'static str],
    pub fallback_query: &'static str,
}

pub const REGIONS: [Region; 6] = [
    Region {
        id: "vn",
        label: "Việt Nam",
        title: "Top 100 Việt Nam",
        subtitle: "Bảng xếp hạng Top 100 Songs Vietnam chính thức từ YouTube Music Global Charts",
        playlists: &[
            "PL4fGSI1pDJn4bRKr6tjRWaGlqRg_zY_is",
            "PL4fGSI1pDJn4FPCRZtojwqQro5GPY6cuV",
            "PLpY7hx7jry7zc4zspi_fBhWQt8z5jrJ8z",
        ],
        fallback_query: "Top V-Pop Hits Vietnam",
    },
    Region {
        id: "global",
        label: "Toàn cầu",
        title: "YouTube Global Top 100",
        subtitle: "Bảng xếp hạng Top 100 Songs Global chính thức từ YouTube Music Global Charts",
        playlists: &[
            "PL4fGSI1pDJn6puJdseH2Rt9sMvt9E2M4i",
            "PL4fGSI1pDJn5kI81J1fYWK5eZRl1zJ5kM",
        ],
        fallback_query: "Global Top 100 Songs Hits",
    },
    Region {
        id: "usuk",
        label: "US-UK",
        title: "Top 100 US-UK",
        subtitle: "Top 100 Songs United States & UK chính thức từ YouTube Music Global Charts",
        playlists: &[
            "PL4fGSI1pDJn6O1LS0XSdF3RyO0Rq_LDeI",
            "PL4fGSI1pDJn6_f5P3MnzXg9l3GDfnSlXa",
            "PL4fGSI1pDJn69On1f-8NAvX_CYlx7QyZc",
        ],
        fallback_query: "Billboard Hot 100 Top Hits",
    },
    Region {
        id: "kr",
        label: "Hàn Quốc",
        title: "Top 100 K-Pop",
        subtitle: "Top 100 Songs South Korea chính thức từ YouTube Music Global Charts",
        playlists: &[
            "PL4fGSI1pDJn6jXS_Tv_N9B8Z0HTRVJE0m",
            "PLOHoVaTp8R7dfrJW5pumS0iD_dhlXKv17",
        ],
        fallback_query: "K-Pop Top Chart Hits",
    },
    Region {
        id: "cn",
        label: "Hoa Ngữ",
        title: "Top 100 Hoa Ngữ",
        subtitle: "Top 100 Songs Taiwan & Hong Kong chính thức từ YouTube Music Global Charts",
        playlists: &[
            "PL4fGSI1pDJn68Qgd3kW_hKrqMhxAHz62W",
            "PL4fGSI1pDJn4jXaIjA8PNyOkIBmMWjNF9",
            "PL3oW2tjiIxvSk0WKXaEiDY78KKbKghOOo",
        ],
        fallback_query: "Top Chinese C-Pop Mandarin Hits",
    },
    Region {
        id: "jp",
        label: "Nhật Bản",
        title: "Top 100 J-Pop",
        subtitle: "Top 100 Songs Japan chính thức từ YouTube Music Global Charts",
        playlists: &["PL4fGSI1pDJn4-UIb6RKHdxam-oAUULIGB"],
        fallback_query: "Top 100 Songs Japan J-Pop Hits",
    },
];

pub fn region(id: &str) -> Option<&'static Region> {
    REGIONS.iter().find(|region| region.id == id)
}

// --- Response shape (field order is part of the contract) --------------------

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ChartTrack {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub thumbnail: String,
    /// Seconds; 0 when the source did not say.
    pub duration: u32,
    pub duration_label: Option<String>,
    pub rank: usize,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ChartMeta {
    pub id: &'static str,
    pub label: &'static str,
    pub title: &'static str,
    pub subtitle: &'static str,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ChartSource {
    pub channel_id: &'static str,
    pub channel_name: &'static str,
    pub playlist_id: Option<String>,
    pub playlist_title: Option<String>,
    pub official: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Chart {
    pub region: &'static str,
    pub meta: ChartMeta,
    pub source: ChartSource,
    /// Epoch milliseconds.
    pub updated_at: u64,
    pub results: Vec<ChartTrack>,
}

// --- Logic --------------------------------------------------------------------

/// Shapes one source track, or rejects it. `rank` is filled in by the caller.
fn chart_track(track: &SourceTrack) -> Option<ChartTrack> {
    let title = track.title.trim();
    if !is_video_id(&track.id) || title.is_empty() {
        return None;
    }
    let duration = track.duration.unwrap_or(0);
    if duration != 0 && !(MIN_TRACK_SECONDS..=MAX_TRACK_SECONDS).contains(&duration) {
        return None;
    }
    Some(ChartTrack {
        id: track.id.clone(),
        title: title.to_owned(),
        artist: artist_line(&track.artists),
        thumbnail: track.thumbnail.as_deref().map_or_else(
            || format!("https://i.ytimg.com/vi/{}/hqdefault.jpg", track.id),
            upgrade_thumbnail_url,
        ),
        duration,
        duration_label: track.duration.map(duration_label),
        rank: 0,
    })
}

/// Usable tracks in order, without repeats, ranked from 1.
fn rank_tracks(
    tracks: &[SourceTrack],
    limit: usize,
    keep: impl Fn(&ChartTrack) -> bool,
) -> Vec<ChartTrack> {
    let mut ranked: Vec<ChartTrack> = Vec::new();
    for track in tracks {
        let Some(mut shaped) = chart_track(track) else {
            continue;
        };
        if !keep(&shaped) || ranked.iter().any(|existing| existing.id == shaped.id) {
            continue;
        }
        shaped.rank = ranked.len() + 1;
        ranked.push(shaped);
        if ranked.len() >= limit {
            break;
        }
    }
    ranked
}

pub fn clamp_limit(requested: Option<f64>) -> usize {
    match requested {
        Some(value) if value.is_finite() && value != 0.0 => {
            (value as i64).clamp(MIN_LIMIT as i64, MAX_LIMIT as i64) as usize
        }
        _ => DEFAULT_LIMIT,
    }
}

/// Builds a region's chart: the first playlist that yields enough tracks wins;
/// if none does, a search stands in and the chart is marked unofficial.
pub async fn load_chart(
    source: &impl MusicSource,
    region: &'static Region,
    limit: usize,
    now_ms: u64,
) -> Result<Chart, String> {
    let meta = ChartMeta {
        id: region.id,
        label: region.label,
        title: region.title,
        subtitle: region.subtitle,
    };

    for playlist_id in region.playlists {
        match source.playlist(playlist_id, limit).await {
            Ok(playlist) => {
                let results = rank_tracks(&playlist.tracks, limit, |_| true);
                if results.len() >= MIN_USABLE_TRACKS {
                    return Ok(Chart {
                        region: region.id,
                        meta,
                        source: ChartSource {
                            channel_id: CHARTS_CHANNEL_ID,
                            channel_name: CHARTS_CHANNEL_NAME,
                            playlist_id: Some((*playlist_id).to_owned()),
                            playlist_title: playlist.title,
                            official: playlist_id.starts_with(OFFICIAL_PLAYLIST_PREFIX),
                        },
                        updated_at: now_ms,
                        results,
                    });
                }
            }
            Err(error) => tracing::warn!(playlist = playlist_id, %error, "chart playlist failed"),
        }
    }

    let found = source.search_tracks(region.fallback_query).await?;
    Ok(Chart {
        region: region.id,
        meta,
        source: ChartSource {
            channel_id: CHARTS_CHANNEL_ID,
            channel_name: CHARTS_CHANNEL_NAME,
            playlist_id: None,
            playlist_title: None,
            official: false,
        },
        updated_at: now_ms,
        // Search results without a credited artist are usually not songs.
        results: rank_tracks(&found, limit, |track| track.artist != UNKNOWN_ARTIST),
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::ytmusic::SourcePlaylist;

    fn track(id: &str, seconds: Option<u32>) -> SourceTrack {
        SourceTrack {
            id: id.to_owned(),
            title: format!(" Song {id} "),
            artists: vec!["Artist".to_owned()],
            duration: seconds,
            thumbnail: Some(format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg?x=1")),
        }
    }

    fn ids(count: usize) -> Vec<String> {
        (0..count).map(|n| format!("id{n:09}")).collect() // 11 characters, like a real video id
    }

    /// Playlists by id; anything missing is an error. Records what was asked.
    #[derive(Default)]
    struct Fake {
        playlists: Vec<(&'static str, Vec<SourceTrack>)>,
        search: Vec<SourceTrack>,
        asked: Mutex<Vec<String>>,
    }

    impl MusicSource for Fake {
        async fn playlist(&self, id: &str, _limit: usize) -> Result<SourcePlaylist, String> {
            self.asked.lock().unwrap().push(format!("playlist:{id}"));
            self.playlists
                .iter()
                .find(|(known, _)| *known == id)
                .map(|(_, tracks)| SourcePlaylist {
                    title: Some("Top 100".to_owned()),
                    tracks: tracks.clone(),
                })
                .ok_or_else(|| "not found".to_owned())
        }

        async fn search_tracks(&self, query: &str) -> Result<Vec<SourceTrack>, String> {
            self.asked.lock().unwrap().push(format!("search:{query}"));
            Ok(self.search.clone())
        }
    }

    #[test]
    fn a_track_is_shaped_for_the_api() {
        let shaped = chart_track(&track("hGu7BVQy5G0", Some(180))).unwrap();
        assert_eq!(shaped.title, "Song hGu7BVQy5G0");
        assert_eq!(
            shaped.thumbnail,
            "https://i.ytimg.com/vi/hGu7BVQy5G0/sddefault.jpg"
        );
        assert_eq!(shaped.duration, 180);
        assert_eq!(shaped.duration_label.as_deref(), Some("3:00"));
    }

    #[test]
    fn unusable_tracks_are_rejected() {
        assert!(chart_track(&track("short", Some(180))).is_none()); // not a video id
        assert!(chart_track(&track("hGu7BVQy5G0", Some(30))).is_none()); // an intro
        assert!(chart_track(&track("hGu7BVQy5G0", Some(3600))).is_none()); // a full album
        let mut untitled = track("hGu7BVQy5G0", Some(180));
        untitled.title = "  ".to_owned();
        assert!(chart_track(&untitled).is_none());
    }

    #[test]
    fn a_missing_duration_is_kept_as_zero_with_no_label_and_a_missing_thumbnail_gets_a_default() {
        let mut bare = track("hGu7BVQy5G0", None);
        bare.thumbnail = None;
        let shaped = chart_track(&bare).unwrap();
        assert_eq!((shaped.duration, shaped.duration_label), (0, None));
        assert_eq!(
            shaped.thumbnail,
            "https://i.ytimg.com/vi/hGu7BVQy5G0/hqdefault.jpg"
        );
    }

    #[test]
    fn ranking_skips_duplicates_and_stops_at_the_limit() {
        let list = ids(4);
        let tracks = vec![
            track(&list[0], Some(200)),
            track(&list[0], Some(200)),
            track(&list[1], Some(10)),
            track(&list[2], Some(200)),
            track(&list[3], Some(200)),
        ];
        let ranked = rank_tracks(&tracks, 2, |_| true);
        assert_eq!(
            ranked
                .iter()
                .map(|t| (t.id.as_str(), t.rank))
                .collect::<Vec<_>>(),
            vec![(list[0].as_str(), 1), (list[2].as_str(), 2)]
        );
    }

    #[test]
    fn limits_are_clamped_like_the_old_server() {
        assert_eq!(clamp_limit(None), 30);
        assert_eq!(clamp_limit(Some(0.0)), 30);
        assert_eq!(clamp_limit(Some(f64::NAN)), 30);
        assert_eq!(clamp_limit(Some(1.0)), 5);
        assert_eq!(clamp_limit(Some(50.9)), 50);
        assert_eq!(clamp_limit(Some(1000.0)), 100);
    }

    #[tokio::test]
    async fn the_first_playlist_with_enough_tracks_wins() {
        let vn = region("vn").unwrap();
        let good: Vec<SourceTrack> = ids(8).iter().map(|id| track(id, Some(200))).collect();
        let thin: Vec<SourceTrack> = ids(2).iter().map(|id| track(id, Some(200))).collect();
        let source = Fake {
            playlists: vec![(vn.playlists[0], thin), (vn.playlists[1], good)],
            ..Default::default()
        };

        let chart = load_chart(&source, vn, 100, 42).await.unwrap();
        assert_eq!(chart.results.len(), 8);
        assert_eq!(chart.source.playlist_id.as_deref(), Some(vn.playlists[1]));
        assert!(chart.source.official);
        assert_eq!(chart.updated_at, 42);
        assert_eq!(source.asked.lock().unwrap().len(), 2); // stopped at the second playlist
    }

    #[tokio::test]
    async fn search_stands_in_when_every_playlist_fails() {
        let jp = region("jp").unwrap();
        let mut anonymous = track("anon0000001", Some(200));
        anonymous.artists.clear();
        let source = Fake {
            search: vec![anonymous, track("named000001", Some(200))],
            ..Default::default()
        };

        let chart = load_chart(&source, jp, 30, 0).await.unwrap();
        assert!(!chart.source.official);
        assert_eq!(chart.source.playlist_id, None);
        assert_eq!(chart.results.len(), 1); // the uncredited result is dropped
        assert_eq!(chart.results[0].id, "named000001");
    }

    #[test]
    fn the_response_keeps_the_field_order_of_the_contract() {
        let chart = Chart {
            region: "vn",
            meta: ChartMeta {
                id: "vn",
                label: "l",
                title: "t",
                subtitle: "s",
            },
            source: ChartSource {
                channel_id: "c",
                channel_name: "n",
                playlist_id: None,
                playlist_title: None,
                official: false,
            },
            updated_at: 1,
            results: vec![chart_track(&track("hGu7BVQy5G0", Some(61))).unwrap()],
        };
        let json = serde_json::to_string(&chart).unwrap();
        let position = |key: &str| json.find(&format!("\"{key}\"")).unwrap();
        let order = ["region", "meta", "source", "updatedAt", "results"];
        assert!(
            order
                .windows(2)
                .all(|pair| position(pair[0]) < position(pair[1]))
        );
        assert!(json.contains(r#""durationLabel":"1:01","rank":0"#));
        assert!(json.contains(r#""channelId":"c","channelName":"n","playlistId":null,"playlistTitle":null,"official":false"#));
    }
}
