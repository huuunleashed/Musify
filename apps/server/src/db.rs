//! The server's database: one SQLite file holding accounts, sessions, plays,
//! announcements, profile pictures and synced libraries.
//!
//! One connection behind a mutex. SQLite takes one writer at a time anyway, the
//! queries here are point lookups and small aggregates, and the work runs on
//! the blocking pool so it never stalls the async runtime. WAL mode lets the
//! file be copied for a backup while the server runs.

use std::{
    path::Path,
    sync::{Arc, Mutex},
};

use rusqlite::Connection;

#[derive(Debug)]
pub enum DbError {
    Sqlite(rusqlite::Error),
    Io(std::io::Error),
    /// The blocking task panicked or was cancelled.
    Task(String),
}

impl std::fmt::Display for DbError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Sqlite(error) => write!(f, "database: {error}"),
            Self::Io(error) => write!(f, "database file: {error}"),
            Self::Task(error) => write!(f, "database task: {error}"),
        }
    }
}

impl std::error::Error for DbError {}

impl From<rusqlite::Error> for DbError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sqlite(error)
    }
}

/// Schema changes, applied in order. The database's `user_version` says how
/// many have run; a change is never edited once released, only followed by a
/// new one.
const MIGRATIONS: &[&str] = &[
    // 1: accounts, sessions, plays, announcements, pictures, password reset, sync.
    r"
    CREATE TABLE meta (
        key TEXT PRIMARY KEY,
        value TEXT NOT NULL
    );

    CREATE TABLE users (
        id TEXT PRIMARY KEY,
        -- 'owner' is the account configured by ADMIN_USERNAME / ADMIN_PASSWORD.
        kind TEXT NOT NULL DEFAULT 'member' CHECK (kind IN ('member', 'owner')),
        email TEXT UNIQUE,
        username TEXT UNIQUE,
        full_name TEXT NOT NULL DEFAULT '',
        role TEXT NOT NULL DEFAULT 'user' CHECK (role IN ('user', 'admin')),
        status TEXT NOT NULL DEFAULT 'pending'
            CHECK (status IN ('pending', 'approved', 'rejected', 'suspended')),
        note TEXT NOT NULL DEFAULT '',
        reject_reason TEXT NOT NULL DEFAULT '',
        password_hash TEXT,
        created_at INTEGER NOT NULL,
        last_sign_in_at INTEGER,
        CHECK (email IS NOT NULL OR username IS NOT NULL)
    );

    CREATE TABLE sessions (
        id TEXT PRIMARY KEY,
        user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        secret_hash BLOB NOT NULL,
        created_at INTEGER NOT NULL,
        last_used_at INTEGER NOT NULL,
        expires_at INTEGER NOT NULL,
        user_agent TEXT NOT NULL DEFAULT ''
    );
    CREATE INDEX sessions_by_user ON sessions(user_id);

    CREATE TABLE plays (
        id INTEGER PRIMARY KEY,
        user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        track_id TEXT NOT NULL,
        title TEXT NOT NULL DEFAULT '',
        artist TEXT NOT NULL DEFAULT '',
        thumbnail TEXT NOT NULL DEFAULT '',
        duration REAL NOT NULL DEFAULT 0,
        played_at INTEGER NOT NULL
    );
    CREATE INDEX plays_by_user ON plays(user_id, played_at);

    CREATE TABLE announcements (
        id TEXT PRIMARY KEY,
        title TEXT NOT NULL,
        message TEXT NOT NULL,
        level TEXT NOT NULL,
        target_user_id TEXT REFERENCES users(id) ON DELETE CASCADE,
        is_active INTEGER NOT NULL DEFAULT 1,
        created_by TEXT NOT NULL,
        created_at INTEGER NOT NULL
    );
    CREATE INDEX announcements_by_time ON announcements(created_at);

    CREATE TABLE announcement_reads (
        announcement_id TEXT NOT NULL REFERENCES announcements(id) ON DELETE CASCADE,
        user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        read_at INTEGER NOT NULL,
        PRIMARY KEY (announcement_id, user_id)
    );
    CREATE INDEX reads_by_user ON announcement_reads(user_id);

    CREATE TABLE avatars (
        user_id TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
        mime TEXT NOT NULL,
        data BLOB NOT NULL,
        updated_at INTEGER NOT NULL
    );

    -- One row per address asked about, whether or not it has an account, so
    -- the answer and its timing say nothing about which addresses exist.
    CREATE TABLE reset_codes (
        email TEXT PRIMARY KEY,
        user_id TEXT REFERENCES users(id) ON DELETE CASCADE,
        code_hash BLOB,
        sent_at INTEGER NOT NULL,
        expires_at INTEGER NOT NULL,
        attempts INTEGER NOT NULL DEFAULT 0
    );

    CREATE TABLE sync_docs (
        user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        kind TEXT NOT NULL,
        revision INTEGER NOT NULL,
        data TEXT NOT NULL,
        updated_at INTEGER NOT NULL,
        PRIMARY KEY (user_id, kind)
    );
    ",
    // 2: keep measurements when the audio cache evicts a track.
    "CREATE TABLE track_loudness (
        video_id TEXT PRIMARY KEY,
        integrated REAL NOT NULL,
        true_peak REAL NOT NULL
    );",
];

