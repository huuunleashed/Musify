//! The admin area: listening figures, accounts and sign-up requests,
//! announcements, Conclude, and how the server itself is doing.
//!
//! Every route takes an `AdminCaller`: an open session of an account whose
//! role is admin, checked against the database on each request.

use std::{collections::HashMap, path::PathBuf, time::Duration, time::Instant};

use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::OnceCell;

use super::me::avatar_url;
use crate::{
    AppState,
    accounts::{
        AdminCaller, clock, conclude, hash_new_password,
        model::{self, Role, Status, User},
        notices, store,
    },
    error::{ApiError, ApiResult},
    extract::JsonBody,
    stream::resolver::ytdlp_version,
};

const ROOMS_TIMEOUT: Duration = Duration::from_secs(2);

pub struct AdminService {
    started: Instant,
    data_dir: PathBuf,
    /// Asked once: yt-dlp takes a few seconds to start, and its version only
    /// changes when the server is restarted after an update.
    ytdlp_version: OnceCell<Option<String>>,
}

impl AdminService {
    pub fn new(data_dir: PathBuf) -> Self {
        Self {
            started: Instant::now(),
            data_dir,
            ytdlp_version: OnceCell::new(),
        }
    }
}

// --- Accounts ------------------------------------------------------------------

/// An account as the admin pages list it, with its listening.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ManagedUser {
    id: String,
    email: Option<String>,
    username: Option<String>,
    full_name: String,
    role: &'static str,
    status: &'static str,
    is_owner: bool,
    note: String,
    reject_reason: String,
    created_at: String,
    last_sign_in_at: Option<String>,
    avatar_url: Option<String>,
    total_plays: i64,
    distinct_songs: i64,
    total_hours: f64,
    last_played_at: Option<String>,
}

fn managed(user: &User, listening: Option<&store::Listening>, avatar: Option<i64>) -> ManagedUser {
    let empty = store::Listening::default();
    let listening = listening.unwrap_or(&empty);
    ManagedUser {
        id: user.id.clone(),
        email: user.email.clone(),
        username: user.username.clone(),
        full_name: user.display_name(),
        role: user.role.as_str(),
        status: user.status.as_str(),
        is_owner: user.is_owner,
        note: user.note.clone(),
        reject_reason: user.reject_reason.clone(),
        created_at: clock::iso(user.created_at),
        last_sign_in_at: clock::iso_opt(user.last_sign_in_at),
        avatar_url: avatar_url(&user.id, avatar),
        total_plays: listening.plays,
        distinct_songs: listening.distinct_tracks,
        total_hours: listening.seconds / 3600.0,
        last_played_at: clock::iso_opt(listening.last_played_at),
    }
}

struct Everyone {
    users: Vec<User>,
    listening: HashMap<String, store::Listening>,
    total: store::Listening,
    avatars: HashMap<String, i64>,
}

async fn everyone(state: &AppState) -> ApiResult<Everyone> {
    Ok(state
        .accounts
        .db
        .run(|c| {
            Ok(Everyone {
                users: store::users(c)?,
                listening: store::listening_by_user(c)?,
                total: store::listening_total(c)?,
                avatars: store::avatar_versions(c)?,
            })
        })
        .await?)
}

fn managed_list(all: &Everyone) -> Vec<ManagedUser> {
    all.users
        .iter()
        .map(|user| {
            managed(
                user,
                all.listening.get(&user.id),
                all.avatars.get(&user.id).copied(),
            )
        })
        .collect()
}

pub async fn dashboard(State(state): State<AppState>, _: AdminCaller) -> ApiResult<Json<Value>> {
    let all = everyone(&state).await?;
    let count = |status: Status| all.users.iter().filter(|u| u.status == status).count();
    let mut listeners = managed_list(&all);
    listeners.sort_by(|a, b| {
        b.total_plays
            .cmp(&a.total_plays)
            .then(b.total_hours.total_cmp(&a.total_hours))
    });
    Ok(Json(json!({
        "syncedAt": clock::iso(clock::now_ms()),
        "summary": {
            "totalUsers": all.users.len(),
            "approvedUsers": count(Status::Approved),
            "pendingRequests": count(Status::Pending),
            "rejectedRequests": count(Status::Rejected),
            "totalPlays": all.total.plays,
            "distinctSongs": all.total.distinct_tracks,
            "totalHours": all.total.seconds / 3600.0,
        },
        "perUserStats": listeners,
    })))
}

pub async fn users(State(state): State<AppState>, _: AdminCaller) -> ApiResult<Json<Value>> {
    let all = everyone(&state).await?;
    Ok(Json(json!({ "users": managed_list(&all) })))
}

