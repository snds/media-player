//! The SQLite backend of [`SyncStore`].
//!
//! **Numbers.** SQLite integers are signed, and device ids use all 64 bits. Every `u64` is stored
//! with its top bit flipped, so that sorting in SQL matches sorting the `u64`s. `MemoryStore`
//! returns events in id order, and this backend has to match it.
//!
//! **Durability.** `commit_local` must be durable before it returns (sync-rules section 9). So
//! this uses WAL with `synchronous=FULL`, and `fullfsync` for Apple devices. Surviving a killed
//! process is tested. Surviving power loss is not.
//!
//! **Events are JSON** in the `body` column. A change to the serde form of `Event` needs a
//! migration, and the test `stored_event_format_is_pinned` fails to remind you.

use crate::cache::{CacheBackend, CacheMeta, CacheOwner};
use crate::migrate::{self, SCHEMA, Schema};
use core_sync::{
    ClockState, Cursor, DeviceId, Event, EventId, Hlc, ProfileId, StoreError, SyncStore, Target,
};
use rusqlite::{Connection, OptionalExtension, Row, params};
use std::path::{Path, PathBuf};

fn to_db(n: u64) -> i64 {
    (n ^ (1 << 63)) as i64
}

fn from_db(n: i64) -> u64 {
    (n as u64) ^ (1 << 63)
}

fn failed(e: impl std::fmt::Display) -> StoreError {
    StoreError {
        detail: e.to_string(),
    }
}

fn target_key(target: &Target) -> (&'static str, &str) {
    match target {
        Target::Item(id) => ("item", &id.0),
        Target::Playlist(id) => ("playlist", &id.0),
    }
}

fn encode(event: &Event) -> Result<String, StoreError> {
    serde_json::to_string(event).map_err(failed)
}

fn decode(body: &str) -> Result<Event, StoreError> {
    serde_json::from_str(body).map_err(|e| failed(format!("a stored event is unreadable: {e}")))
}

fn clock_from(row: &Row<'_>) -> rusqlite::Result<ClockState> {
    Ok(ClockState {
        device: DeviceId(from_db(row.get(0)?)),
        hlc: Hlc {
            wall_ms: from_db(row.get(1)?),
            counter: row.get(2)?,
        },
        next_seq: from_db(row.get(3)?),
    })
}

fn write_clock(conn: &Connection, clock: &ClockState) -> rusqlite::Result<()> {
    conn.prepare_cached(
        "INSERT OR REPLACE INTO clock_state (id, device, hlc_wall, hlc_counter, next_seq)
         VALUES (1, ?1, ?2, ?3, ?4)",
    )?
    .execute(params![
        to_db(clock.device.0),
        to_db(clock.hlc.wall_ms),
        clock.hlc.counter,
        to_db(clock.next_seq)
    ])?;
    Ok(())
}

fn write_event(conn: &Connection, event: &Event) -> Result<(), StoreError> {
    let target = event.target();
    let (kind, id) = target_key(&target);
    conn.prepare_cached(
        "INSERT OR REPLACE INTO event_log
         (device, seq, hlc_wall, hlc_counter, target_kind, target_id, body)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )
    .and_then(|mut s| {
        s.execute(params![
            to_db(event.id.device.0),
            to_db(event.id.seq),
            to_db(event.hlc.wall_ms),
            event.hlc.counter,
            kind,
            id,
            encode(event).map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?
        ])
    })
    .map_err(failed)?;
    Ok(())
}

fn delete_from_queue(conn: &Connection, ids: &[EventId]) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached("DELETE FROM event_queue WHERE device = ?1 AND seq = ?2")?;
    for id in ids {
        stmt.execute(params![to_db(id.device.0), to_db(id.seq)])?;
    }
    Ok(())
}

/// One open store. Only the core's single writer holds one (core/01 section 6).
#[derive(Debug)]
pub struct SqliteStore {
    conn: Connection,
    path: Option<PathBuf>,
}

