//! Devices and the hashes of their tokens. Nothing here sees a real token.

use sqlx::{Any, Transaction};

use crate::accounts::next_sync_id;
use crate::{Db, DbError, new_id, now_ms};

/// A device to create.
#[derive(Debug, Clone)]
#[allow(missing_docs)]
pub struct NewDevice {
    pub name: String,
    pub platform: String,
    pub scope: String,
    pub fresh_auth_at_ms: Option<i64>,
}

/// A token hash to store.
#[derive(Debug, Clone)]
#[allow(missing_docs)]
pub struct NewToken {
    pub token_hash: String,
    pub kind: &'static str,
    pub expires_at_ms: i64,
}

/// One row of the `devices` table.
#[derive(Debug, Clone, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct DeviceRow {
    pub id: String,
    pub user_id: String,
    pub profile_id: String,
    pub name: String,
    pub platform: String,
    pub scope: String,
    pub fresh_auth_at_ms: Option<i64>,
    pub last_seen_at_ms: i64,
    pub revoked_at_ms: Option<i64>,
    pub created_at_ms: i64,
}

/// What a token resolves to: the token's own state, and everything a policy check needs.
#[derive(Debug, Clone, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct SessionRow {
    pub kind: String,
    pub expires_at_ms: i64,
    pub used_at_ms: Option<i64>,
    pub device_id: String,
    pub device_scope: String,
    pub device_revoked_at_ms: Option<i64>,
    pub fresh_auth_at_ms: Option<i64>,
    pub last_seen_at_ms: i64,
    pub user_id: String,
    pub role: String,
    pub user_disabled_at_ms: Option<i64>,
    pub profile_id: String,
    pub profile_sync_id: i64,
    pub is_child: i64,
    pub rating_ceiling_age: Option<i64>,
    pub all_libraries: i64,
    /// The profile's time windows, in `mp-auth`'s stored form (SRV-037).
    pub time_windows: Option<String>,
}

/// [`SessionRow`] without the token's own fields.
#[derive(sqlx::FromRow)]
struct DeviceSessionRow {
    device_id: String,
    device_scope: String,
    device_revoked_at_ms: Option<i64>,
    fresh_auth_at_ms: Option<i64>,
    last_seen_at_ms: i64,
    user_id: String,
    role: String,
    user_disabled_at_ms: Option<i64>,
    profile_id: String,
    profile_sync_id: i64,
    is_child: i64,
    rating_ceiling_age: Option<i64>,
    all_libraries: i64,
    time_windows: Option<String>,
}

const DEVICE_COLUMNS: &str = "SELECT id, user_id, profile_id, name, platform, scope, \
     fresh_auth_at_ms, last_seen_at_ms, revoked_at_ms, created_at_ms FROM devices";

/// Inserts a device and gives it its first sync ID. Returns the device ID and that sync ID.
pub(crate) async fn insert_device(
    tx: &mut Transaction<'_, Any>,
    user_id: &str,
    profile_id: &str,
    device: &NewDevice,
) -> Result<(String, i64), DbError> {
    let id = new_id("dev");
    let now = now_ms();
    sqlx::query(
        "INSERT INTO devices (id, user_id, profile_id, name, platform, scope, fresh_auth_at_ms,
             last_seen_at_ms, created_at_ms)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(id.as_str())
    .bind(user_id)
    .bind(profile_id)
    .bind(device.name.as_str())
    .bind(device.platform.as_str())
    .bind(device.scope.as_str())
    .bind(device.fresh_auth_at_ms)
    .bind(now)
    .bind(now)
    .execute(&mut **tx)
    .await?;
    let sync_id = next_sync_id(tx, "device").await?;
    sqlx::query("INSERT INTO device_sync_ids (sync_id, device_id) VALUES ($1, $2)")
        .bind(sync_id)
        .bind(id.as_str())
        .execute(&mut **tx)
        .await?;
    Ok((id, sync_id))
}

