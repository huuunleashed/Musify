//! The admin routes (`docs/api-contract.md`, "Admin", and `apps/web/src/features/admin/
//! api.ts`). Every one needs the session of an admin, which `Api` sends as a Bearer token.
//! They block, so they are called from workers.

use serde_json::{Value, json};

use super::model::{
    self, Announcement, Audio, Dashboard, Health, Level, ManagedUser, Recipient, Role, UserChanges,
};
use crate::api::{Api, ApiError, encode};

/// A new account, as the "Thêm tài khoản" form makes it.
pub struct NewUser {
    pub email: String,
    pub full_name: String,
    pub password: String,
    pub role: Role,
}

/// What an announcement is made of; `target` is `None` for everyone.
pub struct Draft {
    pub title: String,
    pub message: String,
    pub level: Level,
    pub target: Option<String>,
}

/// Any of these, as the PATCH takes them.
#[derive(Default)]
pub struct NoticeChanges {
    pub title: Option<String>,
    pub message: Option<String>,
    pub level: Option<Level>,
    pub is_active: Option<bool>,
}

impl Api {
    fn send(&self, method: Method, path: &str, body: &Value) -> Result<Value, ApiError> {
        match method {
            Method::Post => self.post::<_, Value>(path, body, None).map(|(v, _)| v),
            Method::Patch => self.patch(path, body),
        }
    }

    pub fn admin_dashboard(&self) -> Result<Dashboard, ApiError> {
        let raw: Value = self.get("/admin/dashboard", &[])?;
        Ok(model::parse_dashboard(&raw))
    }

    pub fn admin_users(&self) -> Result<Vec<ManagedUser>, ApiError> {
        let raw: Value = self.get("/admin/users", &[])?;
        Ok(model::parse_users(&raw))
    }

    /// The account made, approved at once (`409` for a known address).
    pub fn admin_create_user(&self, new: &NewUser) -> Result<Option<ManagedUser>, ApiError> {
        let body = json!({
            "email": new.email,
            "fullName": new.full_name,
            "password": new.password,
            "role": new.role.wire(),
        });
        let raw = self.send(Method::Post, "/admin/users", &body)?;
        Ok(model::parse_user(raw.get("user").unwrap_or(&Value::Null)))
    }

    pub fn admin_update_user(&self, id: &str, changes: &UserChanges) -> Result<(), ApiError> {
        let body = serde_json::to_value(changes).unwrap_or(Value::Null);
        self.send(
            Method::Patch,
            &format!("/admin/users/{}", encode(id)),
            &body,
        )?;
        Ok(())
    }

    pub fn admin_set_password(&self, id: &str, password: &str) -> Result<(), ApiError> {
        let path = format!("/admin/users/{}/password", encode(id));
        self.send(Method::Post, &path, &json!({ "password": password }))?;
        Ok(())
    }

    pub fn admin_delete_user(&self, id: &str) -> Result<(), ApiError> {
        self.delete(&format!("/admin/users/{}", encode(id)), None)?;
        Ok(())
    }

    pub fn admin_approve(&self, id: &str) -> Result<(), ApiError> {
        let path = format!("/admin/requests/{}/approve", encode(id));
        self.send(Method::Post, &path, &json!({}))?;
        Ok(())
    }

    pub fn admin_reject(&self, id: &str, reason: &str) -> Result<(), ApiError> {
        let path = format!("/admin/requests/{}/reject", encode(id));
        self.send(Method::Post, &path, &json!({ "reason": reason }))?;
        Ok(())
    }

    pub fn admin_announcements(&self) -> Result<Vec<Announcement>, ApiError> {
        let raw: Value = self.get("/admin/announcements", &[])?;
        Ok(model::parse_announcements(&raw))
    }

    pub fn admin_create_announcement(&self, draft: &Draft) -> Result<(), ApiError> {
        let body = json!({
            "title": draft.title,
            "message": draft.message,
            "level": draft.level.wire(),
            "targetUserId": draft.target.as_deref().unwrap_or("all"),
        });
        self.send(Method::Post, "/admin/announcements", &body)?;
        Ok(())
    }

    pub fn admin_update_announcement(
        &self,
        id: &str,
        changes: &NoticeChanges,
    ) -> Result<(), ApiError> {
        let mut body = serde_json::Map::new();
        if let Some(title) = &changes.title {
            body.insert("title".into(), json!(title));
        }
        if let Some(message) = &changes.message {
            body.insert("message".into(), json!(message));
        }
        if let Some(level) = changes.level {
            body.insert("level".into(), json!(level.wire()));
        }
        if let Some(active) = changes.is_active {
            body.insert("isActive".into(), json!(active));
        }
        let path = format!("/admin/announcements/{}", encode(id));
        self.send(Method::Patch, &path, &Value::Object(body))?;
        Ok(())
    }

    pub fn admin_delete_announcement(&self, id: &str) -> Result<(), ApiError> {
        self.delete(&format!("/admin/announcements/{}", encode(id)), None)?;
        Ok(())
    }

    /// Whom a Conclude can go to. The answer carries the preview of one account's year too,
    /// which the client has no page to show.
    pub fn admin_conclude_recipients(&self, year: i32) -> Result<Vec<Recipient>, ApiError> {
        let year = year.to_string();
        let raw: Value = self.get(
            "/admin/conclude/preview",
            &[("year", year.as_str()), ("userId", "me")],
        )?;
        Ok(model::parse_recipients(&raw))
    }

    /// How many accounts were sent one; `target` is `"all"` or an account's id.
    pub fn admin_send_conclude(&self, year: i32, target: &str) -> Result<u64, ApiError> {
        let body = json!({ "year": year, "targetUserId": target });
        let raw = self.send(Method::Post, "/admin/conclude/send", &body)?;
        Ok(raw.get("sentCount").and_then(Value::as_u64).unwrap_or(0))
    }

    pub fn admin_health(&self) -> Result<Health, ApiError> {
        let raw: Value = self.get("/admin/server-health", &[])?;
        Ok(model::parse_health(&raw))
    }

    pub fn admin_audio(&self) -> Result<Audio, ApiError> {
        let raw: Value = self.get("/admin/audio", &[])?;
        Ok(model::parse_audio(&raw))
    }

    pub fn admin_settings(&self) -> Result<bool, ApiError> {
        let raw: Value = self.get("/admin/settings", &[])?;
        Ok(model::parse_listen_requires_account(&raw))
    }

    /// Saves the rule; the answer is what the server now holds.
    pub fn admin_save_settings(&self, listen_requires_account: bool) -> Result<bool, ApiError> {
        let body = json!({ "listenRequiresAccount": listen_requires_account });
        let raw = self.send(Method::Patch, "/admin/settings", &body)?;
        Ok(model::parse_listen_requires_account(&raw))
    }
}

#[derive(Clone, Copy)]
enum Method {
    Post,
    Patch,
}
