//! Database layer: connection, migrations and every SQL query the server runs.
//!
//! One migration set and one set of queries serve SQLite and Postgres, through sqlx's `Any`
//! driver. The cost is that queries are checked by tests, not at compile time. Each list query
//! pages in SQL; nothing here loads a whole table.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use sqlx::any::AnyPoolOptions;
use sqlx::migrate::Migrator;
use sqlx::{AnyPool, Executor};

mod accounts;
mod audit;
mod bulk_edit;
mod config_overrides;
mod device_codes;
mod files;
mod fix_match;
mod home;
mod identity;
mod items;
mod jobs;
mod libraries;
mod passkeys;
mod scoped_tokens;
mod search;
mod subtitles;
mod sync_log;
mod throttle;
mod tokens;

pub use accounts::{CreatedUser, FirstDevice, NewProfile, NewUser, ProfileRow, UserRow};
pub use audit::{AuditRow, NewAudit};
pub use bulk_edit::{BulkEdit, BulkEditError, BulkEditedItem, BulkFacts};
pub use device_codes::{DeviceCodeRow, LanRequest, NewDeviceCode};
pub use files::{
    FileMove, FileRow, FileState, MoveCandidate, NewStream, PlayableFile, ProbedFile, StreamRow,
};
pub use fix_match::{
    CandidateSearch, FixAction, FixMatch, FixMatchError, FixMatchOutcome, FixedItem, HandSet,
    HistoryChoice, ItemOutcome, ItemSnapshot, MatchCandidate, MovedFile,
};
pub use home::{ContinueRow, WatchState};
pub use items::{
    ContentRating, ExternalIdRow, FieldSource, FileMatch, FileRating, ItemEdit, ItemFacts,
    ItemField, ItemFieldRow, ItemKind, ItemRow, MatchTarget, MatchedItem, Sourced, sort_title_of,
};
pub use jobs::{JobRow, NewJob};
pub use libraries::{
    ContentFilter, DeletedLibrary, FolderRemoval, FolderRow, LibraryFilter, LibraryRow, NewFolder,
    NewLibrary,
};
pub use passkeys::{NewPasskey, PasskeyRemoval, PasskeyRow};
pub use scoped_tokens::{NewScopedToken, ScopedSessionRow, ScopedTokenRow};
pub use search::{SearchKind, SearchQuery, score_item};
pub use subtitles::SubtitleSidecar;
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
    /// SQLite, rather than Postgres. Only the full-text index differs (see `search.rs`).
    sqlite: bool,
}

impl Db {
    /// Connects to a `sqlite:` or `postgres:` URL. Does not run migrations.
    pub async fn connect(url: &str, max_connections: u32) -> Result<Self, DbError> {
        sqlx::any::install_default_drivers();
        let sqlite = url.starts_with("sqlite:");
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
        Ok(Self { pool, sqlite })
    }

    /// Applies any migrations not yet applied, then makes the full-text index if it's missing and
    /// writes a search document for any item that has none (see `search.rs`), and moves daily-show
    /// episodes stored the old way to their air date (see `items.rs`).
    pub async fn migrate(&self) -> Result<(), DbError> {
        MIGRATOR.run(&self.pool).await?;
        self.create_search_index().await?;
        self.index_unsearchable_items().await?;
        self.move_dated_episodes_to_air_dates().await?;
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

/// The address of a SQLite file, created if it's missing. Use this rather than `sqlite://{path}`.
///
/// The `Any` driver reads the address as a real URL before SQLite sees it, and whatever follows
/// `//` is a host. `sqlite://C:\dir\a.db` comes out as the file `C/\dir\a.db`, so on Windows no
/// absolute path opens. With no `//` there is no host to misread. Only a path that itself starts
/// with `//` needs them back. sqlx percent-decodes the name, so these few characters are escaped.
pub fn sqlite_url(path: &Path) -> String {
    let path = path
        .to_string_lossy()
        .replace('%', "%25")
        .replace('?', "%3F")
        .replace('#', "%23");
    let scheme = if path.starts_with("//") {
        "sqlite://"
    } else {
        "sqlite:"
    };
    format!("{scheme}{path}?mode=rwc")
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

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use sqlx::any::AnyConnectOptions;
    use sqlx::sqlite::SqliteConnectOptions;

    use super::sqlite_url;

    /// The file SQLite would be asked to open: the same two steps as `Db::connect`.
    fn file_opened(url: &str) -> PathBuf {
        let any: AnyConnectOptions = url.parse().unwrap();
        SqliteConnectOptions::try_from(&any)
            .unwrap()
            .get_filename()
            .to_path_buf()
    }

    /// Plain strings, so the Windows shapes are checked on every platform.
    #[test]
    fn every_kind_of_path_reaches_sqlite_unchanged() {
        for path in [
            r"C:\Users\RUNNER~1\AppData\Local\Temp\.tmpAb1\api.db",
            "C:/Users/runner/My Films/api.db",
            r"\\server\share\api.db",
            "/var/lib/server data/server.db",
            "//srv/server.db",
            "server-data/server.db",
            "with%percent?and#hash/a.db",
            "accent\u{e9}/a.db",
        ] {
            let url = sqlite_url(Path::new(path));
            assert_eq!(file_opened(&url), Path::new(path), "{url}");
        }
    }

    /// Why the helper exists. If this stops holding, the workaround above can go.
    #[test]
    fn a_windows_path_after_two_slashes_loses_its_place() {
        let path = r"C:\Users\runner\api.db";
        let url = format!("sqlite://{path}?mode=rwc");
        // sqlx 0.9.0 opened the wrong file (`C/\Users\...`); 0.9.1 reads `C:` as a host with a bad
        // port and refuses the URL. Either way the path never reaches SQLite as written.
        let opened = url
            .parse::<AnyConnectOptions>()
            .ok()
            .and_then(|any| SqliteConnectOptions::try_from(&any).ok())
            .map(|opts| opts.get_filename().to_path_buf());
        assert_ne!(opened.as_deref(), Some(Path::new(path)));
    }
}
