//! Passkeys and each account's passkey user handle (SRV-031). Nothing here is secret: a passkey's
//! private key never leaves the person's device.

use crate::{Db, DbError, map_unique, new_id, now_ms};

/// One row of the `passkeys` table.
#[derive(Debug, Clone, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct PasskeyRow {
    pub id: String,
    pub user_id: String,
    /// The authenticator's ID for it, in hex.
    pub credential_id: String,
    /// The public key and fixed extensions, in hex.
    pub public_key: String,
    /// The counter and flags that change at each sign-in, in hex.
    pub sign_state: String,
    pub transports: i64,
    pub name: String,
    pub created_at_ms: i64,
    pub last_used_at_ms: Option<i64>,
}

/// A passkey to store.
#[derive(Debug, Clone)]
#[allow(missing_docs)]
pub struct NewPasskey<'a> {
    pub user_id: &'a str,
    pub credential_id: &'a str,
    pub public_key: &'a str,
    pub sign_state: &'a str,
    pub transports: i64,
    pub name: &'a str,
}

/// What came of removing a passkey.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasskeyRemoval {
    /// It's gone.
    Removed,
    /// The account has no such passkey.
    NotFound,
    /// It's the account's last way to sign in: no password and no other passkey. It stays.
    LastSignInMethod,
}

const COLUMNS: &str = "SELECT id, user_id, credential_id, public_key, sign_state, transports, name, \
     created_at_ms, last_used_at_ms FROM passkeys";

impl Db {
    /// The account's passkey user handle, in hex, if it has one yet.
    pub async fn passkey_user_handle(&self, user_id: &str) -> Result<Option<String>, DbError> {
        Ok(
            sqlx::query_scalar("SELECT user_handle FROM passkey_users WHERE user_id = $1")
                .bind(user_id)
                .fetch_optional(&self.pool)
                .await?,
        )
    }

    /// Gives the account this user handle, unless it has one already. Returns the one it has after.
    pub async fn ensure_passkey_user_handle(
        &self,
        user_id: &str,
        handle: &str,
    ) -> Result<String, DbError> {
        sqlx::query(
            "INSERT INTO passkey_users (user_id, user_handle) VALUES ($1, $2)
             ON CONFLICT (user_id) DO NOTHING",
        )
        .bind(user_id)
        .bind(handle)
        .execute(&self.pool)
        .await
        .map_err(map_unique)?;
        self.passkey_user_handle(user_id)
            .await?
            .ok_or(DbError::Sqlx(sqlx::Error::RowNotFound))
    }

    /// The account a user handle belongs to.
    pub async fn user_for_passkey_handle(&self, handle: &str) -> Result<Option<String>, DbError> {
        Ok(
            sqlx::query_scalar("SELECT user_id FROM passkey_users WHERE user_handle = $1")
                .bind(handle)
                .fetch_optional(&self.pool)
                .await?,
        )
    }

    /// Stores a new passkey. One whose credential ID is already stored gives [`DbError::Conflict`].
    pub async fn insert_passkey(&self, new: NewPasskey<'_>) -> Result<PasskeyRow, DbError> {
        let id = new_id("pky");
        let now = now_ms();
        sqlx::query(
            "INSERT INTO passkeys (id, user_id, credential_id, public_key, sign_state, transports,
                 name, created_at_ms)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(id.as_str())
        .bind(new.user_id)
        .bind(new.credential_id)
        .bind(new.public_key)
        .bind(new.sign_state)
        .bind(new.transports)
        .bind(new.name)
        .bind(now)
        .execute(&self.pool)
        .await
        .map_err(map_unique)?;
        Ok(PasskeyRow {
            id,
            user_id: new.user_id.to_string(),
            credential_id: new.credential_id.to_string(),
            public_key: new.public_key.to_string(),
            sign_state: new.sign_state.to_string(),
            transports: new.transports,
            name: new.name.to_string(),
            created_at_ms: now,
            last_used_at_ms: None,
        })
    }

    /// An account's passkeys, oldest first. Registration caps how many there can be.
    pub async fn passkeys_of(&self, user_id: &str) -> Result<Vec<PasskeyRow>, DbError> {
        Ok(sqlx::query_as::<_, PasskeyRow>(sqlx::AssertSqlSafe(format!(
            "{COLUMNS} WHERE user_id = $1 ORDER BY id"
        )))
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?)
    }

    /// The passkey with this credential ID, in hex.
    pub async fn passkey_by_credential(
        &self,
        credential_id: &str,
    ) -> Result<Option<PasskeyRow>, DbError> {
        Ok(sqlx::query_as::<_, PasskeyRow>(sqlx::AssertSqlSafe(format!(
            "{COLUMNS} WHERE credential_id = $1"
        )))
        .bind(credential_id)
        .fetch_optional(&self.pool)
        .await?)
    }

    /// Records a sign-in with a passkey: its new counter and flags, and when. Only if its state is
    /// still `old_state`, so of two sign-ins racing with one counter value, only one counts. Returns
    /// whether it was recorded.
    pub async fn record_passkey_use(
        &self,
        id: &str,
        old_state: &str,
        new_state: &str,
        at_ms: i64,
    ) -> Result<bool, DbError> {
        let done = sqlx::query(
            "UPDATE passkeys SET sign_state = $1, last_used_at_ms = $2
             WHERE id = $3 AND sign_state = $4",
        )
        .bind(new_state)
        .bind(at_ms)
        .bind(id)
        .bind(old_state)
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected() == 1)
    }

    /// Removes one of an account's passkeys, unless the account would be left with no way to sign
    /// in: no password and no other passkey.
    ///
    /// The account's own row is written first, which locks it until the end (a row lock in Postgres,
    /// the database in SQLite), so two removals racing for an account's last two passkeys can't both
    /// see the other one still there.
    pub async fn remove_passkey_keeping_a_sign_in(
        &self,
        user_id: &str,
        id: &str,
    ) -> Result<PasskeyRemoval, DbError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("UPDATE users SET disabled_at_ms = disabled_at_ms WHERE id = $1")
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
        let found: Option<String> =
            sqlx::query_scalar("SELECT id FROM passkeys WHERE id = $1 AND user_id = $2")
                .bind(id)
                .bind(user_id)
                .fetch_optional(&mut *tx)
                .await?;
        if found.is_none() {
            return Ok(PasskeyRemoval::NotFound);
        }
        let has_password: Option<i64> =
            sqlx::query_scalar("SELECT 1 FROM users WHERE id = $1 AND password_hash IS NOT NULL")
                .bind(user_id)
                .fetch_optional(&mut *tx)
                .await?;
        let others: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM passkeys WHERE user_id = $1 AND id <> $2")
                .bind(user_id)
                .bind(id)
                .fetch_one(&mut *tx)
                .await?;
        if has_password.is_none() && others == 0 {
            return Ok(PasskeyRemoval::LastSignInMethod);
        }
        sqlx::query("DELETE FROM passkeys WHERE id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(PasskeyRemoval::Removed)
    }
}
