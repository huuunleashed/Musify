//! Accounts: who may sign in, their sessions, and what the server keeps for
//! them. The rules live in the submodules (pure, tested); this is the service
//! the routes share.

pub mod clock;
pub mod conclude;
pub mod import;
pub mod mail;
pub mod model;
pub mod notices;
pub mod password;
mod reset;
pub mod store;
pub mod token;

use std::{
    net::IpAddr,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use axum::{
    extract::FromRequestParts,
    http::{HeaderMap, header, request::Parts},
};
use serde::Serialize;
use subtle::ConstantTimeEq;

use crate::{
    AppState,
    db::Db,
    error::{ApiError, ApiResult},
    rate_limit::{Decision, RateLimiter},
};
use model::{Status, User};
use store::Session;

/// Where `musify.db` goes when `MUSIFY_DB_PATH` is not set: beside this crate,
/// never the temp folder, which cleaners empty.
const DEFAULT_DB: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/data/musify.db");
/// Express's data folder in a development checkout.
const DEFAULT_EXPRESS_DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../backend/data");

/// A session's `last_used_at` is written at most this often.
const TOUCH_EVERY_MS: i64 = 10 * 60 * 1000;

pub struct Settings {
    pub db_path: PathBuf,
    pub owner_username: String,
    /// `ADMIN_PASSWORD`. When set it is the owner's password, whatever is stored.
    pub owner_password: Option<String>,
    pub express_data_dir: PathBuf,
    pub express_avatars_dir: PathBuf,
}

// Never print the password, even in a debug dump.
impl std::fmt::Debug for Settings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Settings")
            .field("db_path", &self.db_path)
            .field("owner_username", &self.owner_username)
            .field(
                "owner_password",
                &self.owner_password.as_ref().map(|_| "<set>"),
            )
            .finish_non_exhaustive()
    }
}

impl Settings {
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Self {
        let value = |key: &str| {
            get(key)
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
        };
        let express_data_dir =
            PathBuf::from(value("ADMIN_DATA_DIR").unwrap_or_else(|| DEFAULT_EXPRESS_DATA.into()));
        Self {
            db_path: PathBuf::from(value("MUSIFY_DB_PATH").unwrap_or_else(|| DEFAULT_DB.into())),
            owner_username: value("ADMIN_USERNAME").unwrap_or_else(|| "admin".into()),
            owner_password: value("ADMIN_PASSWORD"),
            express_avatars_dir: value("AVATARS_DIR")
                .map_or_else(|| express_data_dir.join("avatars"), PathBuf::from),
            express_data_dir,
        }
    }
}

/// Per-client limits on the routes worth guessing at, as Express had them.
pub struct Limits {
    pub sign_in: RateLimiter,
    /// Sign-in attempts per account, wherever they come from. Someone guessing
    /// can hold an account's sign-in up for a quarter of an hour; they cannot
    /// keep guessing.
    pub sign_in_account: RateLimiter<String>,
    pub session: RateLimiter,
    pub register: RateLimiter,
    pub forgot: RateLimiter,
    pub reset: RateLimiter,
    /// Plays an account may report; more than a listener could hear.
    pub plays: RateLimiter<String>,
}

const MINUTE: Duration = Duration::from_secs(60);

impl Limits {
    fn new(trusted_proxies: usize) -> Self {
        Self {
            sign_in: RateLimiter::new(15, MINUTE * 15).trusting(trusted_proxies),
            sign_in_account: RateLimiter::new(10, MINUTE * 15),
            session: RateLimiter::new(60, MINUTE * 15).trusting(trusted_proxies),
            register: RateLimiter::new(10, MINUTE * 15).trusting(trusted_proxies),
            forgot: RateLimiter::new(8, MINUTE * 10).trusting(trusted_proxies),
            reset: RateLimiter::new(15, MINUTE * 10).trusting(trusted_proxies),
            plays: RateLimiter::new(120, MINUTE * 30),
        }
    }
}