impl SqliteStore {
    /// Open or create the file, and bring its schema up to date.
    pub fn open(path: impl AsRef<Path>) -> Result<SqliteStore, StoreError> {
        Self::open_with_schema(path, &SCHEMA)
    }

    /// As [`Self::open`], with a schema of your own. Tests use this to prove upgrades.
    pub fn open_with_schema(
        path: impl AsRef<Path>,
        schema: &Schema,
    ) -> Result<SqliteStore, StoreError> {
        let path = path.as_ref().to_path_buf();
        let conn = Connection::open(&path).map_err(failed)?;
        Self::prepare(conn, Some(path), schema)
    }

    /// Nothing reaches disk. For the simulator and tests.
    pub fn open_in_memory() -> Result<SqliteStore, StoreError> {
        let conn = Connection::open_in_memory().map_err(failed)?;
        Self::prepare(conn, None, &SCHEMA)
    }

    fn prepare(
        mut conn: Connection,
        path: Option<PathBuf>,
        schema: &Schema,
    ) -> Result<SqliteStore, StoreError> {
        // `journal_mode` answers with a row, so it can't go through execute_batch alone.
        // A file that isn't a database first fails here.
        let _: String = conn
            .query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0))
            .map_err(failed)?;
        conn.execute_batch(
            "PRAGMA synchronous = FULL; PRAGMA fullfsync = ON; PRAGMA foreign_keys = ON;",
        )
        .map_err(failed)?;
        conn.busy_timeout(std::time::Duration::from_secs(2))
            .map_err(failed)?;
        conn.set_prepared_statement_cache_capacity(32);
        let target = schema.migrations.last().map_or(0, |m| m.version);
        migrate::migrate_to(&mut conn, schema, target)?;
        migrate::sync_cache(&mut conn, &schema.cache)?;
        Ok(SqliteStore { conn, path })
    }

    /// Close and open again, as a restart does. An in-memory store stays as it is.
    pub fn reopened(self) -> Result<SqliteStore, StoreError> {
        match self.path.clone() {
            Some(path) => {
                drop(self);
                SqliteStore::open(path)
            }
            None => Ok(self),
        }
    }

    /// What a tvOS cache purge does: the log and the cursor go, the durable parts stay.
    pub fn purge_cache(&mut self) -> Result<(), StoreError> {
        self.conn
            .execute_batch(
                "BEGIN; DELETE FROM event_log; DELETE FROM sync_cursor;
                 DELETE FROM catalogue_cache; DELETE FROM catalogue_owner; COMMIT;",
            )
            .map_err(failed)
    }

    /// Lose the saved clock state too. The queue stays. Used to test the worst case.
    pub fn forget_clock(&mut self) -> Result<(), StoreError> {
        self.conn
            .execute_batch("DELETE FROM clock_state")
            .map_err(failed)
    }

    /// Overwrite the saved clock state. Used to test bad restores.
    pub fn overwrite_clock(&mut self, clock: ClockState) -> Result<(), StoreError> {
        write_clock(&self.conn, &clock).map_err(failed)
    }

    /// The server whose numbers this store's events carry, and the profile's number there
    /// (CORE-161). `None` until [`Self::bind_to_server`].
    pub fn server_binding(&self) -> Result<Option<(String, ProfileId)>, StoreError> {
        self.conn
            .query_row(
                "SELECT server_url, profile FROM server_binding WHERE id = 1",
                [],
                |r| Ok((r.get(0)?, ProfileId(from_db(r.get(1)?)))),
            )
            .optional()
            .map_err(failed)
    }

    /// Replaces everything this store holds with `events`, all unsent, saves `clock`, and
    /// records the server and profile they are numbered for, as one atomic step. If this
    /// fails, the file is left exactly as it was.
    pub fn bind_to_server(
        &mut self,
        events: &[Event],
        clock: &ClockState,
        server_url: &str,
        profile: ProfileId,
    ) -> Result<(), StoreError> {
        let tx = self.conn.transaction().map_err(failed)?;
        tx.execute_batch(
            "DELETE FROM event_queue; DELETE FROM event_log; DELETE FROM sync_cursor;",
        )
        .map_err(failed)?;
        {
            let mut queue = tx
                .prepare_cached("INSERT INTO event_queue (device, seq, body) VALUES (?1, ?2, ?3)")
                .map_err(failed)?;
            for e in events {
                write_event(&tx, e)?;
                queue
                    .execute(params![to_db(e.id.device.0), to_db(e.id.seq), encode(e)?])
                    .map_err(failed)?;
            }
        }
        write_clock(&tx, clock).map_err(failed)?;
        tx.execute(
            "INSERT OR REPLACE INTO server_binding (id, server_url, profile) VALUES (1, ?1, ?2)",
            params![server_url, to_db(profile.0)],
        )
        .map_err(failed)?;
        tx.commit().map_err(failed)
    }

    /// Forgets everything: the queue, the log, the cursor, the clock state, the server
    /// binding and the events set aside for other profiles, as one step (a sign-out, CORE-169). Freed space is overwritten with zeros,
    /// the file is rebuilt so no old page is left in it, and the write-ahead log is emptied,
    /// so nothing of what it held can be read from the files afterwards. The schema stays.
    pub fn erase_everything(&mut self) -> Result<(), StoreError> {
        self.conn
            .execute_batch(
                "PRAGMA secure_delete = ON;
                 BEGIN;
                 DELETE FROM event_queue; DELETE FROM event_log; DELETE FROM sync_cursor;
                 DELETE FROM clock_state; DELETE FROM server_binding; DELETE FROM set_aside;
                 DELETE FROM catalogue_cache; DELETE FROM catalogue_owner;
                 COMMIT;
                 VACUUM;",
            )
            .map_err(failed)?;
        // Answers with a row, so not through execute_batch. Empties the -wal file, which still
        // held the old pages until now.
        self.conn
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
            .map_err(failed)
    }

    /// The file this store is in, or `None` in memory.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// The raw connection, for tests of migrations and failures.
    pub fn connection(&mut self) -> &mut Connection {
        &mut self.conn
    }

    fn read_events(
        &self,
        sql: &str,
        args: impl rusqlite::Params,
    ) -> Result<Vec<Event>, StoreError> {
        let mut stmt = self.conn.prepare_cached(sql).map_err(failed)?;
        let bodies = stmt
            .query_map(args, |row| row.get::<_, String>(0))
            .map_err(failed)?
            .collect::<rusqlite::Result<Vec<String>>>()
            .map_err(failed)?;
        bodies.iter().map(|b| decode(b)).collect()
    }
}

