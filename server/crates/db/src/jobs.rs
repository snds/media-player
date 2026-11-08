use crate::{Db, DbError, new_id, now_ms};

pub(crate) const JOB_COLUMNS: &str = "id, kind, priority, state, payload_json, result_json, error_code, \
     attempts, max_attempts, run_after_ms, dedup_key, created_at_ms, started_at_ms, finished_at_ms";

/// One row of the `jobs` table.
#[derive(Debug, Clone, sqlx::FromRow)]
#[allow(missing_docs)]
pub struct JobRow {
    pub id: String,
    pub kind: String,
    pub priority: i64,
    pub state: String,
    pub payload_json: String,
    pub result_json: Option<String>,
    pub error_code: Option<String>,
    pub attempts: i64,
    pub max_attempts: i64,
    pub run_after_ms: i64,
    pub dedup_key: Option<String>,
    pub created_at_ms: i64,
    pub started_at_ms: Option<i64>,
    pub finished_at_ms: Option<i64>,
}

/// What is needed to enqueue a job.
#[derive(Debug, Clone)]
#[allow(missing_docs)]
pub struct NewJob {
    pub kind: String,
    pub priority: i64,
    pub payload_json: String,
    pub max_attempts: i64,
    pub dedup_key: Option<String>,
}

impl Db {
    /// Adds a job. If an active job has the same `dedup_key`, returns that job instead.
    pub async fn insert_job(&self, job: NewJob) -> Result<JobRow, DbError> {
        let now = now_ms();
        let inserted = sqlx::query_as::<_, JobRow>(sqlx::AssertSqlSafe(format!(
            "INSERT INTO jobs (id, kind, priority, state, payload_json, attempts, max_attempts,
                               run_after_ms, dedup_key, created_at_ms)
             VALUES ($1, $2, $3, 'queued', $4, 0, $5, $6, $7, $8)
             ON CONFLICT DO NOTHING
             RETURNING {JOB_COLUMNS}"
        )))
        .bind(new_id("job"))
        .bind(job.kind)
        .bind(job.priority)
        .bind(job.payload_json)
        .bind(job.max_attempts)
        .bind(now)
        .bind(job.dedup_key.clone())
        .bind(now)
        .fetch_optional(&self.pool)
        .await?;
        if let Some(row) = inserted {
            return Ok(row);
        }
        let row = sqlx::query_as::<_, JobRow>(sqlx::AssertSqlSafe(format!(
            "SELECT {JOB_COLUMNS} FROM jobs
             WHERE dedup_key = $1 AND state IN ('queued', 'running')"
        )))
        .bind(job.dedup_key)
        .fetch_one(&self.pool)
        .await?;
        Ok(row)
    }

    /// One job by ID.
    pub async fn job(&self, id: &str) -> Result<Option<JobRow>, DbError> {
        Ok(sqlx::query_as::<_, JobRow>(sqlx::AssertSqlSafe(format!(
            "SELECT {JOB_COLUMNS} FROM jobs WHERE id = $1"
        )))
        .bind(id)
        .fetch_optional(&self.pool)
        .await?)
    }

    /// Takes the most urgent runnable job and marks it running, counting the attempt.
    ///
    /// The repeated `state` check keeps this safe on Postgres, where two claimers can pick the
    /// same row: the second re-checks it after the first commits and updates nothing.
    pub async fn claim_next_job(&self) -> Result<Option<JobRow>, DbError> {
        let now = now_ms();
        Ok(sqlx::query_as::<_, JobRow>(sqlx::AssertSqlSafe(format!(
            "UPDATE jobs
             SET state = 'running', attempts = attempts + 1, started_at_ms = $1
             WHERE state = 'queued' AND id = (
                 SELECT id FROM jobs
                 WHERE state = 'queued' AND run_after_ms <= $2
                 ORDER BY priority ASC, created_at_ms ASC, id ASC
                 LIMIT 1
             )
             RETURNING {JOB_COLUMNS}"
        )))
        .bind(now)
        .bind(now)
        .fetch_optional(&self.pool)
        .await?)
    }

    /// The priority of the most urgent runnable job, if any is waiting.
    pub async fn next_queued_priority(&self) -> Result<Option<i64>, DbError> {
        Ok(sqlx::query_scalar::<_, i64>(
            "SELECT priority FROM jobs
             WHERE state = 'queued' AND run_after_ms <= $1
             ORDER BY priority ASC LIMIT 1",
        )
        .bind(now_ms())
        .fetch_optional(&self.pool)
        .await?)
    }

    /// Marks a running job as finished successfully.
    pub async fn complete_job(&self, id: &str, result_json: Option<String>) -> Result<(), DbError> {
        sqlx::query(
            "UPDATE jobs SET state = 'succeeded', result_json = $1, error_code = NULL,
                             finished_at_ms = $2
             WHERE id = $3",
        )
        .bind(result_json)
        .bind(now_ms())
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Marks a job as failed for good.
    pub async fn fail_job(&self, id: &str, error_code: &str) -> Result<(), DbError> {
        sqlx::query(
            "UPDATE jobs SET state = 'failed', error_code = $1, finished_at_ms = $2 WHERE id = $3",
        )
        .bind(error_code)
        .bind(now_ms())
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Puts a job back in the queue after a failure, to run no earlier than `run_after_ms`.
    pub async fn retry_job(
        &self,
        id: &str,
        error_code: &str,
        run_after_ms: i64,
    ) -> Result<(), DbError> {
        sqlx::query(
            "UPDATE jobs SET state = 'queued', error_code = $1, run_after_ms = $2 WHERE id = $3",
        )
        .bind(error_code)
        .bind(run_after_ms)
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Puts a job back in the queue because it gave way. This doesn't count as an attempt.
    pub async fn yield_job(&self, id: &str) -> Result<(), DbError> {
        sqlx::query("UPDATE jobs SET state = 'queued', attempts = attempts - 1 WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Recovers jobs left `running` by a previous process. Call once at startup, before any
    /// worker runs. Jobs out of attempts fail with `crash_error_code`; the rest are re-queued.
    /// Returns `(requeued, failed)`.
    pub async fn recover_running_jobs(
        &self,
        crash_error_code: &str,
    ) -> Result<(u64, u64), DbError> {
        let mut tx = self.pool.begin().await?;
        let failed = sqlx::query(
            "UPDATE jobs SET state = 'failed', error_code = $1, finished_at_ms = $2
             WHERE state = 'running' AND attempts >= max_attempts",
        )
        .bind(crash_error_code)
        .bind(now_ms())
        .execute(&mut *tx)
        .await?
        .rows_affected();
        let requeued = sqlx::query(
            "UPDATE jobs SET state = 'queued', run_after_ms = $1 WHERE state = 'running'",
        )
        .bind(now_ms())
        .execute(&mut *tx)
        .await?
        .rows_affected();
        tx.commit().await?;
        Ok((requeued, failed))
    }
}