pub fn limited(decision: Decision) -> ApiResult<()> {
    match decision {
        Decision::Allowed => Ok(()),
        Decision::Limited { retry_after } => Err(ApiError::too_many(retry_after.as_secs())),
    }
}

pub struct Accounts {
    pub db: Db,
    key: Vec<u8>,
    owner_username: String,
    owner_password: Option<String>,
    pub mailer: std::sync::Arc<mail::Mailer>,
    pub limits: Limits,
    pub trusted_proxies: usize,
    pub cors_origins: Vec<String>,
    /// Whether audio is only for signed-in listeners. Kept in memory because every
    /// range request of every song asks; the database has the lasting copy.
    listening_needs_account: AtomicBool,
}

/// `meta` key of the "listening needs an account" setting: "1" or "0", "1" when absent.
const LISTEN_SETTING: &str = "listen_requires_account";

/// A sign-in that worked: what the browser keeps.
pub struct SignIn {
    pub token: String,
    pub user: User,
    /// The device cookie's value.
    pub cookie: String,
}

/// The signed-in account a request was made with.
#[derive(Debug, Clone)]
pub struct Caller {
    pub user: User,
    pub session_id: String,
}

/// An admin's request.
#[derive(Debug, Clone)]
pub struct AdminCaller(pub Caller);

/// The account as the web app's account store reads it.
#[derive(Debug, Serialize)]
pub struct AuthUser {
    pub id: String,
    pub email: Option<String>,
    pub full_name: String,
    pub user_name: String,
    pub role: &'static str,
    pub created_at: String,
}

impl From<&User> for AuthUser {
    fn from(user: &User) -> Self {
        Self {
            id: user.id.clone(),
            email: user.email.clone(),
            full_name: user.display_name(),
            user_name: user.username.clone().unwrap_or_else(|| user.display_name()),
            role: user.role.as_str(),
            created_at: clock::iso(user.created_at),
        }
    }
}

pub fn now_seconds() -> i64 {
    clock::now_ms() / 1000
}

pub fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
        .map(str::trim)
        .filter(|token| !token.is_empty())
}

pub fn user_agent(headers: &HeaderMap) -> String {
    headers
        .get(header::USER_AGENT)
        .and_then(|value| value.to_str().ok())
        .map(|ua| model::clean_text(ua, 300))
        .unwrap_or_default()
}

pub fn device_cookie_value(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .find_map(|cookies| token::read_cookie(cookies, token::DEVICE_COOKIE))
        .map(str::to_owned)
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> ApiResult<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(ApiError::internal)
}

fn same_text(a: &str, b: &str) -> bool {
    use sha2::{Digest, Sha256};
    Sha256::digest(a.as_bytes())
        .ct_eq(&Sha256::digest(b.as_bytes()))
        .into()
}

impl Accounts {
    pub fn open(
        settings: &Settings,
        trusted_proxies: usize,
        cors_origins: Vec<String>,
        mailer: mail::Mailer,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let db = Db::open(&settings.db_path)?;
        let accounts = Self::with_db(db, settings, trusted_proxies, cors_origins, mailer)?;
        accounts.carry_over_express(&settings.express_data_dir, &settings.express_avatars_dir);
        Ok(accounts)
    }

    fn with_db(
        db: Db,
        settings: &Settings,
        trusted_proxies: usize,
        cors_origins: Vec<String>,
        mailer: mail::Mailer,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let username = settings.owner_username.clone();
        let needs_account =
            db.run_now(|c| Ok(store::meta(c, LISTEN_SETTING)?.as_deref() != Some("0")))?;
        let key = db.run_now(|c| {
            store::ensure_owner(
                c,
                &username,
                &uuid::Uuid::new_v4().to_string(),
                clock::now_ms(),
            )?;
            store::delete_expired_sessions(c, clock::now_ms())?;
            // The signing key is made once and kept, so tokens survive a restart.
            let key = match store::meta(c, "token_key")? {
                Some(hex_key) => hex::decode(hex_key).unwrap_or_default(),
                None => Vec::new(),
            };
            if key.len() == 32 {
                return Ok(key);
            }
            let fresh = token::random_bytes::<32>().to_vec();
            store::set_meta(c, "token_key", &hex::encode(&fresh))?;
            Ok(fresh)
        })?;
        Ok(Self {
            db,
            key,
            owner_username: settings.owner_username.clone(),
            owner_password: settings.owner_password.clone(),
            mailer: std::sync::Arc::new(mailer),
            limits: Limits::new(trusted_proxies),
            trusted_proxies,
            cors_origins,
            listening_needs_account: AtomicBool::new(needs_account),
        })
    }

