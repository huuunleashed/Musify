//! SQL for accounts and everything that belongs to them. Each function takes a
//! connection and does one thing; the service in `mod.rs` decides when.

use rusqlite::{Connection, OptionalExtension, Row, params};

use super::model::{Role, Status, User};

const USER_COLUMNS: &str = "id, kind, email, username, full_name, role, status, note, \
     reject_reason, password_hash, created_at, last_sign_in_at";

fn user_from(row: &Row<'_>) -> rusqlite::Result<User> {
    let kind: String = row.get(1)?;
    let role: String = row.get(5)?;
    let status: String = row.get(6)?;
    Ok(User {
        id: row.get(0)?,
        is_owner: kind == "owner",
        email: row.get(2)?,
        username: row.get(3)?,
        full_name: row.get(4)?,
        role: Role::parse(&role).unwrap_or(Role::User),
        status: Status::parse(&status).unwrap_or(Status::Pending),
        note: row.get(7)?,
        reject_reason: row.get(8)?,
        password_hash: row.get(9)?,
        created_at: row.get(10)?,
        last_sign_in_at: row.get(11)?,
    })
}

// --- Meta ----------------------------------------------------------------------

pub fn meta(conn: &Connection, key: &str) -> rusqlite::Result<Option<String>> {
    conn.query_row("SELECT value FROM meta WHERE key = ?1", [key], |row| {
        row.get(0)
    })
    .optional()
}

pub fn set_meta(conn: &Connection, key: &str, value: &str) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO meta (key, value) VALUES (?1, ?2)
         ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

// --- Users ---------------------------------------------------------------------

pub fn user(conn: &Connection, id: &str) -> rusqlite::Result<Option<User>> {
    conn.query_row(
        &format!("SELECT {USER_COLUMNS} FROM users WHERE id = ?1"),
        [id],
        user_from,
    )
    .optional()
}

pub fn user_by_email(conn: &Connection, email: &str) -> rusqlite::Result<Option<User>> {
    conn.query_row(
        &format!("SELECT {USER_COLUMNS} FROM users WHERE email = ?1"),
        [email],
        user_from,
    )
    .optional()
}

pub fn owner(conn: &Connection) -> rusqlite::Result<Option<User>> {
    conn.query_row(
        &format!("SELECT {USER_COLUMNS} FROM users WHERE kind = 'owner'"),
        [],
        user_from,
    )
    .optional()
}

/// Every account, newest first.
pub fn users(conn: &Connection) -> rusqlite::Result<Vec<User>> {
    let mut statement = conn.prepare(&format!(
        "SELECT {USER_COLUMNS} FROM users ORDER BY created_at DESC, id"
    ))?;
    statement.query_map([], user_from)?.collect()
}

pub fn insert_user(conn: &Connection, user: &User) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO users (id, kind, email, username, full_name, role, status, note,
                            reject_reason, password_hash, created_at, last_sign_in_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        params![
            user.id,
            if user.is_owner { "owner" } else { "member" },
            user.email,
            user.username,
            user.full_name,
            user.role.as_str(),
            user.status.as_str(),
            user.note,
            user.reject_reason,
            user.password_hash,
            user.created_at,
            user.last_sign_in_at,
        ],
    )?;
    Ok(())
}

/// The owner account, created on first start and renamed when `ADMIN_USERNAME` changes.
pub fn ensure_owner(
    conn: &Connection,
    username: &str,
    new_id: &str,
    now: i64,
) -> rusqlite::Result<User> {
    if let Some(mut existing) = owner(conn)? {
        if existing.username.as_deref() != Some(username) {
            conn.execute(
                "UPDATE users SET username = ?1 WHERE id = ?2",
                params![username, existing.id],
            )?;
            existing.username = Some(username.to_owned());
        }
        return Ok(existing);
    }
    let created = User {
        id: new_id.to_owned(),
        is_owner: true,
        email: None,
        username: Some(username.to_owned()),
        full_name: username.to_owned(),
        role: Role::Admin,
        status: Status::Approved,
        note: String::new(),
        reject_reason: String::new(),
        password_hash: None,
        created_at: now,
        last_sign_in_at: None,
    };
    insert_user(conn, &created)?;
    Ok(created)
}

