//! Signing in and out, registration requests, password reset.
//!
//! `POST /api/auth/login`, `POST /api/admin/login`, `POST /api/auth/register-request`,
//! `POST /api/auth/restore`, `POST /api/auth/logout`, `GET /api/auth/options`,
//! `POST /api/auth/forgot-password`, `POST /api/auth/reset-password`.

use std::{net::SocketAddr, time::Instant};

use axum::{
    Json,
    extract::{ConnectInfo, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::json;

use crate::{
    AppState,
    accounts::{
        self, AuthUser, SignIn, clock, hash_new_password, limited,
        model::{self, Role, Status, User},
        store, token,
    },
    cors,
    error::{ApiError, ApiResult},
    extract::JsonBody,
};

fn with_cookie(mut response: Response, cookie: &str) -> Response {
    if let Ok(value) = HeaderValue::from_str(cookie) {
        response.headers_mut().append(header::SET_COOKIE, value);
    }
    response
}

fn signed_in(result: &SignIn, kind: Option<&'static str>) -> Response {
    let user = AuthUser::from(&result.user);
    let body = match kind {
        Some(kind) => {
            json!({ "authenticated": true, "type": kind, "token": result.token, "user": user })
        }
        None => json!({ "token": result.token, "user": user }),
    };
    with_cookie(
        Json(body).into_response(),
        &token::device_cookie(&result.cookie),
    )
}

fn kind_of(user: &User) -> &'static str {
    if user.is_owner { "admin" } else { "local" }
}

/// The cookie routes act on whatever cookie the browser holds, so another site
/// must not be able to make the browser call them: a header a form cannot set,
/// and an origin this server serves or trusts.
fn same_site_request(headers: &HeaderMap, configured: &[String]) -> ApiResult<()> {
    let marked = headers
        .get("x-requested-with")
        .is_some_and(|value| value == "XMLHttpRequest");
    if !marked {
        return Err(ApiError::forbidden("Yêu cầu không hợp lệ."));
    }
    let Some(origin) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) else {
        return Ok(());
    };
    let host = headers.get(header::HOST).and_then(|v| v.to_str().ok());
    if cors::is_allowed_origin(origin, configured) || cors::is_same_origin(origin, host) {
        Ok(())
    } else {
        Err(ApiError::forbidden("Origin không được phép."))
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct MemberLogin {
    email: String,
    password: String,
}

pub async fn login(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    JsonBody(body): JsonBody<MemberLogin>,
) -> ApiResult<Response> {
    let accounts = &state.accounts;
    limited(
        accounts
            .limits
            .sign_in
            .check(accounts.client(peer.ip(), &headers), Instant::now()),
    )?;
    let result = accounts
        .sign_in_member(&body.email, &body.password, accounts::user_agent(&headers))
        .await?;
    Ok(signed_in(&result, None))
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct OwnerLogin {
    username: String,
    password: String,
}

pub async fn admin_login(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    JsonBody(body): JsonBody<OwnerLogin>,
) -> ApiResult<Response> {
    let accounts = &state.accounts;
    limited(
        accounts
            .limits
            .sign_in
            .check(accounts.client(peer.ip(), &headers), Instant::now()),
    )?;
    let result = accounts
        .sign_in_owner(
            &body.username,
            &body.password,
            accounts::user_agent(&headers),
        )
        .await?;
    Ok(signed_in(&result, None))
}

pub async fn restore(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let accounts = &state.accounts;
    limited(
        accounts
            .limits
            .session
            .check(accounts.client(peer.ip(), &headers), Instant::now()),
    )?;
    same_site_request(&headers, &accounts.cors_origins)?;
    let Some(cookie) = accounts::device_cookie_value(&headers) else {
        return Ok(Json(json!({ "authenticated": false })).into_response());
    };
    match accounts.restore(&cookie).await? {
        Some(result) => Ok(signed_in(&result, Some(kind_of(&result.user)))),
        None => Ok(with_cookie(
            Json(json!({ "authenticated": false })).into_response(),
            &token::clear_device_cookie(),
        )),
    }
}

pub async fn logout(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let accounts = &state.accounts;
    limited(
        accounts
            .limits
            .session
            .check(accounts.client(peer.ip(), &headers), Instant::now()),
    )?;
    same_site_request(&headers, &accounts.cors_origins)?;
    let cookie = accounts::device_cookie_value(&headers);
    accounts
        .sign_out(cookie.as_deref(), accounts::bearer(&headers))
        .await?;
    Ok(with_cookie(
        Json(json!({ "ok": true })).into_response(),
        &token::clear_device_cookie(),
    ))
}

/// What this server offers, so the app shows only what works.
pub async fn options(State(state): State<AppState>) -> Json<serde_json::Value> {
    Json(json!({
        "passwordReset": state.accounts.mailer.is_on(),
        "listenRequiresAccount": state.accounts.listening_needs_account(),
    }))
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Registration {
    email: String,
    full_name: String,
    password: String,
    note: String,
}

pub async fn register(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    JsonBody(body): JsonBody<Registration>,
) -> ApiResult<Response> {
    let accounts = &state.accounts;
    limited(
        accounts
            .limits
            .register
            .check(accounts.client(peer.ip(), &headers), Instant::now()),
    )?;
    let email = model::clean_email(&body.email)
        .ok_or_else(|| ApiError::bad_request("Email không hợp lệ."))?;
    let full_name = model::clean_text(&body.full_name, model::NAME_LIMIT);
    if full_name.is_empty() {
        return Err(ApiError::bad_request("Vui lòng nhập họ và tên."));
    }
    let password_hash = hash_new_password(&body.password).await?;
    let user = User {
        id: uuid::Uuid::new_v4().to_string(),
        is_owner: false,
        email: Some(email),
        username: None,
        full_name,
        role: Role::User,
        status: Status::Pending,
        note: model::clean_text(&body.note, model::NOTE_LIMIT),
        reject_reason: String::new(),
        password_hash: Some(password_hash),
        created_at: clock::now_ms(),
        last_sign_in_at: None,
    };
    let stored = user.clone();
    accounts
        .db
        .run(move |c| {
            let address = stored.email.as_deref().unwrap_or_default();
            if let Some(existing) = store::user_by_email(c, address)? {
                return Ok(Err(ApiError::conflict(
                    if existing.status == Status::Pending {
                        "Email này đã gửi yêu cầu và đang chờ Admin duyệt."
                    } else {
                        "Email này đã được đăng ký."
                    },
                )));
            }
            store::insert_user(c, &stored)?;
            Ok(Ok(()))
        })
        .await??;
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "ok": true,
            "status": "pending",
            "request": {
                "id": user.id,
                "email": user.email,
                "fullName": user.full_name,
                "status": "pending",
            },
            "message": "Yêu cầu đăng ký đã được gửi tới Admin. Bạn sẽ có thể đăng nhập sau khi Admin duyệt.",
        })),
    )
        .into_response())
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Forgot {
    email: String,
}

