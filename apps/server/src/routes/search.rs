//! `GET /api/search`, `GET /api/artist/resolve`, `GET /api/artist/:id`
//!
//! A search is paged by `offset` and `limit`, but upstream pages do not line
//! up with ours. So each query keeps a growing list of ranked tracks and a
//! cursor for fetching more; a request is answered from the list, extending it
//! first if it is too short.

use std::{collections::HashSet, sync::Arc, time::Duration};

use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::sync::Mutex;

use crate::{
    AppState,
    artist::{ArtistProfile, artist_profile, resolve_artist_by_name},
    cache::TtlCache,
    search::{ArtistCard, Next, SearchTrack, TopResult, fetch},
    ytmusic::YtMusic,
};

const DEFAULT_LIMIT: f64 = 20.0;
const MAX_LIMIT: f64 = 50.0;
const MAX_OFFSET: f64 = 10_000.0;
/// Upstream pages fetched for one request before giving up.
const MAX_FETCHES_PER_REQUEST: usize = 12;
const MIN_ARTIST_TTL: Duration = Duration::from_secs(30 * 60);
const MAX_ARTIST_NAME_CHARS: usize = 120;

/// Everything loaded so far for one query.
struct SearchState {
    tracks: Vec<SearchTrack>,
    seen: HashSet<String>,
    top_result: Option<TopResult>,
    artists: Vec<ArtistCard>,
    next: Next<YtMusic>,
}

pub struct SearchService {
    /// Recommendations per (limit, track), kept as long as a search.
    pub(crate) radios: TtlCache<String, Vec<SearchTrack>>,
    pub(crate) source: Arc<YtMusic>,
    /// Per query. The lock also queues concurrent requests for the same query,
    /// so two of them never fetch the same upstream page twice.
    searches: TtlCache<String, Arc<Mutex<SearchState>>>,
    profiles: TtlCache<String, ArtistProfile>,
    /// By lower-cased name; `None` records that nobody matched.
    resolved: TtlCache<String, Option<ArtistProfile>>,
}

impl SearchService {
    pub fn new(source: Arc<YtMusic>, search_ttl: Duration) -> Self {
        let artist_ttl = search_ttl.max(MIN_ARTIST_TTL);
        Self {
            source,
            radios: TtlCache::new(search_ttl, 1000),
            searches: TtlCache::new(search_ttl, 500),
            profiles: TtlCache::new(artist_ttl, 500),
            resolved: TtlCache::new(artist_ttl, 1000),
        }
    }
}