async fn managed_one(state: &AppState, user: User) -> ApiResult<ManagedUser> {
    let id = user.id.clone();
    let (listening, avatar) = state
        .accounts
        .db
        .run(move |c| {
            Ok((
                store::listening_by_user(c)?.remove(&id),
                store::avatar_version(c, &id)?,
            ))
        })
        .await?;
    Ok(managed(&user, listening.as_ref(), avatar))
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct NewUser {
    email: String,
    full_name: String,
    password: String,
    role: String,
}

pub async fn create_user(
    State(state): State<AppState>,
    _: AdminCaller,
    JsonBody(input): JsonBody<NewUser>,
) -> ApiResult<Response> {
    let email = model::clean_email(&input.email)
        .ok_or_else(|| ApiError::bad_request("Email không hợp lệ."))?;
    let full_name = Some(model::clean_text(&input.full_name, model::NAME_LIMIT))
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| email.split('@').next().unwrap_or_default().to_owned());
    let hash = hash_new_password(&input.password).await?;
    let user = User {
        id: uuid::Uuid::new_v4().to_string(),
        is_owner: false,
        email: Some(email),
        username: None,
        full_name,
        role: Role::parse(&input.role).unwrap_or(Role::User),
        status: Status::Approved,
        note: String::new(),
        reject_reason: String::new(),
        password_hash: Some(hash),
        created_at: clock::now_ms(),
        last_sign_in_at: None,
    };
    let stored = user.clone();
    state
        .accounts
        .db
        .run(move |c| {
            if store::user_by_email(c, stored.email.as_deref().unwrap_or_default())?.is_some() {
                return Ok(Err(ApiError::conflict(
                    "Email này đã tồn tại trong hệ thống.",
                )));
            }
            store::insert_user(c, &stored)?;
            Ok(Ok(()))
        })
        .await??;
    let view = managed(&user, None, None);
    Ok((StatusCode::CREATED, Json(json!({ "user": view }))).into_response())
}

