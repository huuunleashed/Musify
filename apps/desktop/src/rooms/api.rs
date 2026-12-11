//! The HTTP side of Listen Together (`apps/web/src/rooms/api.ts`, `docs/api-contract.md`).
//! Everything live goes over the socket (`socket.rs`). These block, so they are called from
//! workers.

use serde_json::{Value, json};

use super::protocol::{RoomSettings, RoomSummary, RoomTrack, parse_summaries, parse_summary};
use crate::api::{Api, ApiError, encode};

/// A room to open, as "Mở phòng" makes it.
pub struct NewRoom {
    pub settings: RoomSettings,
    /// The name the host goes by in the room.
    pub display_name: String,
    /// The host's picture on this server, if they have one.
    pub avatar_url: Option<String>,
    /// What the host is listening to, so the room does not open silent.
    pub initial_track: Option<RoomTrack>,
}

impl Api {
    /// Public rooms, busiest first.
    pub fn rooms(&self) -> Result<Vec<RoomSummary>, ApiError> {
        let body: Value = self.get("/rooms", &[])?;
        Ok(parse_summaries(body.get("rooms")))
    }

    /// One room by code, public or not. `404` when it has closed.
    pub fn room(&self, code: &str) -> Result<RoomSummary, ApiError> {
        let body: Value = self.get(&format!("/rooms/{}", encode(code)), &[])?;
        body.get("room").and_then(parse_summary).ok_or(ApiError {
            status: 0,
            message: "Máy chủ trả về thông tin phòng không hợp lệ.".into(),
            code: None,
        })
    }

    /// Opens a room and gives its code. A host can only have one room at a time: the server
    /// answers `409` with the code of the one that is open, in `ApiError::code`.
    pub fn create_room(&self, room: &NewRoom) -> Result<String, ApiError> {
        let body = json!({
            "name": room.settings.name,
            "isPublic": room.settings.is_public,
            "allowGuestControl": room.settings.allow_guest_control,
            "requireApprovalForRequests": room.settings.require_approval_for_requests,
            "displayName": room.display_name,
            "avatarUrl": room.avatar_url,
            "initialTrack": room.initial_track.as_ref().map(|t| json!({
                "id": t.id,
                "title": t.title,
                "artist": t.artist,
                "thumbnail": t.thumbnail,
                "duration": t.duration,
            })),
        });
        let (answer, _): (Value, _) = self.post("/rooms", &body, None)?;
        answer
            .get("code")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or(ApiError {
                status: 0,
                message: "Máy chủ không trả về mã phòng.".into(),
                code: None,
            })
    }

    /// Ends a room for everyone (the host's).
    pub fn end_room(&self, code: &str) -> Result<(), ApiError> {
        self.delete(&format!("/rooms/{}", encode(code)), None)
            .map(|_| ())
    }
}
