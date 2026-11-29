//! Browsing routes: playlist and album pages, playlist and album search,
//! search suggestions, moods and genres, the charts overview, new releases.
//!
//! Everything here changes slowly upstream and costs a request or more, so
//! each answer is cached; how long depends on how fast it goes stale.

use std::{sync::Arc, time::Duration};

use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    AppState,
    browse::{self, is_browse_id, suggestion_query},
    cache::TtlCache,
    ytmusic::{Unavailable, YtMusic},
};

const MINUTE: Duration = Duration::from_secs(60);
const PLAYLIST_TRACKS: usize = 200;

pub struct BrowseService {
    source: Arc<YtMusic>,
    pages: TtlCache<String, Value>,
    searches: TtlCache<String, Value>,
    suggestions: TtlCache<String, Value>,
    genres: TtlCache<String, Value>,
    charts: TtlCache<String, Value>,
}

impl BrowseService {
    pub fn new(source: Arc<YtMusic>) -> Self {
        Self {
            source,
            pages: TtlCache::new(MINUTE * 30, 256),
            searches: TtlCache::new(MINUTE * 10, 256),
            suggestions: TtlCache::new(MINUTE * 10, 1024),
            genres: TtlCache::new(MINUTE * 360, 128),
            charts: TtlCache::new(MINUTE * 60, 64),
        }
    }
}