/// Writes back the fields a person or an admin may change.
pub fn save_user(conn: &Connection, user: &User) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE users SET email = ?2, full_name = ?3, role = ?4, status = ?5,
                          note = ?6, reject_reason = ?7
         WHERE id = ?1",
        params![
            user.id,
            user.email,
            user.full_name,
            user.role.as_str(),
            user.status.as_str(),
            user.note,
            user.reject_reason,
        ],
    )?;
    Ok(())
}

pub fn set_password_hash(conn: &Connection, id: &str, hash: &str) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE users SET password_hash = ?2 WHERE id = ?1",
        params![id, hash],
    )?;
    Ok(())
}

pub fn touch_sign_in(conn: &Connection, id: &str, now: i64) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE users SET last_sign_in_at = ?2 WHERE id = ?1",
        params![id, now],
    )?;
    Ok(())
}

/// Deletes an account and, by cascade, its sessions, plays, reads, picture and library.
pub fn delete_user(conn: &Connection, id: &str) -> rusqlite::Result<bool> {
    Ok(conn.execute("DELETE FROM users WHERE id = ?1", [id])? > 0)
}

// --- Sessions ------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub id: String,
    pub user_id: String,
    pub created_at: i64,
    pub last_used_at: i64,
    pub expires_at: i64,
    pub user_agent: String,
}

fn session_from(row: &Row<'_>) -> rusqlite::Result<Session> {
    Ok(Session {
        id: row.get(0)?,
        user_id: row.get(1)?,
        created_at: row.get(2)?,
        last_used_at: row.get(3)?,
        expires_at: row.get(4)?,
        user_agent: row.get(5)?,
    })
}

const SESSION_COLUMNS: &str =
    "s.id, s.user_id, s.created_at, s.last_used_at, s.expires_at, s.user_agent";

pub fn insert_session(
    conn: &Connection,
    session: &Session,
    secret_hash: &[u8],
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO sessions (id, user_id, secret_hash, created_at, last_used_at, expires_at, user_agent)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            session.id,
            session.user_id,
            secret_hash,
            session.created_at,
            session.last_used_at,
            session.expires_at,
            session.user_agent,
        ],
    )?;
    Ok(())
}

/// The session a device cookie names, with its account, if the secret matches
/// and it has not expired.
pub fn session_by_secret(
    conn: &Connection,
    session_id: &str,
    secret_hash: &[u8],
    now: i64,
) -> rusqlite::Result<Option<(Session, User)>> {
    let found: Option<(Session, Vec<u8>)> = conn
        .query_row(
            &format!(
                "SELECT {SESSION_COLUMNS}, s.secret_hash FROM sessions s
                 WHERE s.id = ?1 AND s.expires_at > ?2"
            ),
            params![session_id, now],
            |row| Ok((session_from(row)?, row.get(6)?)),
        )
        .optional()?;
    let Some((session, stored)) = found else {
        return Ok(None);
    };
    // Compared in constant time although it is a hash: it costs nothing.
    let matches: bool = subtle::ConstantTimeEq::ct_eq(stored.as_slice(), secret_hash).into();
    if !matches {
        return Ok(None);
    }
    Ok(user(conn, &session.user_id)?.map(|account| (session, account)))
}

/// The session an access token names, with its account, if it is still open.
pub fn open_session(
    conn: &Connection,
    session_id: &str,
    user_id: &str,
    now: i64,
) -> rusqlite::Result<Option<(Session, User)>> {
    let session = conn
        .query_row(
            &format!(
                "SELECT {SESSION_COLUMNS} FROM sessions s
                 WHERE s.id = ?1 AND s.user_id = ?2 AND s.expires_at > ?3"
            ),
            params![session_id, user_id, now],
            session_from,
        )
        .optional()?;
    let Some(session) = session else {
        return Ok(None);
    };
    Ok(user(conn, user_id)?.map(|account| (session, account)))
}

pub fn renew_session(
    conn: &Connection,
    session_id: &str,
    now: i64,
    expires_at: i64,
) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE sessions SET last_used_at = ?2, expires_at = ?3 WHERE id = ?1",
        params![session_id, now, expires_at],
    )?;
    Ok(())
}

