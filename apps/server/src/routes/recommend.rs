//! `GET /api/recommendations?trackId=…&limit=25` and
//! `GET|POST /api/recommendations/personalized`
//!
//! The first: tracks to play after a given one, from the source's "radio".
//! The second: a shelf of suggestions for a listener, from what their device
//! says they like (see `crate::recommend`).

use std::{sync::Arc, time::Duration};

use axum::{
    Json,
    body::Bytes,
    extract::{Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    AppState,
    cache::TtlCache,
    recommend::{
        self, DEFAULT_LIMIT as PERSONAL_DEFAULT, MAX_LIMIT as PERSONAL_MAX, MAX_SHUFFLE_SEED,
        MIN_LIMIT as PERSONAL_MIN, Origin, Taste,
    },
    search::{SearchTrack, search_track},
    ytmusic::{SearchSource, UNKNOWN_ARTIST, YtMusic, is_video_id},
};

const DEFAULT_LIMIT: usize = 25;
const MAX_LIMIT: usize = 50;

#[derive(Deserialize)]
pub struct RecommendQuery {
    #[serde(default, rename = "trackId")]
    track_id: String,
    #[serde(default)]
    limit: String,
}

/// The requested number of tracks: the default for anything that is not a
/// positive number, capped at the maximum.
fn clamp_limit(raw: &str) -> usize {
    match raw.trim().parse::<f64>() {
        Ok(value) if value.is_finite() && value >= 1.0 => (value as usize).min(MAX_LIMIT),
        _ => DEFAULT_LIMIT,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Recommendations<'a> {
    track_id: &'a str,
    cached: bool,
    results: Vec<SearchTrack>,
}

pub async fn recommendations(
    State(state): State<AppState>,
    Query(params): Query<RecommendQuery>,
) -> Response {
    let track_id = params.track_id.trim();
    if !is_video_id(track_id) {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Invalid or missing trackId." })),
        )
            .into_response();
    }
    let limit = clamp_limit(&params.limit);

    let service = &state.search;
    let key = format!("reco:{limit}:{track_id}");
    if let Some(results) = service.radios.get(&key) {
        return Json(Recommendations {
            track_id,
            cached: true,
            results,
        })
        .into_response();
    }

    match service.source.radio(track_id).await {
        Ok(tracks) => {
            let results: Vec<SearchTrack> = tracks
                .into_iter()
                .filter(|track| track.id != track_id && !track.id.is_empty())
                .take(limit)
                .map(|track| search_track(track, UNKNOWN_ARTIST))
                .collect();
            service.radios.insert(key, results.clone());
            Json(Recommendations {
                track_id,
                cached: false,
                results,
            })
            .into_response()
        }
        Err(cause) => {
            tracing::error!(track_id, %cause, "recommendations could not be loaded");
            (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "error": "Failed to fetch recommendations." })),
            )
                .into_response()
        }
    }
}

// --- Personalised ------------------------------------------------------------------

const MAX_SEEDS: usize = 5;
const MAX_ARTISTS: usize = 5;
const MAX_ARTIST_LENGTH: usize = 60;
const MAX_GENRES: usize = 4;
const MAX_GENRE_LENGTH: usize = 40;
const MAX_EXCLUDED: usize = 60;

type Pools = Vec<(Origin, Vec<SearchTrack>)>;

/// What the leads found, by plan. The blend is cheap and depends on what the
/// listener has heard since, so it runs on every request.
pub struct RecommendService {
    source: Arc<YtMusic>,
    leads: TtlCache<String, Pools>,
}

impl RecommendService {
    pub fn new(source: Arc<YtMusic>, ttl: Duration) -> Self {
        Self {
            source,
            leads: TtlCache::new(ttl, 500),
        }
    }
}

/// A request's raw values, whichever way they arrived.
#[derive(Debug, Default, PartialEq)]
struct Raw {
    seeds: Vec<String>,
    artists: Vec<String>,
    genres: Vec<String>,
    exclude: Vec<String>,
    limit: Option<Value>,
    refresh: bool,
    shuffle_seed: Option<Value>,
}

/// A JavaScript `Number(value)`, for the values these routes accept.
fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) if text.trim().is_empty() => Some(0.0),
        Value::String(text) => text.trim().parse().ok(),
        Value::Bool(flag) => Some(if *flag { 1.0 } else { 0.0 }),
        Value::Null => Some(0.0),
        _ => None,
    }
}

/// The length of the shelf: 14 unless a usable number is given, then held to 4–24.
fn shelf_length(value: Option<&Value>) -> usize {
    let wanted = value
        .and_then(number)
        .filter(|n| !n.is_nan() && *n != 0.0)
        .unwrap_or(PERSONAL_DEFAULT as f64);
    wanted
        .clamp(PERSONAL_MIN as f64, PERSONAL_MAX as f64)
        .floor() as usize
}

