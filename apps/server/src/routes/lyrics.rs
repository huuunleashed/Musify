//! `GET /api/lyrics?title=…&artist=…&duration=…`
//!
//! Answers `{ synced, plain, instrumental }`, or JSON `null` when no lyrics
//! exist. Both outcomes are cached for a day: lyrics do not change, and a miss
//! costs several upstream requests.

use std::{sync::Arc, time::Duration};

use axum::{
    Json,
    extract::{Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::json;

use crate::{
    AppState,
    cache::TtlCache,
    lyrics::{LrcLib, Lyrics, find_lyrics},
};

const CACHE_TTL: Duration = Duration::from_secs(24 * 60 * 60);
const CACHE_CAPACITY: usize = 5_000;

pub struct LyricsService {
    source: LrcLib,
    cache: TtlCache<String, Option<Lyrics>>,
}

impl LyricsService {
    pub fn new() -> Result<Self, reqwest::Error> {
        Ok(Self {
            source: LrcLib::new()?,
            cache: TtlCache::new(CACHE_TTL, CACHE_CAPACITY),
        })
    }
}

#[derive(Deserialize)]
pub struct LyricsQuery {
    #[serde(default)]
    title: String,
    #[serde(default)]
    artist: String,
    /// Kept as text: the old server accepted anything here and ignored junk.
    #[serde(default)]
    duration: String,
}

/// Seconds, if the parameter is a positive number.
fn parse_duration(raw: &str) -> Option<f64> {
    raw.trim()
        .parse::<f64>()
        .ok()
        .filter(|d| d.is_finite() && *d > 0.0)
}

fn cache_key(title: &str, artist: &str, duration: Option<f64>) -> String {
    format!(
        "{}:{}:{:.0}",
        title.to_lowercase(),
        artist.to_lowercase(),
        duration.map_or(0.0, f64::round)
    )
}

pub async fn lyrics(State(state): State<AppState>, Query(query): Query<LyricsQuery>) -> Response {
    let title = query.title.trim();
    let artist = query.artist.trim();
    if title.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Missing \"title\" query parameter." })),
        )
            .into_response();
    }
    let duration = parse_duration(&query.duration);

    let service: &Arc<LyricsService> = &state.lyrics;
    let key = cache_key(title, artist, duration);
    let found = match service.cache.get(&key) {
        Some(cached) => cached,
        None => {
            let found = find_lyrics(&service.source, title, artist, duration).await;
            service.cache.insert(key, found.clone());
            found
        }
    };
    // Serialised from the struct, so the fields keep the order the old server used.
    Json(found).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duration_accepts_positive_numbers_only() {
        assert_eq!(parse_duration("214"), Some(214.0));
        assert_eq!(parse_duration(" 199.6 "), Some(199.6));
        assert_eq!(parse_duration("0"), None);
        assert_eq!(parse_duration("-3"), None);
        assert_eq!(parse_duration("abc"), None);
        assert_eq!(parse_duration(""), None);
        assert_eq!(parse_duration("NaN"), None);
    }

    #[test]
    fn cache_keys_ignore_case_and_bucket_the_duration() {
        assert_eq!(cache_key("Song", "ARTIST", Some(199.6)), "song:artist:200");
        assert_eq!(cache_key("Song", "", None), "song::0");
        assert_eq!(
            cache_key("Đi Về Nhà", "Đen", Some(200.4)),
            "đi về nhà:đen:200"
        );
    }
}