fn error(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

#[derive(Deserialize)]
pub struct SearchQuery {
    #[serde(default)]
    q: String,
    limit: Option<String>,
    offset: Option<String>,
}

/// A whole number within `0..=max`, or `default` when the parameter is absent.
fn whole_number(raw: Option<&str>, default: f64, min: f64, max: f64) -> Option<usize> {
    let value = match raw {
        None => default,
        // An empty value is 0, as the old server read it.
        Some(text) if text.trim().is_empty() => 0.0,
        Some(text) => text.trim().parse::<f64>().ok()?,
    };
    (value.fract() == 0.0 && (min..=max).contains(&value)).then_some(value as usize)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SearchResponse<'a> {
    query: &'a str,
    results: &'a [SearchTrack],
    top_result: Option<&'a TopResult>,
    artists: &'a [ArtistCard],
    total_results: usize,
    has_more: bool,
    offset: usize,
    limit: usize,
}

pub async fn search(State(state): State<AppState>, Query(params): Query<SearchQuery>) -> Response {
    let query = params.q.trim();
    let limit = whole_number(params.limit.as_deref(), DEFAULT_LIMIT, 1.0, MAX_LIMIT);
    let offset = whole_number(params.offset.as_deref(), 0.0, 0.0, MAX_OFFSET);
    let (Some(limit), Some(offset)) = (limit, offset) else {
        return error(
            StatusCode::BAD_REQUEST,
            "Invalid search query, limit or offset.",
        );
    };
    if query.is_empty() {
        return error(
            StatusCode::BAD_REQUEST,
            "Invalid search query, limit or offset.",
        );
    }

    let service = &state.search;
    let key = format!("search:{}", query.to_lowercase());
    let entry = service.searches.get(&key).unwrap_or_else(|| {
        Arc::new(Mutex::new(SearchState {
            tracks: Vec::new(),
            seen: HashSet::new(),
            top_result: None,
            artists: Vec::new(),
            next: Next::Start,
        }))
    });

    let end = offset + limit;
    let mut loaded = entry.lock().await;
    let mut fetches = 0;
    // One more than `end`, so `hasMore` is known without another request.
    while loaded.tracks.len() <= end && !matches!(loaded.next, Next::Done) {
        if fetches >= MAX_FETCHES_PER_REQUEST {
            tracing::error!(query, "search continuation did not fill the requested page");
            return error(
                StatusCode::BAD_GATEWAY,
                "Failed to fetch results from YouTube.",
            );
        }
        fetches += 1;
        let page = match fetch(service.source.as_ref(), query, &loaded.next).await {
            Ok(page) => page,
            Err(cause) => {
                tracing::error!(query, %cause, "search failed");
                return error(
                    StatusCode::BAD_GATEWAY,
                    "Failed to fetch results from YouTube.",
                );
            }
        };
        if loaded.top_result.is_none() {
            loaded.top_result = page.top_result;
        }
        if loaded.artists.is_empty() {
            loaded.artists = page.artists;
        }
        for track in page.tracks {
            if loaded.seen.insert(track.id.clone()) {
                loaded.tracks.push(track);
            }
        }
        loaded.next = page.next;
        // Keeps the entry alive for another TTL from the last time it grew.
        service.searches.insert(key.clone(), entry.clone());
    }

    let first_page = offset == 0;
    let from = offset.min(loaded.tracks.len());
    let to = end.min(loaded.tracks.len());
    Json(SearchResponse {
        query,
        results: &loaded.tracks[from..to],
        top_result: loaded.top_result.as_ref().filter(|_| first_page),
        artists: if first_page { &loaded.artists } else { &[] },
        total_results: loaded.tracks.len(),
        has_more: loaded.tracks.len() > end,
        offset,
        limit,
    })
    .into_response()
}

#[derive(Deserialize)]
pub struct ResolveQuery {
    #[serde(default)]
    name: String,
}

/// Control characters removed, whitespace collapsed, capped in length.
fn clean_artist_name(raw: &str) -> String {
    let visible: String = raw.chars().filter(|c| !c.is_control()).collect();
    let collapsed = visible.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed.chars().take(MAX_ARTIST_NAME_CHARS).collect()
}

#[derive(Serialize)]
struct Resolved {
    artist: Option<ArtistProfile>,
}

pub async fn resolve_artist(
    State(state): State<AppState>,
    Query(params): Query<ResolveQuery>,
) -> Response {
    let name = clean_artist_name(&params.name);
    if name.chars().count() < 2 {
        return error(StatusCode::BAD_REQUEST, "Invalid or missing artist name.");
    }

    let service = &state.search;
    let key = format!("artist:name:{}", name.to_lowercase());
    if let Some(artist) = service.resolved.get(&key) {
        return Json(Resolved { artist }).into_response();
    }
    match resolve_artist_by_name(service.source.as_ref(), &name).await {
        Ok(artist) => {
            service.resolved.insert(key, artist.clone());
            Json(Resolved { artist }).into_response()
        }
        Err(cause) => {
            tracing::error!(name, %cause, "artist could not be resolved");
            error(StatusCode::BAD_GATEWAY, "Failed to resolve artist profile.")
        }
    }
}

fn is_artist_id(id: &str) -> bool {
    (4..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

pub async fn artist(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    let id = id.trim();
    if !is_artist_id(id) {
        return error(StatusCode::BAD_REQUEST, "Invalid artist ID.");
    }

    let service = &state.search;
    let key = format!("artist:{id}");
    if let Some(profile) = service.profiles.get(&key) {
        return Json(profile).into_response();
    }
    match artist_profile(service.source.as_ref(), id).await {
        Ok(profile) => {
            service.profiles.insert(key, profile.clone());
            Json(profile).into_response()
        }
        Err(cause) => {
            tracing::error!(id, %cause, "artist profile could not be loaded");
            error(StatusCode::BAD_GATEWAY, "Failed to load artist profile.")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paging_numbers_must_be_whole_and_in_range() {
        let limit = |raw| whole_number(raw, DEFAULT_LIMIT, 1.0, MAX_LIMIT);
        assert_eq!(limit(None), Some(20));
        assert_eq!(limit(Some("5")), Some(5));
        assert_eq!(limit(Some("5.0")), Some(5));
        assert_eq!(limit(Some(" 50 ")), Some(50));
        assert_eq!(limit(Some("51")), None);
        assert_eq!(limit(Some("0")), None);
        assert_eq!(limit(Some("")), None); // read as 0
        assert_eq!(limit(Some("2.5")), None);
        assert_eq!(limit(Some("abc")), None);

        let offset = |raw| whole_number(raw, 0.0, 0.0, MAX_OFFSET);
        assert_eq!(offset(None), Some(0));
        assert_eq!(offset(Some("")), Some(0));
        assert_eq!(offset(Some("10000")), Some(10_000));
        assert_eq!(offset(Some("10001")), None);
        assert_eq!(offset(Some("-1")), None);
    }

    #[test]
    fn artist_names_are_cleaned_before_use() {
        assert_eq!(
            clean_artist_name("  Sơn\u{0007}  Tùng \n M-TP "),
            "Sơn Tùng M-TP"
        );
        assert_eq!(clean_artist_name(&"a".repeat(300)).chars().count(), 120);
        assert_eq!(clean_artist_name("\u{0000}"), "");
    }

    #[test]
    fn artist_ids_are_short_url_safe_tokens() {
        assert!(is_artist_id("UC3muIvzjhubNpJ4Pn_0kCQw"));
        assert!(is_artist_id("abcd"));
        assert!(!is_artist_id("abc"));
        assert!(!is_artist_id("has space"));
        assert!(!is_artist_id("../etc"));
        assert!(!is_artist_id(&"a".repeat(65)));
    }
}
