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
    direct: bool,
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
            .timeout_global(Some(if self.direct {
                req.timeout.min(Duration::from_secs(5))
            } else {
                req.timeout
            }))
            .build()
            .call()
            .map_err(fetch_error)?;
        let status = resp.status().as_u16();
        if matches!(req.method, FetchMethod::Head) && status == REFUSED {
            // Rune would ask again for 35 s, and the listener would watch a spinner: the server
            // has already tried every way it has. Its reason is in the body a GET carries.
            let mut refused = FetchError::disconnected(refusal(status, self.reason(req)));
            refused.retryable = false;
            return Err(refused);
        }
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

impl Ureq {
    /// Why the server will not serve this track, in its own words.
    fn reason(&self, req: &FetchRequest) -> Option<String> {
        let mut b = self.agent.get(req.url.as_str());
        for (k, v) in req.to_http_headers() {
            if !k.eq_ignore_ascii_case("range") {
                b = b.header(k, v);
            }
        }
        let mut resp = b
            .config()
            .timeout_global(Some(REASON_WAIT))
            .build()
            .call()
            .ok()?;
        if resp.status().as_u16() != REFUSED {
            return None;
        }
        let body = resp
            .body_mut()
            .with_config()
            .limit(4096)
            .read_to_vec()
            .ok()?;
        reason_in(&body)
    }
}

/// The status the server answers with when it cannot get a track's audio (`routes/stream.rs`).
const REFUSED: u16 = 503;
/// The reason is a courtesy: it must not keep the failure back.
const REASON_WAIT: Duration = Duration::from_secs(3);
/// What a refusal's message begins with; the server's reason follows `": "`.
pub const REFUSAL: &str = "HTTP 503";

fn refusal(status: u16, reason: Option<String>) -> String {
    match reason {
        Some(reason) => format!("HTTP {status}: {reason}"),
        None => format!("HTTP {status}"),
    }
}

fn reason_in(body: &[u8]) -> Option<String> {
    let json: serde_json::Value = serde_json::from_slice(body).ok()?;
    let reason = json.get("error")?.as_str()?.trim();
    (!reason.is_empty()).then(|| reason.to_owned())
}

/// The server's own reason in a failure that carries one.
pub fn reason_of(why: &str) -> Option<&str> {
    let (_, reason) = why.split_once(REFUSAL)?;
    let reason = reason.strip_prefix(": ")?.trim();
    (!reason.is_empty()).then_some(reason)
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
    open_with(url, token, false)
}

pub fn direct(url: &str) -> Result<HttpRangeStream, String> {
    open_with(url, None, true)
}

fn open_with(url: &str, token: Option<&str>, direct: bool) -> Result<HttpRangeStream, String> {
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
    let mut builder = HttpRangeStream::builder(url, Arc::new(Ureq { agent, direct }))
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
    if direct {
        builder = builder.reconnect_policy(rune_media::ReconnectPolicy {
            max_attempts_per_read: 1,
            max_retry_window: Duration::from_secs(5),
            ..Default::default()
        });
    }
    if let Some(t) = token {
        builder = builder.header("Authorization", format!("Bearer {t}"));
    }
    builder.open().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::time::Instant;

    use super::*;

    /// A server that cannot get the audio, as the live one answers when YouTube refuses it.
    fn refusing(body: &'static str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
        let port = listener.local_addr().expect("an address").port();
        std::thread::spawn(move || {
            for mut client in listener.incoming().flatten() {
                std::thread::spawn(move || {
                    let mut reader = BufReader::new(client.try_clone().expect("a reader"));
                    loop {
                        let mut line = String::new();
                        if reader.read_line(&mut line).unwrap_or(0) == 0 {
                            return;
                        }
                        let head = line.starts_with("HEAD");
                        while reader.read_line(&mut line).unwrap_or(0) > 2 {
                            line.clear();
                        }
                        let answer = format!(
                            "HTTP/1.1 503 Service Unavailable\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                            body.len(),
                            if head { "" } else { body },
                        );
                        if client.write_all(answer.as_bytes()).is_err() {
                            return;
                        }
                    }
                });
            }
        });
        format!("http://localhost:{port}/track")
    }

    #[test]
    fn a_refusal_is_reported_at_once_with_the_servers_reason() {
        let began = Instant::now();
        let Err(why) = open(
            &refusing(r#"{"error":"YouTube đang từ chối máy chủ này."}"#),
            None,
        ) else {
            panic!("a refusing server opened");
        };
        assert!(
            began.elapsed() < Duration::from_secs(5),
            "{:?}",
            began.elapsed()
        );
        assert_eq!(
            reason_of(&why),
            Some("YouTube đang từ chối máy chủ này."),
            "{why}"
        );
    }

    #[test]
    fn a_refusal_without_a_reason_is_still_a_refusal() {
        let Err(why) = open(&refusing("not json"), None) else {
            panic!("a refusing server opened");
        };
        assert!(why.contains(REFUSAL), "{why}");
        assert_eq!(reason_of(&why), None);
        assert_eq!(
            reason_of("remote stream offline after 30000ms: timeout"),
            None
        );
    }
}