pub fn touch_session(conn: &Connection, session_id: &str, now: i64) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE sessions SET last_used_at = ?2 WHERE id = ?1",
        params![session_id, now],
    )?;
    Ok(())
}

pub fn sessions_of(conn: &Connection, user_id: &str, now: i64) -> rusqlite::Result<Vec<Session>> {
    let mut statement = conn.prepare(&format!(
        "SELECT {SESSION_COLUMNS} FROM sessions s
         WHERE s.user_id = ?1 AND s.expires_at > ?2
         ORDER BY s.last_used_at DESC"
    ))?;
    statement
        .query_map(params![user_id, now], session_from)?
        .collect()
}

pub fn delete_session(
    conn: &Connection,
    user_id: &str,
    session_id: &str,
) -> rusqlite::Result<bool> {
    Ok(conn.execute(
        "DELETE FROM sessions WHERE id = ?1 AND user_id = ?2",
        params![session_id, user_id],
    )? > 0)
}

/// Ends every session of an account, or every one but `keep`.
pub fn delete_sessions(
    conn: &Connection,
    user_id: &str,
    keep: Option<&str>,
) -> rusqlite::Result<usize> {
    conn.execute(
        "DELETE FROM sessions WHERE user_id = ?1 AND id IS NOT ?2",
        params![user_id, keep],
    )
}

pub fn delete_expired_sessions(conn: &Connection, now: i64) -> rusqlite::Result<usize> {
    conn.execute("DELETE FROM sessions WHERE expires_at <= ?1", [now])
}

// --- Plays ---------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct Play {
    pub user_id: String,
    pub track_id: String,
    pub title: String,
    pub artist: String,
    pub thumbnail: String,
    pub duration: f64,
    pub played_at: i64,
}

pub fn insert_play(conn: &Connection, play: &Play) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO plays (user_id, track_id, title, artist, thumbnail, duration, played_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            play.user_id,
            play.track_id,
            play.title,
            play.artist,
            play.thumbnail,
            play.duration,
            play.played_at,
        ],
    )?;
    Ok(())
}

pub fn plays_of(conn: &Connection, user_id: &str) -> rusqlite::Result<Vec<Play>> {
    let mut statement = conn.prepare(
        "SELECT user_id, track_id, title, artist, thumbnail, duration, played_at
         FROM plays WHERE user_id = ?1 ORDER BY played_at",
    )?;
    statement
        .query_map([user_id], |row| {
            Ok(Play {
                user_id: row.get(0)?,
                track_id: row.get(1)?,
                title: row.get(2)?,
                artist: row.get(3)?,
                thumbnail: row.get(4)?,
                duration: row.get(5)?,
                played_at: row.get(6)?,
            })
        })?
        .collect()
}

/// One account's plays from `from` (inclusive) to `to` (exclusive), oldest
/// first, at most `limit` of them.
pub fn plays_between(
    conn: &Connection,
    user_id: &str,
    from: i64,
    to: i64,
    limit: i64,
) -> rusqlite::Result<Vec<Play>> {
    let mut statement = conn.prepare(
        "SELECT user_id, track_id, title, artist, thumbnail, duration, played_at
         FROM plays WHERE user_id = ?1 AND played_at >= ?2 AND played_at < ?3
         ORDER BY played_at LIMIT ?4",
    )?;
    statement
        .query_map(rusqlite::params![user_id, from, to, limit], |row| {
            Ok(Play {
                user_id: row.get(0)?,
                track_id: row.get(1)?,
                title: row.get(2)?,
                artist: row.get(3)?,
                thumbnail: row.get(4)?,
                duration: row.get(5)?,
                played_at: row.get(6)?,
            })
        })?
        .collect()
}

