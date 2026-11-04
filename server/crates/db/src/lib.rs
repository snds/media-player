//! Database layer: connection, migrations and every SQL query the server runs.
//!
//! One migration set and one set of queries serve SQLite and Postgres, through sqlx's `Any`
//! driver. The cost is that queries are checked by tests, not at compile time. Each list query
//! pages in SQL; nothing here loads a whole table.

use std::time::{SystemTime, UNIX_EPOCH};

use sqlx::any::AnyPoolOptions;
use sqlx::migrate::Migrator;
use sqlx::{AnyPool, Executor};

mod accounts;
mod audit;
mod config_overrides;
mod device_codes;
mod files;
mod identity;
mod jobs;
mod libraries;
mod sync_log;
mod throttle;
mod tokens;

pub use accounts::{CreatedUser, FirstDevice, NewProfile, NewUser, ProfileRow, UserRow};
pub use audit::{AuditRow, NewAudit};
pub use device_codes::{DeviceCodeRow, NewDeviceCode};
pub use files::{FileRow, FileState, NewStream, ProbedFile, StreamRow};
pub use jobs::{JobRow, NewJob};
pub use libraries::{FolderRow, LibraryFilter, LibraryRow, NewFolder, NewLibrary};
pub use sync_log::{SyncHead, SyncLogRow, SyncWrite};
pub use throttle::ThrottleOutcome;
pub use tokens::{DeviceRow, NewDevice, NewToken, SessionRow};

/// The migrations compiled into the binary.
pub static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

/// A database failure.
#[derive(Debug, thiserror::Error)]
pub enum DbError {
    /// The driver or database reported an error.
    #[error("database error: {0}")]
    Sqlx(#[from] sqlx::Error),
    /// A migration failed to apply.
    #[error("database migration failed: {0}")]
    Migrate(#[from] sqlx::migrate::MigrateError),
    /// A unique rule was broken, such as a folder already used by a library.
    #[error("a record with this value already exists")]
    Conflict,
}

/// A handle to the database. Cheap to clone.
#[derive(Clone)]
pub struct Db {
    pool: AnyPool,
}

impl Db {
    /// Connects to a `sqlite:` or `postgres:` URL. Does not run migrations.
    pub async fn connect(url: &str, max_connections: u32) -> Result<Self, DbError> {
        sqlx::any::install_default_drivers();
        let pool = AnyPoolOptions::new()
            .max_connections(max_connections)
            .after_connect(|conn, _meta| {
                Box::pin(async move {
                    if conn.backend_name() == "SQLite" {
                        // WAL lets readers carry on during a scan's writes. NORMAL survives a
                        // process crash, which is the failure the job queue has to handle.
                        conn.execute("PRAGMA journal_mode = WAL").await?;
                        conn.execute("PRAGMA synchronous = NORMAL").await?;
                    }
                    Ok(())
                })
            })
            .connect(url)
            .await?;
        Ok(Self { pool })
    }

    /// Applies any migrations not yet applied.
    pub async fn migrate(&self) -> Result<(), DbError> {
        MIGRATOR.run(&self.pool).await?;
        Ok(())
    }

    /// Closes all connections, waiting for work in progress.
    pub async fn close(&self) {
        self.pool.close().await;
    }

    /// The underlying pool, for tests that inspect the database directly.
    pub fn pool(&self) -> &AnyPool {
        &self.pool
    }
}

/// Milliseconds since the Unix epoch.
pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// A new prefixed, time-sortable ID, such as `job_01J...`.
pub fn new_id(prefix: &str) -> String {
    format!("{prefix}_{}", ulid::Ulid::generate())
}

fn map_unique(err: sqlx::Error) -> DbError {
    match &err {
        sqlx::Error::Database(db) if db.is_unique_violation() => DbError::Conflict,
        _ => DbError::Sqlx(err),
    }
}
