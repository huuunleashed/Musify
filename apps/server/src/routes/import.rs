//! `POST /api/import/resolve` `{ "url": "…" }`: what a playlist link holds.
//!
//! Reading is in `crate::import`; this route fetches what it needs (a short
//! link's destination, Spotify's embed page) and keeps answers for ten minutes.

use std::{sync::Arc, time::Duration};

use axum::{
    Json,
    body::Bytes,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use reqwest::header::{ACCEPT_LANGUAGE, USER_AGENT};
use serde::Serialize;
use serde_json::{Value, json};

use crate::{
    AppState,
    cache::TtlCache,
    import::{
        ImportError, Imported, Kind, Link, Pasted, SPOTIFY_MISSING, from_spotify_embed,
        from_youtube, link_of, read_pasted, spotify_embed_url,
    },
    ytmusic::YtMusic,
};

const ANSWER_TTL: Duration = Duration::from_secs(10 * 60);
const MAX_URL_LENGTH: usize = 2048;
const INVALID_URL: &str = "Đường link không hợp lệ.";
const SPOTIFY_UNREACHABLE: &str = "Không kết nối được tới Spotify. Thử lại sau giây lát.";
/// Spotify serves its embed page to browsers; ask as one.
const BROWSER: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36";

pub struct ImportService {
    source: Arc<YtMusic>,
    http: reqwest::Client,
    answers: TtlCache<String, Imported>,
}

impl ImportService {
    pub fn new(source: Arc<YtMusic>) -> Result<Self, String> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .redirect(reqwest::redirect::Policy::limited(5))
            .build()
            .map_err(|error| error.to_string())?;
        Ok(Self {
            source,
            http,
            answers: TtlCache::new(ANSWER_TTL, 200),
        })
    }

    /// Where a short link leads. The page itself is not needed, only the address.
    async fn follow(&self, url: reqwest::Url) -> Result<Link, ImportError> {
        let unsupported = || ImportError::Rejected(INVALID_URL.into());
        let response = self
            .http
            .get(url)
            .header(USER_AGENT, BROWSER)
            .send()
            .await
            .map_err(|_| ImportError::Failed(SPOTIFY_UNREACHABLE.into()))?;
        link_of(response.url()).ok_or_else(unsupported)
    }

    async fn spotify(&self, kind: Kind, id: &str) -> Result<Imported, ImportError> {
        let response = self
            .http
            .get(spotify_embed_url(kind, id))
            .header(USER_AGENT, BROWSER)
            .header(ACCEPT_LANGUAGE, "vi,en-US;q=0.9,en;q=0.8")
            .send()
            .await
            .map_err(|_| ImportError::Failed(SPOTIFY_UNREACHABLE.into()))?;
        let status = response.status();
        if status == reqwest::StatusCode::NOT_FOUND {
            return Err(ImportError::Rejected(SPOTIFY_MISSING.into()));
        }
        if !status.is_success() {
            return Err(ImportError::Failed(format!(
                "Spotify trả về lỗi ({}).",
                status.as_u16()
            )));
        }
        let html = response
            .text()
            .await
            .map_err(|_| ImportError::Failed(SPOTIFY_UNREACHABLE.into()))?;
        from_spotify_embed(&html, kind)
    }

    async fn resolve(&self, raw: &str) -> Result<Imported, ImportError> {
        let link = match read_pasted(raw)? {
            Pasted::Link(link) => link,
            Pasted::Short(url) => self.follow(url).await?,
        };
        match link {
            Link::Spotify { kind, id } => self.spotify(kind, &id).await,
            Link::YouTube { list, video } => {
                from_youtube(self.source.as_ref(), list.as_deref(), video.as_deref()).await
            }
        }
    }
}

#[derive(Serialize)]
struct Answer {
    #[serde(flatten)]
    imported: Imported,
    cached: bool,
}

/// The `url` field of a body, as the old server read it: anything that is not
/// a string or number counts as missing.
fn url_of(body: &[u8]) -> String {
    match serde_json::from_slice::<Value>(body) {
        Ok(Value::Object(fields)) => match fields.get("url") {
            Some(Value::String(text)) => text.trim().to_owned(),
            Some(Value::Number(number)) => number.to_string(),
            _ => String::new(),
        },
        _ => String::new(),
    }
}

pub async fn resolve(State(state): State<AppState>, body: Bytes) -> Response {
    let url = url_of(&body);
    if url.is_empty() || url.chars().count() > MAX_URL_LENGTH {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": INVALID_URL })),
        )
            .into_response();
    }

    let service = &state.import;
    if let Some(imported) = service.answers.get(&url) {
        return Json(Answer {
            imported,
            cached: true,
        })
        .into_response();
    }
    match service.resolve(&url).await {
        Ok(imported) => {
            service.answers.insert(url, imported.clone());
            Json(Answer {
                imported,
                cached: false,
            })
            .into_response()
        }
        Err(error) => {
            let status = match error {
                ImportError::Rejected(_) => StatusCode::BAD_REQUEST,
                ImportError::Failed(_) => StatusCode::UNPROCESSABLE_ENTITY,
            };
            (status, Json(json!({ "error": error.message() }))).into_response()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_url_is_read_leniently_from_the_body() {
        assert_eq!(
            url_of(br#"{"url":"  https://youtu.be/x  "}"#),
            "https://youtu.be/x"
        );
        assert_eq!(url_of(br#"{"url":42}"#), "42");
        assert_eq!(url_of(br#"{"url":["a"]}"#), "");
        assert_eq!(url_of(br#"{"link":"a"}"#), "");
        assert_eq!(url_of(b"not json"), "");
    }
}
