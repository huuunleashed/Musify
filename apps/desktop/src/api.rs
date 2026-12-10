//! The Musify server's HTTP API (`docs/api-contract.md`). Every call blocks, so it runs on a
//! worker (`rune::Latest` or `rune::task::spawn`), never on the UI thread.

use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use ureq::Agent;
use ureq::http::Response;

/// The cookie the server trades for a fresh token (`/auth/restore`).
pub const DEVICE_COOKIE: &str = "musify_device_session";

/// Covers can be large; anything past this is not a picture we want.
const MAX_IMAGE_BYTES: u64 = 8 * 1024 * 1024;

#[derive(Clone)]
pub struct Api {
    agent: Agent,
    /// Artwork comes from YouTube's CDN, which now and then leaves a request hanging: a short
    /// limit and one retry beat waiting half a minute.
    images: Agent,
    origin: String,
    token: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ApiError {
    /// 0 when the server could not be reached at all.
    pub status: u16,
    /// Fit to show: the server's own (Vietnamese) message when it sent one.
    pub message: String,
    pub code: Option<String>,
}

impl ApiError {
    fn network(detail: impl std::fmt::Display) -> Self {
        eprintln!("musify: network error: {detail}");
        Self {
            status: 0,
            message: "Không kết nối được máy chủ.".into(),
            code: None,
        }
    }