    pub fn listening_needs_account(&self) -> bool {
        self.listening_needs_account.load(Ordering::Relaxed)
    }

    pub async fn set_listening_needs_account(&self, on: bool) -> ApiResult<()> {
        self.db
            .run(move |c| {
                Ok(store::set_meta(
                    c,
                    LISTEN_SETTING,
                    if on { "1" } else { "0" },
                )?)
            })
            .await?;
        self.listening_needs_account.store(on, Ordering::Relaxed);
        Ok(())
    }

    /// Whether this request may have audio: always when the setting is off,
    /// otherwise with a live session, from `Authorization` or, for an `<audio>`
    /// element (which cannot send headers), the `t` query parameter.
    pub async fn may_listen(
        &self,
        headers: &HeaderMap,
        query_token: Option<&str>,
    ) -> ApiResult<()> {
        if !self.listening_needs_account() {
            return Ok(());
        }
        if let Some(token) = bearer(headers).or(query_token)
            && self.caller(token).await?.is_some()
        {
            return Ok(());
        }
        Err(ApiError::unauthorized("Đăng nhập để nghe nhạc.").with_code("SIGN_IN_TO_LISTEN"))
    }

    #[cfg(test)]
    pub fn for_tests(owner_password: Option<&str>) -> Self {
        let settings = Settings {
            db_path: PathBuf::new(),
            owner_username: "admin".into(),
            owner_password: owner_password.map(str::to_owned),
            express_data_dir: PathBuf::new(),
            express_avatars_dir: PathBuf::new(),
        };
        Self::with_db(Db::in_memory(), &settings, 0, Vec::new(), mail::Mailer::Off)
            .expect("test accounts")
    }

    fn carry_over_express(&self, data_dir: &Path, avatars_dir: &Path) {
        let (data_dir, avatars_dir) = (data_dir.to_owned(), avatars_dir.to_owned());
        let outcome = self.db.run_now(move |c| {
            let Some(owner) = store::owner(c)? else {
                return Ok(Ok(None));
            };
            Ok(import::run(c, &data_dir, &avatars_dir, &owner))
        });
        match outcome {
            Ok(Ok(Some(imported))) => {
                tracing::info!(?imported, "carried accounts over from Express")
            }
            Ok(Ok(None)) => {}
            Ok(Err(error)) => tracing::error!(%error, "could not carry accounts over from Express"),
            Err(error) => tracing::error!(%error, "could not carry accounts over from Express"),
        }
    }

    pub fn owner_username(&self) -> &str {
        &self.owner_username
    }

    /// Whether the owner's password comes from `ADMIN_PASSWORD` (and so cannot be changed here).
    pub fn owner_password_is_fixed(&self) -> bool {
        self.owner_password.is_some()
    }

    pub fn client(&self, peer: IpAddr, headers: &HeaderMap) -> IpAddr {
        let forwarded = headers
            .get("x-forwarded-for")
            .and_then(|value| value.to_str().ok());
        crate::rate_limit::client_ip(peer, forwarded, self.trusted_proxies)
    }

    fn access_token(&self, session_id: &str, user_id: &str) -> String {
        token::sign(
            &self.key,
            &token::Claims {
                sid: session_id.to_owned(),
                uid: user_id.to_owned(),
                exp: now_seconds() + token::ACCESS_TTL_SECONDS,
            },
        )
    }

