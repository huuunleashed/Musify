//! `GET /api/admin/audio` — what the audio side of the server is doing, for
//! the admin dashboard: the cache on disk, downloads in flight, yt-dlp.
//!
//! Accounts still live in Express, so Express decides who is an admin: the
//! caller's `Authorization` header is sent to `/api/admin/diagnostics`, and
//! anything but a `200` is passed back unchanged.

use std::{path::PathBuf, time::Duration, time::Instant};

use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde_json::json;
use tokio::sync::OnceCell;

use crate::{AppState, stream::resolver::ytdlp_version};

const CHECK_TIMEOUT: Duration = Duration::from_secs(5);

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

fn refusal(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

pub async fn audio(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let Some(authorization) = headers.get(header::AUTHORIZATION) else {
        return refusal(StatusCode::UNAUTHORIZED, "Yêu cầu đăng nhập quyền Admin.");
    };
    match state
        .proxy
        .ask("/api/admin/diagnostics", Some(authorization), CHECK_TIMEOUT)
        .await
    {
        Ok((StatusCode::OK, _)) => {}
        Ok((status, body)) => {
            return (
                status,
                [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
                body,
            )
                .into_response();
        }
        Err(error) => {
            tracing::warn!(%error, "could not ask Express who is an admin");
            return refusal(
                StatusCode::BAD_GATEWAY,
                "Không kiểm tra được quyền quản trị lúc này.",
            );
        }
    }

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
    .into_response()
}