#[derive(Clone)]
pub struct Db {
    connection: Arc<Mutex<Connection>>,
}

fn prepare(connection: &mut Connection) -> Result<(), DbError> {
    connection.pragma_update(None, "foreign_keys", true)?;
    connection.pragma_update(None, "busy_timeout", 5000)?;
    migrate(connection)
}

fn migrate(connection: &mut Connection) -> Result<(), DbError> {
    let applied: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
    let applied = usize::try_from(applied).unwrap_or(0);
    for (index, migration) in MIGRATIONS.iter().enumerate().skip(applied) {
        let transaction = connection.transaction()?;
        transaction.execute_batch(migration)?;
        transaction.pragma_update(
            None,
            "user_version",
            i64::try_from(index + 1).unwrap_or(i64::MAX),
        )?;
        transaction.commit()?;
        tracing::info!(version = index + 1, "database migrated");
    }
    Ok(())
}

impl Db {
    /// Opens (or creates) the database file and brings its schema up to date.
    pub fn open(path: &Path) -> Result<Self, DbError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(DbError::Io)?;
        }
        let mut connection = Connection::open(path)?;
        connection.pragma_update(None, "journal_mode", "WAL")?;
        connection.pragma_update(None, "synchronous", "NORMAL")?;
        prepare(&mut connection)?;
        Ok(Self {
            connection: Arc::new(Mutex::new(connection)),
        })
    }

    /// A private database that lives as long as this value, for tests.
    #[cfg(test)]
    pub fn in_memory() -> Self {
        let mut connection = Connection::open_in_memory().expect("in-memory database");
        prepare(&mut connection).expect("schema");
        Self {
            connection: Arc::new(Mutex::new(connection)),
        }
    }

    /// Runs `work` with the connection on the blocking pool.
    pub async fn run<T, F>(&self, work: F) -> Result<T, DbError>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> Result<T, DbError> + Send + 'static,
    {
        let connection = self.connection.clone();
        tokio::task::spawn_blocking(move || {
            // A panic mid-query leaves nothing half-applied that SQLite would not
            // roll back, so a poisoned lock is still a usable connection.
            let mut guard = connection
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            work(&mut guard)
        })
        .await
        .map_err(|error| DbError::Task(error.to_string()))?
    }

    /// Runs `work` on the calling thread, for startup and tests.
    pub fn run_now<T>(
        &self,
        work: impl FnOnce(&mut Connection) -> Result<T, DbError>,
    ) -> Result<T, DbError> {
        let mut guard = self
            .connection
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        work(&mut guard)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_database_gets_every_migration() {
        let db = Db::in_memory();
        let version: i64 = db
            .run_now(|c| Ok(c.pragma_query_value(None, "user_version", |row| row.get(0))?))
            .unwrap();
        assert_eq!(usize::try_from(version).unwrap(), MIGRATIONS.len());
    }

    #[test]
    fn migrating_twice_changes_nothing() {
        let db = Db::in_memory();
        db.run_now(migrate).unwrap();
        let tables: i64 = db
            .run_now(|c| {
                Ok(c.query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'users'",
                    [],
                    |row| row.get(0),
                )?)
            })
            .unwrap();
        assert_eq!(tables, 1);
    }

    #[test]
    fn foreign_keys_are_enforced() {
        let db = Db::in_memory();
        let result = db.run_now(|c| {
            Ok(c.execute(
                "INSERT INTO plays (user_id, track_id, played_at) VALUES ('nobody', 'x', 0)",
                [],
            )?)
        });
        assert!(result.is_err());
    }
}
