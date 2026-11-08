//! RFC 8628 device authorization records.

use crate::{Db, DbError, map_unique, now_ms};

/// One row of the `device_codes` table.
#[derive(Debug, Clone, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct DeviceCodeRow {
    pub device_code_hash: String,
    pub user_code: String,
    pub device_name: String,
    pub platform: String,
    pub state: String,
    pub poll_interval_secs: i64,
    pub last_poll_at_ms: Option<i64>,
    pub approved_by_user_id: Option<String>,
    pub profile_id: Option<String>,
    pub scope: Option<String>,
    pub created_at_ms: i64,
    pub expires_at_ms: i64,
    /// `code` for a code someone types in, `lan` for a request in the admin queue (SRV-039).
    pub origin: String,
    /// A queued request's public ID. Only `lan` codes have one.
    pub request_id: Option<String>,
    /// The model a queued device claims to be.
    pub model: Option<String>,
    /// The address a queued request came from.
    pub requester_address: Option<String>,
}

/// What a request in the admin queue adds to a device code (SRV-039).
#[derive(Debug, Clone)]
#[allow(missing_docs)]
pub struct LanRequest {
    pub request_id: String,
    pub model: Option<String>,
    pub requester_address: String,
    /// The address as limits count it: an IPv6 address as its /64 (SRV-262).
    pub requester_group: String,
}

/// A device code to store.
#[derive(Debug, Clone)]
#[allow(missing_docs)]
pub struct NewDeviceCode {
    pub device_code_hash: String,
    pub user_code: String,
    pub device_name: String,
    pub platform: String,
    pub poll_interval_secs: i64,
    pub expires_at_ms: i64,
    /// Set for a request that waits in the admin queue.
    pub lan: Option<LanRequest>,
}

const COLUMNS: &str = "SELECT device_code_hash, user_code, device_name, platform, state, \
     poll_interval_secs, last_poll_at_ms, approved_by_user_id, profile_id, scope, created_at_ms, \
     expires_at_ms, origin, request_id, model, requester_address FROM device_codes";

