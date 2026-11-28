//! Forwards requests to the Express server that still owns the unported
//! routes. Bodies are streamed in both directions, so audio with `Range`
//! passes through untouched, and WebSocket upgrades are tunnelled.

use std::{net::SocketAddr, sync::Arc, time::Duration};

use axum::{
    Json,
    body::Body,
    extract::Request,
    http::{
        HeaderMap, HeaderValue, StatusCode, Uri, Version,
        header::{self, HeaderName},
    },
    response::{IntoResponse, Response},
};
use http_body_util::BodyExt;
use hyper_util::{
    client::legacy::{Client, connect::HttpConnector},
    rt::{TokioExecutor, TokioIo},
};
use serde_json::{Value, json};

/// Headers that describe one connection and must not be forwarded (RFC 9110 §7.6.1).
const HOP_BY_HOP: [HeaderName; 8] = [
    header::CONNECTION,
    HeaderName::from_static("keep-alive"),
    header::PROXY_AUTHENTICATE,
    header::PROXY_AUTHORIZATION,
    header::TE,
    header::TRAILER,
    header::TRANSFER_ENCODING,
    header::UPGRADE,
];

const X_FORWARDED_FOR: HeaderName = HeaderName::from_static("x-forwarded-for");
const X_FORWARDED_HOST: HeaderName = HeaderName::from_static("x-forwarded-host");
const X_FORWARDED_PROTO: HeaderName = HeaderName::from_static("x-forwarded-proto");

#[derive(Clone)]
pub struct LegacyProxy {
    client: Client<HttpConnector, Body>,
    base: Arc<str>,
}

/// True when the request asks to switch protocols (a WebSocket handshake).
pub fn wants_upgrade(headers: &HeaderMap) -> bool {
    let connection_upgrade = headers
        .get_all(header::CONNECTION)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .any(|token| token.trim().eq_ignore_ascii_case("upgrade"));
    connection_upgrade && headers.contains_key(header::UPGRADE)
}

/// Builds the upstream URL for a request path and query.
pub fn target_uri(base: &str, uri: &Uri) -> Result<Uri, axum::http::uri::InvalidUri> {
    let path_and_query = uri.path_and_query().map_or("/", |pq| pq.as_str());
    format!("{base}{path_and_query}").parse()
}

fn strip_hop_by_hop(headers: &mut HeaderMap) {
    // Headers named in `Connection` are hop-by-hop too.
    let named: Vec<HeaderName> = headers
        .get_all(header::CONNECTION)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .filter_map(|token| token.trim().parse().ok())
        .collect();
    for name in named.iter().chain(HOP_BY_HOP.iter()) {
        headers.remove(name);
    }
}

fn bad_gateway(reason: &str) -> Response {
    (StatusCode::BAD_GATEWAY, Json(json!({ "error": reason }))).into_response()
}

impl LegacyProxy {
    pub fn new(base: &str) -> Self {
        let mut connector = HttpConnector::new();
        connector.set_connect_timeout(Some(Duration::from_secs(5)));
        connector.set_nodelay(true);
        let client = Client::builder(TokioExecutor::new())
            .pool_idle_timeout(Duration::from_secs(30))
            .build(connector);
        Self {
            client,
            base: Arc::from(base),
        }
    }

    /// Forwards one request and returns the upstream response.
    pub async fn forward(&self, peer: SocketAddr, mut request: Request) -> Response {
        let uri = match target_uri(&self.base, request.uri()) {
            Ok(uri) => uri,
            Err(_) => return bad_gateway("Không chuyển tiếp được yêu cầu."),
        };

        let upgrade = wants_upgrade(request.headers());
        let upgrade_protocol = request.headers().get(header::UPGRADE).cloned();
        // Must be taken before the request is handed to the client.
        let client_upgrade = upgrade.then(|| hyper::upgrade::on(&mut request));

        let original_host = request.headers().get(header::HOST).cloned();
        let headers = request.headers_mut();
        strip_hop_by_hop(headers);
        headers.remove(header::HOST); // the client sets it from the target URI

        if let Some(host) = original_host {
            headers.insert(X_FORWARDED_HOST, host);
        }
        headers.insert(X_FORWARDED_PROTO, HeaderValue::from_static("http"));
        let forwarded_for = match headers.get(&X_FORWARDED_FOR).and_then(|v| v.to_str().ok()) {
            Some(existing) => format!("{existing}, {}", peer.ip()),
            None => peer.ip().to_string(),
        };
        if let Ok(value) = HeaderValue::from_str(&forwarded_for) {
            headers.insert(X_FORWARDED_FOR, value);
        }
        if let Some(protocol) = upgrade_protocol.filter(|_| upgrade) {
            headers.insert(header::CONNECTION, HeaderValue::from_static("upgrade"));
            headers.insert(header::UPGRADE, protocol);
        }

        *request.uri_mut() = uri;
        *request.version_mut() = Version::HTTP_11;

        let mut upstream = match self.client.request(request).await {
            Ok(response) => response,
            Err(error) => {
                tracing::warn!(%error, "legacy server did not answer");
                return bad_gateway("Máy chủ nhạc chưa sẵn sàng. Vui lòng thử lại sau.");
            }
        };

        if upstream.status() == StatusCode::SWITCHING_PROTOCOLS {
            let Some(client_upgrade) = client_upgrade else {
                return bad_gateway("Máy chủ nhạc trả về phản hồi không hợp lệ.");
            };
            let upstream_upgrade = hyper::upgrade::on(&mut upstream);
            tokio::spawn(async move {
                match tokio::try_join!(client_upgrade, upstream_upgrade) {
                    Ok((client_io, upstream_io)) => {
                        let mut client_io = TokioIo::new(client_io);
                        let mut upstream_io = TokioIo::new(upstream_io);
                        // Ends when either side closes; an error here is just a dropped socket.
                        let _ =
                            tokio::io::copy_bidirectional(&mut client_io, &mut upstream_io).await;
                    }
                    Err(error) => tracing::debug!(%error, "upgrade tunnel was not established"),
                }
            });
            // Keep `Connection` and `Upgrade`: the browser needs them to finish the handshake.
            let (parts, _) = upstream.into_parts();
            return Response::from_parts(parts, Body::empty());
        }

        let (mut parts, body) = upstream.into_parts();
        strip_hop_by_hop(&mut parts.headers);
        Response::from_parts(parts, Body::new(body))
    }