/// A whole number from 0 up, at most `MAX_SHUFFLE_SEED`; 0 for anything else.
fn shuffle_seed(value: Option<&Value>) -> u32 {
    match value.and_then(number) {
        Some(n) if n.fract() == 0.0 && n >= 0.0 => n.min(f64::from(MAX_SHUFFLE_SEED)) as u32,
        _ => 0,
    }
}

impl Raw {
    fn taste(&self) -> Taste {
        fn strs(list: &[String]) -> impl Iterator<Item = &str> {
            list.iter().map(String::as_str)
        }
        Taste {
            seeds: recommend::clean_ids(strs(&self.seeds), MAX_SEEDS),
            artists: recommend::clean_labels(strs(&self.artists), MAX_ARTISTS, MAX_ARTIST_LENGTH),
            genres: recommend::clean_labels(strs(&self.genres), MAX_GENRES, MAX_GENRE_LENGTH),
            exclude: recommend::clean_ids(strs(&self.exclude), MAX_EXCLUDED),
            limit: shelf_length(self.limit.as_ref()),
            shuffle_seed: shuffle_seed(self.shuffle_seed.as_ref()),
        }
    }
}

#[derive(Deserialize)]
pub struct PersonalQuery {
    seeds: Option<String>,
    artists: Option<String>,
    genres: Option<String>,
    exclude: Option<String>,
    limit: Option<String>,
    refresh: Option<String>,
    #[serde(rename = "shuffleSeed")]
    shuffle_seed: Option<String>,
}

fn split(raw: Option<&str>, separator: char) -> Vec<String> {
    raw.map(|text| {
        text.split(separator)
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .map(str::to_owned)
            .collect()
    })
    .unwrap_or_default()
}

fn flag(value: Option<&Value>) -> bool {
    matches!(value, Some(Value::Bool(true)))
        || matches!(value, Some(Value::String(text)) if text == "1" || text == "true")
}

impl From<PersonalQuery> for Raw {
    fn from(query: PersonalQuery) -> Self {
        Self {
            seeds: split(query.seeds.as_deref(), ','),
            artists: split(query.artists.as_deref(), '|'),
            genres: split(query.genres.as_deref(), '|'),
            exclude: split(query.exclude.as_deref(), ','),
            limit: query.limit.map(Value::String),
            refresh: flag(query.refresh.map(Value::String).as_ref()),
            shuffle_seed: query.shuffle_seed.map(Value::String),
        }
    }
}

/// A JSON body as sent by older clients. Anything that is not an object, or
/// not JSON at all, counts as empty.
fn from_body(body: &[u8]) -> Raw {
    let Ok(Value::Object(fields)) = serde_json::from_slice::<Value>(body) else {
        return Raw::default();
    };
    let strings = |name: &str| match fields.get(name) {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|item| item.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    };
    Raw {
        seeds: strings("seedTrackIds"),
        artists: strings("artists"),
        genres: strings("genres"),
        exclude: strings("excludeIds"),
        limit: fields.get("limit").cloned(),
        refresh: flag(fields.get("refresh")),
        shuffle_seed: fields.get("shuffleSeed").cloned(),
    }
}

#[derive(Serialize)]
struct Basis {
    artists: Vec<String>,
    genres: Vec<String>,
}

#[derive(Serialize)]
struct Personal {
    cached: bool,
    basis: Basis,
    results: Vec<SearchTrack>,
}

/// Identifies what a plan will fetch: equal keys, equal leads.
fn leads_key(plan: &recommend::Plan, shuffle_seed: u32) -> String {
    format!(
        "{}|{}|{}|{shuffle_seed}",
        plan.seeds.join(","),
        plan.artist.as_deref().unwrap_or("").to_lowercase(),
        plan.genre_query.as_deref().unwrap_or("").to_lowercase(),
    )
}

async fn personal(state: &AppState, raw: Raw) -> Response {
    let taste = raw.taste();
    if taste.seeds.is_empty() && taste.artists.is_empty() && taste.genres.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "At least one seed track, artist, or genre is required." })),
        )
            .into_response();
    }

    let service = &state.recommend;
    let plan = recommend::plan(&taste);
    let key = leads_key(&plan, taste.shuffle_seed);
    let remembered = (!raw.refresh).then(|| service.leads.get(&key)).flatten();
    let cached = remembered.is_some();
    let pools = match remembered {
        Some(pools) => pools,
        None => {
            let Some(pools) =
                recommend::gather(service.source.as_ref(), &plan, taste.shuffle_seed).await
            else {
                return (
                    StatusCode::BAD_GATEWAY,
                    Json(json!({ "error": "Failed to fetch personalized recommendations." })),
                )
                    .into_response();
            };
            service.leads.insert(key, pools.clone());
            pools
        }
    };

    let results = recommend::blend(pools, &taste);
    Json(Personal {
        cached,
        basis: Basis {
            artists: taste.artists,
            genres: taste.genres,
        },
        results,
    })
    .into_response()
}