    async fn open_session(&self, user: User, user_agent: String) -> ApiResult<SignIn> {
        let now = clock::now_ms();
        let id = token::random_id();
        let (cookie, secret_hash) = token::new_device_secret(&id);
        let session = Session {
            id,
            user_id: user.id.clone(),
            created_at: now,
            last_used_at: now,
            expires_at: now + token::DEVICE_TTL_SECONDS * 1000,
            user_agent,
        };
        let stored = session.clone();
        self.db
            .run(move |c| {
                store::insert_session(c, &stored, &secret_hash)?;
                store::touch_sign_in(c, &stored.user_id, now)?;
                Ok(())
            })
            .await?;
        Ok(SignIn {
            token: self.access_token(&session.id, &user.id),
            user: User {
                last_sign_in_at: Some(now),
                ..user
            },
            cookie,
        })
    }

    /// Checks a password against an account, upgrading an old hash on success.
    async fn password_matches(&self, user: Option<&User>, password: &str) -> ApiResult<bool> {
        let stored = user.and_then(|u| u.password_hash.clone());
        let has_hash = stored.is_some();
        let candidate = password.to_owned();
        let (ok, upgrade) = blocking(move || {
            // Without an account the decoy is checked anyway, so both take as long.
            let hash = stored.unwrap_or_else(|| password::decoy().to_owned());
            let ok = password::verify(&candidate, &hash) && has_hash;
            let upgrade = (ok && password::needs_upgrade(&hash))
                .then(|| password::hash(&candidate).ok())
                .flatten();
            (ok, upgrade)
        })
        .await?;
        if let (Some(user), Some(fresh)) = (user, upgrade) {
            let id = user.id.clone();
            self.db
                .run(move |c| Ok(store::set_password_hash(c, &id, &fresh)?))
                .await?;
        }
        Ok(ok)
    }

    pub async fn sign_in_member(
        &self,
        email: &str,
        password: &str,
        user_agent: String,
    ) -> ApiResult<SignIn> {
        let wrong = || ApiError::unauthorized("Email hoặc mật khẩu không đúng.");
        let Some(email) = model::clean_email(email) else {
            return Err(wrong());
        };
        limited(
            self.limits
                .sign_in_account
                .check(email.clone(), Instant::now()),
        )?;
        let lookup = email.clone();
        let user = self
            .db
            .run(move |c| Ok(store::user_by_email(c, &lookup)?))
            .await?
            .filter(|user| !user.is_owner);
        if !self.password_matches(user.as_ref(), password).await? {
            return Err(wrong());
        }
        let Some(user) = user else {
            return Err(wrong());
        };
        match user.status {
            Status::Approved => {}
            Status::Pending => {
                return Err(ApiError::forbidden(
                    "Tài khoản của bạn đang chờ Admin duyệt. Vui lòng đợi Admin xác nhận để sử dụng.",
                )
                .with_code("PENDING_APPROVAL"));
            }
            Status::Rejected => {
                let message = if user.reject_reason.is_empty() {
                    "Yêu cầu đăng ký của bạn đã bị Admin từ chối.".to_owned()
                } else {
                    format!(
                        "Yêu cầu đăng ký của bạn đã bị từ chối: {}",
                        user.reject_reason
                    )
                };
                return Err(ApiError::forbidden(message).with_code("REJECTED"));
            }
            Status::Suspended => {
                return Err(
                    ApiError::forbidden("Tài khoản của bạn đã bị tạm khóa bởi Admin.")
                        .with_code("SUSPENDED"),
                );
            }
        }
        self.open_session(user, user_agent).await
    }