async fn find_user(state: &AppState, id: &str) -> ApiResult<User> {
    let lookup = id.to_owned();
    state
        .accounts
        .db
        .run(move |c| Ok(store::user(c, &lookup)?))
        .await?
        .ok_or_else(|| ApiError::not_found("Không tìm thấy người dùng."))
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct UserChange {
    email: Option<String>,
    full_name: Option<String>,
    role: Option<String>,
    status: Option<String>,
}

pub async fn update_user(
    State(state): State<AppState>,
    AdminCaller(admin): AdminCaller,
    Path(id): Path<String>,
    JsonBody(change): JsonBody<UserChange>,
) -> ApiResult<Json<Value>> {
    let mut user = find_user(&state, &id).await?;
    let role = change.role.as_deref().and_then(Role::parse);
    let status = change.status.as_deref().and_then(Status::parse);
    let email = match change.email.as_deref() {
        Some(raw) => Some(
            model::clean_email(raw).ok_or_else(|| ApiError::bad_request("Email không hợp lệ."))?,
        ),
        None => None,
    };
    let touches_access =
        role.is_some_and(|r| r != user.role) || status.is_some_and(|s| s != user.status);
    if user.is_owner && (touches_access || email.is_some()) {
        return Err(ApiError::bad_request(
            "Tài khoản chủ máy chủ không đổi được vai trò, trạng thái hay e-mail.",
        ));
    }
    if user.id == admin.user.id && touches_access {
        return Err(ApiError::bad_request(
            "Không thể tự đổi vai trò hoặc trạng thái của chính mình.",
        ));
    }
    if let Some(name) = change.full_name {
        user.full_name = model::clean_text(&name, model::NAME_LIMIT);
    }
    if let Some(role) = role {
        user.role = role;
    }
    let closes_sessions = status.is_some_and(|s| s != Status::Approved && s != user.status);
    if let Some(status) = status {
        user.status = status;
    }
    let saved = user.clone();
    let updated = state
        .accounts
        .db
        .run(move |c| {
            let mut saved = saved;
            if let Some(email) = email.filter(|e| saved.email.as_deref() != Some(e.as_str())) {
                if store::user_by_email(c, &email)?.is_some() {
                    return Ok(Err(ApiError::conflict(
                        "Email này đã được dùng bởi tài khoản khác.",
                    )));
                }
                saved.email = Some(email);
            }
            store::save_user(c, &saved)?;
            if closes_sessions {
                store::delete_sessions(c, &saved.id, None)?;
            }
            Ok(Ok(saved))
        })
        .await??;
    Ok(Json(json!({ "user": managed_one(&state, updated).await? })))
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct NewPassword {
    password: String,
}

pub async fn set_password(
    State(state): State<AppState>,
    _: AdminCaller,
    Path(id): Path<String>,
    JsonBody(input): JsonBody<NewPassword>,
) -> ApiResult<Json<Value>> {
    let user = find_user(&state, &id).await?;
    if user.is_owner && state.accounts.owner_password_is_fixed() {
        return Err(ApiError::conflict(
            "Mật khẩu quản trị lấy từ biến ADMIN_PASSWORD trên máy chủ; hãy đổi ở đó.",
        ));
    }
    let hash = hash_new_password(&input.password).await?;
    state
        .accounts
        .db
        .run(move |c| {
            store::set_password_hash(c, &user.id, &hash)?;
            // Signed out everywhere: the new password is the only way back in.
            store::delete_sessions(c, &user.id, None)?;
            Ok(())
        })
        .await?;
    Ok(Json(json!({ "ok": true })))
}

pub async fn delete_user(
    State(state): State<AppState>,
    AdminCaller(admin): AdminCaller,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    if id == admin.user.id {
        return Err(ApiError::bad_request(
            "Không thể tự xóa tài khoản đang đăng nhập.",
        ));
    }
    let user = find_user(&state, &id).await?;
    if user.is_owner {
        return Err(ApiError::bad_request(
            "Không thể xóa tài khoản chủ máy chủ.",
        ));
    }
    state
        .accounts
        .db
        .run(move |c| Ok(store::delete_user(c, &user.id)?))
        .await?;
    Ok(Json(json!({ "ok": true })))
}

pub async fn approve(
    State(state): State<AppState>,
    _: AdminCaller,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let mut user = find_user(&state, &id)
        .await
        .map_err(|_| ApiError::not_found("Không tìm thấy yêu cầu đăng ký."))?;
    user.status = Status::Approved;
    user.reject_reason.clear();
    let saved = user.clone();
    state
        .accounts
        .db
        .run(move |c| Ok(store::save_user(c, &saved)?))
        .await?;
    Ok(Json(
        json!({ "ok": true, "user": managed_one(&state, user).await? }),
    ))
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Rejection {
    reason: String,
}

pub async fn reject(
    State(state): State<AppState>,
    AdminCaller(admin): AdminCaller,
    Path(id): Path<String>,
    JsonBody(input): JsonBody<Rejection>,
) -> ApiResult<Json<Value>> {
    let mut user = find_user(&state, &id)
        .await
        .map_err(|_| ApiError::not_found("Không tìm thấy yêu cầu đăng ký."))?;
    if user.is_owner || user.id == admin.user.id {
        return Err(ApiError::bad_request("Không thể từ chối tài khoản này."));
    }
    user.status = Status::Rejected;
    user.reject_reason = model::clean_text(&input.reason, model::NOTE_LIMIT);
    let saved = user.clone();
    state
        .accounts
        .db
        .run(move |c| {
            store::save_user(c, &saved)?;
            store::delete_sessions(c, &saved.id, None)?;
            Ok(())
        })
        .await?;
    Ok(Json(
        json!({ "ok": true, "user": managed_one(&state, user).await? }),
    ))
}

// --- Announcements -------------------------------------------------------------

fn author(admin: &User) -> String {
    admin
        .username
        .clone()
        .or_else(|| admin.email.clone())
        .unwrap_or_else(|| admin.display_name())
}

pub async fn announcements(
    State(state): State<AppState>,
    _: AdminCaller,
) -> ApiResult<Json<Value>> {
    let list = state
        .accounts
        .db
        .run(|c| Ok(store::announcements_with_reads(c)?))
        .await?;
    let announcements: Vec<notices::AdminView> = list
        .iter()
        .map(|(item, readers)| notices::AdminView {
            item: item.into(),
            read_count: readers.len(),
            read_user_ids: readers.clone(),
        })
        .collect();
    Ok(Json(json!({ "announcements": announcements })))
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct NewAnnouncement {
    title: String,
    message: String,
    level: String,
    target_user_id: Option<String>,
}

pub async fn create_announcement(
    State(state): State<AppState>,
    AdminCaller(admin): AdminCaller,
    JsonBody(input): JsonBody<NewAnnouncement>,
) -> ApiResult<Response> {
    let title = notices::clean_title(&input.title).map_err(ApiError::bad_request)?;
    let message = notices::clean_message(&input.message).map_err(ApiError::bad_request)?;
    let target = input
        .target_user_id
        .map(|t| t.trim().to_owned())
        .filter(|t| !t.is_empty() && t != "all");
    let item = store::Announcement {
        id: uuid::Uuid::new_v4().to_string(),
        title,
        message,
        level: notices::level_or_info(&input.level).to_owned(),
        target_user_id: target,
        is_active: true,
        created_by: author(&admin.user),
        created_at: clock::now_ms(),
    };
    let stored = item.clone();
    state
        .accounts
        .db
        .run(move |c| {
            if let Some(target) = &stored.target_user_id
                && store::user(c, target)?.is_none()
            {
                return Ok(Err(ApiError::bad_request("Người nhận không hợp lệ.")));
            }
            store::insert_announcement(c, &stored)?;
            Ok(Ok(()))
        })
        .await??;
    let view = notices::AdminView {
        item: (&item).into(),
        read_count: 0,
        read_user_ids: Vec::new(),
    };
    Ok((StatusCode::CREATED, Json(json!({ "announcement": view }))).into_response())
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct AnnouncementChange {
    title: Option<String>,
    message: Option<String>,
    level: Option<String>,
    is_active: Option<bool>,
}

pub async fn update_announcement(
    State(state): State<AppState>,
    _: AdminCaller,
    Path(id): Path<String>,
    JsonBody(change): JsonBody<AnnouncementChange>,
) -> ApiResult<Json<Value>> {
    let title = change
        .title
        .as_deref()
        .map(notices::clean_title)
        .transpose()
        .map_err(|_| ApiError::bad_request("Tiêu đề không được để trống."))?;
    let message = change
        .message
        .as_deref()
        .map(notices::clean_message)
        .transpose()
        .map_err(|_| ApiError::bad_request("Nội dung không được để trống."))?;
    let updated = state
        .accounts
        .db
        .run(move |c| {
            let Some(mut item) = store::announcement(c, &id)? else {
                return Ok(None);
            };
            if let Some(title) = title {
                item.title = title;
            }
            if let Some(message) = message {
                item.message = message;
            }
            if let Some(level) = change
                .level
                .filter(|l| notices::LEVELS.contains(&l.as_str()))
            {
                item.level = level;
            }
            if let Some(active) = change.is_active {
                item.is_active = active;
            }
            store::save_announcement(c, &item)?;
            Ok(Some(item))
        })
        .await?
        .ok_or_else(|| ApiError::not_found("Không tìm thấy thông báo."))?;
    let view: notices::ListenerView = (&updated).into();
    Ok(Json(json!({ "announcement": view })))
}

pub async fn delete_announcement(
    State(state): State<AppState>,
    _: AdminCaller,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let deleted = state
        .accounts
        .db
        .run(move |c| Ok(store::delete_announcement(c, &id)?))
        .await?;
    if !deleted {
        return Err(ApiError::not_found("Không tìm thấy thông báo."));
    }
    Ok(Json(json!({ "ok": true })))
}

// --- Conclude -------------------------------------------------------------------

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PreviewQuery {
    year: Option<String>,
    user_id: Option<String>,
}

pub async fn conclude_preview(
    State(state): State<AppState>,
    AdminCaller(admin): AdminCaller,
    Query(query): Query<PreviewQuery>,
) -> ApiResult<Json<Value>> {
    let period = conclude::Period::parse(query.year.as_deref());
    let wanted = query
        .user_id
        .filter(|id| !id.is_empty() && id != "me" && id != "all");
    let fallback = admin.user.id.clone();
    let (users, counts, selected, plays, avatars) = state
        .accounts
        .db
        .run(move |c| {
            let users = store::users(c)?;
            let counts = store::listening_by_user(c)?;
            let selected = wanted
                .and_then(|id| users.iter().find(|u| u.id == id).cloned())
                .or_else(|| users.iter().find(|u| u.id == fallback).cloned());
            let plays = match &selected {
                Some(user) => store::plays_of(c, &user.id)?,
                None => Vec::new(),
            };
            Ok((users, counts, selected, plays, store::avatar_versions(c)?))
        })
        .await?;
    let selected = selected.unwrap_or_else(|| admin.user.clone());

    let mut available: Vec<Value> = users
        .iter()
        .filter(|u| u.status == Status::Approved)
        .map(|u| {
            json!({
                "id": u.id,
                "fullName": u.display_name(),
                "email": u.email.clone().unwrap_or_default(),
                "avatarUrl": avatar_url(&u.id, avatars.get(&u.id).copied()),
                "totalPlays": counts.get(&u.id).map_or(0, |l| l.plays),
            })
        })
        .collect();
    available.sort_by_key(|u| std::cmp::Reverse(u["totalPlays"].as_i64().unwrap_or(0)));

    let name = selected.display_name();
    let email = selected.email.clone().unwrap_or_default();
    let avatar = avatar_url(&selected.id, avatars.get(&selected.id).copied());
    let report = conclude::report(
        &conclude::Listener {
            id: &selected.id,
            name: &name,
            email: &email,
            avatar_url: avatar.as_deref(),
        },
        &plays,
        period,
    );
    Ok(Json(
        json!({ "ok": true, "report": report, "availableUsers": available }),
    ))
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct ConcludeSend {
    year: Value,
    target_user_id: Option<String>,
}

pub async fn conclude_send(
    State(state): State<AppState>,
    AdminCaller(admin): AdminCaller,
    JsonBody(input): JsonBody<ConcludeSend>,
) -> ApiResult<Response> {
    let period = conclude::Period::from_json(&input.year);
    let target = input
        .target_user_id
        .filter(|id| !id.is_empty() && id != "all");
    let created_by = author(&admin.user);
    let results = state
        .accounts
        .db
        .run(move |c| {
            let recipients: Vec<User> = store::users(c)?
                .into_iter()
                .filter(|u| u.status == Status::Approved)
                .filter(|u| target.as_ref().is_none_or(|id| &u.id == id))
                .collect();
            if recipients.is_empty() {
                return Ok(Err(ApiError::not_found(
                    "Không tìm thấy người dùng hợp lệ để gửi Conclude.",
                )));
            }
            let transaction = c.transaction()?;
            let mut results = Vec::new();
            let now = clock::now_ms();
            for user in recipients {
                let plays = store::plays_of(&transaction, &user.id)?;
                let summary = conclude::summary(&user.display_name(), &plays, period);
                store::insert_announcement(
                    &transaction,
                    &store::Announcement {
                        id: uuid::Uuid::new_v4().to_string(),
                        title: summary.title,
                        message: summary.message,
                        level: "update".into(),
                        target_user_id: Some(user.id.clone()),
                        is_active: true,
                        created_by: created_by.clone(),
                        created_at: now,
                    },
                )?;
                results.push(json!({
                    "userId": user.id,
                    "fullName": user.display_name(),
                    "email": user.email.clone().unwrap_or_default(),
                    "totalPlays": summary.total_plays,
                    "totalHours": summary.total_hours,
                    "topTrack": summary.top_track,
                }));
            }
            transaction.commit()?;
            Ok(Ok(results))
        })
        .await??;
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "ok": true,
            "year": period.to_json(),
            "sentCount": results.len(),
            "results": results,
        })),
    )
        .into_response())
}

// --- The server ----------------------------------------------------------------

pub async fn server_health(State(state): State<AppState>, _: AdminCaller) -> Json<Value> {
    // Rooms still live in Express; it answers on a path the proxy never forwards.
    let rooms = state
        .proxy
        .get_json("/internal/rooms/stats", ROOMS_TIMEOUT)
        .await
        .ok()
        .filter(|value| value.get("totalRooms").is_some());
    Json(state.monitor.report(rooms))
}

fn settings_json(state: &AppState) -> Json<Value> {
    Json(json!({ "listenRequiresAccount": state.accounts.listening_needs_account() }))
}

/// `GET /api/admin/settings`: switches that change how the server treats everyone.
pub async fn settings(State(state): State<AppState>, _: AdminCaller) -> Json<Value> {
    settings_json(&state)
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct SettingsChange {
    listen_requires_account: Option<bool>,
}

/// `PATCH /api/admin/settings`.
pub async fn update_settings(
    State(state): State<AppState>,
    _: AdminCaller,
    JsonBody(change): JsonBody<SettingsChange>,
) -> ApiResult<Json<Value>> {
    if let Some(on) = change.listen_requires_account {
        state.accounts.set_listening_needs_account(on).await?;
    }
    Ok(settings_json(&state))
}

/// `GET /api/admin/audio`: the cache on disk, downloads in flight, yt-dlp.
pub async fn audio(State(state): State<AppState>, _: AdminCaller) -> Json<Value> {
    let bin = state.stream.resolver().ytdlp_bin().map(ToOwned::to_owned);
    let version = match &bin {
        Some(bin) => state
            .admin
            .ytdlp_version
            .get_or_init(|| ytdlp_version(bin))
            .await
            .clone(),
        None => None,
    };
    Json(json!({
        "cache": state.stream.figures(),
        "ytDlp": {
            "found": bin.is_some(),
            "path": bin.map(|path| path.display().to_string()),
            "version": version,
        },
        "dataDir": state.admin.data_dir.display().to_string(),
        "uptimeSeconds": state.admin.started.elapsed().as_secs(),
    }))
}