impl Db {
    /// Stores a new code. A short code that is already pending gives [`DbError::Conflict`], and
    /// the caller picks another.
    pub async fn insert_device_code(&self, code: &NewDeviceCode) -> Result<(), DbError> {
        sqlx::query(
            "INSERT INTO device_codes (device_code_hash, user_code, device_name, platform, state,
                 poll_interval_secs, created_at_ms, expires_at_ms, origin, request_id, model,
                 requester_address, requester_group)
             VALUES ($1, $2, $3, $4, 'pending', $5, $6, $7, $8, $9, $10, $11, $12)",
        )
        .bind(code.device_code_hash.as_str())
        .bind(code.user_code.as_str())
        .bind(code.device_name.as_str())
        .bind(code.platform.as_str())
        .bind(code.poll_interval_secs)
        .bind(now_ms())
        .bind(code.expires_at_ms)
        .bind(if code.lan.is_some() { "lan" } else { "code" })
        .bind(code.lan.as_ref().map(|l| l.request_id.as_str()))
        .bind(code.lan.as_ref().and_then(|l| l.model.as_deref()))
        .bind(code.lan.as_ref().map(|l| l.requester_address.as_str()))
        .bind(code.lan.as_ref().map(|l| l.requester_group.as_str()))
        .execute(&self.pool)
        .await
        .map_err(map_unique)?;
        Ok(())
    }

    /// How many codes are waiting for a person right now.
    pub async fn pending_device_code_count(&self, now: i64) -> Result<i64, DbError> {
        Ok(sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM device_codes WHERE state = 'pending' AND expires_at_ms > $1",
        )
        .bind(now)
        .fetch_one(&self.pool)
        .await?)
    }

    /// Removes codes past their expiry, which also frees their short codes.
    pub async fn delete_expired_device_codes(&self, now: i64) -> Result<u64, DbError> {
        Ok(
            sqlx::query("DELETE FROM device_codes WHERE expires_at_ms <= $1")
                .bind(now)
                .execute(&self.pool)
                .await?
                .rows_affected(),
        )
    }

    /// A code by the hash of its long form.
    pub async fn device_code(&self, hash: &str) -> Result<Option<DeviceCodeRow>, DbError> {
        Ok(
            sqlx::query_as::<_, DeviceCodeRow>(sqlx::AssertSqlSafe(format!(
                "{COLUMNS} WHERE device_code_hash = $1"
            )))
            .bind(hash)
            .fetch_optional(&self.pool)
            .await?,
        )
    }

    /// A code still waiting for a person, by its short form.
    pub async fn pending_device_code(
        &self,
        user_code: &str,
        now: i64,
    ) -> Result<Option<DeviceCodeRow>, DbError> {
        Ok(
            sqlx::query_as::<_, DeviceCodeRow>(sqlx::AssertSqlSafe(format!(
                "{COLUMNS} WHERE user_code = $1 AND state = 'pending' AND expires_at_ms > $2"
            )))
            .bind(user_code)
            .bind(now)
            .fetch_optional(&self.pool)
            .await?,
        )
    }

    /// Records a poll, and the new interval if it was slowed down.
    pub async fn record_device_code_poll(
        &self,
        hash: &str,
        now: i64,
        interval_secs: i64,
    ) -> Result<(), DbError> {
        sqlx::query(
            "UPDATE device_codes SET last_poll_at_ms = $1, poll_interval_secs = $2
             WHERE device_code_hash = $3",
        )
        .bind(now)
        .bind(interval_secs)
        .bind(hash)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Approves a pending code. Returns false if it is no longer pending.
    pub async fn approve_device_code(
        &self,
        user_code: &str,
        approved_by: &str,
        profile_id: &str,
        scope: &str,
        now: i64,
    ) -> Result<bool, DbError> {
        Ok(sqlx::query(
            "UPDATE device_codes
             SET state = 'approved', approved_by_user_id = $1, profile_id = $2, scope = $3
             WHERE user_code = $4 AND state = 'pending' AND expires_at_ms > $5",
        )
        .bind(approved_by)
        .bind(profile_id)
        .bind(scope)
        .bind(user_code)
        .bind(now)
        .execute(&self.pool)
        .await?
        .rows_affected()
            == 1)
    }

    /// Denies a pending code. Returns false if it is no longer pending.
    pub async fn deny_device_code(&self, user_code: &str, now: i64) -> Result<bool, DbError> {
        Ok(sqlx::query(
            "UPDATE device_codes SET state = 'denied'
             WHERE user_code = $1 AND state = 'pending' AND expires_at_ms > $2",
        )
        .bind(user_code)
        .bind(now)
        .execute(&self.pool)
        .await?
        .rows_affected()
            == 1)
    }

    /// Marks an approved code used, once. Returns false if another request got there first.
    pub async fn consume_device_code(&self, hash: &str) -> Result<bool, DbError> {
        Ok(sqlx::query(
            "UPDATE device_codes SET state = 'consumed'
             WHERE device_code_hash = $1 AND state = 'approved'",
        )
        .bind(hash)
        .execute(&self.pool)
        .await?
        .rows_affected()
            == 1)
    }

    /// How many requests wait in the admin queue now: all of them, or those from one address group (an
    /// IPv6 address counts as its /64, SRV-262).
    pub async fn pending_lan_request_count(
        &self,
        address: Option<&str>,
        now: i64,
    ) -> Result<i64, DbError> {
        let query = match address {
            Some(address) => sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM device_codes
                 WHERE origin = 'lan' AND state = 'pending' AND expires_at_ms > $1
                   AND requester_group = $2",
            )
            .bind(now)
            .bind(address.to_owned()),
            None => sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM device_codes
                 WHERE origin = 'lan' AND state = 'pending' AND expires_at_ms > $1",
            )
            .bind(now),
        };
        Ok(query.fetch_one(&self.pool).await?)
    }

    /// One page of the admin queue: requests still waiting, oldest first. Request IDs sort by time, to
    /// the millisecond.
    pub async fn pending_lan_requests_page(
        &self,
        after: Option<&str>,
        limit: i64,
        now: i64,
    ) -> Result<Vec<DeviceCodeRow>, DbError> {
        Ok(
            sqlx::query_as::<_, DeviceCodeRow>(sqlx::AssertSqlSafe(format!(
                "{COLUMNS} WHERE origin = 'lan' AND state = 'pending' AND expires_at_ms > $1
                   AND request_id > $2 ORDER BY request_id ASC LIMIT $3"
            )))
            .bind(now)
            .bind(after.unwrap_or(""))
            .bind(limit)
            .fetch_all(&self.pool)
            .await?,
        )
    }

    /// A request still waiting in the admin queue, by its ID.
    pub async fn pending_lan_request(
        &self,
        request_id: &str,
        now: i64,
    ) -> Result<Option<DeviceCodeRow>, DbError> {
        Ok(
            sqlx::query_as::<_, DeviceCodeRow>(sqlx::AssertSqlSafe(format!(
                "{COLUMNS} WHERE request_id = $1 AND origin = 'lan' AND state = 'pending'
                   AND expires_at_ms > $2"
            )))
            .bind(request_id)
            .bind(now)
            .fetch_optional(&self.pool)
            .await?,
        )
    }

    /// How many others already go by this name: devices still signed in, and other requests
    /// waiting in the admin queue. A rogue device can call itself anything (threat model INV-9).
    pub async fn devices_named(
        &self,
        name: &str,
        except_request: &str,
        now: i64,
    ) -> Result<i64, DbError> {
        let devices: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM devices WHERE name = $1 AND revoked_at_ms IS NULL",
        )
        .bind(name)
        .fetch_one(&self.pool)
        .await?;
        let waiting: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM device_codes
             WHERE device_name = $1 AND origin = 'lan' AND state = 'pending' AND expires_at_ms > $2
               AND request_id <> $3",
        )
        .bind(name)
        .bind(now)
        .bind(except_request)
        .fetch_one(&self.pool)
        .await?;
        Ok(devices + waiting)
    }
}