    fn decode(detail: impl std::fmt::Display) -> Self {
        eprintln!("musify: unreadable answer: {detail}");
        Self {
            status: 0,
            message: "Máy chủ trả lời không đọc được.".into(),
            code: None,
        }
    }
}

#[derive(Deserialize)]
struct ErrorBody {
    error: Option<String>,
    code: Option<String>,
}

// ---------------------------------------------------------------- shapes

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub thumbnail: Option<String>,
    /// Seconds; 0 when unknown.
    #[serde(default)]
    pub duration: f64,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ArtistCard {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub subscribers: Option<String>,
    #[serde(default)]
    pub subtitle: Option<String>,
    #[serde(default)]
    pub thumbnail: Option<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum TopResult {
    Artist { artist: ArtistCard },
    Track { track: Track },
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SearchPage {
    #[serde(default)]
    pub query: String,
    #[serde(default)]
    pub results: Vec<Track>,
    #[serde(default)]
    pub top_result: Option<TopResult>,
    #[serde(default)]
    pub artists: Vec<ArtistCard>,
    #[serde(default)]
    pub has_more: bool,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ChartMeta {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub subtitle: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Chart {
    pub region: String,
    #[serde(default)]
    pub meta: ChartMeta,
    #[serde(default)]
    pub results: Vec<Track>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct User {
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub full_name: Option<String>,
    #[serde(default)]
    pub user_name: Option<String>,
    #[serde(default)]
    pub role: Option<String>,
}

impl User {
    /// What the app calls the listener.
    pub fn display_name(&self) -> String {
        [&self.full_name, &self.user_name, &self.email]
            .into_iter()
            .flatten()
            .map(|s| s.trim())
            .find(|s| !s.is_empty())
            .unwrap_or("Bạn")
            .to_owned()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SignedIn {
    pub token: String,
    pub user: User,
    /// `name=value` of the device cookie, when the server set one.
    pub cookie: Option<String>,
}

#[derive(Deserialize)]
struct TokenBody {
    token: String,
    user: User,
}

#[derive(Deserialize)]
struct RestoreBody {
    #[serde(default)]
    authenticated: bool,
    token: Option<String>,
    user: Option<User>,
}

/// `GET /lyrics`: LRC text with `[mm:ss.xx]` stamps when a timed version exists.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Lyrics {
    #[serde(default)]
    pub synced: Option<String>,
    #[serde(default)]
    pub plain: Option<String>,
    #[serde(default)]
    pub instrumental: bool,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AuthOptions {
    #[serde(default)]
    pub password_reset: bool,
    #[serde(default)]
    pub listen_requires_account: bool,
}

// ---------------------------------------------------------------- the client

impl Api {
    pub fn new(origin: String) -> Self {
        let agent = Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(30)))
            .http_status_as_error(false)
            .user_agent(concat!(
                "MusifyDesktop/",
                env!("CARGO_PKG_VERSION"),
                " (Windows)"
            ))
            .build()
            .into();
        let images = Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(10)))
            .http_status_as_error(false)
            .build()
            .into();
        Self {
            agent,
            images,
            origin,
            token: None,
        }
    }

    pub fn origin(&self) -> &str {
        &self.origin
    }

    pub fn token(&self) -> Option<&str> {
        self.token.as_deref()
    }

    pub fn set_token(&mut self, token: Option<String>) {
        self.token = token;
    }

    fn url(&self, path: &str) -> String {
        format!("{}/api{}", self.origin, path)
    }

    /// The audio of a track. AAC in MP4: Media Foundation reads it on every Windows 10 and 11
    /// without extra codecs, where Opus in WebM needs the Web Media Extensions. The session
    /// goes as a header (`stream::open`), never in the address.
    pub fn stream_url(&self, id: &str) -> String {
        self.url(&format!("/stream/{}?fmt=m4a", encode(id)))
    }

    fn bearer(&self) -> Option<String> {
        self.token.as_ref().map(|t| format!("Bearer {t}"))
    }

    fn get<T: DeserializeOwned>(&self, path: &str, query: &[(&str, &str)]) -> Result<T, ApiError> {
        let mut req = self.agent.get(self.url(path));
        for (k, v) in query {
            req = req.query(*k, *v);
        }
        if let Some(b) = self.bearer() {
            req = req.header("Authorization", b);
        }
        let resp = req.call().map_err(ApiError::network)?;
        read(resp)
    }

    fn post<B: Serialize, T: DeserializeOwned>(
        &self,
        path: &str,
        body: &B,
        cookie: Option<&str>,
    ) -> Result<(T, Option<String>), ApiError> {
        let mut req = self
            .agent
            .post(self.url(path))
            .header("X-Requested-With", "XMLHttpRequest");
        if let Some(b) = self.bearer() {
            req = req.header("Authorization", b);
        }
        if let Some(c) = cookie {
            req = req.header("Cookie", c);
        }
        let resp = req.send_json(body).map_err(ApiError::network)?;
        let cookie = device_cookie(&resp);
        Ok((read(resp)?, cookie))
    }

    pub fn auth_options(&self) -> Result<AuthOptions, ApiError> {
        self.get("/auth/options", &[])
    }

    /// Signs in by e-mail address, or as the owner by name when there is no `@`.
    pub fn login(&self, id: &str, password: &str) -> Result<SignedIn, ApiError> {
        let id = id.trim();
        let (body, cookie): (TokenBody, _) = if id.contains('@') {
            self.post(
                "/auth/login",
                &serde_json::json!({ "email": id, "password": password }),
                None,
            )?
        } else {
            self.post(
                "/admin/login",
                &serde_json::json!({ "username": id, "password": password }),
                None,
            )?
        };
        Ok(SignedIn {
            token: body.token,
            user: body.user,
            cookie,
        })
    }

    /// Trades the device cookie for a token. `Ok(None)`: the cookie is no longer good.
    pub fn restore(&self, cookie: &str) -> Result<Option<SignedIn>, ApiError> {
        let (body, renewed): (RestoreBody, _) =
            self.post("/auth/restore", &serde_json::json!({}), Some(cookie))?;
        Ok(match (body.authenticated, body.token, body.user) {
            (true, Some(token), Some(user)) => Some(SignedIn {
                token,
                user,
                cookie: renewed.or_else(|| Some(cookie.to_owned())),
            }),
            _ => None,
        })
    }

    pub fn logout(&self, cookie: Option<&str>) -> Result<(), ApiError> {
        let _: (serde_json::Value, _) =
            self.post("/auth/logout", &serde_json::json!({}), cookie)?;
        Ok(())
    }

    pub fn search(&self, q: &str) -> Result<SearchPage, ApiError> {
        self.get("/search", &[("q", q), ("limit", "30")])
    }

    pub fn chart(&self, region: &str) -> Result<Chart, ApiError> {
        self.get("/charts", &[("region", region), ("limit", "40")])
    }

    /// A track's lyrics; `Ok(None)` when the server has none.
    pub fn lyrics(&self, t: &Track) -> Result<Option<Lyrics>, ApiError> {
        let duration = if t.duration > 0.0 {
            format!("{}", t.duration)
        } else {
            String::new()
        };
        let query: Vec<(&str, &str)> = [
            ("title", t.title.as_str()),
            ("artist", t.artist.as_str()),
            ("duration", duration.as_str()),
        ]
        .into_iter()
        .filter(|(_, v)| !v.is_empty())
        .collect();
        self.get("/lyrics", &query)
    }

    /// Asks the server to start fetching a track before anyone plays it.
    pub fn resolve_ahead(&self, id: &str) {
        let _: Result<serde_json::Value, _> = self.get(&format!("/resolve/{id}"), &[]);
    }

    /// A picture's bytes (artwork lives on YouTube's CDN, not on our server).
    pub fn image_bytes(&self, url: &str) -> Result<Vec<u8>, ApiError> {
        // YouTube's image CDN sometimes resets a pooled connection; one more try on a fresh one.
        let mut resp = match self.images.get(url).call() {
            Ok(r) => r,
            Err(_) => self.images.get(url).call().map_err(ApiError::network)?,
        };
        if !resp.status().is_success() {
            return Err(ApiError {
                status: resp.status().as_u16(),
                message: "Không tải được ảnh.".into(),
                code: None,
            });
        }
        resp.body_mut()
            .with_config()
            .limit(MAX_IMAGE_BYTES)
            .read_to_vec()
            .map_err(ApiError::network)
    }
}

fn read<T: DeserializeOwned>(mut resp: Response<ureq::Body>) -> Result<T, ApiError> {
    let status = resp.status().as_u16();
    let text = resp
        .body_mut()
        .read_to_string()
        .map_err(ApiError::network)?;
    if (200..300).contains(&status) {
        return serde_json::from_str(&text).map_err(ApiError::decode);
    }
    let body: Option<ErrorBody> = serde_json::from_str(&text).ok();
    let (message, code) = body.map(|b| (b.error, b.code)).unwrap_or((None, None));
    Err(ApiError {
        status,
        message: message.unwrap_or_else(|| fallback_message(status)),
        code,
    })
}

fn fallback_message(status: u16) -> String {
    match status {
        401 => "Phiên đăng nhập đã hết. Đăng nhập lại nhé.".into(),
        429 => "Bạn thao tác hơi nhanh. Đợi một chút rồi thử lại.".into(),
        500..=599 => "Máy chủ đang gặp sự cố. Thử lại sau giây lát.".into(),
        _ => format!("Máy chủ từ chối yêu cầu ({status})."),
    }
}

/// `name=value` of the device cookie in a response's `Set-Cookie` headers.
fn device_cookie(resp: &Response<ureq::Body>) -> Option<String> {
    resp.headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .find_map(cookie_pair)
}

fn cookie_pair(header: &str) -> Option<String> {
    let pair = header.split(';').next()?.trim();
    let (name, value) = pair.split_once('=')?;
    (name.trim() == DEVICE_COOKIE && !value.trim().is_empty())
        .then(|| format!("{DEVICE_COOKIE}={}", value.trim()))
}

/// Percent-encodes everything but RFC 3986's unreserved characters.
fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn format_time(seconds: f64) -> String {
    if !seconds.is_finite() || seconds < 0.0 {
        return "0:00".into();
    }
    let s = seconds.floor() as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_device_cookie_is_picked_out_of_set_cookie() {
        let h = "musify_device_session=abc.def; Path=/api; Max-Age=15552000; HttpOnly; Secure; SameSite=None; Partitioned";
        assert_eq!(
            cookie_pair(h).as_deref(),
            Some("musify_device_session=abc.def")
        );
        assert_eq!(cookie_pair("other=1; Path=/"), None);
        assert_eq!(cookie_pair("musify_device_session=; Max-Age=0"), None);
    }

    #[test]
    fn search_answers_parse_with_either_top_result() {
        let page: SearchPage = serde_json::from_str(
            r#"{"query":"a","results":[{"id":"qHpE45b4INk","title":"Nơi Này Có Anh","artist":"Sơn Tùng M-TP","thumbnail":null,"duration":261,"durationLabel":"4:21"}],
               "topResult":{"type":"artist","artist":{"id":"UC1","name":"Sơn Tùng M-TP","subscribers":"11 Tr","thumbnail":null}},
               "artists":[],"totalResults":1,"hasMore":false,"offset":0,"limit":20}"#,
        )
        .unwrap();
        assert_eq!(page.results[0].duration, 261.0);
        assert!(matches!(page.top_result, Some(TopResult::Artist { .. })));
        let page: SearchPage = serde_json::from_str(
            r#"{"results":[],"topResult":{"type":"track","track":{"id":"x","title":"t"}}}"#,
        )
        .unwrap();
        assert!(matches!(page.top_result, Some(TopResult::Track { .. })));
    }

    #[test]
    fn the_stream_address_names_the_track_and_never_the_session() {
        let mut api = Api::new("http://localhost:4000".into());
        api.set_token(Some("secret".into()));
        assert_eq!(
            api.stream_url("qHp-E45b_4I"),
            "http://localhost:4000/api/stream/qHp-E45b_4I?fmt=m4a"
        );
        assert_eq!(
            api.stream_url("a b"),
            "http://localhost:4000/api/stream/a%20b?fmt=m4a"
        );
    }

    #[test]
    fn times_read_like_a_player() {
        assert_eq!(format_time(0.0), "0:00");
        assert_eq!(format_time(261.9), "4:21");
        assert_eq!(format_time(3725.0), "1:02:05");
        assert_eq!(format_time(f64::NAN), "0:00");
    }

    #[test]
    fn names_fall_back_in_order() {
        let u = User {
            full_name: Some("  ".into()),
            user_name: Some("owner".into()),
            ..User::default()
        };
        assert_eq!(u.display_name(), "owner");
        assert_eq!(User::default().display_name(), "Bạn");
    }

    #[test]
    fn lyrics_answers_parse_and_null_means_none() {
        let none: Option<Lyrics> = serde_json::from_str("null").unwrap();
        assert_eq!(none, None);
        let some: Option<Lyrics> = serde_json::from_str(
            r#"{"synced":"[00:14.98] Một","plain":"Một","instrumental":false}"#,
        )
        .unwrap();
        assert_eq!(some.unwrap().synced.as_deref(), Some("[00:14.98] Một"));
    }
}