fn read_json<T: for<'de> serde::Deserialize<'de>>(text: &str) -> Result<T, StoreError> {
    serde_json::from_str(text).map_err(|e| failed(format!("a cached answer is unreadable: {e}")))
}

/// The metadata cache (CORE-031) in its two cache tables. A write is one statement, so each is
/// atomic on its own; the cache's rules don't need more, since all of it can be fetched again.
impl CacheBackend for SqliteStore {
    fn cache_index(&self) -> Result<Vec<CacheMeta>, StoreError> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT meta FROM catalogue_cache")
            .map_err(failed)?;
        let metas = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(failed)?
            .collect::<rusqlite::Result<Vec<String>>>()
            .map_err(failed)?;
        metas.iter().map(|m| read_json(m)).collect()
    }

    fn cache_body(&self, profile: &str, key: &str) -> Result<Option<String>, StoreError> {
        self.conn
            .prepare_cached("SELECT body FROM catalogue_cache WHERE profile = ?1 AND query = ?2")
            .and_then(|mut s| s.query_row(params![profile, key], |r| r.get(0)).optional())
            .map_err(failed)
    }

    fn cache_put(&mut self, meta: &CacheMeta, body: Option<&str>) -> Result<(), StoreError> {
        let text = serde_json::to_string(meta).map_err(failed)?;
        let key = meta.query.key();
        match body {
            Some(body) => self
                .conn
                .prepare_cached(
                    "INSERT OR REPLACE INTO catalogue_cache (profile, query, meta, body)
                     VALUES (?1, ?2, ?3, ?4)",
                )
                .and_then(|mut s| s.execute(params![meta.profile, key, text, body])),
            None => self
                .conn
                .prepare_cached(
                    "UPDATE catalogue_cache SET meta = ?3 WHERE profile = ?1 AND query = ?2",
                )
                .and_then(|mut s| s.execute(params![meta.profile, key, text])),
        }
        .map_err(failed)?;
        Ok(())
    }

    fn cache_delete(&mut self, profile: &str, key: &str) -> Result<(), StoreError> {
        self.conn
            .prepare_cached("DELETE FROM catalogue_cache WHERE profile = ?1 AND query = ?2")
            .and_then(|mut s| s.execute(params![profile, key]))
            .map_err(failed)?;
        Ok(())
    }

    fn cache_clear(&mut self) -> Result<(), StoreError> {
        self.conn
            .execute_batch(
                "BEGIN; DELETE FROM catalogue_cache; DELETE FROM catalogue_owner; COMMIT;",
            )
            .map_err(failed)
    }

    fn cache_owner(&self) -> Result<Option<CacheOwner>, StoreError> {
        let text: Option<String> = self
            .conn
            .query_row("SELECT owner FROM catalogue_owner WHERE id = 1", [], |r| {
                r.get(0)
            })
            .optional()
            .map_err(failed)?;
        text.map(|t| read_json(&t)).transpose()
    }

    fn set_cache_owner(&mut self, owner: Option<&CacheOwner>) -> Result<(), StoreError> {
        match owner {
            Some(owner) => {
                let text = serde_json::to_string(owner).map_err(failed)?;
                self.conn.execute(
                    "INSERT OR REPLACE INTO catalogue_owner (id, owner) VALUES (1, ?1)",
                    [text],
                )
            }
            None => self.conn.execute("DELETE FROM catalogue_owner", []),
        }
        .map_err(failed)?;
        Ok(())
    }
}

