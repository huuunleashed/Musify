//! `GET /api/health` — liveness for the whole stack.
//!
//! Accounts and rooms still live in the Express server, so its health document
//! is passed through with a `server` field added; if Express is down the answer
//! says so instead of timing out. Audio is served here, so `streamMode` is
//! added here too: always `local`.

use std::time::Duration;

use axum::{Json, extract::State, http::StatusCode};
use serde_json::{Value, json};

use crate::AppState;

const LEGACY_TIMEOUT: Duration = Duration::from_secs(2);

pub async fn health(State(state): State<AppState>) -> (StatusCode, Json<Value>) {
    match state.proxy.get_json("/api/health", LEGACY_TIMEOUT).await {
        Ok(Value::Object(mut document)) => {
            document.insert("server".into(), json!("rust"));
            document.insert("streamMode".into(), json!("local"));
            (StatusCode::OK, Json(Value::Object(document)))
        }
        Ok(_) | Err(_) => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({
                "ok": false,
                "status": "legacy-unreachable",
                "streamMode": "local",
                "server": "rust",
            })),
        ),
    }
}