    /// Asks the legacy server for `path` with the caller's credentials and
    /// returns its status and body. Used to let Express decide who is an admin
    /// while it still owns the accounts.
    pub async fn ask(
        &self,
        path: &str,
        authorization: Option<&HeaderValue>,
        timeout: Duration,
    ) -> Result<(StatusCode, bytes::Bytes), String> {
        let uri: Uri = format!("{}{path}", self.base)
            .parse()
            .map_err(|_| "bad path".to_owned())?;
        let mut builder = Request::builder()
            .uri(uri)
            .header(header::ACCEPT, "application/json");
        if let Some(value) = authorization {
            builder = builder.header(header::AUTHORIZATION, value);
        }
        let request = builder
            .body(Body::empty())
            .map_err(|error| error.to_string())?;
        let fetch = async {
            let response = self
                .client
                .request(request)
                .await
                .map_err(|e| e.to_string())?;
            let status = response.status();
            let bytes = response
                .into_body()
                .collect()
                .await
                .map_err(|e| e.to_string())?
                .to_bytes();
            Ok::<_, String>((status, bytes))
        };
        tokio::time::timeout(timeout, fetch)
            .await
            .map_err(|_| "timed out".to_owned())?
    }

    /// Fetches a small JSON document from the legacy server.
    pub async fn get_json(&self, path: &str, timeout: Duration) -> Result<Value, String> {
        let uri: Uri = format!("{}{path}", self.base)
            .parse()
            .map_err(|_| "bad path".to_owned())?;
        let request = Request::builder()
            .uri(uri)
            .header(header::ACCEPT, "application/json")
            .body(Body::empty())
            .map_err(|error| error.to_string())?;

        let fetch = async {
            let response = self
                .client
                .request(request)
                .await
                .map_err(|e| e.to_string())?;
            let bytes = response
                .into_body()
                .collect()
                .await
                .map_err(|e| e.to_string())?
                .to_bytes();
            serde_json::from_slice::<Value>(&bytes).map_err(|e| e.to_string())
        };
        tokio::time::timeout(timeout, fetch)
            .await
            .map_err(|_| "timed out".to_owned())?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in pairs {
            map.append(
                name.parse::<HeaderName>().unwrap(),
                HeaderValue::from_str(value).unwrap(),
            );
        }
        map
    }

    #[test]
    fn detects_websocket_handshakes_only() {
        assert!(wants_upgrade(&headers(&[
            ("connection", "keep-alive, Upgrade"),
            ("upgrade", "websocket")
        ])));
        assert!(!wants_upgrade(&headers(&[("connection", "keep-alive")])));
        assert!(!wants_upgrade(&headers(&[("upgrade", "websocket")])));
    }

    #[test]
    fn target_keeps_path_and_query() {
        let uri: Uri = "/api/charts?region=vn&limit=5".parse().unwrap();
        assert_eq!(
            target_uri("http://127.0.0.1:4001", &uri)
                .unwrap()
                .to_string(),
            "http://127.0.0.1:4001/api/charts?region=vn&limit=5"
        );
    }

    #[test]
    fn hop_by_hop_headers_are_removed_including_those_named_by_connection() {
        let mut map = headers(&[
            ("connection", "close, x-private"),
            ("x-private", "1"),
            ("transfer-encoding", "chunked"),
            ("range", "bytes=0-99"),
            ("content-type", "audio/mp4"),
        ]);
        strip_hop_by_hop(&mut map);
        assert!(map.get("connection").is_none());
        assert!(map.get("x-private").is_none());
        assert!(map.get("transfer-encoding").is_none());
        assert_eq!(map.get("range").unwrap(), "bytes=0-99");
        assert_eq!(map.get("content-type").unwrap(), "audio/mp4");
    }
}
