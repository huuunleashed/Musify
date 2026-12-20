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
    /// `POST /rooms` names the room a host already has open (`409`); it travels as the code.
    #[serde(rename = "existingCode")]
    existing_code: Option<String>,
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
    /// Place on a chart, when the answer ranks its tracks.
    #[serde(default)]
    pub rank: Option<i64>,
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

/// One page of `/search`. The web shows no top result (the first artist leads the artists), so
/// `topResult` is not read.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SearchPage {
    #[serde(default)]
    pub query: String,
    #[serde(default)]
    pub results: Vec<Track>,
    /// Only on the first page.
    #[serde(default)]
    pub artists: Vec<ArtistCard>,
    #[serde(default)]
    pub has_more: bool,
    #[serde(default)]
    pub offset: usize,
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
    /// When the chart was made (epoch milliseconds); 0 when the server did not say.
    #[serde(default)]
    pub updated_at: f64,
}

/// YouTube Music's own charts for one country (/charts/overview).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct ChartsOverview {
    #[serde(default)]
    pub country: String,
    #[serde(default)]
    pub countries: Vec<String>,
    #[serde(default)]
    pub top: Vec<Track>,
    #[serde(default)]
    pub trending: Vec<Track>,
    #[serde(default)]
    pub artists: Vec<ArtistCard>,
    #[serde(default)]
    pub playlists: Vec<Collection>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Recommendations {
    #[serde(default)]
    pub results: Vec<Track>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct User {
    /// The account's id: what its synced library is kept under.
    #[serde(default)]
    pub id: String,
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
        let mut config = Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(30)))
            .http_status_as_error(false)
            .user_agent(concat!(
                "MusifyDesktop/",
                env!("CARGO_PKG_VERSION"),
                " (Windows)"
            ));
        if origin.starts_with("http://localhost:") {
            // As `stream::open`: the local server listens on IPv4 only, and Windows takes two
            // seconds to give up on `localhost`'s first address, ::1, on every new connection.
            config = config.ip_family(ureq::config::IpFamily::Ipv4Only);
        }
        let agent = config.build().into();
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

    pub(crate) fn get<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<T, ApiError> {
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

    pub(crate) fn post<B: Serialize, T: DeserializeOwned>(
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

    /// One page of tracks (the web's `SEARCH_PAGE_SIZE`, 20) from `offset`.
    pub fn search(&self, q: &str, offset: usize) -> Result<SearchPage, ApiError> {
        let offset = offset.to_string();
        self.get(
            "/search",
            &[("q", q), ("limit", "20"), ("offset", offset.as_str())],
        )
    }

    pub fn chart(&self, region: &str) -> Result<Chart, ApiError> {
        self.chart_n(region, 40)
    }

    pub fn chart_n(&self, region: &str, limit: u32) -> Result<Chart, ApiError> {
        let limit = limit.to_string();
        self.get("/charts", &[("region", region), ("limit", &limit)])
    }

    pub fn new_releases(&self) -> Result<Vec<Collection>, ApiError> {
        #[derive(Deserialize)]
        struct NewReleases {
            #[serde(default)]
            albums: Vec<Collection>,
        }
        Ok(self.get::<NewReleases>("/browse/new", &[])?.albums)
    }

    pub fn charts_overview(&self, country: &str) -> Result<ChartsOverview, ApiError> {
        self.get("/charts/overview", &[("country", country)])
    }

    /// What plays after a track (/recommendations).
    pub fn recommendations(&self, track_id: &str, limit: u32) -> Result<Recommendations, ApiError> {
        let limit = limit.to_string();
        self.get(
            "/recommendations",
            &[("trackId", track_id), ("limit", &limit)],
        )
    }

    /// Suggestions for a listener's taste (/recommendations/personalized, as a GET).
    #[allow(clippy::too_many_arguments)]
    pub fn personalized(
        &self,
        seeds: &[String],
        artists: &[String],
        genres: &[String],
        exclude: &[String],
        limit: u32,
        shuffle_seed: u32,
    ) -> Result<Recommendations, ApiError> {
        let seeds = seeds.join(",");
        let artists = artists.join("|");
        let genres = genres.join("|");
        let exclude = exclude.join(",");
        let limit = limit.to_string();
        let seed = shuffle_seed.to_string();
        let mut query: Vec<(&str, &str)> = vec![
            ("seeds", &seeds),
            ("artists", &artists),
            ("genres", &genres),
            ("exclude", &exclude),
            ("limit", &limit),
        ];
        if shuffle_seed != 0 {
            query.push(("shuffleSeed", &seed));
        }
        self.get("/recommendations/personalized", &query)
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

    /// The gain measured for this song, or None while the server measures it.
    pub fn loudness(&self, id: &str) -> Result<Option<f64>, ApiError> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Level {
            gain_db: Option<f64>,
        }
        let level: Level = self.get(&format!("/loudness/{}", encode(id)), &[])?;
        Ok(level.gain_db)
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

// ---------------------------------------------------------------- the catalogue (search, artists,
// playlists, albums, moods and genres)

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum CollectionKind {
    #[default]
    Playlist,
    Album,
}

impl CollectionKind {
    /// Its address on the server, and the web's route (`/playlist/:id`, `/album/:id`).
    pub fn path(self) -> &'static str {
        match self {
            CollectionKind::Playlist => "playlist",
            CollectionKind::Album => "album",
        }
    }
}

/// A playlist or an album as a card (`<card>` in the contract).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Collection {
    pub id: String,
    #[serde(default)]
    pub kind: CollectionKind,
    #[serde(default)]
    pub name: String,
    /// Who made it; empty when unknown.
    #[serde(default)]
    pub subtitle: Option<String>,
    #[serde(default)]
    pub thumbnail: Option<String>,
    #[serde(default)]
    pub track_count: Option<u32>,
    #[serde(default)]
    pub year: Option<i32>,
}

/// `/playlist/:id`, `/album/:id`.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CollectionPage {
    #[serde(flatten)]
    pub card: Collection,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub tracks: Vec<Track>,
    #[serde(default)]
    pub related: Vec<Collection>,
}

