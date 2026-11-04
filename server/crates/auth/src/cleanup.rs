//! Periodic removal of expired sign-in records.

use async_trait::async_trait;
use mp_db::JobRow;
use mp_jobs::{JobContext, JobError, JobHandler};

use crate::service::Auth;

/// The job kind.
pub const CLEANUP_JOB_KIND: &str = "auth.cleanup";

/// Runs [`Auth::cleanup`] from the queue.
pub struct CleanupJobHandler {
    auth: Auth,
}

impl CleanupJobHandler {
    /// Wraps the sign-in operations.
    pub fn new(auth: Auth) -> Self {
        Self { auth }
    }
}

#[async_trait]
impl JobHandler for CleanupJobHandler {
    async fn run(&self, _job: &JobRow, _ctx: &JobContext) -> Result<Option<String>, JobError> {
        let removed = self
            .auth
            .cleanup()
            .await
            .map_err(|_| JobError::Retryable("AUTH.CLEANUP_FAILED".to_string()))?;
        Ok(Some(serde_json::json!({"removed": removed}).to_string()))
    }
}