impl SyncStore for SqliteStore {
    fn load_clock(&self) -> Result<Option<ClockState>, StoreError> {
        self.conn
            .query_row(
                "SELECT device, hlc_wall, hlc_counter, next_seq FROM clock_state WHERE id = 1",
                [],
                clock_from,
            )
            .optional()
            .map_err(failed)
    }

    fn save_clock(&mut self, clock: &ClockState) -> Result<(), StoreError> {
        write_clock(&self.conn, clock).map_err(failed)
    }

    fn commit_local(&mut self, events: &[Event], clock: &ClockState) -> Result<(), StoreError> {
        // Dropping the transaction on any early return rolls everything back.
        let tx = self.conn.transaction().map_err(failed)?;
        {
            let mut queue = tx
                .prepare_cached("INSERT INTO event_queue (device, seq, body) VALUES (?1, ?2, ?3)")
                .map_err(failed)?;
            for e in events {
                write_event(&tx, e)?;
                queue
                    .execute(params![to_db(e.id.device.0), to_db(e.id.seq), encode(e)?])
                    .map_err(failed)?;
            }
        }
        write_clock(&tx, clock).map_err(failed)?;
        tx.commit().map_err(failed)
    }

    fn queue(&self) -> Result<Vec<Event>, StoreError> {
        self.read_events("SELECT body FROM event_queue ORDER BY position", [])
    }

    fn queue_len(&self) -> Result<usize, StoreError> {
        let n: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM event_queue", [], |r| r.get(0))
            .map_err(failed)?;
        usize::try_from(n).map_err(failed)
    }

    fn remove_from_queue(&mut self, ids: &[EventId]) -> Result<(), StoreError> {
        let tx = self.conn.transaction().map_err(failed)?;
        delete_from_queue(&tx, ids).map_err(failed)?;
        tx.commit().map_err(failed)
    }