/// `/artist/:id`.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ArtistProfile {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Display text; may be empty.
    #[serde(default)]
    pub subscribers: String,
    #[serde(default)]
    pub thumbnail: Option<String>,
    #[serde(default)]
    pub songs: Vec<Track>,
    #[serde(default)]
    pub related_artists: Vec<ArtistCard>,
}

/// A mood or genre tile.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct GenreChip {
    pub id: String,
    #[serde(default)]
    pub name: String,
    /// `#rrggbb`.
    #[serde(default)]
    pub color: String,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Genres {
    #[serde(default)]
    pub moods: Vec<GenreChip>,
    #[serde(default)]
    pub genres: Vec<GenreChip>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct GenreSection {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub items: Vec<Collection>,
}

/// `/browse/genre/:id`.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct GenrePage {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub sections: Vec<GenreSection>,
}

#[derive(Deserialize)]
struct Suggestions {
    #[serde(default)]
    suggestions: Vec<String>,
}

#[derive(Deserialize)]
struct CollectionHits {
    #[serde(default)]
    results: Vec<Collection>,
}

#[derive(Deserialize)]
struct Resolved {
    artist: Option<ArtistCard>,
}

impl Api {
    /// What YouTube Music would complete `q` to.
    pub fn suggestions(&self, q: &str) -> Result<Vec<String>, ApiError> {
        let body: Suggestions = self.get("/search/suggestions", &[("q", q)])?;
        Ok(body.suggestions)
    }

    /// Playlists or albums for `q`.
    pub fn search_collections(
        &self,
        q: &str,
        kind: CollectionKind,
    ) -> Result<Vec<Collection>, ApiError> {
        let kind = match kind {
            CollectionKind::Playlist => "playlists",
            CollectionKind::Album => "albums",
        };
        let body: CollectionHits = self.get("/search/collections", &[("q", q), ("kind", kind)])?;
        Ok(body.results)
    }

    pub fn artist(&self, id: &str) -> Result<ArtistProfile, ApiError> {
        self.get(&format!("/artist/{}", encode(id)), &[])
    }

    /// The lead artist of a credit line ("MIN, Trúc Nhân"); `None` when nothing matches.
    pub fn resolve_artist(&self, name: &str) -> Result<Option<ArtistCard>, ApiError> {
        let body: Resolved = self.get("/artist/resolve", &[("name", name)])?;
        Ok(body.artist)
    }

    pub fn collection(&self, kind: CollectionKind, id: &str) -> Result<CollectionPage, ApiError> {
        self.get(&format!("/{}/{}", kind.path(), encode(id)), &[])
    }

