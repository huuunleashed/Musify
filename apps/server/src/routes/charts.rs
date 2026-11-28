//! `GET /api/charts?region=vn&limit=30&refresh=0`
//!
//! Charts move slowly and cost several upstream requests, so each
//! (region, limit) is cached for half an hour. `refresh=1` bypasses the cache.

use std::{
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use axum::{
    Json,
    extract::{Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{
    AppState,
    cache::TtlCache,
    charts::{Chart, REGIONS, clamp_limit, load_chart, region},
    ytmusic::YtMusic,
};

const CACHE_TTL: Duration = Duration::from_secs(30 * 60);
const CACHE_CAPACITY: usize = 64;

pub struct ChartsService {
    source: Arc<YtMusic>,
    cache: TtlCache<String, Chart>,
}

impl ChartsService {
    pub fn new(source: Arc<YtMusic>) -> Self {
        Self {
            source,
            cache: TtlCache::new(CACHE_TTL, CACHE_CAPACITY),
        }
    }
}

#[derive(Deserialize)]
pub struct ChartsQuery {
    #[serde(default)]
    region: String,
    /// Text, because the old server accepted anything and fell back to the default.
    #[serde(default)]
    limit: String,
    #[serde(default)]
    refresh: String,
}

/// The chart plus whether it came from the cache, in the old server's field order.
#[derive(Serialize)]
struct ChartResponse {
    #[serde(flatten)]
    chart: Chart,
    cached: bool,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}

pub async fn charts(State(state): State<AppState>, Query(query): Query<ChartsQuery>) -> Response {
    let requested = query.region.trim().to_lowercase();
    let region_id = if requested.is_empty() {
        "vn"
    } else {
        requested.as_str()
    };
    let Some(region) = region(region_id) else {
        let supported: Vec<&str> = REGIONS.iter().map(|region| region.id).collect();
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Invalid chart region.", "supportedRegions": supported })),
        )
            .into_response();
    };

    let limit = clamp_limit(query.limit.trim().parse::<f64>().ok());
    let refresh = matches!(query.refresh.as_str(), "1" | "true");
    let service = &state.charts;
    let key = format!("charts:{}:{limit}", region.id);

    if !refresh && let Some(chart) = service.cache.get(&key) {
        return Json(ChartResponse {
            chart,
            cached: true,
        })
        .into_response();
    }

    match load_chart(service.source.as_ref(), region, limit, now_ms()).await {
        Ok(chart) => {
            service.cache.insert(key, chart.clone());
            Json(ChartResponse {
                chart,
                cached: false,
            })
            .into_response()
        }
        Err(error) => {
            tracing::error!(region = region.id, %error, "chart could not be loaded");
            (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "error": "Failed to load music charts." })),
            )
                .into_response()
        }
    }
}
