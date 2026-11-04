//! Durable background job queue with priorities (SRV-015).
//!
//! Jobs live in the database, so they survive a restart or crash. The [`Runner`] claims the most
//! urgent runnable job when a worker is free. When every worker is busy and a more urgent job is
//! waiting, it asks the least urgent running job to give way.
//!
//! Pre-emption is cooperative: a handler checks [`JobContext::stop_requested`] between units of
//! work and returns [`JobError::Yielded`]. It isn't killed, so a unit in progress finishes first.
//! Handlers must therefore be safe to run again from the start. Jobs run at least once.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use mp_db::{Db, DbError, JobRow, NewJob, now_ms};
use tokio::sync::Notify;
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;

/// Job urgency. Lower runs first, and a more urgent job pre-empts a less urgent one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority {
    /// Something a viewer is waiting on right now.
    Playback,
    /// Something an admin asked for and is watching.
    Interactive,
    /// Library scans.
    Scan,
    /// Background work nobody is waiting for.
    Low,
}

impl Priority {
    /// The value stored in the database. Gaps leave room for new levels.
    pub fn rank(self) -> i64 {
        match self {
            Priority::Playback => 0,
            Priority::Interactive => 10,
            Priority::Scan => 50,
            Priority::Low => 90,
        }
    }
}

/// Error code for a job that was running each time the server crashed, until out of attempts.
pub const CRASHED_CODE: &str = "JOB.CRASHED";
/// Error code for a job kind with no registered handler.
pub const UNKNOWN_KIND_CODE: &str = "JOB.UNKNOWN_KIND";
/// Error code for a handler that panicked.
pub const PANICKED_CODE: &str = "JOB.PANICKED";

/// How a handler ended, other than success.
#[derive(Debug, thiserror::Error)]
pub enum JobError {
    /// The handler gave way because [`JobContext::stop_requested`] fired. It isn't a failure and
    /// doesn't use up an attempt.
    #[error("job gave way")]
    Yielded,
    /// Worth trying again later, if attempts remain.
    #[error("job failed and may be retried: {0}")]
    Retryable(String),
    /// Trying again won't help. The code is stored on the job. It must hold no paths or names.
    #[error("job failed: {0}")]
    Permanent(String),
}

/// What a handler gets to see of the runner.
#[derive(Clone)]
pub struct JobContext {
    stop: CancellationToken,
}

impl JobContext {
    /// A context not attached to any runner, for calling a handler directly in tests.
    pub fn detached(stop: CancellationToken) -> Self {
        Self { stop }
    }

    /// True once the job should give way, because of a more urgent job or shutdown.
    pub fn stop_requested(&self) -> bool {
        self.stop.is_cancelled()
    }

    /// The token behind [`Self::stop_requested`], for waiting on it.
    pub fn stop_token(&self) -> CancellationToken {
        self.stop.clone()
    }
}

/// Code that performs one kind of job.
#[async_trait::async_trait]
pub trait JobHandler: Send + Sync {
    /// Does the work. On success, returns optional JSON stored as the job's result.
    async fn run(&self, job: &JobRow, ctx: &JobContext) -> Result<Option<String>, JobError>;
}

/// A handle for adding jobs and reading them back.
#[derive(Clone)]
pub struct Queue {
    db: Db,
    wake: Arc<Notify>,
}

impl Queue {
    /// Wraps a database.
    pub fn new(db: Db) -> Self {
        Self {
            db,
            wake: Arc::new(Notify::new()),
        }
    }

    /// Re-queues whatever the previous process left running. Call once at startup, before
    /// starting a [`Runner`]. Returns `(requeued, failed)`.
    pub async fn recover(&self) -> Result<(u64, u64), DbError> {
        self.db.recover_running_jobs(CRASHED_CODE).await
    }

    /// Adds a job. With a `dedup_key` already active, returns the existing job.
    pub async fn enqueue(
        &self,
        kind: &str,
        priority: Priority,
        payload: serde_json::Value,
        dedup_key: Option<String>,
    ) -> Result<JobRow, DbError> {
        let row = self
            .db
            .insert_job(NewJob {
                kind: kind.to_string(),
                priority: priority.rank(),
                payload_json: payload.to_string(),
                max_attempts: 3,
                dedup_key,
            })
            .await?;
        self.wake.notify_one();
        Ok(row)
    }

    /// One job by ID.
    pub async fn get(&self, id: &str) -> Result<Option<JobRow>, DbError> {
        self.db.job(id).await
    }
}

/// Runs jobs from a [`Queue`].
pub struct Runner {
    queue: Queue,
    handlers: HashMap<String, Arc<dyn JobHandler>>,
    workers: usize,
    poll_every: Duration,
    retry_base: Duration,
    shutdown_grace: Duration,
}

struct Running {
    priority: i64,
    stop: CancellationToken,
}

impl Runner {
    /// A runner with `workers` slots and no handlers yet.
    pub fn new(queue: Queue, workers: usize) -> Self {
        Self {
            queue,
            handlers: HashMap::new(),
            workers: workers.max(1),
            poll_every: Duration::from_secs(1),
            retry_base: Duration::from_secs(5),
            shutdown_grace: Duration::from_secs(10),
        }
    }

    /// Registers the handler for one job kind.
    pub fn handler(mut self, kind: &str, handler: Arc<dyn JobHandler>) -> Self {
        self.handlers.insert(kind.to_string(), handler);
        self
    }