    pub fn genres(&self) -> Result<Genres, ApiError> {
        self.get("/browse/genres", &[])
    }

    pub fn genre(&self, id: &str) -> Result<GenrePage, ApiError> {
        self.get(&format!("/browse/genre/{}", encode(id)), &[])
    }
}

// ---------------------------------------------------------------- the library's sync

/// A synced document as the server holds it (`GET /me/sync/:kind`).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct SyncedDoc {
    /// 0 before the first write.
    #[serde(default)]
    pub revision: i64,
    /// `null` before the first write, absent when `unchanged`.
    #[serde(default)]
    pub data: serde_json::Value,
    /// Still the revision the device named in `since`.
    #[serde(default)]
    pub unchanged: bool,
}

#[derive(Deserialize)]
struct Written {
    revision: Option<i64>,
}

impl Api {
    fn put<B: Serialize, T: DeserializeOwned>(&self, path: &str, body: &B) -> Result<T, ApiError> {
        let mut req = self
            .agent
            .put(self.url(path))
            .header("X-Requested-With", "XMLHttpRequest");
        if let Some(b) = self.bearer() {
            req = req.header("Authorization", b);
        }
        read(req.send_json(body).map_err(ApiError::network)?)
    }

    /// The account's copy of a synced document; `since` names the revision this device has.
    pub fn synced(&self, kind: &str, since: Option<i64>) -> Result<SyncedDoc, ApiError> {
        let since = since.map(|r| r.to_string());
        let query: Vec<(&str, &str)> = since.iter().map(|r| ("since", r.as_str())).collect();
        self.get(&format!("/me/sync/{}", encode(kind)), &query)
    }

    /// Replaces the account's copy if it is still at `base_revision` (`409` otherwise), and
    /// gives the new revision when the server says it.
    pub fn write_synced(
        &self,
        kind: &str,
        base_revision: i64,
        data: &impl Serialize,
    ) -> Result<Option<i64>, ApiError> {
        // A struct, not `json!`: the document keeps its fields in the web's order.
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Write<'a, T> {
            base_revision: i64,
            data: &'a T,
        }
        let written: Written = self.put(
            &format!("/me/sync/{}", encode(kind)),
            &Write {
                base_revision,
                data,
            },
        )?;
        Ok(written.revision)
    }

    /// One counted play, for the server's statistics (Conclude, the admin). Names go too, so
    /// its summaries read as songs, not ids.
    pub fn record_play(&self, track: &Track) -> Result<(), ApiError> {
        let _: (serde_json::Value, _) = self.post(
            "/stats/play",
            &serde_json::json!({
                "trackId": track.id,
                "duration": track.duration,
                "title": track.title,
                "artist": track.artist,
                "thumbnail": track.thumbnail,
            }),
            None,
        )?;
        Ok(())
    }
}

// ---------------------------------------------------------------- the account page

/// What `GET /me` says about the signed-in person beyond who they are.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    #[serde(default)]
    pub is_owner: bool,
    /// The owner's password comes from the server's settings and is changed there.
    #[serde(default)]
    pub password_fixed: bool,
    #[serde(default)]
    pub avatar_url: Option<String>,
}

/// `GET /me` and `PATCH /me`.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Me {
    #[serde(default)]
    pub user: Option<User>,
    #[serde(default)]
    pub profile: Option<Profile>,
}

/// A device signed in to the account, as `GET /me/sessions` lists it.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SessionRow {
    pub id: String,
    #[serde(default)]
    pub user_agent: Option<String>,
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub last_used_at: Option<String>,
    #[serde(default)]
    pub current: bool,
}

#[derive(Deserialize)]
struct Sessions {
    #[serde(default)]
    sessions: Vec<SessionRow>,
}

/// The server's note, where an answer carries one.
#[derive(Deserialize)]
struct Note {
    message: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Picture {
    avatar_url: Option<String>,
}

impl Api {
    fn with_session(
        &self,
        req: ureq::RequestBuilder<ureq::typestate::WithBody>,
    ) -> ureq::RequestBuilder<ureq::typestate::WithBody> {
        let req = req.header("X-Requested-With", "XMLHttpRequest");
        match self.bearer() {
            Some(b) => req.header("Authorization", b),
            None => req,
        }
    }

    pub(crate) fn patch<B: Serialize, T: DeserializeOwned>(
        &self,
        path: &str,
        body: &B,
    ) -> Result<T, ApiError> {
        let req = self.with_session(self.agent.patch(self.url(path)));
        read(req.send_json(body).map_err(ApiError::network)?)
    }

