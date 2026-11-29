//! Per-client fixed-window rate limiting, matching the Express server:
//! 600 requests per 60 seconds per IP, with stream chunks, health checks and
//! CORS preflights exempt.
//!
//! Behind a hosting proxy every request arrives from the proxy's address. With
//! `MUSIFY_TRUSTED_PROXIES` set to the number of proxies in front (as Express's
//! `trust proxy`), the client is read from `X-Forwarded-For` instead; without
//! it the header is ignored, since anyone can send one.

use std::{
    collections::HashMap,
    hash::Hash,
    net::{IpAddr, SocketAddr},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use axum::{
    Json,
    extract::{ConnectInfo, Request, State},
    http::{Method, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use serde_json::json;

/// Above this many tracked clients, expired windows are swept on the next request.
const SWEEP_THRESHOLD: usize = 10_000;

#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    Allowed,
    Limited { retry_after: Duration },
}

struct Window {
    count: u32,
    resets_at: Instant,
}

/// Counts requests per key: a client address by default, or anything else
/// worth limiting (an account, say).
pub struct RateLimiter<K = IpAddr> {
    window: Duration,
    max_requests: u32,
    trusted_proxies: usize,
    hits: Mutex<HashMap<K, Window>>,
}

/// The client behind `trusted` proxies: each appends the address it heard from
/// to `X-Forwarded-For`, so the client is that many entries from the end. With
/// no trusted proxies, or a header that does not hold up, the connection's own
/// address.
pub fn client_ip(peer: IpAddr, forwarded_for: Option<&str>, trusted: usize) -> IpAddr {
    if trusted == 0 {
        return peer;
    }
    let Some(header) = forwarded_for else {
        return peer;
    };
    let entries: Vec<&str> = header.split(',').map(str::trim).collect();
    entries
        .len()
        .checked_sub(trusted)
        .and_then(|index| entries.get(index))
        .and_then(|entry| entry.parse().ok())
        .unwrap_or(peer)
}

impl<K: Eq + Hash> RateLimiter<K> {
    pub fn new(max_requests: u32, window: Duration) -> Self {
        Self {
            window,
            max_requests,
            trusted_proxies: 0,
            hits: Mutex::new(HashMap::new()),
        }
    }

    /// Counts clients by `X-Forwarded-For` behind this many proxies.
    pub fn trusting(mut self, proxies: usize) -> Self {
        self.trusted_proxies = proxies;
        self
    }

    pub fn check(&self, client: K, now: Instant) -> Decision {
        // A poisoned lock only means another request panicked mid-update; the
        // counters are still usable.
        let mut hits = self
            .hits
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        if hits.len() > SWEEP_THRESHOLD {
            hits.retain(|_, window| window.resets_at > now);
        }

        match hits.get_mut(&client) {
            Some(window) if window.resets_at > now => {
                window.count += 1;
                if window.count > self.max_requests {
                    Decision::Limited {
                        retry_after: window.resets_at - now,
                    }
                } else {
                    Decision::Allowed
                }
            }
            _ => {
                hits.insert(
                    client,
                    Window {
                        count: 1,
                        resets_at: now + self.window,
                    },
                );
                Decision::Allowed
            }
        }
    }
}

impl RateLimiter {
    /// The limits the Express server shipped with.
    pub fn express_defaults() -> Self {
        Self::new(600, Duration::from_secs(60))
    }
}

/// Requests the limiter never counts.
pub fn is_exempt(method: &Method, path: &str) -> bool {
    method == Method::OPTIONS || path.starts_with("/api/stream") || path == "/api/health"
}

/// Axum middleware for native API routes. Proxied routes are still limited by
/// Express, so this must not wrap the proxy fallback.
pub async fn enforce(
    State(limiter): State<Arc<RateLimiter>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    request: Request,
    next: Next,
) -> Response {
    if is_exempt(request.method(), request.uri().path()) {
        return next.run(request).await;
    }

    let forwarded = request
        .headers()
        .get("x-forwarded-for")
        .and_then(|value| value.to_str().ok());
    let client = client_ip(peer.ip(), forwarded, limiter.trusted_proxies);
    match limiter.check(client, Instant::now()) {
        Decision::Allowed => next.run(request).await,
        Decision::Limited { retry_after } => {
            let seconds = retry_after.as_secs().max(1);
            let message =
                format!("Quá nhiều yêu cầu từ thiết bị này. Vui lòng thử lại sau {seconds} giây.");
            (
                StatusCode::TOO_MANY_REQUESTS,
                [(header::RETRY_AFTER, seconds.to_string())],
                Json(json!({ "error": message })),
            )
                .into_response()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLIENT: IpAddr = IpAddr::V4(std::net::Ipv4Addr::new(10, 0, 0, 1));
    const PROXY: IpAddr = IpAddr::V4(std::net::Ipv4Addr::new(10, 9, 9, 9));

    #[test]
    fn forwarded_addresses_are_ignored_unless_a_proxy_is_trusted() {
        assert_eq!(client_ip(PROXY, Some("1.2.3.4"), 0), PROXY);
        assert_eq!(client_ip(PROXY, None, 1), PROXY);
    }

    #[test]
    fn the_client_is_read_from_the_end_by_the_number_of_trusted_proxies() {
        let client: IpAddr = "1.2.3.4".parse().unwrap();
        // A client can put anything at the front; only what the proxy appended counts.
        assert_eq!(client_ip(PROXY, Some("6.6.6.6, 1.2.3.4"), 1), client);
        assert_eq!(client_ip(PROXY, Some("1.2.3.4, 10.0.0.2"), 2), client);
        assert_eq!(client_ip(PROXY, Some("1.2.3.4"), 2), PROXY);
        assert_eq!(client_ip(PROXY, Some("not an address"), 1), PROXY);
    }
    const OTHER: IpAddr = IpAddr::V4(std::net::Ipv4Addr::new(10, 0, 0, 2));

    #[test]
    fn allows_up_to_the_limit_then_reports_time_left() {
        let limiter: RateLimiter = RateLimiter::new(3, Duration::from_secs(60));
        let start = Instant::now();
        for _ in 0..3 {
            assert_eq!(limiter.check(CLIENT, start), Decision::Allowed);
        }
        let later = start + Duration::from_secs(20);
        assert_eq!(
            limiter.check(CLIENT, later),
            Decision::Limited {
                retry_after: Duration::from_secs(40)
            }
        );
    }

    #[test]
    fn clients_are_counted_separately() {
        let limiter: RateLimiter = RateLimiter::new(1, Duration::from_secs(60));
        let now = Instant::now();
        assert_eq!(limiter.check(CLIENT, now), Decision::Allowed);
        assert_eq!(limiter.check(OTHER, now), Decision::Allowed);
        assert!(matches!(
            limiter.check(CLIENT, now),
            Decision::Limited { .. }
        ));
    }

    #[test]
    fn a_new_window_starts_after_the_old_one_expires() {
        let limiter: RateLimiter = RateLimiter::new(1, Duration::from_secs(60));
        let start = Instant::now();
        assert_eq!(limiter.check(CLIENT, start), Decision::Allowed);
        assert!(matches!(
            limiter.check(CLIENT, start),
            Decision::Limited { .. }
        ));
        assert_eq!(
            limiter.check(CLIENT, start + Duration::from_secs(60)),
            Decision::Allowed
        );
    }

    #[test]
    fn exemptions_match_the_express_server() {
        assert!(is_exempt(&Method::OPTIONS, "/api/search"));
        assert!(is_exempt(&Method::GET, "/api/stream/abc"));
        assert!(is_exempt(&Method::GET, "/api/health"));
        assert!(!is_exempt(&Method::GET, "/api/search"));
        assert!(!is_exempt(&Method::GET, "/api/healthz"));
    }
}
