//! What a signed-in person does with their own account: their profile,
//! password, devices, picture, plays, notices, and the library and settings
//! kept in step across their devices. Plus the two public reads: pictures and
//! the notice board.

use std::time::Instant;

use axum::{
    Json,
    body::Body,
    extract::{Path, Query, State},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    AppState,
    accounts::{AuthUser, Caller, clock, hash_new_password, limited, model, notices, store, token},
    error::{ApiError, ApiResult},
    extract::JsonBody,
};

/// Where an account's picture is served. The version makes the address change
/// whenever the picture does, so it can be cached for good.
pub fn avatar_url(user_id: &str, version: Option<i64>) -> Option<String> {
    version.map(|v| format!("/api/avatars/{user_id}?v={v}"))
}

// --- Profile -------------------------------------------------------------------

fn profile(state: &AppState, user: &model::User, avatar: Option<i64>) -> Value {
    json!({
        "user": AuthUser::from(user),
        "profile": {
            "id": user.id,
            "email": user.email,
            "username": user.username,
            "fullName": user.display_name(),
            "role": user.role.as_str(),
            "isOwner": user.is_owner,
            // The owner's password is set on the server when ADMIN_PASSWORD is.
            "passwordFixed": user.is_owner && state.accounts.owner_password_is_fixed(),
            "createdAt": clock::iso(user.created_at),
            "lastSignInAt": clock::iso_opt(user.last_sign_in_at),
            "avatarUrl": avatar_url(&user.id, avatar),
        },
    })
}

