use crate::{Db, DbError, now_ms};

impl Db {
    /// All settings changed through the admin API, as `(key, JSON text)`.
    pub async fn config_overrides(&self) -> Result<Vec<(String, String)>, DbError> {
        Ok(sqlx::query_as::<_, (String, String)>(
            "SELECT setting_key, value_json FROM config_overrides ORDER BY setting_key",
        )
        .fetch_all(&self.pool)
        .await?)
    }

    /// Applies a set of override changes in one transaction. `None` removes an override.
    pub async fn apply_config_overrides(
        &self,
        changes: &[(String, Option<String>)],
    ) -> Result<(), DbError> {
        let mut tx = self.pool.begin().await?;
        for (key, value) in changes {
            match value {
                Some(json) => {
                    sqlx::query(
                        "INSERT INTO config_overrides (setting_key, value_json, updated_at_ms)
                         VALUES ($1, $2, $3)
                         ON CONFLICT (setting_key)
                         DO UPDATE SET value_json = excluded.value_json,
                                       updated_at_ms = excluded.updated_at_ms",
                    )
                    .bind(key.as_str())
                    .bind(json.as_str())
                    .bind(now_ms())
                    .execute(&mut *tx)
                    .await?;
                }
                None => {
                    sqlx::query("DELETE FROM config_overrides WHERE setting_key = $1")
                        .bind(key.as_str())
                        .execute(&mut *tx)
                        .await?;
                }
            }
        }
        tx.commit().await?;
        Ok(())
    }
}