/// What one account had heard before a moment: the distinct track ids, and
/// the distinct artist credits as they were written.
pub fn heard_before(
    conn: &Connection,
    user_id: &str,
    before: i64,
) -> rusqlite::Result<(Vec<String>, Vec<String>)> {
    let distinct = |column: &str| -> rusqlite::Result<Vec<String>> {
        let mut statement = conn.prepare(&format!(
            "SELECT DISTINCT {column} FROM plays
             WHERE user_id = ?1 AND played_at < ?2 AND {column} <> ''"
        ))?;
        statement
            .query_map(rusqlite::params![user_id, before], |row| row.get(0))?
            .collect()
    };
    Ok((distinct("track_id")?, distinct("artist")?))
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Listening {
    pub plays: i64,
    pub distinct_tracks: i64,
    pub seconds: f64,
    pub last_played_at: Option<i64>,
}

/// Per account, keyed by user id.
pub fn listening_by_user(
    conn: &Connection,
) -> rusqlite::Result<std::collections::HashMap<String, Listening>> {
    let mut statement = conn.prepare(
        "SELECT user_id, COUNT(*), COUNT(DISTINCT track_id), COALESCE(SUM(duration), 0), MAX(played_at)
         FROM plays GROUP BY user_id",
    )?;
    statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                Listening {
                    plays: row.get(1)?,
                    distinct_tracks: row.get(2)?,
                    seconds: row.get(3)?,
                    last_played_at: row.get(4)?,
                },
            ))
        })?
        .collect()
}

pub fn listening_total(conn: &Connection) -> rusqlite::Result<Listening> {
    conn.query_row(
        "SELECT COUNT(*), COUNT(DISTINCT track_id), COALESCE(SUM(duration), 0), MAX(played_at) FROM plays",
        [],
        |row| {
            Ok(Listening {
                plays: row.get(0)?,
                distinct_tracks: row.get(1)?,
                seconds: row.get(2)?,
                last_played_at: row.get(3)?,
            })
        },
    )
}

// --- Announcements -------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Announcement {
    pub id: String,
    pub title: String,
    pub message: String,
    pub level: String,
    pub target_user_id: Option<String>,
    pub is_active: bool,
    pub created_by: String,
    pub created_at: i64,
}

const ANNOUNCEMENT_COLUMNS: &str =
    "a.id, a.title, a.message, a.level, a.target_user_id, a.is_active, a.created_by, a.created_at";

fn announcement_from(row: &Row<'_>) -> rusqlite::Result<Announcement> {
    Ok(Announcement {
        id: row.get(0)?,
        title: row.get(1)?,
        message: row.get(2)?,
        level: row.get(3)?,
        target_user_id: row.get(4)?,
        is_active: row.get::<_, i64>(5)? != 0,
        created_by: row.get(6)?,
        created_at: row.get(7)?,
    })
}

/// Announcements kept; older ones go when there are more.
pub const ANNOUNCEMENT_LIMIT: usize = 500;

pub fn insert_announcement(conn: &Connection, item: &Announcement) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO announcements (id, title, message, level, target_user_id, is_active, created_by, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            item.id,
            item.title,
            item.message,
            item.level,
            item.target_user_id,
            i64::from(item.is_active),
            item.created_by,
            item.created_at,
        ],
    )?;
    conn.execute(
        "DELETE FROM announcements WHERE id IN (
             SELECT id FROM announcements ORDER BY created_at DESC, id LIMIT -1 OFFSET ?1)",
        [ANNOUNCEMENT_LIMIT as i64],
    )?;
    Ok(())
}

pub fn announcement(conn: &Connection, id: &str) -> rusqlite::Result<Option<Announcement>> {
    conn.query_row(
        &format!("SELECT {ANNOUNCEMENT_COLUMNS} FROM announcements a WHERE a.id = ?1"),
        [id],
        announcement_from,
    )
    .optional()
}

pub fn save_announcement(conn: &Connection, item: &Announcement) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE announcements SET title = ?2, message = ?3, level = ?4, is_active = ?5 WHERE id = ?1",
        params![
            item.id,
            item.title,
            item.message,
            item.level,
            i64::from(item.is_active)
        ],
    )?;
    Ok(())
}

pub fn delete_announcement(conn: &Connection, id: &str) -> rusqlite::Result<bool> {
    Ok(conn.execute("DELETE FROM announcements WHERE id = ?1", [id])? > 0)
}