fn error(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

fn upstream(message: &str) -> Response {
    error(StatusCode::BAD_GATEWAY, message)
}

fn unavailable(reason: Unavailable, missing: &str, failed: &str) -> Response {
    match reason {
        Unavailable::Missing => error(StatusCode::NOT_FOUND, missing),
        Unavailable::Failed(cause) => {
            tracing::warn!(%cause, "browse lookup failed");
            upstream(failed)
        }
    }
}

/// Answers from `cache` under `key`, or runs `load` and keeps what it made.
async fn cached<F>(cache: &TtlCache<String, Value>, key: String, load: F) -> Response
where
    F: Future<Output = Result<Value, Response>>,
{
    if let Some(hit) = cache.get(&key) {
        return Json(hit).into_response();
    }
    match load.await {
        Ok(value) => {
            cache.insert(key, value.clone());
            Json(value).into_response()
        }
        Err(response) => response,
    }
}

/// `GET /api/playlist/{id}`
pub async fn playlist(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    if !is_browse_id(&id) {
        return error(StatusCode::BAD_REQUEST, "Mã danh sách phát không hợp lệ.");
    }
    let service = state.browse.clone();
    let key = format!("playlist:{id}");
    cached(&service.pages, key, async {
        let found = service
            .source
            .playlist_page(&id, PLAYLIST_TRACKS)
            .await
            .map_err(|reason| {
                unavailable(
                    reason,
                    "Không tìm thấy danh sách phát này.",
                    "Không đọc được danh sách phát lúc này.",
                )
            })?;
        Ok(json!(browse::page(found)))
    })
    .await
}

/// `GET /api/album/{id}`
pub async fn album(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    if !is_browse_id(&id) {
        return error(StatusCode::BAD_REQUEST, "Mã album không hợp lệ.");
    }
    let service = state.browse.clone();
    let key = format!("album:{id}");
    cached(&service.pages, key, async {
        let found = service.source.album_page(&id).await.map_err(|reason| {
            unavailable(
                reason,
                "Không tìm thấy album này.",
                "Không đọc được album lúc này.",
            )
        })?;
        Ok(json!(browse::page(found)))
    })
    .await
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct CollectionQuery {
    q: String,
    kind: String,
}

/// `GET /api/search/collections?q=…&kind=playlists|albums`
pub async fn search_collections(
    State(state): State<AppState>,
    Query(query): Query<CollectionQuery>,
) -> Response {
    let text: String = query.q.trim().chars().take(200).collect();
    if text.is_empty() {
        return error(StatusCode::BAD_REQUEST, "Thiếu từ khóa tìm kiếm.");
    }
    let albums = match query.kind.as_str() {
        "albums" => true,
        "playlists" | "" => false,
        _ => return error(StatusCode::BAD_REQUEST, "Loại tìm kiếm không hợp lệ."),
    };
    let service = state.browse.clone();
    let key = format!("{}:{}", if albums { "a" } else { "p" }, text.to_lowercase());
    cached(&service.searches, key, async {
        let found = if albums {
            service.source.search_albums(&text).await
        } else {
            service.source.search_playlists(&text).await
        };
        let found = found.map_err(|cause| {
            tracing::warn!(%cause, "collection search failed");
            upstream("Không tìm được lúc này.")
        })?;
        Ok(json!({ "query": text, "results": browse::cards(found) }))
    })
    .await
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct SuggestionQuery {
    q: String,
}

/// `GET /api/search/suggestions?q=…`
pub async fn suggestions(
    State(state): State<AppState>,
    Query(query): Query<SuggestionQuery>,
) -> Response {
    let Some(text) = suggestion_query(&query.q) else {
        return Json(json!({ "suggestions": [] })).into_response();
    };
    let service = state.browse.clone();
    let key = text.to_lowercase();
    cached(&service.suggestions, key, async {
        let found = service.source.suggestions(&text).await.map_err(|cause| {
            tracing::debug!(%cause, "suggestions failed");
            upstream("Không có gợi ý lúc này.")
        })?;
        let suggestions: Vec<String> = found.into_iter().take(8).collect();
        Ok(json!({ "suggestions": suggestions }))
    })
    .await
}

/// `GET /api/browse/genres`: moods and genres to explore.
pub async fn genres(State(state): State<AppState>) -> Response {
    let service = state.browse.clone();
    cached(&service.genres, "list".to_owned(), async {
        let found = service.source.genres().await.map_err(|cause| {
            tracing::warn!(%cause, "genres failed");
            upstream("Không tải được thể loại lúc này.")
        })?;
        Ok(json!(browse::genre_list(found)))
    })
    .await
}

/// `GET /api/browse/genre/{id}`
pub async fn genre(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    if !is_browse_id(&id) {
        return error(StatusCode::BAD_REQUEST, "Mã thể loại không hợp lệ.");
    }
    let service = state.browse.clone();
    let key = format!("genre:{id}");
    cached(&service.genres, key, async {
        let found = service.source.genre(&id).await.map_err(|reason| {
            unavailable(
                reason,
                "Không tìm thấy thể loại này.",
                "Không tải được thể loại lúc này.",
            )
        })?;
        Ok(json!(browse::genre_page(found)))
    })
    .await
}

/// `GET /api/browse/new`: new albums and singles.
pub async fn new_releases(State(state): State<AppState>) -> Response {
    let service = state.browse.clone();
    cached(&service.genres, "new".to_owned(), async {
        let found = service.source.new_albums().await.map_err(|cause| {
            tracing::warn!(%cause, "new releases failed");
            upstream("Không tải được nhạc mới lúc này.")
        })?;
        Ok(json!({ "albums": browse::cards(found) }))
    })
    .await
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct OverviewQuery {
    country: String,
}

/// `GET /api/charts/overview?country=VN`
pub async fn charts_overview(
    State(state): State<AppState>,
    Query(query): Query<OverviewQuery>,
) -> Response {
    let country = if query.country.trim().len() == 2
        && query
            .country
            .trim()
            .bytes()
            .all(|byte| byte.is_ascii_alphabetic())
    {
        query.country.trim().to_uppercase()
    } else {
        "VN".to_owned()
    };
    let service = state.browse.clone();
    cached(&service.charts, country.clone(), async {
        let found = service
            .source
            .charts_overview(&country)
            .await
            .map_err(|cause| {
                tracing::warn!(%cause, "charts overview failed");
                upstream("Không tải được bảng xếp hạng lúc này.")
            })?;
        Ok(json!(browse::overview(&country, found)))
    })
    .await
}