    /// `DELETE`, with a JSON body when the route reads one (`DELETE /me` takes the password).
    pub(crate) fn delete(
        &self,
        path: &str,
        body: Option<&serde_json::Value>,
    ) -> Result<serde_json::Value, ApiError> {
        let req = self.with_session(self.agent.delete(self.url(path)).force_send_body());
        let resp = match body {
            Some(b) => req.send_json(b),
            None => req.send_empty(),
        };
        read(resp.map_err(ApiError::network)?)
    }

    pub fn me(&self) -> Result<Me, ApiError> {
        self.get("/me", &[])
    }

    /// Saves a new display name (2–120 characters); the answer carries the renamed user.
    pub fn rename(&self, full_name: &str) -> Result<Me, ApiError> {
        self.patch("/me", &serde_json::json!({ "fullName": full_name }))
    }

    /// How many other devices were signed out.
    pub fn change_password(&self, current: &str, next: &str) -> Result<u64, ApiError> {
        let (answer, _): (serde_json::Value, _) = self.post(
            "/me/password",
            &serde_json::json!({ "currentPassword": current, "newPassword": next }),
            None,
        )?;
        Ok(answer
            .get("endedSessions")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0))
    }

    /// Deletes the account and everything the server keeps for it.
    pub fn delete_account(&self, password: &str) -> Result<(), ApiError> {
        self.delete("/me", Some(&serde_json::json!({ "password": password })))?;
        Ok(())
    }

    pub fn sessions(&self) -> Result<Vec<SessionRow>, ApiError> {
        Ok(self.get::<Sessions>("/me/sessions", &[])?.sessions)
    }

    pub fn end_session(&self, id: &str) -> Result<(), ApiError> {
        self.delete(&format!("/me/sessions/{}", encode(id)), None)?;
        Ok(())
    }