/// Every announcement, newest first, with who has read it.
pub fn announcements_with_reads(
    conn: &Connection,
) -> rusqlite::Result<Vec<(Announcement, Vec<String>)>> {
    let mut statement = conn.prepare(&format!(
        "SELECT {ANNOUNCEMENT_COLUMNS} FROM announcements a ORDER BY a.created_at DESC, a.id"
    ))?;
    let items: Vec<Announcement> = statement
        .query_map([], announcement_from)?
        .collect::<rusqlite::Result<_>>()?;
    let mut reads =
        conn.prepare("SELECT announcement_id, user_id FROM announcement_reads ORDER BY read_at")?;
    let mut by_item: std::collections::HashMap<String, Vec<String>> =
        std::collections::HashMap::new();
    for pair in reads.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get(1)?)))? {
        let (announcement_id, user_id) = pair?;
        by_item.entry(announcement_id).or_default().push(user_id);
    }
    Ok(items
        .into_iter()
        .map(|item| {
            let readers = by_item.remove(&item.id).unwrap_or_default();
            (item, readers)
        })
        .collect())
}

/// Active notices for everyone or for this account that it has not read, newest first.
pub fn unread_for(
    conn: &Connection,
    user_id: &str,
    limit: usize,
) -> rusqlite::Result<Vec<Announcement>> {
    let mut statement = conn.prepare(&format!(
        "SELECT {ANNOUNCEMENT_COLUMNS} FROM announcements a
         WHERE a.is_active = 1
           AND (a.target_user_id IS NULL OR a.target_user_id = ?1)
           AND NOT EXISTS (SELECT 1 FROM announcement_reads r
                           WHERE r.announcement_id = a.id AND r.user_id = ?1)
         ORDER BY a.created_at DESC, a.id LIMIT ?2"
    ))?;
    statement
        .query_map(params![user_id, limit as i64], announcement_from)?
        .collect()
}

/// Active notices for everyone, newest first: what someone signed out may see.
pub fn public_announcements(
    conn: &Connection,
    limit: usize,
) -> rusqlite::Result<Vec<Announcement>> {
    let mut statement = conn.prepare(&format!(
        "SELECT {ANNOUNCEMENT_COLUMNS} FROM announcements a
         WHERE a.is_active = 1 AND a.target_user_id IS NULL
         ORDER BY a.created_at DESC, a.id LIMIT ?1"
    ))?;
    statement
        .query_map([limit as i64], announcement_from)?
        .collect()
}

/// Records a read. Unknown or foreign announcements are ignored, as Express did.
pub fn mark_read(
    conn: &Connection,
    announcement_id: &str,
    user_id: &str,
    now: i64,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO announcement_reads (announcement_id, user_id, read_at)
         SELECT id, ?2, ?3 FROM announcements
         WHERE id = ?1 AND (target_user_id IS NULL OR target_user_id = ?2)",
        params![announcement_id, user_id, now],
    )?;
    Ok(())
}

// --- Profile pictures ----------------------------------------------------------

pub struct Avatar {
    pub mime: String,
    pub data: Vec<u8>,
    pub updated_at: i64,
}

pub fn put_avatar(
    conn: &Connection,
    user_id: &str,
    mime: &str,
    data: &[u8],
    now: i64,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO avatars (user_id, mime, data, updated_at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (user_id) DO UPDATE SET mime = excluded.mime, data = excluded.data,
                                             updated_at = excluded.updated_at",
        params![user_id, mime, data, now],
    )?;
    Ok(())
}

pub fn avatar(conn: &Connection, user_id: &str) -> rusqlite::Result<Option<Avatar>> {
    conn.query_row(
        "SELECT mime, data, updated_at FROM avatars WHERE user_id = ?1",
        [user_id],
        |row| {
            Ok(Avatar {
                mime: row.get(0)?,
                data: row.get(1)?,
                updated_at: row.get(2)?,
            })
        },
    )
    .optional()
}

/// When each account's picture last changed, for building its address.
pub fn avatar_versions(
    conn: &Connection,
) -> rusqlite::Result<std::collections::HashMap<String, i64>> {
    let mut statement = conn.prepare("SELECT user_id, updated_at FROM avatars")?;
    statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect()
}