    pub async fn sign_in_owner(
        &self,
        username: &str,
        password: &str,
        user_agent: String,
    ) -> ApiResult<SignIn> {
        let wrong = || ApiError::unauthorized("Tài khoản hoặc mật khẩu Admin không đúng.");
        let name = username.trim().to_lowercase();
        limited(
            self.limits
                .sign_in_account
                .check(format!("owner:{name}"), Instant::now()),
        )?;
        let owner = self
            .db
            .run(|c| Ok(store::owner(c)?))
            .await?
            .ok_or_else(|| ApiError::internal("the owner account is missing"))?;
        let name_matches = owner
            .username
            .as_deref()
            .is_some_and(|known| same_text(&known.to_lowercase(), &name));
        let ok = if let Some(fixed) = &self.owner_password {
            same_text(password, fixed)
        } else if owner.password_hash.is_some() {
            self.password_matches(Some(&owner), password).await?
        } else {
            return Err(ApiError::new(
                axum::http::StatusCode::PRECONDITION_REQUIRED,
                "Tài khoản quản trị chưa có mật khẩu. Đặt ADMIN_PASSWORD trên máy chủ rồi thử lại.",
            )
            .with_code("ADMIN_NEEDS_SETUP"));
        };
        if !(ok && name_matches) {
            return Err(wrong());
        }
        self.open_session(owner, user_agent).await
    }

    /// Trades a device cookie for a fresh token, renewing the session.
    pub async fn restore(&self, cookie: &str) -> ApiResult<Option<SignIn>> {
        let Some((session_id, secret_hash)) = token::parse_device_cookie(cookie) else {
            return Ok(None);
        };
        let now = clock::now_ms();
        let found = self
            .db
            .run(move |c| {
                let Some((session, user)) =
                    store::session_by_secret(c, &session_id, &secret_hash, now)?
                else {
                    return Ok(None);
                };
                if user.status != Status::Approved {
                    store::delete_session(c, &user.id, &session.id)?;
                    return Ok(None);
                }
                store::renew_session(c, &session.id, now, now + token::DEVICE_TTL_SECONDS * 1000)?;
                store::touch_sign_in(c, &user.id, now)?;
                Ok(Some((session, user)))
            })
            .await?;
        Ok(found.map(|(session, user)| SignIn {
            token: self.access_token(&session.id, &user.id),
            user: User {
                last_sign_in_at: Some(now),
                ..user
            },
            cookie: cookie.to_owned(),
        }))
    }

    /// Ends the session a device cookie or an access token belongs to.
    pub async fn sign_out(&self, cookie: Option<&str>, token: Option<&str>) -> ApiResult<()> {
        let from_cookie = cookie.and_then(token::parse_device_cookie);
        let from_token = token.and_then(|t| token::verify(&self.key, t, now_seconds()));
        let now = clock::now_ms();
        self.db
            .run(move |c| {
                if let Some((session_id, secret_hash)) = from_cookie
                    && let Some((session, user)) =
                        store::session_by_secret(c, &session_id, &secret_hash, now)?
                {
                    store::delete_session(c, &user.id, &session.id)?;
                }
                if let Some(claims) = from_token {
                    store::delete_session(c, &claims.uid, &claims.sid)?;
                }
                Ok(())
            })
            .await?;
        Ok(())
    }

    /// The approved account behind an access token, if its session is still open.
    pub async fn caller(&self, token: &str) -> ApiResult<Option<Caller>> {
        let Some(claims) = token::verify(&self.key, token, now_seconds()) else {
            return Ok(None);
        };
        let now = clock::now_ms();
        let found = self
            .db
            .run(move |c| {
                let Some((session, user)) = store::open_session(c, &claims.sid, &claims.uid, now)?
                else {
                    return Ok(None);
                };
                if now - session.last_used_at > TOUCH_EVERY_MS {
                    store::touch_session(c, &session.id, now)?;
                }
                Ok(Some((session, user)))
            })
            .await?;
        Ok(found
            .filter(|(_, user)| user.status == Status::Approved)
            .map(|(session, user)| Caller {
                user,
                session_id: session.id,
            }))
    }