    fn forget_queued(&mut self, ids: &[EventId]) -> Result<(), StoreError> {
        let tx = self.conn.transaction().map_err(failed)?;
        delete_from_queue(&tx, ids).map_err(failed)?;
        {
            let mut log = tx
                .prepare_cached("DELETE FROM event_log WHERE device = ?1 AND seq = ?2")
                .map_err(failed)?;
            for id in ids {
                log.execute(params![to_db(id.device.0), to_db(id.seq)])
                    .map_err(failed)?;
            }
        }
        tx.commit().map_err(failed)
    }

    fn load_cursor(&self) -> Result<Cursor, StoreError> {
        let saved: Option<i64> = self
            .conn
            .query_row("SELECT position FROM sync_cursor WHERE id = 1", [], |r| {
                r.get(0)
            })
            .optional()
            .map_err(failed)?;
        Ok(saved.map_or(Cursor::default(), |p| Cursor(from_db(p))))
    }

    fn save_cursor(&mut self, cursor: Cursor) -> Result<(), StoreError> {
        self.conn
            .prepare_cached("INSERT OR REPLACE INTO sync_cursor (id, position) VALUES (1, ?1)")
            .and_then(|mut s| s.execute([to_db(cursor.0)]))
            .map_err(failed)?;
        Ok(())
    }

    fn event_hlc(&self, id: EventId) -> Result<Option<Hlc>, StoreError> {
        self.conn
            .prepare_cached(
                "SELECT hlc_wall, hlc_counter FROM event_log WHERE device = ?1 AND seq = ?2",
            )
            .and_then(|mut s| {
                s.query_row(params![to_db(id.device.0), to_db(id.seq)], |r| {
                    Ok(Hlc {
                        wall_ms: from_db(r.get(0)?),
                        counter: r.get(1)?,
                    })
                })
                .optional()
            })
            .map_err(failed)
    }

    fn put_event(&mut self, event: &Event) -> Result<(), StoreError> {
        write_event(&self.conn, event)
    }

    fn all_events(&self) -> Result<Vec<Event>, StoreError> {
        self.read_events("SELECT body FROM event_log ORDER BY device, seq", [])
    }

    fn events_for(&self, target: &Target) -> Result<Vec<Event>, StoreError> {
        let (kind, id) = target_key(target);
        self.read_events(
            "SELECT body FROM event_log WHERE target_kind = ?1 AND target_id = ?2 ORDER BY device, seq",
            params![kind, id],
        )
    }

    fn switch_profile(&mut self, to: ProfileId) -> Result<(), StoreError> {
        let leaving = self.queue()?;
        let back = self.read_events(
            "SELECT body FROM set_aside WHERE profile = ?1 ORDER BY position",
            [to_db(to.0)],
        )?;
        // Dropping the transaction on any early return rolls everything back.
        let tx = self.conn.transaction().map_err(failed)?;
        {
            let mut aside = tx
                .prepare_cached("INSERT INTO set_aside (profile, body) VALUES (?1, ?2)")
                .map_err(failed)?;
            for e in &leaving {
                aside
                    .execute(params![to_db(e.profile.0), encode(e)?])
                    .map_err(failed)?;
            }
        }
        tx.execute_batch(
            "DELETE FROM event_queue; DELETE FROM event_log; DELETE FROM sync_cursor;",
        )
        .map_err(failed)?;
        tx.execute("DELETE FROM set_aside WHERE profile = ?1", [to_db(to.0)])
            .map_err(failed)?;
        {
            let mut queue = tx
                .prepare_cached("INSERT INTO event_queue (device, seq, body) VALUES (?1, ?2, ?3)")
                .map_err(failed)?;
            for e in &back {
                write_event(&tx, e)?;
                queue
                    .execute(params![to_db(e.id.device.0), to_db(e.id.seq), encode(e)?])
                    .map_err(failed)?;
            }
        }
        tx.execute(
            "UPDATE server_binding SET profile = ?1 WHERE id = 1",
            [to_db(to.0)],
        )
        .map_err(failed)?;
        tx.commit().map_err(failed)
    }

    fn set_aside(&self) -> Result<Vec<Event>, StoreError> {
        self.read_events("SELECT body FROM set_aside ORDER BY position", [])
    }
}
