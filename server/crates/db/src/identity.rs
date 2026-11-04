use crate::{Db, DbError, now_ms};

impl Db {
    /// Returns this server's stable ID, creating it on first run.
    ///
    /// The ID is fully random with no timestamp or owner data, because it will be public in
    /// certificate logs (threat model RA-2).
    pub async fn server_id(&self) -> Result<String, DbError> {
        let mut bytes = [0u8; 16];
        getrandom::fill(&mut bytes).map_err(|e| {
            DbError::Sqlx(sqlx::Error::Protocol(format!("no system randomness: {e}")))
        })?;
        let candidate = format!(
            "srv_{}",
            ulid::Ulid(u128::from_be_bytes(bytes))
                .to_string()
                .to_lowercase()
        );
        sqlx::query(
            "INSERT INTO server_identity (singleton, server_id, created_at_ms)
             VALUES (1, $1, $2) ON CONFLICT (singleton) DO NOTHING",
        )
        .bind(candidate)
        .bind(now_ms())
        .execute(&self.pool)
        .await?;
        let id: String =
            sqlx::query_scalar("SELECT server_id FROM server_identity WHERE singleton = 1")
                .fetch_one(&self.pool)
                .await?;
        Ok(id)
    }
}
