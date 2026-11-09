//! Scoped tokens for scripts, tools and plugins (SRV-221). Nothing here sees a real token, only its
//! hash. What a scope allows is decided in `mp-auth`, not here.

use crate::tokens::SessionRow;
use crate::{Db, DbError, map_unique, new_id, now_ms};

/// A scoped token to store.
#[derive(Debug, Clone)]
#[allow(missing_docs)]
pub struct NewScopedToken {
    pub token_hash: String,
    pub name: String,
    /// Scope names joined by single spaces.
    pub scopes: String,
    pub user_id: String,
    pub profile_id: String,
    pub expires_at_ms: i64,
}

/// One row of the `scoped_tokens` table, without its hash.
#[derive(Debug, Clone, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct ScopedTokenRow {
    pub id: String,
    pub name: String,
    /// Scope names joined by single spaces.
    pub scopes: String,
    pub user_id: String,
    pub profile_id: String,
    pub created_at_ms: i64,
    pub expires_at_ms: i64,
    pub last_used_at_ms: Option<i64>,
    pub revoked_at_ms: Option<i64>,
}

/// What a scoped token resolves to: the token, and everything a policy check needs about its account
/// and profile, looked up afresh on every request.
#[derive(Debug, Clone, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct ScopedSessionRow {
    pub token_id: String,
    pub scopes: String,
    pub expires_at_ms: i64,
    pub last_used_at_ms: Option<i64>,
    pub revoked_at_ms: Option<i64>,
    pub user_id: String,
    pub role: String,
    pub user_disabled_at_ms: Option<i64>,
    pub profile_id: String,
    pub profile_sync_id: i64,
    pub is_child: i64,
    pub rating_ceiling_age: Option<i64>,
    pub all_libraries: i64,
    pub time_windows: Option<String>,
}

impl ScopedSessionRow {
    /// The same facts in the shape a device's token gives, so one function turns both into a caller.
    /// The token stands where a device would: its ID is the "device", it's never a password check,
    /// and `kind` is `scoped`.
    pub fn as_session(&self) -> SessionRow {
        SessionRow {
            kind: "scoped".to_owned(),
            expires_at_ms: self.expires_at_ms,
            used_at_ms: None,
            device_id: self.token_id.clone(),
            device_scope: "full".to_owned(),
            device_revoked_at_ms: self.revoked_at_ms,
            fresh_auth_at_ms: None,
            last_seen_at_ms: self.last_used_at_ms.unwrap_or(0),
            user_id: self.user_id.clone(),
            role: self.role.clone(),
            user_disabled_at_ms: self.user_disabled_at_ms,
            profile_id: self.profile_id.clone(),
            profile_sync_id: self.profile_sync_id,
            is_child: self.is_child,
            rating_ceiling_age: self.rating_ceiling_age,
            all_libraries: self.all_libraries,
            time_windows: self.time_windows.clone(),
        }
    }
}

const COLUMNS: &str = "SELECT id, name, scopes, user_id, profile_id, created_at_ms, expires_at_ms, \
     last_used_at_ms, revoked_at_ms FROM scoped_tokens";

impl Db {
    /// Stores a new scoped token's hash. Returns its row.
    pub async fn create_scoped_token(
        &self,
        token: &NewScopedToken,
    ) -> Result<ScopedTokenRow, DbError> {
        let row = ScopedTokenRow {
            id: new_id("stk"),
            name: token.name.clone(),
            scopes: token.scopes.clone(),
            user_id: token.user_id.clone(),
            profile_id: token.profile_id.clone(),
            created_at_ms: now_ms(),
            expires_at_ms: token.expires_at_ms,
            last_used_at_ms: None,
            revoked_at_ms: None,
        };
        sqlx::query(
            "INSERT INTO scoped_tokens (id, token_hash, name, scopes, user_id, profile_id,
                 created_at_ms, expires_at_ms)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(row.id.as_str())
        .bind(token.token_hash.as_str())
        .bind(row.name.as_str())
        .bind(row.scopes.as_str())
        .bind(row.user_id.as_str())
        .bind(row.profile_id.as_str())
        .bind(row.created_at_ms)
        .bind(row.expires_at_ms)
        .execute(&self.pool)
        .await
        .map_err(map_unique)?;
        Ok(row)
    }

    /// Looks up a scoped token by its hash, with its account and profile.
    pub async fn session_for_scoped_token(
        &self,
        hash: &str,
    ) -> Result<Option<ScopedSessionRow>, DbError> {
        Ok(sqlx::query_as::<_, ScopedSessionRow>(
            "SELECT t.id AS token_id, t.scopes, t.expires_at_ms, t.last_used_at_ms, t.revoked_at_ms,
                    u.id AS user_id, u.role, u.disabled_at_ms AS user_disabled_at_ms,
                    p.id AS profile_id, p.sync_id AS profile_sync_id, p.is_child,
                    p.rating_ceiling_age, p.all_libraries, p.time_windows
             FROM scoped_tokens t
             JOIN users u ON u.id = t.user_id
             JOIN profiles p ON p.id = t.profile_id AND p.user_id = t.user_id
             WHERE t.token_hash = $1",
        )
        .bind(hash)
        .fetch_optional(&self.pool)
        .await?)
    }

    /// One scoped token by ID.
    pub async fn scoped_token(&self, id: &str) -> Result<Option<ScopedTokenRow>, DbError> {
        Ok(
            sqlx::query_as::<_, ScopedTokenRow>(sqlx::AssertSqlSafe(format!(
                "{COLUMNS} WHERE id = $1"
            )))
            .bind(id)
            .fetch_optional(&self.pool)
            .await?,
        )
    }

    /// One page of one account's scoped tokens, in ID order, revoked and expired ones too.
    pub async fn scoped_tokens_page(
        &self,
        user_id: &str,
        after: Option<&str>,
        limit: i64,
    ) -> Result<Vec<ScopedTokenRow>, DbError> {
        Ok(
            sqlx::query_as::<_, ScopedTokenRow>(sqlx::AssertSqlSafe(format!(
                "{COLUMNS} WHERE user_id = $1 AND id > $2 ORDER BY id ASC LIMIT $3"
            )))
            .bind(user_id)
            .bind(after.unwrap_or(""))
            .bind(limit)
            .fetch_all(&self.pool)
            .await?,
        )
    }

    /// Revokes a scoped token. It fails at its next use. Returns false if it was already revoked or
    /// doesn't exist.
    pub async fn revoke_scoped_token(&self, id: &str) -> Result<bool, DbError> {
        Ok(sqlx::query(
            "UPDATE scoped_tokens SET revoked_at_ms = $1 WHERE id = $2 AND revoked_at_ms IS NULL",
        )
        .bind(now_ms())
        .bind(id)
        .execute(&self.pool)
        .await?
        .rows_affected()
            == 1)
    }

    /// Records that a scoped token was used, at most about once a minute, so that reads stay reads.
    pub async fn touch_scoped_token(&self, id: &str, now: i64) -> Result<(), DbError> {
        sqlx::query(
            "UPDATE scoped_tokens SET last_used_at_ms = $1
             WHERE id = $2 AND (last_used_at_ms IS NULL OR last_used_at_ms < $3)",
        )
        .bind(now)
        .bind(id)
        .bind(now - 60_000)
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
