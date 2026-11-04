//! Storage for the sync event log. Every rule that decides what to store lives in `core-sync`,
//! and `mp-sync` applies those rules. This layer only reads and writes rows.

use sqlx::{Any, Transaction};

use crate::{Db, DbError};

/// One stored event.
#[derive(Debug, Clone, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct SyncLogRow {
    pub seq: i64,
    pub arrived_at_ms: i64,
    pub event_json: String,
}

/// A profile's place in its log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)]
pub struct SyncHead {
    pub next_seq: i64,
    pub clock_wall_ms: i64,
    pub clock_counter: i64,
}

/// One open write to a profile's log. Opening it locks that profile's log until commit: on SQLite
/// through the first statement being a write, and on Postgres through the row lock. So arrival
/// numbers can't commit out of order, and a pull can't skip one.
pub struct SyncWrite<'a> {
    tx: Transaction<'a, Any>,
    profile: i64,
    /// The head as it stands within this write.
    pub head: SyncHead,
}

impl Db {
    /// Opens a write to one profile's log, creating its row on first use.
    pub async fn sync_write(&self, profile: i64) -> Result<SyncWrite<'_>, DbError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO sync_heads (profile_sync_id, next_seq, clock_wall_ms, clock_counter)
             VALUES ($1, 0, 0, 0) ON CONFLICT (profile_sync_id) DO NOTHING",
        )
        .bind(profile)
        .execute(&mut *tx)
        .await?;
        // A do-nothing insert takes no row lock on Postgres. This does.
        let (next_seq, clock_wall_ms, clock_counter): (i64, i64, i64) = sqlx::query_as(
            "UPDATE sync_heads SET next_seq = next_seq WHERE profile_sync_id = $1
             RETURNING next_seq, clock_wall_ms, clock_counter",
        )
        .bind(profile)
        .fetch_one(&mut *tx)
        .await?;
        Ok(SyncWrite {
            tx,
            profile,
            head: SyncHead {
                next_seq,
                clock_wall_ms,
                clock_counter,
            },
        })
    }

    /// One page of a profile's log in arrival order, from arrival number `from` on.
    pub async fn sync_log_page(
        &self,
        profile: i64,
        from: i64,
        limit: i64,
    ) -> Result<Vec<SyncLogRow>, DbError> {
        Ok(sqlx::query_as::<_, SyncLogRow>(
            "SELECT seq, arrived_at_ms, event_json FROM sync_log
             WHERE profile_sync_id = $1 AND seq >= $2 ORDER BY seq ASC LIMIT $3",
        )
        .bind(profile)
        .bind(from)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?)
    }

    /// One page of the profiles that have a log, in order.
    pub async fn sync_profile_ids(&self, after: i64, limit: i64) -> Result<Vec<i64>, DbError> {
        Ok(sqlx::query_scalar::<_, i64>(
            "SELECT profile_sync_id FROM sync_heads WHERE profile_sync_id > $1
             ORDER BY profile_sync_id ASC LIMIT $2",
        )
        .bind(after)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?)
    }
}

impl SyncWrite<'_> {
    /// The time stored for an event ID already accepted.
    pub async fn stored_time(
        &mut self,
        device: i64,
        event_seq: i64,
    ) -> Result<Option<(i64, i64)>, DbError> {
        Ok(sqlx::query_as::<_, (i64, i64)>(
            "SELECT wall_ms, counter FROM sync_known
             WHERE profile_sync_id = $1 AND device_sync_id = $2 AND event_seq = $3",
        )
        .bind(self.profile)
        .bind(device)
        .bind(event_seq)
        .fetch_optional(&mut *self.tx)
        .await?)
    }

    /// Appends an event at the next arrival number, and records its ID as known.
    pub async fn append(
        &mut self,
        device: i64,
        event_seq: i64,
        stored: (i64, i64),
        arrived_at_ms: i64,
        event_json: &str,
    ) -> Result<(), DbError> {
        sqlx::query(
            "INSERT INTO sync_known (profile_sync_id, device_sync_id, event_seq, wall_ms, counter)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(self.profile)
        .bind(device)
        .bind(event_seq)
        .bind(stored.0)
        .bind(stored.1)
        .execute(&mut *self.tx)
        .await?;
        sqlx::query(
            "INSERT INTO sync_log (profile_sync_id, seq, arrived_at_ms, event_json)
             VALUES ($1, $2, $3, $4)",
        )
        .bind(self.profile)
        .bind(self.head.next_seq)
        .bind(arrived_at_ms)
        .bind(event_json)
        .execute(&mut *self.tx)
        .await?;
        self.head.next_seq += 1;
        Ok(())
    }

    /// All of this profile's stored rows, in arrival order, for compaction. The rule that lists
    /// should page in SQL is about requests: this runs in a background job, one profile at a time.
    pub async fn all_rows(&mut self) -> Result<Vec<SyncLogRow>, DbError> {
        Ok(sqlx::query_as::<_, SyncLogRow>(
            "SELECT seq, arrived_at_ms, event_json FROM sync_log
             WHERE profile_sync_id = $1 ORDER BY seq ASC",
        )
        .bind(self.profile)
        .fetch_all(&mut *self.tx)
        .await?)
    }

    /// Removes one row from the log. The idempotency table keeps its ID.
    pub async fn remove(&mut self, seq: i64) -> Result<(), DbError> {
        sqlx::query("DELETE FROM sync_log WHERE profile_sync_id = $1 AND seq = $2")
            .bind(self.profile)
            .bind(seq)
            .execute(&mut *self.tx)
            .await?;
        Ok(())
    }

    /// Saves the head and ends the write.
    pub async fn commit(mut self) -> Result<(), DbError> {
        sqlx::query(
            "UPDATE sync_heads SET next_seq = $1, clock_wall_ms = $2, clock_counter = $3
             WHERE profile_sync_id = $4",
        )
        .bind(self.head.next_seq)
        .bind(self.head.clock_wall_ms)
        .bind(self.head.clock_counter)
        .bind(self.profile)
        .execute(&mut *self.tx)
        .await?;
        self.tx.commit().await?;
        Ok(())
    }
}
