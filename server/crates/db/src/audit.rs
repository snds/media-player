//! The audit log: who did what, and when. Details must never hold a secret.

use crate::{Db, DbError, new_id, now_ms};

/// One row of the `audit_events` table.
#[derive(Debug, Clone, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct AuditRow {
    pub id: String,
    pub at_ms: i64,
    pub actor_user_id: Option<String>,
    pub actor_device_id: Option<String>,
    pub action: String,
    pub target_id: Option<String>,
    pub detail_json: String,
}

/// An event to record.
#[derive(Debug, Clone, Default)]
#[allow(missing_docs)]
pub struct NewAudit<'a> {
    pub actor_user_id: Option<&'a str>,
    pub actor_device_id: Option<&'a str>,
    pub action: &'a str,
    pub target_id: Option<&'a str>,
    pub detail_json: Option<String>,
}

impl Db {
    /// Records an event.
    pub async fn audit(&self, event: NewAudit<'_>) -> Result<(), DbError> {
        sqlx::query(
            "INSERT INTO audit_events (id, at_ms, actor_user_id, actor_device_id, action,
                 target_id, detail_json)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(new_id("aud"))
        .bind(now_ms())
        .bind(event.actor_user_id)
        .bind(event.actor_device_id)
        .bind(event.action)
        .bind(event.target_id)
        .bind(event.detail_json.as_deref().unwrap_or("{}"))
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// One page of events, newest first, starting before `before`.
    pub async fn audit_page(
        &self,
        before: Option<&str>,
        limit: i64,
    ) -> Result<Vec<AuditRow>, DbError> {
        const COLUMNS: &str = "SELECT id, at_ms, actor_user_id, actor_device_id, action, target_id, \
             detail_json FROM audit_events";
        Ok(match before {
            Some(before) => {
                sqlx::query_as::<_, AuditRow>(sqlx::AssertSqlSafe(format!(
                    "{COLUMNS} WHERE id < $1 ORDER BY id DESC LIMIT $2"
                )))
                .bind(before)
                .bind(limit)
                .fetch_all(&self.pool)
                .await?
            }
            None => {
                sqlx::query_as::<_, AuditRow>(sqlx::AssertSqlSafe(format!(
                    "{COLUMNS} ORDER BY id DESC LIMIT $1"
                )))
                .bind(limit)
                .fetch_all(&self.pool)
                .await?
            }
        })
    }
}
