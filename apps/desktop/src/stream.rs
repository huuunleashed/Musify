//! Audio over HTTP `Range`, for Rune's player.
//!
//! Handing Media Foundation the address directly left the clip "playing" at 0:00 (it never
//! read the fragmented MP4 the server sends) and Rune cannot pass request headers to it on
//! Windows. Rune's `HttpRangeStream` reads through a transport the app supplies instead: this
//! one is ureq, so the session travels as a Bearer header, and Rune does the chunk cache,
//! seeking, look-ahead and reconnecting.

use std::sync::Arc;
use std::time::Duration;

use rune_media::{
    FetchError, FetchMethod, FetchRequest, FetchResponse, HttpRangeStream, RangeFetcher, UrlPolicy,
};
use ureq::Agent;

struct Ureq {
    agent: Agent,
}

impl RangeFetcher for Ureq {
    fn fetch(&self, req: &FetchRequest) -> Result<FetchResponse, FetchError> {
        let url = req.url.as_str();
        let mut b = match req.method {
            FetchMethod::Head => self.agent.head(url),
            _ => self.agent.get(url),
        };
        for (k, v) in req.to_http_headers() {
            b = b.header(k, v);
        }
        let mut resp = b
            .config()
            .timeout_global(Some(req.timeout))
            .build()
            .call()
            .map_err(fetch_error)?;
        let status = resp.status().as_u16();
        let headers = resp
            .headers()
            .iter()
            .filter_map(|(k, v)| Some((k.as_str().to_owned(), v.to_str().ok()?.to_owned())))
            .collect();
        let body = if matches!(req.method, FetchMethod::Head) {
            Vec::new()
        } else {
            resp.body_mut()
                .with_config()
                .limit(req.max_body_bytes as u64)
                .read_to_vec()
                .map_err(fetch_error)?
        };
        Ok(FetchResponse {
            status,
            headers,
            body,
        })
    }
}

fn fetch_error(e: ureq::Error) -> FetchError {
    match e {
        ureq::Error::Timeout(_) => FetchError::timeout(e.to_string()),
        ureq::Error::Tls(_) => FetchError::tls(e.to_string()),
        ureq::Error::HostNotFound => FetchError::dns(e.to_string()),
        _ => FetchError::disconnected(e.to_string()),
    }
}

/// Opens a track's audio. Blocks (it asks the server for the file's size first): call it on
/// a worker.
pub fn open(url: &str, token: Option<&str>) -> Result<HttpRangeStream, String> {
    let agent = Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .timeout_connect(Some(Duration::from_secs(10)))
        .user_agent(concat!(
            "MusifyDesktop/",
            env!("CARGO_PKG_VERSION"),
            " (Windows)"
        ))
        .build()
        .into();
    let mut policy = if url.starts_with("http://") {
        UrlPolicy::allow_local_dev()
    } else {
        UrlPolicy::strict()
    };
    if url.starts_with("http://") {
        // Only a debug build points at http (the local server, see `config`).
        policy.allow_http = true;
    }
    let mut builder = HttpRangeStream::builder(url, Arc::new(Ureq { agent }))
        .url_policy(policy)
        .mime("audio/mp4")
        .ext("m4a");
    if let Some(t) = token {
        builder = builder.header("Authorization", format!("Bearer {t}"));
    }
    builder.open().map_err(|e| e.to_string())
}