    /// Checks a signed-in person's own password, for changes that need it.
    pub async fn confirm_password(&self, user: &User, password: &str) -> ApiResult<bool> {
        if user.is_owner
            && let Some(fixed) = &self.owner_password
        {
            return Ok(same_text(password, fixed));
        }
        if user.password_hash.is_none() {
            return Ok(false);
        }
        self.password_matches(Some(user), password).await
    }
}

/// A hash of a new password, made on the blocking pool.
pub async fn hash_new_password(password: &str) -> ApiResult<String> {
    if let Some(problem) = password::problem(password) {
        return Err(ApiError::bad_request(problem));
    }
    let candidate = password.to_owned();
    blocking(move || password::hash(&candidate))
        .await?
        .map_err(ApiError::internal)
}

impl FromRequestParts<AppState> for Caller {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let token =
            bearer(&parts.headers).ok_or_else(|| ApiError::unauthorized("Yêu cầu đăng nhập."))?;
        state
            .accounts
            .caller(token)
            .await?
            .ok_or_else(|| ApiError::unauthorized("Phiên đăng nhập không hợp lệ hoặc đã hết hạn."))
    }
}

impl FromRequestParts<AppState> for AdminCaller {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let token = bearer(&parts.headers)
            .ok_or_else(|| ApiError::unauthorized("Yêu cầu đăng nhập quyền Admin."))?;
        let caller =
            state.accounts.caller(token).await?.ok_or_else(|| {
                ApiError::unauthorized("Phiên Admin không hợp lệ hoặc đã hết hạn.")
            })?;
        if !caller.user.is_admin() {
            return Err(ApiError::forbidden("Bạn không có quyền quản trị."));
        }
        Ok(Self(caller))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use store::tests::member;

    async fn with_member(accounts: &Accounts, status: Status) -> User {
        let hash = password::hash("mật khẩu dài").unwrap();
        let mut user = member(
            "0b9f7c1e-5a2d-4c3b-9e8f-1a2b3c4d5e6f",
            "lan@example.vn",
            status,
        );
        user.password_hash = Some(hash);
        let stored = user.clone();
        accounts
            .db
            .run(move |c| Ok(store::insert_user(c, &stored)?))
            .await
            .unwrap();
        user
    }