/// `GET`: no preflight, which some WebViews handle badly.
pub async fn personalized(
    State(state): State<AppState>,
    Query(query): Query<PersonalQuery>,
) -> Response {
    personal(&state, query.into()).await
}

/// `POST` with a JSON body, as the old client sent it.
pub async fn personalized_post(State(state): State<AppState>, body: Bytes) -> Response {
    personal(&state, from_body(&body)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_default_and_cap() {
        assert_eq!(clamp_limit(""), 25);
        assert_eq!(clamp_limit("abc"), 25);
        assert_eq!(clamp_limit("0"), 25);
        assert_eq!(clamp_limit("-3"), 25);
        assert_eq!(clamp_limit("10"), 10);
        assert_eq!(clamp_limit("20.9"), 20);
        assert_eq!(clamp_limit("500"), 50);
    }

    fn text(value: &str) -> Option<Value> {
        Some(Value::String(value.to_owned()))
    }

    #[test]
    fn the_shelf_length_follows_the_old_server() {
        assert_eq!(shelf_length(None), 14);
        assert_eq!(shelf_length(text("").as_ref()), 14);
        assert_eq!(shelf_length(text("abc").as_ref()), 14);
        assert_eq!(shelf_length(text("0").as_ref()), 14);
        assert_eq!(shelf_length(text("2").as_ref()), 4);
        assert_eq!(shelf_length(text("-5").as_ref()), 4);
        assert_eq!(shelf_length(text("7.9").as_ref()), 7);
        assert_eq!(shelf_length(text("100").as_ref()), 24);
        assert_eq!(shelf_length(Some(&json!(10))), 10);
        assert_eq!(shelf_length(Some(&json!([1]))), 14);
    }

    #[test]
    fn the_shuffle_seed_is_a_small_whole_number_or_nothing() {
        assert_eq!(shuffle_seed(None), 0);
        assert_eq!(shuffle_seed(text("3").as_ref()), 3);
        assert_eq!(shuffle_seed(text("3.5").as_ref()), 0);
        assert_eq!(shuffle_seed(text("-1").as_ref()), 0);
        assert_eq!(shuffle_seed(text("5000000").as_ref()), MAX_SHUFFLE_SEED);
        assert_eq!(shuffle_seed(Some(&json!(42))), 42);
    }

    #[test]
    fn a_query_string_is_split_the_way_the_client_joins_it() {
        let raw: Raw = PersonalQuery {
            seeds: Some("XqLsUne19Gs, 9bZkp7q19f0,,".into()),
            artists: Some("Đen|Sơn Tùng M-TP|".into()),
            genres: Some("V-Pop".into()),
            exclude: None,
            limit: Some("8".into()),
            refresh: Some("1".into()),
            shuffle_seed: Some("2".into()),
        }
        .into();
        assert_eq!(raw.seeds, ["XqLsUne19Gs", "9bZkp7q19f0"]);
        assert_eq!(raw.artists, ["Đen", "Sơn Tùng M-TP"]);
        assert!(raw.refresh);
        let taste = raw.taste();
        assert_eq!(taste.limit, 8);
        assert_eq!(taste.shuffle_seed, 2);
        assert_eq!(taste.genres, ["V-Pop"]);
    }

    #[test]
    fn a_json_body_is_read_leniently() {
        let raw = from_body(
            r#"{"seedTrackIds":["XqLsUne19Gs",7,"bad"],"artists":["Đen"],"limit":"9","refresh":true}"#
                .as_bytes(),
        );
        assert_eq!(raw.seeds, ["XqLsUne19Gs", "bad"]);
        assert!(raw.refresh);
        let taste = raw.taste();
        // Invalid ids are dropped when the taste is built.
        assert_eq!(taste.seeds, ["XqLsUne19Gs"]);
        assert_eq!(taste.limit, 9);
        assert_eq!(from_body(b"not json"), Raw::default());
        assert_eq!(from_body(b"[1,2]"), Raw::default());
    }

    #[test]
    fn plans_that_fetch_the_same_share_a_key() {
        let plan = |artist: &str| recommend::Plan {
            seeds: vec!["a".into()],
            artist: Some(artist.into()),
            genre_query: None,
        };
        assert_eq!(leads_key(&plan("Đen"), 0), leads_key(&plan("ĐEN"), 0));
        assert_ne!(leads_key(&plan("Đen"), 0), leads_key(&plan("Đen"), 1));
    }
}
