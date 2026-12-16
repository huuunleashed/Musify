//! Audio over HTTP `Range`, for the player's demuxer (`audio::mp4`).
//!
//! Rune's `HttpRangeStream` reads through a transport the app supplies: this one is ureq, so the
//! session travels as a Bearer header, and Rune does the chunk cache, look-ahead and
//! reconnecting. Its chunks are a quarter of Rune's default, so the first request (the header
//! and the first ten-second fragment, about 160 KB) comes back sooner on a slow line.

use std::sync::Arc;
use std::time::Duration;

use rune_media::{
    ChunkCacheConfig, FetchError, FetchMethod, FetchRequest, FetchResponse, HttpRangeStream,
    PrefetchConfig, RangeFetcher, UrlPolicy,
};

/// A chunk is the smallest range asked for; reading on in order asks for `LOOKAHEAD` more. A
/// request's bytes count only once all of them are in, so a long one that the server holds at
/// its end would keep back music that is ready.
const CHUNK: usize = 64 << 10;
const LOOKAHEAD: usize = 1;
/// What has arrived is kept by `audio::ahead`; this only holds the look-ahead.
const CACHE: usize = 1 << 20;
use ureq::Agent;
use ureq::config::IpFamily;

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
    let mut config = Agent::config_builder();
    if url.starts_with("http://localhost:") {
        // The local server listens on IPv4 only, and Windows takes two seconds to give up on
        // `localhost`'s first address, ::1: every track would start two seconds late.
        config = config.ip_family(IpFamily::Ipv4Only);
    }
    let agent = config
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
        .cache_config(ChunkCacheConfig {
            chunk_size: CHUNK,
            max_memory_bytes: CACHE,
            max_chunks: CACHE / CHUNK,
            ..ChunkCacheConfig::default()
        })
        .prefetch_config(PrefetchConfig {
            lookahead_chunks: LOOKAHEAD,
            max_coalesce_chunks: LOOKAHEAD + 1,
            ..PrefetchConfig::default()
        })
        .mime("audio/mp4")
        .ext("m4a");
    if let Some(t) = token {
        builder = builder.header("Authorization", format!("Bearer {t}"));
    }
    builder.open().map_err(|e| e.to_string())
}