    /// Ends every session but this one; how many ended.
    pub fn end_other_sessions(&self) -> Result<u64, ApiError> {
        let answer = self.delete("/me/sessions", None)?;
        Ok(answer
            .get("ended")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0))
    }

    /// The path of an account's picture (`/api/avatars/<id>?v=…`), or `None` without one.
    pub fn avatar_path(&self, user_id: &str) -> Result<Option<String>, ApiError> {
        let meta: Picture = self.get(&format!("/avatars/{}/meta", encode(user_id)), &[])?;
        Ok(meta.avatar_url)
    }

    /// Stores a picture given as a `data:image/…;base64,…` URL; the answer is its new path.
    pub fn put_avatar(&self, data_url: &str) -> Result<Option<String>, ApiError> {
        let answer: Picture = self.put(
            "/profile/avatar",
            &serde_json::json!({ "dataUrl": data_url }),
        )?;
        Ok(answer.avatar_url)
    }

    pub fn delete_avatar(&self) -> Result<(), ApiError> {
        self.delete("/profile/avatar", None)?;
        Ok(())
    }

    /// Sends a registration request for an admin to approve; the answer is the server's note.
    pub fn register_request(
        &self,
        email: &str,
        full_name: &str,
        password: &str,
        note: &str,
    ) -> Result<Option<String>, ApiError> {
        let (answer, _): (Note, _) = self.post(
            "/auth/register-request",
            &serde_json::json!({
                "email": email,
                "fullName": full_name,
                "password": password,
                "note": note,
            }),
            None,
        )?;
        Ok(answer.message)
    }

    /// Asks for a reset code by e-mail. The server answers the same whether or not the address
    /// has an account.
    pub fn forgot_password(&self, email: &str) -> Result<Option<String>, ApiError> {
        let (answer, _): (Note, _) = self.post(
            "/auth/forgot-password",
            &serde_json::json!({ "email": email }),
            None,
        )?;
        Ok(answer.message)
    }

    pub fn reset_password(
        &self,
        email: &str,
        code: &str,
        new_password: &str,
    ) -> Result<Option<String>, ApiError> {
        let (answer, _): (Note, _) = self.post(
            "/auth/reset-password",
            &serde_json::json!({ "email": email, "code": code, "newPassword": new_password }),
            None,
        )?;
        Ok(answer.message)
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
    let (message, code) = body
        .map(|b| (b.error, b.code.or(b.existing_code)))
        .unwrap_or((None, None));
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
pub(crate) fn encode(s: &str) -> String {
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
    fn search_answers_parse_with_or_without_a_top_result() {
        let page: SearchPage = serde_json::from_str(
            r#"{"query":"a","results":[{"id":"qHpE45b4INk","title":"Nơi Này Có Anh","artist":"Sơn Tùng M-TP","thumbnail":null,"duration":261,"durationLabel":"4:21"}],
               "topResult":{"type":"artist","artist":{"id":"UC1","name":"Sơn Tùng M-TP","subscribers":"11 Tr","thumbnail":null}},
               "artists":[{"id":"UC1","name":"Sơn Tùng M-TP","thumbnail":null}],"totalResults":1,"hasMore":true,"offset":20,"limit":20}"#,
        )
        .unwrap();
        assert_eq!(page.results[0].duration, 261.0);
        assert_eq!(page.artists[0].id, "UC1");
        assert!(page.has_more);
        assert_eq!(page.offset, 20);
        let page: SearchPage = serde_json::from_str(r#"{"results":[],"topResult":null}"#).unwrap();
        assert!(page.results.is_empty() && !page.has_more);
    }

    #[test]
    fn catalogue_answers_parse_as_the_server_sends_them() {
        let page: CollectionPage = serde_json::from_str(
            r#"{"description":null,"id":"MPREb_5fay3lGdVBU","kind":"album","name":"Không Phải Dạng Vừa Đâu",
                "subtitle":"Sơn Tùng M-TP","thumbnail":null,"trackCount":1,"year":2015,
                "tracks":[{"artist":"Sơn Tùng M-TP","duration":248,"id":"opejV49frug","thumbnail":null,"title":"Không Phải Dạng Vừa Đâu"}],
                "related":[{"id":"VLx","kind":"playlist","name":"Mix","subtitle":"","thumbnail":null,"trackCount":null,"year":null}]}"#,
        )
        .unwrap();
        assert_eq!(page.card.kind, CollectionKind::Album);
        assert_eq!(page.card.year, Some(2015));
        assert_eq!(page.tracks[0].duration, 248.0);
        assert_eq!(page.related[0].kind, CollectionKind::Playlist);
        let artist: ArtistProfile = serde_json::from_str(
            r#"{"id":"UC1","name":"Sơn Tùng M-TP","description":"…","subscribers":"","thumbnail":null,
                "songs":[],"relatedArtists":[{"id":"UC2","name":"Jack - J97","subscribers":"6,77 Tr","thumbnail":null}]}"#,
        )
        .unwrap();
        assert_eq!(artist.related_artists[0].name, "Jack - J97");
        let genre: GenrePage = serde_json::from_str(
            r#"{"id":"g","name":"Buồn","sections":[{"title":"Tim vỡ","items":[{"id":"p","kind":"playlist","name":"x"}]}]}"#,
        )
        .unwrap();
        assert_eq!(genre.sections[0].items[0].name, "x");
    }

    #[test]
    fn catalogue_addresses_encode_their_ids() {
        assert_eq!(CollectionKind::Album.path(), "album");
        assert_eq!(encode("RDCLAK5uy_mz-E"), "RDCLAK5uy_mz-E");
        assert_eq!(encode("a/b"), "a%2Fb");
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
    fn browse_answers_parse() {
        let g: Genres = serde_json::from_str(
            r##"{"moods":[{"id":"m1","name":"Buồn","color":"#8c8c8c"}],"genres":[]}"##,
        )
        .unwrap();
        assert_eq!(g.moods[0].color, "#8c8c8c");
        let o: ChartsOverview = serde_json::from_str(
            r#"{"country":"VN","countries":["VN"],"top":[{"id":"x","title":"t","rank":1}],"trending":[],"artists":[],"playlists":[{"id":"PL1","kind":"playlist","name":"P","subtitle":"YouTube Charts","thumbnail":null,"trackCount":null,"year":null}]}"#,
        )
        .unwrap();
        assert_eq!(o.top[0].rank, Some(1));
        assert_eq!(o.playlists[0].kind, CollectionKind::Playlist);
        let c: Chart = serde_json::from_str(
            r#"{"region":"vn","meta":{"title":"Top 100 Việt Nam"},"updatedAt":1796911892989,"results":[]}"#,
        )
        .unwrap();
        assert_eq!(c.updated_at, 1796911892989.0);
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