    /// Overrides timings. Tests use this so they don't wait on real backoff.
    pub fn timings(mut self, poll_every: Duration, retry_base: Duration, grace: Duration) -> Self {
        self.poll_every = poll_every;
        self.retry_base = retry_base;
        self.shutdown_grace = grace;
        self
    }

    /// Runs until `shutdown` fires, then asks running jobs to give way and waits a grace period.
    /// A job that outlasts the grace period stays `running` and is recovered on the next start.
    pub async fn run(self, shutdown: CancellationToken) {
        let mut running: HashMap<String, Running> = HashMap::new();
        let mut tasks: JoinSet<(JobRow, Result<Option<String>, JobError>)> = JoinSet::new();
        while !shutdown.is_cancelled() {
            self.fill_slots(&mut running, &mut tasks).await;
            self.preempt_if_needed(&running).await;
            tokio::select! {
                Some(done) = tasks.join_next(), if !tasks.is_empty() => {
                    self.settle(done, &mut running).await;
                }
                () = self.queue.wake.notified() => {}
                () = tokio::time::sleep(self.poll_every) => {}
                () = shutdown.cancelled() => {}
            }
        }
        for job in running.values() {
            job.stop.cancel();
        }
        let drain = async {
            while let Some(done) = tasks.join_next().await {
                self.settle(done, &mut running).await;
            }
        };
        if tokio::time::timeout(self.shutdown_grace, drain)
            .await
            .is_err()
        {
            tracing::warn!(
                left_running = tasks.len(),
                "jobs outlasted the shutdown grace period"
            );
            tasks.abort_all();
        }
    }

    async fn fill_slots(
        &self,
        running: &mut HashMap<String, Running>,
        tasks: &mut JoinSet<(JobRow, Result<Option<String>, JobError>)>,
    ) {
        while running.len() < self.workers {
            match self.queue.db.claim_next_job().await {
                Ok(Some(job)) => {
                    let stop = CancellationToken::new();
                    running.insert(
                        job.id.clone(),
                        Running {
                            priority: job.priority,
                            stop: stop.clone(),
                        },
                    );
                    tracing::info!(job_id = %job.id, kind = %job.kind, attempt = job.attempts, "job started");
                    let handler = self.handlers.get(&job.kind).cloned();
                    tasks.spawn(run_one(job, handler, JobContext { stop }));
                }
                Ok(None) => break,
                Err(error) => {
                    tracing::error!(%error, "could not claim a job");
                    break;
                }
            }
        }
    }

    async fn preempt_if_needed(&self, running: &HashMap<String, Running>) {
        if running.len() < self.workers {
            return;
        }
        let waiting = match self.queue.db.next_queued_priority().await {
            Ok(Some(priority)) => priority,
            Ok(None) => return,
            Err(error) => {
                tracing::error!(%error, "could not check the job queue");
                return;
            }
        };
        let victim = running
            .iter()
            .filter(|(_, r)| r.priority > waiting && !r.stop.is_cancelled())
            .max_by_key(|(_, r)| r.priority);
        if let Some((id, job)) = victim {
            tracing::info!(job_id = %id, "asking job to give way to a more urgent one");
            job.stop.cancel();
        }
    }

    async fn settle(
        &self,
        done: Result<(JobRow, Result<Option<String>, JobError>), tokio::task::JoinError>,
        running: &mut HashMap<String, Running>,
    ) {
        let Ok((job, outcome)) = done else {
            // Tasks catch handler panics, so this is only an abort during shutdown.
            return;
        };
        running.remove(&job.id);
        let db = &self.queue.db;
        let stored = match outcome {
            Ok(result) => {
                tracing::info!(job_id = %job.id, "job succeeded");
                db.complete_job(&job.id, result).await
            }
            Err(JobError::Yielded) => {
                tracing::info!(job_id = %job.id, "job gave way");
                db.yield_job(&job.id).await
            }
            Err(JobError::Retryable(code)) if job.attempts < job.max_attempts => {
                let factor = 1u32 << (job.attempts.clamp(1, 16) - 1) as u32;
                let delay = self.retry_base.saturating_mul(factor);
                tracing::warn!(job_id = %job.id, code = %code, attempt = job.attempts, "job will retry");
                db.retry_job(&job.id, &code, now_ms() + delay.as_millis() as i64)
                    .await
            }
            Err(JobError::Retryable(code)) | Err(JobError::Permanent(code)) => {
                tracing::error!(job_id = %job.id, code = %code, "job failed");
                db.fail_job(&job.id, &code).await
            }
        };
        if let Err(error) = stored {
            tracing::error!(job_id = %job.id, %error, "could not store a job's outcome");
        }
    }
}

async fn run_one(
    job: JobRow,
    handler: Option<Arc<dyn JobHandler>>,
    ctx: JobContext,
) -> (JobRow, Result<Option<String>, JobError>) {
    let Some(handler) = handler else {
        return (job, Err(JobError::Permanent(UNKNOWN_KIND_CODE.to_string())));
    };
    // A nested task turns a handler panic into an error, so one bad job can't take the runner.
    let for_task = job.clone();
    let task = tokio::spawn(async move { handler.run(&for_task, &ctx).await });
    let outcome = task
        .await
        .unwrap_or_else(|_| Err(JobError::Permanent(PANICKED_CODE.to_string())));
    (job, outcome)
}
