//! Versioned schema changes. Each step runs in one transaction with its version number, so a
//! failed step leaves the file exactly as it was.
//!
//! Two kinds of table, per core/03 section 2.3:
//! - **Migrated** tables hold what cannot be rebuilt or is costly to lose. Their version is
//!   SQLite's `user_version`.
//! - **Cache** tables are never migrated. When their version changes, they are dropped and
//!   created again, and refill from the server.

use core_sync::StoreError;
use rusqlite::{Connection, OptionalExtension};

/// One step. `down` must undo `up`.
#[derive(Clone, Copy, Debug)]
pub struct Migration {
    pub version: u32,
    pub up: &'static str,
    pub down: &'static str,
}

/// The rebuildable tables, as one unit.
#[derive(Clone, Copy, Debug)]
pub struct CacheSchema {
    /// Bump this to drop and rebuild. It is not a migration.
    pub version: u32,
    pub create: &'static str,
    pub drop: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub struct Schema {
    /// In rising version order, from 1, with no gaps.
    pub migrations: &'static [Migration],
    pub cache: CacheSchema,
}

/// What ships. Numbers are stored as described in `sqlite.rs`.
pub const SCHEMA: Schema = Schema {
    migrations: &[
        Migration {
            version: 1,
            up: "
            CREATE TABLE clock_state (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                device INTEGER NOT NULL,
                hlc_wall INTEGER NOT NULL,
                hlc_counter INTEGER NOT NULL,
                next_seq INTEGER NOT NULL
            );
            CREATE TABLE event_queue (
                position INTEGER PRIMARY KEY AUTOINCREMENT,
                device INTEGER NOT NULL,
                seq INTEGER NOT NULL,
                body TEXT NOT NULL
            );
            CREATE INDEX event_queue_id ON event_queue (device, seq);
            CREATE TABLE event_log (
                device INTEGER NOT NULL,
                seq INTEGER NOT NULL,
                hlc_wall INTEGER NOT NULL,
                hlc_counter INTEGER NOT NULL,
                target_kind TEXT NOT NULL,
                target_id TEXT NOT NULL,
                body TEXT NOT NULL,
                PRIMARY KEY (device, seq)
            ) WITHOUT ROWID;
            CREATE INDEX event_log_target ON event_log (target_kind, target_id);
            CREATE TABLE sync_cursor (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                position INTEGER NOT NULL
            );
        ",
            down: "
            DROP TABLE sync_cursor;
            DROP TABLE event_log;
            DROP TABLE event_queue;
            DROP TABLE clock_state;
        ",
        },
        // CORE-161: the server whose numbers this store's events carry, and the profile's
        // number there, so a restart keeps syncing as the same device. Durable: losing it
        // would mean pushing under a number the server never gave.
        Migration {
            version: 2,
            up: "
                CREATE TABLE server_binding (
                    id INTEGER PRIMARY KEY CHECK (id = 1),
                    server_url TEXT NOT NULL,
                    profile INTEGER NOT NULL
                );
            ",
            down: "DROP TABLE server_binding;",
        },
        // Sync after a profile switch (sync rules, section 19): unsent events of profiles
        // other than the one syncing now, each under the profile it names, oldest first.
        // Durable, like the queue they came from.
        Migration {
            version: 3,
            up: "
                CREATE TABLE set_aside (
                    position INTEGER PRIMARY KEY AUTOINCREMENT,
                    profile INTEGER NOT NULL,
                    body TEXT NOT NULL
                );
                CREATE INDEX set_aside_profile ON set_aside (profile, position);
            ",
            down: "DROP TABLE set_aside;",
        },
    ],
    // CORE-031: the metadata cache. Rebuilt, never migrated: a new version drops it and the
    // screens fetch again. `meta` is `core_store::CacheMeta` as JSON, the same form the
    // browser's store keeps, so the open reads no bodies.
    cache: CacheSchema {
        version: 2,
        create: "
            CREATE TABLE catalogue_cache (
                profile TEXT NOT NULL,
                query TEXT NOT NULL,
                meta TEXT NOT NULL,
                body TEXT NOT NULL,
                PRIMARY KEY (profile, query)
            ) WITHOUT ROWID;
            CREATE TABLE catalogue_owner (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                owner TEXT NOT NULL
            );
        ",
        drop: "
            DROP TABLE IF EXISTS catalogue_cache;
            DROP TABLE IF EXISTS catalogue_owner;
        ",
    },
};

fn failed(context: &str, e: impl std::fmt::Display) -> StoreError {
    StoreError {
        detail: format!("{context}: {e}"),
    }
}

pub fn schema_version(conn: &Connection) -> Result<u32, StoreError> {
    conn.query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(|e| failed("reading the schema version", e))
}

/// Move the migrated tables to `target`, up or down, one step at a time.
pub fn migrate_to(conn: &mut Connection, schema: &Schema, target: u32) -> Result<(), StoreError> {
    let known = schema.migrations.last().map_or(0, |m| m.version);
    if target > known {
        return Err(failed("migrating", format!("no version {target}")));
    }
    let current = schema_version(conn)?;
    if current > known {
        // An older app build must not write to a newer file. It might not understand it.
        return Err(failed(
            "opening",
            format!("the file is at version {current}, and this build knows up to {known}"),
        ));
    }
    if target >= current {
        for m in schema
            .migrations
            .iter()
            .filter(|m| m.version > current && m.version <= target)
        {
            step(conn, m.version, m.up)?;
        }
    } else {
        for m in schema
            .migrations
            .iter()
            .rev()
            .filter(|m| m.version <= current && m.version > target)
        {
            step(conn, m.version - 1, m.down)?;
        }
    }
    Ok(())
}

fn step(conn: &mut Connection, version_after: u32, sql: &str) -> Result<(), StoreError> {
    let tx = conn.transaction().map_err(|e| failed("migrating", e))?;
    tx.execute_batch(sql)
        .map_err(|e| failed(&format!("migrating to version {version_after}"), e))?;
    // PRAGMA takes no bound values. This is a number we made, so it is safe to format.
    tx.execute_batch(&format!("PRAGMA user_version = {version_after}"))
        .map_err(|e| failed("migrating", e))?;
    tx.commit().map_err(|e| failed("migrating", e))
}

/// Create the cache tables, or drop and rebuild them if their version changed.
pub fn sync_cache(conn: &mut Connection, cache: &CacheSchema) -> Result<(), StoreError> {
    let tx = conn.transaction().map_err(|e| failed("cache schema", e))?;
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS store_meta (key TEXT PRIMARY KEY, value INTEGER NOT NULL)",
    )
    .map_err(|e| failed("cache schema", e))?;
    let stored: Option<u32> = tx
        .query_row(
            "SELECT value FROM store_meta WHERE key = 'cache_version'",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| failed("cache schema", e))?;
    if stored != Some(cache.version) {
        if stored.is_some() {
            tx.execute_batch(cache.drop)
                .map_err(|e| failed("dropping the cache", e))?;
        }
        tx.execute_batch(cache.create)
            .map_err(|e| failed("building the cache", e))?;
        tx.execute(
            "INSERT OR REPLACE INTO store_meta (key, value) VALUES ('cache_version', ?1)",
            [cache.version],
        )
        .map_err(|e| failed("cache schema", e))?;
    }
    tx.commit().map_err(|e| failed("cache schema", e))
}