pub(crate) async fn insert_tokens(
    tx: &mut Transaction<'_, Any>,
    device_id: &str,
    tokens: &[NewToken],
) -> Result<(), DbError> {
    for token in tokens {
        sqlx::query(
            "INSERT INTO device_tokens (token_hash, device_id, kind, expires_at_ms, created_at_ms)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(token.token_hash.as_str())
        .bind(device_id)
        .bind(token.kind)
        .bind(token.expires_at_ms)
        .bind(now_ms())
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

impl Db {
    /// Creates a device with its first tokens. Returns the device ID and its sync ID.
    pub async fn create_device(
        &self,
        user_id: &str,
        profile_id: &str,
        device: &NewDevice,
        tokens: &[NewToken],
    ) -> Result<(String, i64), DbError> {
        let mut tx = self.pool.begin().await?;
        let created = insert_device(&mut tx, user_id, profile_id, device).await?;
        insert_tokens(&mut tx, &created.0, tokens).await?;
        tx.commit().await?;
        Ok(created)
    }

    /// Looks up a token by its hash, with its device, user and profile.
    pub async fn session_for_token(&self, hash: &str) -> Result<Option<SessionRow>, DbError> {
        Ok(sqlx::query_as::<_, SessionRow>(
            "SELECT t.kind, t.expires_at_ms, t.used_at_ms,
                    d.id AS device_id, d.scope AS device_scope,
                    d.revoked_at_ms AS device_revoked_at_ms, d.fresh_auth_at_ms,
                    d.last_seen_at_ms,
                    u.id AS user_id, u.role, u.disabled_at_ms AS user_disabled_at_ms,
                    p.id AS profile_id, p.sync_id AS profile_sync_id, p.is_child,
                    p.rating_ceiling_age, p.all_libraries, p.time_windows
             FROM device_tokens t
             JOIN devices d ON d.id = t.device_id
             JOIN users u ON u.id = d.user_id
             JOIN profiles p ON p.id = d.profile_id
             WHERE t.token_hash = $1",
        )
        .bind(hash)
        .fetch_optional(&self.pool)
        .await?)
    }

    /// What a device resolves to with no token, in the same shape as [`Db::session_for_token`]. The
    /// token's own fields say nothing here: `kind` is `device`, and it never expires or is used.
    pub async fn session_for_device(&self, device_id: &str) -> Result<Option<SessionRow>, DbError> {
        let row = sqlx::query_as::<_, DeviceSessionRow>(
            "SELECT d.id AS device_id, d.scope AS device_scope,
                    d.revoked_at_ms AS device_revoked_at_ms, d.fresh_auth_at_ms,
                    d.last_seen_at_ms,
                    u.id AS user_id, u.role, u.disabled_at_ms AS user_disabled_at_ms,
                    p.id AS profile_id, p.sync_id AS profile_sync_id, p.is_child,
                    p.rating_ceiling_age, p.all_libraries, p.time_windows
             FROM devices d
             JOIN users u ON u.id = d.user_id
             JOIN profiles p ON p.id = d.profile_id
             WHERE d.id = $1",
        )
        .bind(device_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|row| SessionRow {
            kind: "device".to_owned(),
            expires_at_ms: i64::MAX,
            used_at_ms: None,
            device_id: row.device_id,
            device_scope: row.device_scope,
            device_revoked_at_ms: row.device_revoked_at_ms,
            fresh_auth_at_ms: row.fresh_auth_at_ms,
            last_seen_at_ms: row.last_seen_at_ms,
            user_id: row.user_id,
            role: row.role,
            user_disabled_at_ms: row.user_disabled_at_ms,
            profile_id: row.profile_id,
            profile_sync_id: row.profile_sync_id,
            is_child: row.is_child,
            rating_ceiling_age: row.rating_ceiling_age,
            all_libraries: row.all_libraries,
            time_windows: row.time_windows,
        }))
    }

    /// Swaps a refresh token for new tokens, atomically. Returns false, changing nothing, if that
    /// refresh token was already used or has expired. The device's old access tokens end here.
    pub async fn rotate_refresh_token(
        &self,
        old_hash: &str,
        device_id: &str,
        new_tokens: &[NewToken],
    ) -> Result<bool, DbError> {
        let now = now_ms();
        let mut tx = self.pool.begin().await?;
        let claimed = sqlx::query(
            "UPDATE device_tokens SET used_at_ms = $1
             WHERE token_hash = $2 AND kind = 'refresh' AND used_at_ms IS NULL
               AND expires_at_ms > $3",
        )
        .bind(now)
        .bind(old_hash)
        .bind(now)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if claimed != 1 {
            tx.rollback().await?;
            return Ok(false);
        }
        sqlx::query("DELETE FROM device_tokens WHERE device_id = $1 AND kind = 'access'")
            .bind(device_id)
            .execute(&mut *tx)
            .await?;
        insert_tokens(&mut tx, device_id, new_tokens).await?;
        tx.commit().await?;
        Ok(true)
    }

    /// Revokes one device. Its tokens stop working at their next use. Returns false if it was
    /// already revoked or doesn't exist.
    pub async fn revoke_device(&self, device_id: &str) -> Result<bool, DbError> {
        Ok(sqlx::query(
            "UPDATE devices SET revoked_at_ms = $1 WHERE id = $2 AND revoked_at_ms IS NULL",
        )
        .bind(now_ms())
        .bind(device_id)
        .execute(&self.pool)
        .await?
        .rows_affected()
            == 1)
    }

    /// Revokes every device of a user, optionally sparing one. Returns how many it revoked.
    pub async fn revoke_user_devices(
        &self,
        user_id: &str,
        except_device_id: Option<&str>,
    ) -> Result<u64, DbError> {
        Ok(sqlx::query(
            "UPDATE devices SET revoked_at_ms = $1
             WHERE user_id = $2 AND revoked_at_ms IS NULL AND id <> $3",
        )
        .bind(now_ms())
        .bind(user_id)
        .bind(except_device_id.unwrap_or(""))
        .execute(&self.pool)
        .await?
        .rows_affected())
    }

    /// One device by ID.
    pub async fn device(&self, id: &str) -> Result<Option<DeviceRow>, DbError> {
        Ok(sqlx::query_as::<_, DeviceRow>(sqlx::AssertSqlSafe(format!(
            "{DEVICE_COLUMNS} WHERE id = $1"
        )))
        .bind(id)
        .fetch_optional(&self.pool)
        .await?)
    }

    /// One page of devices in ID order, for one user or for everyone.
    pub async fn devices_page(
        &self,
        user_id: Option<&str>,
        after: Option<&str>,
        limit: i64,
    ) -> Result<Vec<DeviceRow>, DbError> {
        let after = after.unwrap_or("");
        let rows = match user_id {
            Some(user_id) => {
                sqlx::query_as::<_, DeviceRow>(sqlx::AssertSqlSafe(format!(
                    "{DEVICE_COLUMNS} WHERE user_id = $1 AND id > $2 ORDER BY id ASC LIMIT $3"
                )))
                .bind(user_id)
                .bind(after)
                .bind(limit)
                .fetch_all(&self.pool)
                .await?
            }
            None => {
                sqlx::query_as::<_, DeviceRow>(sqlx::AssertSqlSafe(format!(
                    "{DEVICE_COLUMNS} WHERE id > $1 ORDER BY id ASC LIMIT $2"
                )))
                .bind(after)
                .bind(limit)
                .fetch_all(&self.pool)
                .await?
            }
        };
        Ok(rows)
    }

    /// Records that a device was seen, at most about once a minute, so that reads stay reads.
    pub async fn touch_device(&self, device_id: &str, now: i64) -> Result<(), DbError> {
        sqlx::query(
            "UPDATE devices SET last_seen_at_ms = $1 WHERE id = $2 AND last_seen_at_ms < $3",
        )
        .bind(now)
        .bind(device_id)
        .bind(now - 60_000)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Records a fresh password check for a device (threat model T-2).
    pub async fn set_fresh_auth(&self, device_id: &str, at_ms: i64) -> Result<(), DbError> {
        sqlx::query("UPDATE devices SET fresh_auth_at_ms = $1 WHERE id = $2")
            .bind(at_ms)
            .bind(device_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Binds a device to another profile of its account (SRV-037), and forgets its last password
    /// check, so a PIN never stands in for a password. Its tokens stay, and name the new profile from
    /// the next request. Returns false, changing nothing, when the device is revoked or the profile
    /// isn't its account's.
    pub async fn set_device_profile(
        &self,
        device_id: &str,
        profile_id: &str,
    ) -> Result<bool, DbError> {
        Ok(sqlx::query(
            "UPDATE devices SET profile_id = $1, fresh_auth_at_ms = NULL
             WHERE id = $2 AND revoked_at_ms IS NULL
               AND user_id = (SELECT user_id FROM profiles WHERE id = $3)",
        )
        .bind(profile_id)
        .bind(device_id)
        .bind(profile_id)
        .execute(&self.pool)
        .await?
        .rows_affected()
            == 1)
    }

    /// The sync IDs a device may write events under, oldest first.
    pub async fn device_sync_ids(&self, device_id: &str) -> Result<Vec<i64>, DbError> {
        Ok(sqlx::query_scalar::<_, i64>(
            "SELECT sync_id FROM device_sync_ids WHERE device_id = $1 ORDER BY sync_id ASC",
        )
        .bind(device_id)
        .fetch_all(&self.pool)
        .await?)
    }

    /// Gives a device another sync ID, for when it lost its clock state.
    pub async fn add_device_sync_id(&self, device_id: &str) -> Result<i64, DbError> {
        let mut tx = self.pool.begin().await?;
        let sync_id = next_sync_id(&mut tx, "device").await?;
        sqlx::query("INSERT INTO device_sync_ids (sync_id, device_id) VALUES ($1, $2)")
            .bind(sync_id)
            .bind(device_id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(sync_id)
    }

    /// Removes tokens past their expiry, and returns how many went.
    pub async fn delete_expired_tokens(&self, now: i64) -> Result<u64, DbError> {
        Ok(
            sqlx::query("DELETE FROM device_tokens WHERE expires_at_ms <= $1")
                .bind(now)
                .execute(&self.pool)
                .await?
                .rows_affected(),
        )
    }
}