pub fn avatar_version(conn: &Connection, user_id: &str) -> rusqlite::Result<Option<i64>> {
    conn.query_row(
        "SELECT updated_at FROM avatars WHERE user_id = ?1",
        [user_id],
        |row| row.get(0),
    )
    .optional()
}

pub fn delete_avatar(conn: &Connection, user_id: &str) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM avatars WHERE user_id = ?1", [user_id])?;
    Ok(())
}

// --- Password reset ------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResetCode {
    pub email: String,
    pub user_id: Option<String>,
    pub code_hash: Option<Vec<u8>>,
    pub sent_at: i64,
    pub expires_at: i64,
    pub attempts: i64,
}

pub fn reset_code(conn: &Connection, email: &str) -> rusqlite::Result<Option<ResetCode>> {
    conn.query_row(
        "SELECT email, user_id, code_hash, sent_at, expires_at, attempts FROM reset_codes WHERE email = ?1",
        [email],
        |row| {
            Ok(ResetCode {
                email: row.get(0)?,
                user_id: row.get(1)?,
                code_hash: row.get(2)?,
                sent_at: row.get(3)?,
                expires_at: row.get(4)?,
                attempts: row.get(5)?,
            })
        },
    )
    .optional()
}

pub fn put_reset_code(conn: &Connection, code: &ResetCode) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO reset_codes (email, user_id, code_hash, sent_at, expires_at, attempts)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT (email) DO UPDATE SET user_id = excluded.user_id, code_hash = excluded.code_hash,
             sent_at = excluded.sent_at, expires_at = excluded.expires_at, attempts = excluded.attempts",
        params![
            code.email,
            code.user_id,
            code.code_hash,
            code.sent_at,
            code.expires_at,
            code.attempts
        ],
    )?;
    Ok(())
}

pub fn count_reset_attempt(conn: &Connection, email: &str) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE reset_codes SET attempts = attempts + 1 WHERE email = ?1",
        [email],
    )?;
    Ok(())
}

pub fn delete_reset_code(conn: &Connection, email: &str) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM reset_codes WHERE email = ?1", [email])?;
    Ok(())
}

pub fn delete_stale_reset_codes(conn: &Connection, before: i64) -> rusqlite::Result<usize> {
    conn.execute("DELETE FROM reset_codes WHERE expires_at <= ?1", [before])
}

// --- Synced documents ----------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncDoc {
    pub revision: i64,
    pub data: String,
    pub updated_at: i64,
}

pub fn sync_doc(conn: &Connection, user_id: &str, kind: &str) -> rusqlite::Result<Option<SyncDoc>> {
    conn.query_row(
        "SELECT revision, data, updated_at FROM sync_docs WHERE user_id = ?1 AND kind = ?2",
        params![user_id, kind],
        |row| {
            Ok(SyncDoc {
                revision: row.get(0)?,
                data: row.get(1)?,
                updated_at: row.get(2)?,
            })
        },
    )
    .optional()
}