pub async fn forgot_password(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    JsonBody(body): JsonBody<Forgot>,
) -> ApiResult<Json<serde_json::Value>> {
    let accounts = &state.accounts;
    limited(
        accounts
            .limits
            .forgot
            .check(accounts.client(peer.ip(), &headers), Instant::now()),
    )?;
    Ok(Json(accounts.request_reset_code(&body.email).await?))
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Reset {
    email: String,
    code: String,
    new_password: String,
}

pub async fn reset_password(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    JsonBody(body): JsonBody<Reset>,
) -> ApiResult<Json<serde_json::Value>> {
    let accounts = &state.accounts;
    limited(
        accounts
            .limits
            .reset
            .check(accounts.client(peer.ip(), &headers), Instant::now()),
    )?;
    Ok(Json(
        accounts
            .reset_password(&body.email, &body.code, &body.new_password)
            .await?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in pairs {
            map.insert(
                header::HeaderName::from_bytes(name.as_bytes()).unwrap(),
                HeaderValue::from_str(value).unwrap(),
            );
        }
        map
    }

    #[test]
    fn cookie_routes_need_the_marker_and_a_known_origin() {
        let configured = vec!["https://huuunleashed.github.io".to_owned()];
        assert!(same_site_request(&headers(&[]), &configured).is_err());
        let marked = [("x-requested-with", "XMLHttpRequest")];
        assert!(same_site_request(&headers(&marked), &configured).is_ok());
        assert!(
            same_site_request(
                &headers(&[marked[0], ("origin", "https://huuunleashed.github.io")]),
                &configured
            )
            .is_ok()
        );
        assert!(
            same_site_request(
                &headers(&[marked[0], ("origin", "https://evil.example")]),
                &configured
            )
            .is_err()
        );
        // The copy of the app the server itself serves calls from its own origin.
        assert!(
            same_site_request(
                &headers(&[
                    marked[0],
                    ("origin", "https://musify.up.railway.app"),
                    ("host", "musify.up.railway.app")
                ]),
                &configured
            )
            .is_ok()
        );
    }
}
