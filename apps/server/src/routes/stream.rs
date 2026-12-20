//! `GET /api/stream/:id` and `GET /api/resolve/:id`: audio for a video id.
//!
//! The stream route serves the cached file, or follows the download while it is
//! still arriving, honouring `Range` either way. The resolve route starts that
//! download ahead of time and, after a failure, says why in words the player
//! can show.

use axum::{
    Json,
    body::Body,
    extract::{Path, Query, State},
    http::{
        HeaderMap, HeaderName, HeaderValue, Method, StatusCode,
        header::{
            ACCEPT_RANGES, CACHE_CONTROL, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, RANGE,
            USER_AGENT,
        },
    },
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::json;

use crate::{
    AppState,
    stream::{
        cache::{Handle, IngestState, Meta},
        format::{Container, Quality, extension},
        priority::Need,
        range::{RangeRequest, parse_range},
    },
    ytmusic::is_video_id,
};

#[derive(Debug, Deserialize)]
pub struct StreamQuery {
    q: Option<String>,
    fmt: Option<String>,
    /// The access token, for an `<audio>` element that cannot send headers.
    t: Option<String>,
    /// `ahead=1`: a download for later, which lets plays go first.
    ahead: Option<String>,
}

const DURATION: HeaderName = HeaderName::from_static("x-musify-duration");
const CACHE_STATE: HeaderName = HeaderName::from_static("x-musify-cache");

fn invalid_id() -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({ "error": "Invalid video id." })),
    )
        .into_response()
}

fn wanted(query: &StreamQuery, headers: &HeaderMap) -> (Quality, Container) {
    let user_agent = headers
        .get(USER_AGENT)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    (
        Quality::from_query(query.q.as_deref()),
        Container::choose(query.fmt.as_deref(), user_agent),
    )
}

fn value(text: &str) -> HeaderValue {
    HeaderValue::from_str(text).unwrap_or_else(|_| HeaderValue::from_static(""))
}

/// The headers every audio response carries, whatever part of the file it is.
fn describe(response: &mut Response, meta: &Meta, cached: bool) {
    let headers = response.headers_mut();
    headers.insert(CONTENT_TYPE, value(&meta.content_type));
    headers.insert(ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    // The address is stable but the bytes behind it may be re-downloaded; do not let
    // a browser or proxy keep its own copy.
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        CACHE_STATE,
        HeaderValue::from_static(if cached { "disk" } else { "progressive" }),
    );
    if let Some(duration) = meta.duration {
        headers.insert(DURATION, value(&format!("{duration:.2}")));
    }
}

pub async fn stream(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(query): Query<StreamQuery>,
    method: Method,
    headers: HeaderMap,
) -> Response {
    if !is_video_id(&id) {
        return invalid_id();
    }
    if let Err(refused) = state
        .accounts
        .may_listen(&headers, query.t.as_deref())
        .await
    {
        return refused.into_response();
    }
    let (quality, container) = wanted(&query, &headers);
    let unavailable = |reason: String| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "error": reason })),
        )
            .into_response()
    };

    let need = if query.ahead.as_deref() == Some("1") {
        Need::Ahead
    } else {
        Need::Now
    };
    let handle = match state.stream.open(&id, quality, container, need) {
        Ok(handle) => handle,
        Err(reason) => return unavailable(reason),
    };
    state.loudness.schedule(&id, &handle);
    let meta = match handle.meta().await {
        Ok(meta) => meta,
        Err(reason) => return unavailable(reason),
    };
    let cached = matches!(handle, Handle::Entry(_));
    let head = method == Method::HEAD;

    let Some(total) = meta.size else {
        // A source that does not say how long the file is: send it as it comes.
        let body = if head {
            Body::empty()
        } else {
            Body::from_stream(handle.read(0, None))
        };
        let mut response = Response::new(body);
        describe(&mut response, &meta, cached);
        return response;
    };

    let range = headers.get(RANGE).and_then(|value| value.to_str().ok());
    let (status, start, end) = match parse_range(range, total) {
        RangeRequest::Unsatisfiable => {
            let mut response = StatusCode::RANGE_NOT_SATISFIABLE.into_response();
            response
                .headers_mut()
                .insert(CONTENT_RANGE, value(&format!("bytes */{total}")));
            return response;
        }
        RangeRequest::Whole => (StatusCode::OK, 0, total.saturating_sub(1)),
        RangeRequest::Bytes { start, end } => (StatusCode::PARTIAL_CONTENT, start, end),
    };
    let length = if total == 0 { 0 } else { end - start + 1 };

    let body = if head || length == 0 {
        Body::empty()
    } else {
        Body::from_stream(handle.read(start, Some(end)))
    };
    let mut response = Response::new(body);
    *response.status_mut() = status;
    describe(&mut response, &meta, cached);
    let headers = response.headers_mut();
    headers.insert(CONTENT_LENGTH, HeaderValue::from(length));
    if status == StatusCode::PARTIAL_CONTENT {
        headers.insert(
            CONTENT_RANGE,
            value(&format!("bytes {start}-{end}/{total}")),
        );
    }
    response
}

pub async fn loudness(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    if !is_video_id(&id) {
        return invalid_id();
    }
    if let Err(refused) = state.accounts.may_listen(&headers, None).await {
        return refused.into_response();
    }
    let gain = state.loudness.gain(&id).await;
    if gain.is_none() {
        // An earlier scan may have followed an abandoned download. A player
        // polling for its result can pick up the replacement without fetching it.
        for quality in [Quality::Best, Quality::Low] {
            if let Some(handle) = state.stream.peek(&id, quality, Container::Any) {
                state.loudness.schedule(&id, &handle);
                break;
            }
        }
    }
    ([(CACHE_CONTROL, "no-store")], Json(json!({"gainDb": gain}))).into_response()
}

pub async fn resolve(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(query): Query<StreamQuery>,
    headers: HeaderMap,
) -> Response {
    if !is_video_id(&id) {
        return invalid_id();
    }
    if let Err(refused) = state
        .accounts
        .may_listen(&headers, query.t.as_deref())
        .await
    {
        return refused.into_response();
    }
    let (quality, container) = wanted(&query, &headers);
    let failed = |reason: String| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "ok": false, "error": reason })),
        )
            .into_response()
    };

    match state.stream.peek(&id, quality, container) {
        Some(handle @ Handle::Entry(_)) => {
            state.loudness.schedule(&id, &handle);
            return Json(json!({ "ok": true, "cached": "disk" })).into_response();
        }
        Some(Handle::Ingest(ingest)) => {
            let progress = ingest.progress();
            if progress.state == IngestState::Running && progress.meta.is_some() {
                return Json(json!({
                    "ok": true,
                    "cached": "progressive",
                    "bytesReady": progress.available,
                }))
                .into_response();
            }
        }
        None => {}
    }

    // The player asks this for the track after the one playing.
    let handle = match state.stream.open(&id, quality, container, Need::Ahead) {
        Ok(handle) => handle,
        Err(reason) => return failed(reason),
    };
    state.loudness.schedule(&id, &handle);
    match handle.meta().await {
        Ok(meta) => Json(json!({
            "ok": true,
            "cached": "warming",
            "ext": extension(&meta.content_type),
        }))
        .into_response(),
        Err(reason) => failed(reason),
    }
}