/// Stores a new version if the stored one is still `base` (0: none yet).
/// Returns the new revision, or `None` when someone else wrote first.
pub fn put_sync_doc(
    conn: &mut Connection,
    user_id: &str,
    kind: &str,
    base: i64,
    data: &str,
    now: i64,
) -> rusqlite::Result<Option<i64>> {
    let transaction = conn.transaction()?;
    let current: i64 = transaction
        .query_row(
            "SELECT revision FROM sync_docs WHERE user_id = ?1 AND kind = ?2",
            params![user_id, kind],
            |row| row.get(0),
        )
        .optional()?
        .unwrap_or(0);
    if current != base {
        return Ok(None);
    }
    let next = current + 1;
    transaction.execute(
        "INSERT INTO sync_docs (user_id, kind, revision, data, updated_at) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (user_id, kind) DO UPDATE SET revision = excluded.revision, data = excluded.data,
                                                   updated_at = excluded.updated_at",
        params![user_id, kind, next, data, now],
    )?;
    transaction.commit()?;
    Ok(Some(next))
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::db::Db;

    pub fn member(id: &str, email: &str, status: Status) -> User {
        User {
            id: id.into(),
            is_owner: false,
            email: Some(email.into()),
            username: None,
            full_name: format!("Người {id}"),
            role: Role::User,
            status,
            note: String::new(),
            reject_reason: String::new(),
            password_hash: Some("hash".into()),
            created_at: 1,
            last_sign_in_at: None,
        }
    }

    fn session(id: &str, user_id: &str, expires_at: i64) -> Session {
        Session {
            id: id.into(),
            user_id: user_id.into(),
            created_at: 0,
            last_used_at: 0,
            expires_at,
            user_agent: "test".into(),
        }
    }

    #[test]
    fn the_owner_is_created_once_and_follows_its_configured_name() {
        let db = Db::in_memory();
        db.run_now(|c| {
            let first = ensure_owner(c, "admin", "owner-1", 5)?;
            let again = ensure_owner(c, "boss", "owner-2", 6)?;
            assert_eq!(first.id, again.id);
            assert_eq!(again.username.as_deref(), Some("boss"));
            assert!(again.is_owner && again.is_admin());
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn a_session_opens_only_with_its_secret_and_before_it_expires() {
        let db = Db::in_memory();
        db.run_now(|c| {
            insert_user(c, &member("u1", "a@b.vn", Status::Approved))?;
            insert_session(c, &session("s1", "u1", 100), b"hash")?;
            assert!(session_by_secret(c, "s1", b"hash", 99)?.is_some());
            assert!(session_by_secret(c, "s1", b"nope", 99)?.is_none());
            assert!(session_by_secret(c, "s1", b"hash", 100)?.is_none());
            assert!(open_session(c, "s1", "u1", 50)?.is_some());
            assert!(open_session(c, "s1", "u2", 50)?.is_none());
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn ending_other_sessions_keeps_the_current_one() {
        let db = Db::in_memory();
        db.run_now(|c| {
            insert_user(c, &member("u1", "a@b.vn", Status::Approved))?;
            for id in ["s1", "s2", "s3"] {
                insert_session(c, &session(id, "u1", 100), b"h")?;
            }
            assert_eq!(delete_sessions(c, "u1", Some("s2"))?, 2);
            let left: Vec<String> = sessions_of(c, "u1", 0)?.into_iter().map(|s| s.id).collect();
            assert_eq!(left, ["s2"]);
            assert_eq!(delete_sessions(c, "u1", None)?, 1);
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn deleting_an_account_takes_everything_of_it() {
        let db = Db::in_memory();
        db.run_now(|c| {
            insert_user(c, &member("u1", "a@b.vn", Status::Approved))?;
            insert_session(c, &session("s1", "u1", 100), b"h")?;
            insert_play(
                c,
                &Play {
                    user_id: "u1".into(),
                    track_id: "t".into(),
                    title: String::new(),
                    artist: String::new(),
                    thumbnail: String::new(),
                    duration: 10.0,
                    played_at: 1,
                },
            )?;
            put_avatar(c, "u1", "image/webp", b"x", 1)?;
            put_sync_doc(c, "u1", "library", 0, "{}", 1)?;
            assert!(delete_user(c, "u1")?);
            let rows: i64 = c.query_row(
                "SELECT (SELECT COUNT(*) FROM sessions) + (SELECT COUNT(*) FROM plays)
                      + (SELECT COUNT(*) FROM avatars) + (SELECT COUNT(*) FROM sync_docs)",
                [],
                |row| row.get(0),
            )?;
            assert_eq!(rows, 0);
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn unread_notices_skip_what_was_read_and_what_is_for_someone_else() {
        let db = Db::in_memory();
        db.run_now(|c| {
            insert_user(c, &member("u1", "a@b.vn", Status::Approved))?;
            insert_user(c, &member("u2", "c@d.vn", Status::Approved))?;
            let notice = |id: &str, target: Option<&str>, at: i64| Announcement {
                id: id.into(),
                title: id.into(),
                message: "m".into(),
                level: "info".into(),
                target_user_id: target.map(str::to_owned),
                is_active: true,
                created_by: "admin".into(),
                created_at: at,
            };
            insert_announcement(c, &notice("all", None, 1))?;
            insert_announcement(c, &notice("mine", Some("u1"), 2))?;
            insert_announcement(c, &notice("theirs", Some("u2"), 3))?;
            let ids = |list: Vec<Announcement>| list.into_iter().map(|a| a.id).collect::<Vec<_>>();
            assert_eq!(ids(unread_for(c, "u1", 50)?), ["mine", "all"]);
            mark_read(c, "all", "u1", 5)?;
            // Someone else's notice cannot be marked read.
            mark_read(c, "theirs", "u1", 5)?;
            assert_eq!(ids(unread_for(c, "u1", 50)?), ["mine"]);
            assert_eq!(ids(public_announcements(c, 15)?), ["all"]);
            let reads = announcements_with_reads(c)?;
            let all = reads.iter().find(|(a, _)| a.id == "all").unwrap();
            assert_eq!(all.1, ["u1"]);
            assert!(
                reads
                    .iter()
                    .find(|(a, _)| a.id == "theirs")
                    .unwrap()
                    .1
                    .is_empty()
            );
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn a_synced_document_is_only_replaced_from_the_revision_it_was_based_on() {
        let db = Db::in_memory();
        db.run_now(|c| {
            insert_user(c, &member("u1", "a@b.vn", Status::Approved))?;
            assert_eq!(put_sync_doc(c, "u1", "library", 0, "one", 1)?, Some(1));
            assert_eq!(put_sync_doc(c, "u1", "library", 0, "stale", 2)?, None);
            assert_eq!(put_sync_doc(c, "u1", "library", 1, "two", 3)?, Some(2));
            let doc = sync_doc(c, "u1", "library")?.unwrap();
            assert_eq!((doc.revision, doc.data.as_str()), (2, "two"));
            assert!(sync_doc(c, "u1", "settings")?.is_none());
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn plays_are_read_by_range_with_what_came_before() {
        let db = Db::in_memory();
        db.run_now(|c| {
            insert_user(c, &member("u1", "a@b.vn", Status::Approved))?;
            insert_user(c, &member("u2", "c@d.vn", Status::Approved))?;
            for (user, track, artist, at) in [
                ("u1", "a", "Đen", 1),
                ("u1", "b", "MIN", 5),
                ("u1", "a", "Đen", 6),
                ("u1", "c", "", 9),
                ("u2", "z", "Other", 5),
            ] {
                insert_play(
                    c,
                    &Play {
                        user_id: user.into(),
                        track_id: track.into(),
                        title: String::new(),
                        artist: artist.into(),
                        thumbnail: String::new(),
                        duration: 100.0,
                        played_at: at,
                    },
                )?;
            }
            let range = plays_between(c, "u1", 5, 9, 10)?;
            let ids: Vec<&str> = range.iter().map(|p| p.track_id.as_str()).collect();
            assert_eq!(ids, ["b", "a"]);
            assert_eq!(plays_between(c, "u1", 0, 100, 2)?.len(), 2);
            let (tracks, artists) = heard_before(c, "u1", 6)?;
            let mut tracks = tracks;
            tracks.sort();
            assert_eq!(tracks, ["a", "b"]);
            assert_eq!(artists.len(), 2);
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn listening_is_summed_per_account() {
        let db = Db::in_memory();
        db.run_now(|c| {
            insert_user(c, &member("u1", "a@b.vn", Status::Approved))?;
            for (track, at) in [("a", 1), ("a", 2), ("b", 3)] {
                insert_play(
                    c,
                    &Play {
                        user_id: "u1".into(),
                        track_id: track.into(),
                        title: String::new(),
                        artist: String::new(),
                        thumbnail: String::new(),
                        duration: 100.0,
                        played_at: at,
                    },
                )?;
            }
            let by_user = listening_by_user(c)?;
            let mine = &by_user["u1"];
            assert_eq!((mine.plays, mine.distinct_tracks), (3, 2));
            assert!((mine.seconds - 300.0).abs() < f64::EPSILON);
            assert_eq!(mine.last_played_at, Some(3));
            Ok(())
        })
        .unwrap();
    }
}
