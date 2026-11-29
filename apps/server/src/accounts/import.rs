//! Brings over what the Express server kept in `admin-store.json` and its
//! avatar folder, once, on the first start that finds them.
//!
//! The file is left where it is, as a backup. Accounts keep their ids and
//! password hashes (scrypt, upgraded at the next sign-in). Plays and reads of
//! the old admin account (`admin:<name>`) go to the owner. Rows that point at
//! accounts that no longer exist, or whose address is already taken, are
//! skipped and counted.

use std::path::Path;

use rusqlite::Connection;
use serde_json::Value;

use super::{
    clock,
    model::{self, Role, Status, User},
    store,
};

const DONE_KEY: &str = "imported_express_store";

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Imported {
    pub users: usize,
    pub plays: usize,
    pub announcements: usize,
    pub reads: usize,
    pub avatars: usize,
    pub skipped: usize,
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn time_of(value: &Value, key: &str) -> Option<i64> {
    value
        .get(key)
        .and_then(Value::as_str)
        .and_then(clock::parse_iso)
}

/// Imports `admin-store.json` from `data_dir` and pictures from `avatars_dir`
/// unless it has been done. Returns `None` when there was nothing to import.
pub fn run(
    conn: &mut Connection,
    data_dir: &Path,
    avatars_dir: &Path,
    owner: &User,
    old_admin_username: &str,
) -> Result<Option<Imported>, String> {
    let file = data_dir.join("admin-store.json");
    if !file.exists()
        || store::meta(conn, DONE_KEY)
            .map_err(|e| e.to_string())?
            .is_some()
    {
        return Ok(None);
    }
    let raw = std::fs::read_to_string(&file).map_err(|e| e.to_string())?;
    let document: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let transaction = conn.transaction().map_err(|e| e.to_string())?;
    let imported = import_document(
        &transaction,
        &document,
        avatars_dir,
        owner,
        old_admin_username,
    )
    .map_err(|e| e.to_string())?;
    store::set_meta(&transaction, DONE_KEY, &clock::iso(clock::now_ms()))
        .map_err(|e| e.to_string())?;
    transaction.commit().map_err(|e| e.to_string())?;
    Ok(Some(imported))
}

fn import_document(
    conn: &Connection,
    document: &Value,
    avatars_dir: &Path,
    owner: &User,
    old_admin_username: &str,
) -> rusqlite::Result<Imported> {
    let mut imported = Imported::default();
    let empty = Vec::new();
    let list = |key: &str| {
        document
            .get(key)
            .and_then(Value::as_array)
            .unwrap_or(&empty)
    };
    let old_admin_id = format!("admin:{old_admin_username}");
    let resolve = |id: &str| {
        if id == old_admin_id {
            Some(owner.id.clone())
        } else {
            model::is_safe_id(id).then(|| id.to_owned())
        }
    };

    // The admin password set through Express's first-run screen, if no
    // ADMIN_PASSWORD replaced it.
    if owner.password_hash.is_none()
        && let Some(hash) = document
            .get("adminCredential")
            .and_then(|credential| credential.get("passwordHash"))
            .and_then(Value::as_str)
    {
        store::set_password_hash(conn, &owner.id, hash)?;
    }

    for row in list("users") {
        let id = text(row, "id");
        let Some(email) = model::clean_email(text(row, "email")) else {
            imported.skipped += 1;
            continue;
        };
        if !model::is_safe_id(id)
            || store::user(conn, id)?.is_some()
            || store::user_by_email(conn, &email)?.is_some()
        {
            imported.skipped += 1;
            continue;
        }
        let user = User {
            id: id.to_owned(),
            is_owner: false,
            email: Some(email),
            username: None,
            full_name: model::clean_text(text(row, "fullName"), model::NAME_LIMIT),
            role: Role::parse(text(row, "role")).unwrap_or(Role::User),
            status: Status::parse(text(row, "status")).unwrap_or(Status::Pending),
            note: model::clean_text(text(row, "note"), model::NOTE_LIMIT),
            reject_reason: model::clean_text(text(row, "rejectReason"), model::NOTE_LIMIT),
            password_hash: Some(text(row, "passwordHash").to_owned()).filter(|h| !h.is_empty()),
            created_at: time_of(row, "createdAt").unwrap_or_else(clock::now_ms),
            last_sign_in_at: time_of(row, "lastSignInAt"),
        };
        store::insert_user(conn, &user)?;
        imported.users += 1;

        for extension in ["webp", "jpg", "png"] {
            let path = avatars_dir.join(format!("{id}.{extension}"));
            if let Ok(data) = std::fs::read(&path) {
                let mime = match extension {
                    "jpg" => "image/jpeg",
                    "png" => "image/png",
                    _ => "image/webp",
                };
                store::put_avatar(conn, id, mime, &data, clock::now_ms())?;
                imported.avatars += 1;
                break;
            }
        }
    }

    for row in list("history") {
        let Some(user_id) = resolve(text(row, "user_id")) else {
            imported.skipped += 1;
            continue;
        };
        let track_id = text(row, "track_id");
        if track_id.is_empty() || store::user(conn, &user_id)?.is_none() {
            imported.skipped += 1;
            continue;
        }
        store::insert_play(
            conn,
            &store::Play {
                user_id,
                track_id: track_id.to_owned(),
                title: text(row, "title").to_owned(),
                artist: text(row, "artist").to_owned(),
                thumbnail: text(row, "thumbnail").to_owned(),
                duration: row
                    .get("duration")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0)
                    .max(0.0),
                played_at: time_of(row, "played_at").unwrap_or(0),
            },
        )?;
        imported.plays += 1;
    }

    for row in list("announcements") {
        let id = text(row, "id");
        let target = row
            .get("targetUserId")
            .and_then(Value::as_str)
            .and_then(resolve);
        let target_missing = match &target {
            Some(user_id) => store::user(conn, user_id)?.is_none(),
            None => row.get("targetUserId").is_some_and(|v| !v.is_null()),
        };
        if id.is_empty() || target_missing || store::announcement(conn, id)?.is_some() {
            imported.skipped += 1;
            continue;
        }
        store::insert_announcement(
            conn,
            &store::Announcement {
                id: id.to_owned(),
                title: text(row, "title").to_owned(),
                message: text(row, "message").to_owned(),
                level: super::notices::level_or_info(text(row, "level")).to_owned(),
                target_user_id: target,
                is_active: row.get("isActive").and_then(Value::as_bool).unwrap_or(true),
                created_by: Some(text(row, "createdBy"))
                    .filter(|name| !name.is_empty())
                    .unwrap_or("Admin")
                    .to_owned(),
                created_at: time_of(row, "createdAt").unwrap_or(0),
            },
        )?;
        imported.announcements += 1;
    }

    for row in list("announcementReads") {
        let Some(user_id) = resolve(text(row, "userId")) else {
            imported.skipped += 1;
            continue;
        };
        let announcement_id = text(row, "announcementId");
        let before: i64 =
            conn.query_row("SELECT COUNT(*) FROM announcement_reads", [], |r| r.get(0))?;
        if store::user(conn, &user_id)?.is_some() {
            store::mark_read(
                conn,
                announcement_id,
                &user_id,
                time_of(row, "readAt").unwrap_or(0),
            )?;
        }
        let after: i64 =
            conn.query_row("SELECT COUNT(*) FROM announcement_reads", [], |r| r.get(0))?;
        if after > before {
            imported.reads += 1;
        } else {
            imported.skipped += 1;
        }
    }

    Ok(imported)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use serde_json::json;

    #[test]
    fn an_express_store_is_carried_over_once() {
        let folder = std::env::temp_dir().join(format!(
            "musify-import-{}",
            super::super::token::random_id()
        ));
        let avatars = folder.join("avatars");
        std::fs::create_dir_all(&avatars).unwrap();
        let member_id = "0b9f7c1e-5a2d-4c3b-9e8f-1a2b3c4d5e6f";
        std::fs::write(avatars.join(format!("{member_id}.jpg")), b"jpeg").unwrap();
        let document = json!({
            "adminCredential": { "passwordHash": "scrypt$aa$bb" },
            "users": [
                {
                    "id": member_id, "email": "Lan@Example.vn", "fullName": "Lan",
                    "role": "user", "status": "approved", "passwordHash": "scrypt$cc$dd",
                    "createdAt": "2026-01-02T03:04:05.000Z"
                },
                { "id": "bad id", "email": "x@y.vn" },
                { "id": "1b9f7c1e-5a2d-4c3b-9e8f-1a2b3c4d5e6f", "email": "lan@example.vn" }
            ],
            "history": [
                { "user_id": member_id, "track_id": "t1", "duration": 200, "played_at": "2026-01-03T00:00:00.000Z", "title": "Song" },
                { "user_id": "admin:admin", "track_id": "t2", "duration": 100, "played_at": "2026-01-04T00:00:00.000Z" },
                { "user_id": "gone-user-id", "track_id": "t3", "played_at": "2026-01-04T00:00:00.000Z" }
            ],
            "announcements": [
                { "id": "n1", "title": "Hi", "message": "All", "level": "info", "targetUserId": null, "createdAt": "2026-01-01T00:00:00.000Z" },
                { "id": "n2", "title": "You", "message": "One", "level": "weird", "targetUserId": member_id },
                { "id": "n3", "title": "Lost", "message": "Gone", "targetUserId": "gone-user-id" }
            ],
            "announcementReads": [
                { "announcementId": "n1", "userId": member_id, "readAt": "2026-01-05T00:00:00.000Z" }
            ]
        });
        std::fs::write(folder.join("admin-store.json"), document.to_string()).unwrap();

        let db = Db::in_memory();
        db.run_now(|c| {
            let owner = store::ensure_owner(c, "admin", "owner-id", 1)?;
            let first = run(c, &folder, &avatars, &owner, "admin").unwrap().unwrap();
            assert_eq!(
                first,
                Imported {
                    users: 1,
                    plays: 2,
                    announcements: 2,
                    reads: 1,
                    avatars: 1,
                    skipped: 4
                }
            );
            assert_eq!(run(c, &folder, &avatars, &owner, "admin").unwrap(), None);

            let member = store::user(c, member_id)?.unwrap();
            assert_eq!(member.email.as_deref(), Some("lan@example.vn"));
            assert_eq!(member.password_hash.as_deref(), Some("scrypt$cc$dd"));
            let owner = store::user(c, "owner-id")?.unwrap();
            assert_eq!(owner.password_hash.as_deref(), Some("scrypt$aa$bb"));
            assert_eq!(store::plays_of(c, "owner-id")?.len(), 1);
            assert_eq!(store::announcement(c, "n2")?.unwrap().level, "info");
            assert_eq!(store::avatar(c, member_id)?.unwrap().mime, "image/jpeg");
            Ok(())
        })
        .unwrap();
        std::fs::remove_dir_all(folder).ok();
    }
}
