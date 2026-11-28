//! Runtime configuration, read once from the environment at startup.

use std::{
    env,
    net::{IpAddr, SocketAddr},
    path::PathBuf,
};

/// The web build next to this crate, wherever the server is started from.
const DEFAULT_WEB_DIST: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../web/dist");

#[derive(Debug, Clone)]
pub struct Config {
    /// Address this server listens on.
    pub listen: SocketAddr,
    /// Base URL of the Express server that still owns the unported routes,
    /// without a trailing slash.
    pub legacy_url: String,
    /// Directory holding the built web app.
    pub web_dist: PathBuf,
    /// Extra browser origins allowed to call the API (`CORS_ORIGIN`, comma-separated).
    pub cors_origins: Vec<String>,
    /// Proxies in front of this server whose `X-Forwarded-For` is believed
    /// (`MUSIFY_TRUSTED_PROXIES`, default 0: none).
    pub trusted_proxies: usize,
    /// Where the server keeps its own files, such as the YouTube client cache (`MUSIFY_DATA_DIR`).
    pub data_dir: PathBuf,
    /// How long a search and its loaded pages are kept (SEARCH_CACHE_TTL, seconds).
    pub search_ttl: std::time::Duration,
    /// How much audio is kept on disk before the least recently played tracks
    /// are deleted (`AUDIO_CACHE_MAX_MB`).
    pub audio_cache_bytes: u64,
}

/// Roughly a thousand tracks at 128 kbps.
const DEFAULT_AUDIO_CACHE_MB: u64 = 4096;

impl Config {
    pub fn from_env() -> Result<Self, String> {
        Self::from_lookup(|key| env::var(key).ok())
    }

    /// Separated from `from_env` so tests can supply their own variables.
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let value = |key: &str| {
            get(key)
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
        };

        let host: IpAddr = value("MUSIFY_HOST")
            .unwrap_or_else(|| "127.0.0.1".into())
            .parse()
            .map_err(|_| "MUSIFY_HOST must be an IP address".to_owned())?;
        let port: u16 = value("MUSIFY_PORT")
            .unwrap_or_else(|| "4000".into())
            .parse()
            .map_err(|_| "MUSIFY_PORT must be a port number".to_owned())?;

        let legacy_url = value("MUSIFY_LEGACY_URL")
            .unwrap_or_else(|| "http://127.0.0.1:4001".into())
            .trim_end_matches('/')
            .to_owned();
        // The proxy speaks plain HTTP/1.1 to a server on the same machine or network.
        if !legacy_url.starts_with("http://") {
            return Err("MUSIFY_LEGACY_URL must start with http://".into());
        }

        let web_dist =
            PathBuf::from(value("MUSIFY_WEB_DIST").unwrap_or_else(|| DEFAULT_WEB_DIST.into()));

        Ok(Self {
            listen: SocketAddr::new(host, port),
            legacy_url,
            web_dist,
            search_ttl: std::time::Duration::from_secs(
                value("SEARCH_CACHE_TTL")
                    .and_then(|raw| raw.parse::<u64>().ok())
                    .filter(|seconds| *seconds > 0)
                    .unwrap_or(600),
            ),
            audio_cache_bytes: value("AUDIO_CACHE_MAX_MB")
                .and_then(|raw| raw.parse::<u64>().ok())
                .unwrap_or(DEFAULT_AUDIO_CACHE_MB)
                .saturating_mul(1024 * 1024),
            data_dir: value("MUSIFY_DATA_DIR")
                .map_or_else(|| env::temp_dir().join("musify-server"), PathBuf::from),
            cors_origins: crate::cors::parse_configured(&value("CORS_ORIGIN").unwrap_or_default()),
            trusted_proxies: value("MUSIFY_TRUSTED_PROXIES")
                .map(|raw| raw.parse::<usize>())
                .transpose()
                .map_err(|_| "MUSIFY_TRUSTED_PROXIES must be a whole number".to_owned())?
                .unwrap_or(0),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lookup<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |key| {
            pairs
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| (*v).to_owned())
        }
    }

    #[test]
    fn defaults_apply_when_nothing_is_set() {
        let config = Config::from_lookup(lookup(&[])).unwrap();
        assert_eq!(config.listen.to_string(), "127.0.0.1:4000");
        assert_eq!(config.legacy_url, "http://127.0.0.1:4001");
        assert!(config.web_dist.ends_with("web/dist"));
        assert_eq!(config.audio_cache_bytes, 4096 * 1024 * 1024);
    }

    #[test]
    fn the_audio_cache_limit_is_given_in_megabytes() {
        let config = Config::from_lookup(lookup(&[("AUDIO_CACHE_MAX_MB", "512")])).unwrap();
        assert_eq!(config.audio_cache_bytes, 512 * 1024 * 1024);
        // Not a number: the default, rather than a server that will not start.
        let config = Config::from_lookup(lookup(&[("AUDIO_CACHE_MAX_MB", "lots")])).unwrap();
        assert_eq!(config.audio_cache_bytes, 4096 * 1024 * 1024);
    }

    #[test]
    fn values_are_trimmed_and_the_trailing_slash_is_dropped() {
        let config = Config::from_lookup(lookup(&[
            ("MUSIFY_PORT", " 8080 "),
            ("MUSIFY_LEGACY_URL", "http://10.0.0.5:4001/"),
        ]))
        .unwrap();
        assert_eq!(config.listen.port(), 8080);
        assert_eq!(config.legacy_url, "http://10.0.0.5:4001");
    }

    #[test]
    fn bad_values_are_rejected_with_the_variable_named() {
        assert!(
            Config::from_lookup(lookup(&[("MUSIFY_PORT", "eighty")]))
                .unwrap_err()
                .contains("MUSIFY_PORT")
        );
        assert!(
            Config::from_lookup(lookup(&[("MUSIFY_LEGACY_URL", "https://example.test")]))
                .unwrap_err()
                .contains("MUSIFY_LEGACY_URL")
        );
    }
}
