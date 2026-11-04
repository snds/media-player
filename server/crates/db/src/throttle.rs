//! Counters behind sign-in lockouts and rate limits. The limits themselves are in `mp-auth`.

use crate::{Db, DbError};

/// What recording a failure did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThrottleOutcome {
    /// Failures now counted in this window.
    pub failures: i64,
    /// True only for the failure that set the lock, so a notice is written once per lock.
    pub newly_locked: bool,
}

impl Db {
    /// When this key's lock ends, if it is locked right now.
    pub async fn throttle_locked_until(&self, key: &str, now: i64) -> Result<Option<i64>, DbError> {
        Ok(sqlx::query_scalar::<_, i64>(
            "SELECT locked_until_ms FROM auth_throttle
             WHERE scope_key = $1 AND locked_until_ms > $2",
        )
        .bind(key)
        .bind(now)
        .fetch_optional(&self.pool)
        .await?)
    }

    /// Counts one failure against a key, in one atomic step. Reaching `max_failures` within
    /// `window_ms` locks the key for `lock_ms`, and the count starts again after that.
    pub async fn throttle_record_failure(
        &self,
        key: &str,
        now: i64,
        window_ms: i64,
        max_failures: i64,
        lock_ms: i64,
    ) -> Result<ThrottleOutcome, DbError> {
        // The insert or update comes first, so SQLite takes its write lock before any read.
        let failures: i64 = sqlx::query_scalar(
            "INSERT INTO auth_throttle (scope_key, failures, window_started_ms, locked_until_ms)
             VALUES ($1, 1, $2, 0)
             ON CONFLICT (scope_key) DO UPDATE SET
                 failures = CASE WHEN auth_throttle.window_started_ms <= $3
                                 THEN 1 ELSE auth_throttle.failures + 1 END,
                 window_started_ms = CASE WHEN auth_throttle.window_started_ms <= $4
                                 THEN excluded.window_started_ms
                                 ELSE auth_throttle.window_started_ms END
             RETURNING failures",
        )
        .bind(key)
        .bind(now)
        .bind(now - window_ms)
        .bind(now - window_ms)
        .fetch_one(&self.pool)
        .await?;
        if failures < max_failures {
            return Ok(ThrottleOutcome {
                failures,
                newly_locked: false,
            });
        }
        sqlx::query(
            "UPDATE auth_throttle SET locked_until_ms = $1, failures = 0, window_started_ms = $2
             WHERE scope_key = $3",
        )
        .bind(now + lock_ms)
        .bind(now)
        .bind(key)
        .execute(&self.pool)
        .await?;
        Ok(ThrottleOutcome {
            failures,
            newly_locked: true,
        })
    }

    /// Forgets a key, after a success or an owner recovery.
    pub async fn throttle_clear(&self, key: &str) -> Result<(), DbError> {
        sqlx::query("DELETE FROM auth_throttle WHERE scope_key = $1")
            .bind(key)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Forgets every key with a given prefix, for an owner recovery.
    pub async fn throttle_clear_prefix(&self, prefix: &str) -> Result<(), DbError> {
        // Compare the start directly, not with LIKE, so a `%` or `_` in a username can't widen the
        // match, and not with a range, whose order depends on Postgres's collation.
        sqlx::query(
            "DELETE FROM auth_throttle WHERE substr(scope_key, 1, CAST($1 AS INTEGER)) = $2",
        )
        .bind(prefix.chars().count() as i64)
        .bind(prefix)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Removes counters with no live lock and a window older than `before`.
    pub async fn delete_stale_throttles(&self, now: i64, before: i64) -> Result<u64, DbError> {
        Ok(sqlx::query(
            "DELETE FROM auth_throttle WHERE locked_until_ms <= $1 AND window_started_ms < $2",
        )
        .bind(now)
        .bind(before)
        .execute(&self.pool)
        .await?
        .rows_affected())
    }
}