    #[tokio::test]
    async fn a_member_signs_in_restores_and_signs_out() {
        let accounts = Accounts::for_tests(None);
        with_member(&accounts, Status::Approved).await;
        let signed = accounts
            .sign_in_member(" Lan@Example.vn ", "mật khẩu dài", "test".into())
            .await
            .unwrap();
        let caller = accounts.caller(&signed.token).await.unwrap().unwrap();
        assert_eq!(caller.user.email.as_deref(), Some("lan@example.vn"));

        let restored = accounts.restore(&signed.cookie).await.unwrap().unwrap();
        assert!(accounts.caller(&restored.token).await.unwrap().is_some());

        accounts.sign_out(Some(&signed.cookie), None).await.unwrap();
        assert!(accounts.caller(&signed.token).await.unwrap().is_none());
        assert!(accounts.restore(&signed.cookie).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn wrong_passwords_and_unknown_addresses_get_the_same_answer() {
        let accounts = Accounts::for_tests(None);
        with_member(&accounts, Status::Approved).await;
        let wrong = accounts
            .sign_in_member("lan@example.vn", "sai", String::new())
            .await
            .err()
            .unwrap();
        let unknown = accounts
            .sign_in_member("ai@example.vn", "mật khẩu dài", String::new())
            .await
            .err()
            .unwrap();
        assert_eq!(wrong, unknown);
        assert_eq!(wrong.status, axum::http::StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn listening_needs_a_session_until_the_admin_says_otherwise() {
        let accounts = Accounts::for_tests(None);
        with_member(&accounts, Status::Approved).await;
        let empty = HeaderMap::new();
        let refused = accounts.may_listen(&empty, None).await.err().unwrap();
        assert_eq!(refused.code, Some("SIGN_IN_TO_LISTEN"));
        assert!(
            accounts
                .may_listen(&empty, Some("not-a-token"))
                .await
                .is_err()
        );

        let signed = accounts
            .sign_in_member("lan@example.vn", "mật khẩu dài", String::new())
            .await
            .unwrap();
        assert!(
            accounts
                .may_listen(&empty, Some(&signed.token))
                .await
                .is_ok()
        );
        let mut headers = HeaderMap::new();
        headers.insert(
            header::AUTHORIZATION,
            format!("Bearer {}", signed.token).parse().unwrap(),
        );
        assert!(accounts.may_listen(&headers, None).await.is_ok());

        accounts.set_listening_needs_account(false).await.unwrap();
        assert!(accounts.may_listen(&empty, None).await.is_ok());
        let kept = accounts
            .db
            .run(|c| Ok(store::meta(c, LISTEN_SETTING)?))
            .await
            .unwrap();
        assert_eq!(kept.as_deref(), Some("0"));
    }

    #[tokio::test]
    async fn pending_accounts_are_told_to_wait() {
        let accounts = Accounts::for_tests(None);
        with_member(&accounts, Status::Pending).await;
        let refused = accounts
            .sign_in_member("lan@example.vn", "mật khẩu dài", String::new())
            .await
            .err()
            .unwrap();
        assert_eq!(refused.code, Some("PENDING_APPROVAL"));
    }

    #[tokio::test]
    async fn suspending_an_account_closes_its_sessions_at_once() {
        let accounts = Accounts::for_tests(None);
        let user = with_member(&accounts, Status::Approved).await;
        let signed = accounts
            .sign_in_member("lan@example.vn", "mật khẩu dài", String::new())
            .await
            .unwrap();
        let id = user.id.clone();
        accounts
            .db
            .run(move |c| {
                c.execute("UPDATE users SET status = 'suspended' WHERE id = ?1", [&id])?;
                Ok(())
            })
            .await
            .unwrap();
        assert!(accounts.caller(&signed.token).await.unwrap().is_none());
        assert!(accounts.restore(&signed.cookie).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn the_owner_signs_in_with_the_configured_password() {
        let accounts = Accounts::for_tests(Some("owner secret"));
        let signed = accounts
            .sign_in_owner("Admin", "owner secret", String::new())
            .await
            .unwrap();
        assert!(signed.user.is_owner && signed.user.is_admin());
        assert!(
            accounts
                .sign_in_owner("admin", "nope", String::new())
                .await
                .is_err()
        );
        assert!(
            accounts
                .sign_in_owner("someone", "owner secret", String::new())
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn an_owner_without_a_password_is_asked_to_set_one() {
        let accounts = Accounts::for_tests(None);
        let refused = accounts
            .sign_in_owner("admin", "anything", String::new())
            .await
            .err()
            .unwrap();
        assert_eq!(refused.code, Some("ADMIN_NEEDS_SETUP"));
    }

    #[tokio::test]
    async fn old_scrypt_hashes_are_upgraded_on_sign_in() {
        let accounts = Accounts::for_tests(None);
        let mut user = member(
            "1b9f7c1e-5a2d-4c3b-9e8f-1a2b3c4d5e6f",
            "old@example.vn",
            Status::Approved,
        );
        user.password_hash = Some("scrypt$00112233445566778899aabbccddeeff$3e19ebeabf15ad17c24de695284e79441c0d80c6d98b95a3c052c58a0d57b09f83b0742a5805af28a0b5bbcf673af62819b91eb830a104fb0bb42def767f52aa".into());
        let stored = user.clone();
        accounts
            .db
            .run(move |c| Ok(store::insert_user(c, &stored)?))
            .await
            .unwrap();
        accounts
            .sign_in_member("old@example.vn", "correct horse", String::new())
            .await
            .unwrap();
        let id = user.id.clone();
        let hash = accounts
            .db
            .run(move |c| Ok(store::user(c, &id)?.and_then(|u| u.password_hash)))
            .await
            .unwrap()
            .unwrap();
        assert!(hash.starts_with("$argon2id$"));
    }
}
