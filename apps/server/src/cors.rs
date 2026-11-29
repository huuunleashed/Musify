//! Cross-origin policy for routes this server answers itself. It mirrors the
//! Express server so both halves of the API accept the same callers.

use axum::http::{HeaderName, HeaderValue, Method, header};
use tower_http::cors::{AllowOrigin, CorsLayer};

/// Origins always accepted: the phone app shells. Deployed sites are named in
/// `CORS_ORIGIN`; nothing else on the web may call with the listener's cookies.
const FIXED_ORIGINS: [&str; 2] = ["capacitor://localhost", "ionic://localhost"];

/// Splits `scheme://host[:port]` into scheme and host. No path is expected in an Origin.
fn split_origin(origin: &str) -> Option<(&str, &str)> {
    let (scheme, rest) = origin.split_once("://")?;
    let authority = rest.split('/').next().unwrap_or(rest);
    let host = if let Some(bracketed) = authority.strip_prefix('[') {
        bracketed.split(']').next().unwrap_or(bracketed) // IPv6 literal
    } else {
        authority
            .rsplit_once(':')
            .map_or(authority, |(host, _)| host)
    };
    (!scheme.is_empty() && !host.is_empty()).then_some((scheme, host))
}

/// Whether a browser origin may call the API with credentials.
pub fn is_allowed_origin(origin: &str, configured: &[String]) -> bool {
    if origin == "null" {
        return true; // sandboxed documents and some WebViews
    }
    if FIXED_ORIGINS.contains(&origin) || configured.iter().any(|allowed| allowed == origin) {
        return true;
    }
    let Some((scheme, host)) = split_origin(origin) else {
        return false;
    };
    let host = host.to_ascii_lowercase();
    matches!(scheme, "http" | "https" | "capacitor" | "ionic")
        && (host == "localhost" || host == "127.0.0.1")
}

/// Whether an Origin names the host the request was sent to: the copy of the
/// web app this server serves itself, on whatever address it is deployed.
pub fn is_same_origin(origin: &str, host: Option<&str>) -> bool {
    let (Some(host), Some((scheme, authority))) = (host, origin.split_once("://")) else {
        return false;
    };
    matches!(scheme, "http" | "https") && !host.is_empty() && authority.eq_ignore_ascii_case(host)
}

/// Parses `CORS_ORIGIN`: comma-separated, with `*` and blanks ignored.
pub fn parse_configured(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(str::trim)
        .filter(|origin| !origin.is_empty() && *origin != "*")
        .map(str::to_owned)
        .collect()
}

pub fn layer(configured: Vec<String>) -> CorsLayer {
    CorsLayer::new()
        .allow_origin(AllowOrigin::predicate(move |origin: &HeaderValue, _| {
            origin
                .to_str()
                .is_ok_and(|origin| is_allowed_origin(origin, &configured))
        }))
        .allow_credentials(true)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([
            header::CONTENT_TYPE,
            header::AUTHORIZATION,
            header::RANGE,
            // The cookie routes require it (see `routes::auth`).
            HeaderName::from_static("x-requested-with"),
        ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn allowed(origin: &str) -> bool {
        is_allowed_origin(origin, &["https://staging.example.test".to_owned()])
    }

    #[test]
    fn local_development_origins_are_allowed_on_any_port() {
        assert!(allowed("http://localhost:3100"));
        assert!(allowed("http://127.0.0.1:5173"));
        assert!(allowed("https://localhost"));
        assert!(allowed("capacitor://localhost"));
    }

    #[test]
    fn configured_and_fixed_origins_are_allowed() {
        assert!(allowed("https://staging.example.test"));
        assert!(allowed("ionic://localhost"));
        assert!(allowed("null"));
    }

    #[test]
    fn other_sites_on_shared_hosts_are_rejected() {
        // Allowing a whole hosting domain would let any site on it call with cookies.
        assert!(!allowed("https://someone-else.github.io"));
        assert!(!allowed("https://preview-123.run.app"));
        assert!(!allowed("app://anything"));
    }

    #[test]
    fn look_alike_and_plain_http_remote_origins_are_rejected() {
        assert!(!allowed("https://evil.example"));
        assert!(!allowed("http://staging.example.test"));
        assert!(!allowed("https://staging.example.test.evil.example"));
        assert!(!allowed("https://localhost.evil.example"));
        assert!(!allowed("http://192.168.1.20:3000"));
        assert!(!allowed("not an origin"));
    }

    #[test]
    fn same_origin_means_the_host_the_request_was_sent_to() {
        assert!(is_same_origin(
            "https://musify.up.railway.app",
            Some("musify.up.railway.app")
        ));
        assert!(is_same_origin(
            "http://localhost:4000",
            Some("localhost:4000")
        ));
        assert!(!is_same_origin(
            "https://evil.example",
            Some("musify.up.railway.app")
        ));
        assert!(!is_same_origin(
            "https://musify.up.railway.app.evil.example",
            Some("musify.up.railway.app")
        ));
        assert!(!is_same_origin("https://musify.up.railway.app", None));
        assert!(!is_same_origin("null", Some("null")));
    }

    #[test]
    fn configured_origins_ignore_wildcards_and_blanks() {
        assert_eq!(
            parse_configured("http://localhost:3000, *, ,https://a.test"),
            vec!["http://localhost:3000", "https://a.test"]
        );
    }
}