pub async fn me(State(state): State<AppState>, caller: Caller) -> ApiResult<Json<Value>> {
    let id = caller.user.id.clone();
    let avatar = state
        .accounts
        .db
        .run(move |c| Ok(store::avatar_version(c, &id)?))
        .await?;
    Ok(Json(profile(&state, &caller.user, avatar)))
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct ProfileChange {
    full_name: Option<String>,
}

pub async fn update_me(
    State(state): State<AppState>,
    caller: Caller,
    JsonBody(change): JsonBody<ProfileChange>,
) -> ApiResult<Json<Value>> {
    let mut user = caller.user;
    if let Some(name) = change.full_name {
        let name = model::clean_text(&name, model::NAME_LIMIT);
        if name.chars().count() < 2 {
            return Err(ApiError::bad_request("Tên hiển thị cần ít nhất 2 ký tự."));
        }
        user.full_name = name;
    }
    let saved = user.clone();
    let avatar = state
        .accounts
        .db
        .run(move |c| {
            store::save_user(c, &saved)?;
            Ok(store::avatar_version(c, &saved.id)?)
        })
        .await?;
    Ok(Json(profile(&state, &user, avatar)))
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct PasswordChange {
    current_password: String,
    new_password: String,
}

pub async fn change_password(
    State(state): State<AppState>,
    caller: Caller,
    JsonBody(change): JsonBody<PasswordChange>,
) -> ApiResult<Json<Value>> {
    let accounts = &state.accounts;
    if caller.user.is_owner && accounts.owner_password_is_fixed() {
        return Err(ApiError::conflict(
            "Mật khẩu quản trị lấy từ biến ADMIN_PASSWORD trên máy chủ; hãy đổi ở đó.",
        ));
    }
    limited(
        accounts
            .limits
            .sign_in_account
            .check(format!("password:{}", caller.user.id), Instant::now()),
    )?;
    if !accounts
        .confirm_password(&caller.user, &change.current_password)
        .await?
    {
        return Err(ApiError::bad_request("Mật khẩu hiện tại không đúng."));
    }
    let hash = hash_new_password(&change.new_password).await?;
    let (id, keep) = (caller.user.id.clone(), caller.session_id.clone());
    let ended = accounts
        .db
        .run(move |c| {
            store::set_password_hash(c, &id, &hash)?;
            Ok(store::delete_sessions(c, &id, Some(&keep))?)
        })
        .await?;
    Ok(Json(json!({ "ok": true, "endedSessions": ended })))
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Confirmation {
    password: String,
}

/// Deletes the account and everything kept for it.
pub async fn delete_me(
    State(state): State<AppState>,
    caller: Caller,
    JsonBody(confirmation): JsonBody<Confirmation>,
) -> ApiResult<Response> {
    if caller.user.is_owner {
        return Err(ApiError::bad_request(
            "Tài khoản chủ máy chủ không xóa được. Đổi ADMIN_USERNAME nếu muốn dùng tên khác.",
        ));
    }
    if !state
        .accounts
        .confirm_password(&caller.user, &confirmation.password)
        .await?
    {
        return Err(ApiError::bad_request("Mật khẩu không đúng."));
    }
    let id = caller.user.id.clone();
    state
        .accounts
        .db
        .run(move |c| Ok(store::delete_user(c, &id)?))
        .await?;
    let mut response = Json(json!({ "ok": true })).into_response();
    if let Ok(value) = HeaderValue::from_str(&token::clear_device_cookie()) {
        response.headers_mut().append(header::SET_COOKIE, value);
    }
    Ok(response)
}

// --- Devices -------------------------------------------------------------------

pub async fn sessions(State(state): State<AppState>, caller: Caller) -> ApiResult<Json<Value>> {
    let id = caller.user.id.clone();
    let now = clock::now_ms();
    let list = state
        .accounts
        .db
        .run(move |c| Ok(store::sessions_of(c, &id, now)?))
        .await?;
    let sessions: Vec<Value> = list
        .iter()
        .map(|session| {
            json!({
                "id": session.id,
                "userAgent": session.user_agent,
                "createdAt": clock::iso(session.created_at),
                "lastUsedAt": clock::iso(session.last_used_at),
                "current": session.id == caller.session_id,
            })
        })
        .collect();
    Ok(Json(json!({ "sessions": sessions })))
}

pub async fn end_session(
    State(state): State<AppState>,
    caller: Caller,
    Path(session_id): Path<String>,
) -> ApiResult<Json<Value>> {
    if session_id == caller.session_id {
        return Err(ApiError::bad_request(
            "Đây là thiết bị đang dùng; hãy dùng Đăng xuất.",
        ));
    }
    let id = caller.user.id.clone();
    let ended = state
        .accounts
        .db
        .run(move |c| Ok(store::delete_session(c, &id, &session_id)?))
        .await?;
    if !ended {
        return Err(ApiError::not_found("Không tìm thấy phiên đăng nhập này."));
    }
    Ok(Json(json!({ "ok": true })))
}

/// Signs out every other device.
pub async fn end_other_sessions(
    State(state): State<AppState>,
    caller: Caller,
) -> ApiResult<Json<Value>> {
    let (id, keep) = (caller.user.id.clone(), caller.session_id.clone());
    let ended = state
        .accounts
        .db
        .run(move |c| Ok(store::delete_sessions(c, &id, Some(&keep))?))
        .await?;
    Ok(Json(json!({ "ok": true, "ended": ended })))
}

// --- Profile pictures ----------------------------------------------------------

const AVATAR_LIMIT: usize = 350 * 1024;

/// The type a picture's first bytes say it is, if it is one the app makes.
fn sniff(data: &[u8]) -> Option<&'static str> {
    if data.len() >= 12 && &data[0..4] == b"RIFF" && &data[8..12] == b"WEBP" {
        Some("image/webp")
    } else if data.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else {
        None
    }
}

/// Reads `data:image/<type>;base64,<data>` into its type and bytes.
pub fn parse_data_url(url: &str) -> Result<(&'static str, Vec<u8>), &'static str> {
    let invalid = "Định dạng ảnh không hợp lệ.";
    let rest = url.trim().strip_prefix("data:").ok_or(invalid)?;
    let (declared, encoded) = rest.split_once(";base64,").ok_or(invalid)?;
    if !matches!(declared, "image/webp" | "image/jpeg" | "image/png") {
        return Err(invalid);
    }
    let data = STANDARD.decode(encoded).map_err(|_| invalid)?;
    if data.is_empty() || data.len() > AVATAR_LIMIT {
        return Err("Ảnh quá lớn (tối đa 350 KB sau khi nén).");
    }
    let kind = sniff(&data).ok_or(invalid)?;
    Ok((kind, data))
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct AvatarUpload {
    data_url: String,
}

pub async fn put_avatar(
    State(state): State<AppState>,
    caller: Caller,
    JsonBody(upload): JsonBody<AvatarUpload>,
) -> ApiResult<Json<Value>> {
    let (mime, data) = parse_data_url(&upload.data_url).map_err(ApiError::bad_request)?;
    let id = caller.user.id.clone();
    let now = clock::now_ms();
    state
        .accounts
        .db
        .run(move |c| Ok(store::put_avatar(c, &id, mime, &data, now)?))
        .await?;
    Ok(Json(json!({
        "ok": true,
        "avatarUrl": avatar_url(&caller.user.id, Some(now)),
    })))
}

pub async fn delete_avatar(
    State(state): State<AppState>,
    caller: Caller,
) -> ApiResult<Json<Value>> {
    let id = caller.user.id.clone();
    state
        .accounts
        .db
        .run(move |c| Ok(store::delete_avatar(c, &id)?))
        .await?;
    Ok(Json(json!({ "ok": true })))
}

/// Always `200`, so a browser's console does not fill with 404s for people without one.
pub async fn avatar_meta(
    State(state): State<AppState>,
    Path(user_id): Path<String>,
) -> ApiResult<Json<Value>> {
    if !model::is_safe_id(&user_id) {
        return Ok(Json(json!({ "exists": false, "avatarUrl": null })));
    }
    let lookup = user_id.clone();
    let version = state
        .accounts
        .db
        .run(move |c| Ok(store::avatar_version(c, &lookup)?))
        .await?;
    Ok(Json(json!({
        "exists": version.is_some(),
        "avatarUrl": avatar_url(&user_id, version),
    })))
}

#[derive(Deserialize, Default)]
pub struct Version {
    v: Option<String>,
}

pub async fn avatar(
    State(state): State<AppState>,
    Path(user_id): Path<String>,
    Query(version): Query<Version>,
) -> ApiResult<Response> {
    if !model::is_safe_id(&user_id) {
        return Err(ApiError::bad_request("Mã người dùng không hợp lệ."));
    }
    let picture = state
        .accounts
        .db
        .run(move |c| Ok(store::avatar(c, &user_id)?))
        .await?
        .ok_or_else(|| ApiError::not_found("Chưa có ảnh đại diện."))?;
    // A versioned address names one picture forever; a bare one may change.
    let caching = if version
        .v
        .is_some_and(|v| v == picture.updated_at.to_string())
    {
        "public, max-age=31536000, immutable"
    } else {
        "public, max-age=300"
    };
    Ok((
        [
            (header::CONTENT_TYPE, picture.mime),
            (header::CACHE_CONTROL, caching.to_owned()),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_owned()),
            (
                header::HeaderName::from_static("cross-origin-resource-policy"),
                "cross-origin".to_owned(),
            ),
        ],
        Body::from(picture.data),
    )
        .into_response())
}

// --- Plays ---------------------------------------------------------------------

/// Text from a play report: no control characters, at most `max` characters.
fn play_text(value: Option<&str>, max: usize) -> String {
    value.map_or_else(String::new, |text| model::clean_text(text, max))
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct PlayReport {
    track_id: String,
    duration: Option<f64>,
    title: Option<String>,
    artist: Option<String>,
    thumbnail: Option<String>,
}

pub async fn record_play(
    State(state): State<AppState>,
    caller: Caller,
    JsonBody(report): JsonBody<PlayReport>,
) -> ApiResult<Json<Value>> {
    let track_id = report.track_id.trim();
    if track_id.is_empty() || track_id.len() > 64 {
        return Err(ApiError::bad_request("Invalid trackId"));
    }
    limited(
        state
            .accounts
            .limits
            .plays
            .check(caller.user.id.clone(), Instant::now()),
    )?;
    let thumbnail = play_text(report.thumbnail.as_deref(), 500);
    let play = store::Play {
        user_id: caller.user.id,
        track_id: track_id.to_owned(),
        title: play_text(report.title.as_deref(), 200),
        artist: play_text(report.artist.as_deref(), 200),
        thumbnail: if thumbnail.to_ascii_lowercase().starts_with("https://") {
            thumbnail
        } else {
            String::new()
        },
        duration: report
            .duration
            .filter(|d| d.is_finite())
            .unwrap_or(0.0)
            .clamp(0.0, 6.0 * 3600.0),
        played_at: clock::now_ms(),
    };
    state
        .accounts
        .db
        .run(move |c| Ok(store::insert_play(c, &play)?))
        .await?;
    Ok(Json(json!({ "ok": true })))
}

/// Most plays one request returns: years of heavy listening, a few MB at most.
const PLAYS_LIMIT: i64 = 60_000;

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct PlayRange {
    from: Option<i64>,
    to: Option<i64>,
}

/// The caller's own plays in a range, for Musify Conclude on any device, with
/// the tracks and artists heard before it (to tell what was new).
pub async fn my_plays(
    State(state): State<AppState>,
    caller: Caller,
    Query(range): Query<PlayRange>,
) -> ApiResult<Json<Value>> {
    let from = range.from.unwrap_or(0).max(0);
    let to = range.to.unwrap_or(i64::MAX).max(from);
    let user_id = caller.user.id;
    let (plays, (tracks, artists)) = state
        .accounts
        .db
        .run(move |c| {
            Ok((
                store::plays_between(c, &user_id, from, to, PLAYS_LIMIT)?,
                store::heard_before(c, &user_id, from)?,
            ))
        })
        .await?;
    let plays: Vec<Value> = plays
        .into_iter()
        .map(|play| {
            json!({
                "trackId": play.track_id,
                "title": play.title,
                "artist": play.artist,
                "thumbnail": play.thumbnail,
                "duration": play.duration,
                "at": play.played_at,
            })
        })
        .collect();
    Ok(Json(json!({
        "ok": true,
        "plays": plays,
        "earlier": { "tracks": tracks, "artists": artists },
    })))
}

// --- Notices -------------------------------------------------------------------

pub async fn public_notices(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    let list = state
        .accounts
        .db
        .run(|c| Ok(store::public_announcements(c, 15)?))
        .await?;
    let announcements: Vec<notices::PublicView> = list.iter().map(Into::into).collect();
    Ok(Json(json!({ "announcements": announcements })))
}

pub async fn unread_notices(
    State(state): State<AppState>,
    caller: Caller,
) -> ApiResult<Json<Value>> {
    let id = caller.user.id;
    let list = state
        .accounts
        .db
        .run(move |c| Ok(store::unread_for(c, &id, 50)?))
        .await?;
    let announcements: Vec<notices::ListenerView> = list.iter().map(Into::into).collect();
    Ok(Json(json!({ "announcements": announcements })))
}

pub async fn read_notice(
    State(state): State<AppState>,
    caller: Caller,
    Path(announcement_id): Path<String>,
) -> ApiResult<Json<Value>> {
    if announcement_id.is_empty() || announcement_id.len() > 64 {
        return Err(ApiError::bad_request(
            "Thông tin xác nhận đã đọc không hợp lệ.",
        ));
    }
    let (id, user_id) = (announcement_id.clone(), caller.user.id);
    let now = clock::now_ms();
    state
        .accounts
        .db
        .run(move |c| Ok(store::mark_read(c, &id, &user_id, now)?))
        .await?;
    Ok(Json(json!({ "ok": true, "id": announcement_id })))
}

// --- Library and settings sync -------------------------------------------------

/// What may be synced, and how large each may grow.
fn sync_limit(kind: &str) -> Option<usize> {
    match kind {
        // Under the 2 MB request limit, with room for the request around it.
        "library" => Some(1_500_000),
        "settings" => Some(16 * 1024),
        _ => None,
    }
}

#[derive(Deserialize, Default)]
pub struct Since {
    since: Option<i64>,
}

pub async fn get_synced(
    State(state): State<AppState>,
    caller: Caller,
    Path(kind): Path<String>,
    Query(since): Query<Since>,
) -> ApiResult<Json<Value>> {
    if sync_limit(&kind).is_none() {
        return Err(ApiError::not_found("Không có dữ liệu đồng bộ này."));
    }
    let id = caller.user.id;
    let doc = state
        .accounts
        .db
        .run(move |c| Ok(store::sync_doc(c, &id, &kind)?))
        .await?;
    let Some(doc) = doc else {
        return Ok(Json(
            json!({ "revision": 0, "data": null, "updatedAt": null }),
        ));
    };
    if since.since == Some(doc.revision) {
        return Ok(Json(json!({ "revision": doc.revision, "unchanged": true })));
    }
    let data: Value = serde_json::from_str(&doc.data).map_err(ApiError::internal)?;
    Ok(Json(json!({
        "revision": doc.revision,
        "data": data,
        "updatedAt": clock::iso(doc.updated_at),
    })))
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct SyncWrite {
    base_revision: i64,
    data: Value,
}

/// Replaces a synced document if it is still the version the device last saw.
/// Otherwise `409` with the current version, for the device to merge and retry.
pub async fn put_synced(
    State(state): State<AppState>,
    caller: Caller,
    Path(kind): Path<String>,
    JsonBody(write): JsonBody<SyncWrite>,
) -> ApiResult<Response> {
    let Some(limit) = sync_limit(&kind) else {
        return Err(ApiError::not_found("Không có dữ liệu đồng bộ này."));
    };
    if !write.data.is_object() {
        return Err(ApiError::bad_request("Dữ liệu đồng bộ không hợp lệ."));
    }
    let text = write.data.to_string();
    if text.len() > limit {
        return Err(ApiError::new(
            StatusCode::PAYLOAD_TOO_LARGE,
            "Thư viện quá lớn để đồng bộ.",
        ));
    }
    let id = caller.user.id;
    let now = clock::now_ms();
    let base = write.base_revision;
    let outcome = state
        .accounts
        .db
        .run(move |c| {
            if let Some(revision) = store::put_sync_doc(c, &id, &kind, base, &text, now)? {
                return Ok(Ok(revision));
            }
            Ok(Err(store::sync_doc(c, &id, &kind)?))
        })
        .await?;
    match outcome {
        Ok(revision) => {
            Ok(Json(json!({ "revision": revision, "updatedAt": clock::iso(now) })).into_response())
        }
        Err(current) => {
            let (revision, data) = match current {
                Some(doc) => (
                    doc.revision,
                    serde_json::from_str::<Value>(&doc.data).unwrap_or(Value::Null),
                ),
                None => (0, Value::Null),
            };
            Ok((
                StatusCode::CONFLICT,
                Json(json!({
                    "error": "Dữ liệu đã đổi trên thiết bị khác.",
                    "code": "SYNC_CONFLICT",
                    "revision": revision,
                    "data": data,
                })),
            )
                .into_response())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_must_be_what_they_claim() {
        let webp = [b"RIFF".as_slice(), &[0, 0, 0, 0], b"WEBPVP8 "].concat();
        let url = format!("data:image/webp;base64,{}", STANDARD.encode(&webp));
        assert_eq!(parse_data_url(&url).unwrap().0, "image/webp");
        // Declared as JPEG, actually WebP: stored as what it is.
        let url = format!("data:image/jpeg;base64,{}", STANDARD.encode(&webp));
        assert_eq!(parse_data_url(&url).unwrap().0, "image/webp");
        let html = format!("data:image/png;base64,{}", STANDARD.encode(b"<html>"));
        assert!(parse_data_url(&html).is_err());
        assert!(parse_data_url("data:image/gif;base64,R0lGOD").is_err());
        let big = format!(
            "data:image/png;base64,{}",
            STANDARD.encode([b"\x89PNG\r\n\x1a\n".as_slice(), &vec![0; AVATAR_LIMIT]].concat())
        );
        assert!(parse_data_url(&big).unwrap_err().contains("350 KB"));
    }

    #[test]
    fn only_known_documents_sync() {
        assert!(sync_limit("library").is_some());
        assert!(sync_limit("settings").is_some());
        assert!(sync_limit("passwords").is_none());
    }
}
