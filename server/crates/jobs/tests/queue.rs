//! Queue behaviour, including a real process crash.
//!
//! `crash_child` re-runs this test binary as a separate process that dies with `abort()` in the
//! middle of a job, so nothing gets to clean up. The parent then recovers from the same database.

use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mp_db::{Db, JobRow};
use mp_jobs::{JobContext, JobError, JobHandler, Priority, Queue, Runner};
use tokio_util::sync::CancellationToken;

const CHILD_ENV: &str = "MP_JOBS_CRASH_CHILD_DB";

async fn open(url: &str) -> Db {
    let db = Db::connect(url, 4).await.unwrap();
    db.migrate().await.unwrap();
    db
}

fn url(dir: &tempfile::TempDir) -> String {
    format!("sqlite://{}/jobs.db?mode=rwc", dir.path().display())
}

fn fast(runner: Runner) -> Runner {
    runner.timings(
        Duration::from_millis(10),
        Duration::from_millis(10),
        Duration::from_secs(2),
    )
}

async fn wait_state(queue: &Queue, id: &str, state: &str) -> JobRow {
    let start = Instant::now();
    loop {
        let job = queue.get(id).await.unwrap().unwrap();
        if job.state == state {
            return job;
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "job stuck in {}",
            job.state
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

/// Records the order jobs ran in.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<String>>>);
impl Log {
    fn push(&self, s: &str) {
        self.0.lock().unwrap().push(s.to_string());
    }
    fn get(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }
}

struct Record(Log);
#[async_trait::async_trait]
impl JobHandler for Record {
    async fn run(&self, job: &JobRow, _: &JobContext) -> Result<Option<String>, JobError> {
        self.0.push(&job.kind);
        Ok(Some("{\"done\":true}".into()))
    }
}

#[tokio::test]
async fn jobs_run_most_urgent_first() {
    let dir = tempfile::tempdir().unwrap();
    let queue = Queue::new(open(&url(&dir)).await);
    let log = Log::default();
    let handler = Arc::new(Record(log.clone()));
    // Queued before the runner starts, least urgent first, so only priority can order them.
    let mut last = None;
    for (kind, p) in [
        ("low", Priority::Low),
        ("scan", Priority::Scan),
        ("play", Priority::Playback),
        ("admin", Priority::Interactive),
    ] {
        last = Some(
            queue
                .enqueue(kind, p, serde_json::json!({}), None)
                .await
                .unwrap(),
        );
    }
    let runner = ["low", "scan", "play", "admin"]
        .iter()
        .fold(fast(Runner::new(queue.clone(), 1)), |r, k| {
            r.handler(k, handler.clone())
        });
    let stop = CancellationToken::new();
    let task = tokio::spawn(runner.run(stop.clone()));
    wait_state(&queue, &last.unwrap().id, "succeeded").await;
    while log.get().len() < 4 {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    stop.cancel();
    task.await.unwrap();
    assert_eq!(log.get(), ["play", "admin", "scan", "low"]);
}

/// Works in small steps until told to give way, like a scan.
struct Cooperative {
    log: Log,
    runs: AtomicUsize,
    started: tokio::sync::Notify,
}
#[async_trait::async_trait]
impl JobHandler for Cooperative {
    async fn run(&self, _: &JobRow, ctx: &JobContext) -> Result<Option<String>, JobError> {
        let run = self.runs.fetch_add(1, Ordering::SeqCst);
        self.log.push(&format!("scan-run-{run}"));
        self.started.notify_one();
        if run > 0 {
            return Ok(None);
        }
        loop {
            if ctx.stop_requested() {
                self.log.push("scan-yielded");
                return Err(JobError::Yielded);
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    }
}

#[tokio::test]
async fn playback_job_pre_empts_a_running_scan_which_resumes_after() {
    let dir = tempfile::tempdir().unwrap();
    let queue = Queue::new(open(&url(&dir)).await);
    let log = Log::default();
    let scan_handler = Arc::new(Cooperative {
        log: log.clone(),
        runs: AtomicUsize::new(0),
        started: tokio::sync::Notify::new(),
    });
    let runner = fast(Runner::new(queue.clone(), 1))
        .handler("scan", scan_handler.clone())
        .handler("play", Arc::new(Record(log.clone())));
    let stop = CancellationToken::new();
    let task = tokio::spawn(runner.run(stop.clone()));

    let scan = queue
        .enqueue("scan", Priority::Scan, serde_json::json!({}), None)
        .await
        .unwrap();
    scan_handler.started.notified().await;

    let begin = Instant::now();
    let play = queue
        .enqueue("play", Priority::Playback, serde_json::json!({}), None)
        .await
        .unwrap();
    wait_state(&queue, &play.id, "succeeded").await;
    assert!(
        begin.elapsed() < Duration::from_secs(2),
        "took {:?}",
        begin.elapsed()
    );

    let finished = wait_state(&queue, &scan.id, "succeeded").await;
    assert_eq!(
        finished.attempts, 1,
        "giving way must not use up an attempt"
    );
    stop.cancel();
    task.await.unwrap();
    assert_eq!(
        log.get(),
        ["scan-run-0", "scan-yielded", "play", "scan-run-1"]
    );
}

#[tokio::test]
async fn equal_or_lower_priority_does_not_pre_empt() {
    let dir = tempfile::tempdir().unwrap();
    let queue = Queue::new(open(&url(&dir)).await);
    let log = Log::default();
    let scan_handler = Arc::new(Cooperative {
        log: log.clone(),
        runs: AtomicUsize::new(0),
        started: tokio::sync::Notify::new(),
    });
    let runner = fast(Runner::new(queue.clone(), 1)).handler("scan", scan_handler.clone());
    let stop = CancellationToken::new();
    let task = tokio::spawn(runner.run(stop.clone()));
    queue
        .enqueue("scan", Priority::Scan, serde_json::json!({}), None)
        .await
        .unwrap();
    scan_handler.started.notified().await;
    queue
        .enqueue("other", Priority::Scan, serde_json::json!({}), None)
        .await
        .unwrap();
    queue
        .enqueue("later", Priority::Low, serde_json::json!({}), None)
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert!(!log.get().contains(&"scan-yielded".to_string()));
    stop.cancel();
    task.await.unwrap();
}

struct FailTwice(AtomicUsize);
#[async_trait::async_trait]
impl JobHandler for FailTwice {
    async fn run(&self, _: &JobRow, _: &JobContext) -> Result<Option<String>, JobError> {
        if self.0.fetch_add(1, Ordering::SeqCst) < 2 {
            Err(JobError::Retryable("TEST.FLAKY".into()))
        } else {
            Ok(None)
        }
    }
}

struct Failing(JobErrorKind);
enum JobErrorKind {
    Retryable,
    Permanent,
    Panic,
}
#[async_trait::async_trait]
impl JobHandler for Failing {
    async fn run(&self, _: &JobRow, _: &JobContext) -> Result<Option<String>, JobError> {
        match self.0 {
            JobErrorKind::Retryable => Err(JobError::Retryable("TEST.ALWAYS".into())),
            JobErrorKind::Permanent => Err(JobError::Permanent("TEST.FINAL".into())),
            JobErrorKind::Panic => panic!("handler bug"),
        }
    }
}

#[tokio::test]
async fn failures_retry_then_stop_and_panics_do_not_kill_the_runner() {
    let dir = tempfile::tempdir().unwrap();
    let queue = Queue::new(open(&url(&dir)).await);
    let runner = fast(Runner::new(queue.clone(), 2))
        .handler("flaky", Arc::new(FailTwice(AtomicUsize::new(0))))
        .handler("retry", Arc::new(Failing(JobErrorKind::Retryable)))
        .handler("final", Arc::new(Failing(JobErrorKind::Permanent)))
        .handler("panic", Arc::new(Failing(JobErrorKind::Panic)));
    let stop = CancellationToken::new();
    let task = tokio::spawn(runner.run(stop.clone()));
    let mk = |k: &'static str| {
        let q = queue.clone();
        async move {
            q.enqueue(k, Priority::Low, serde_json::json!({}), None)
                .await
                .unwrap()
                .id
        }
    };
    let (flaky, retry, last, panics, unknown) = (
        mk("flaky").await,
        mk("retry").await,
        mk("final").await,
        mk("panic").await,
        mk("nope").await,
    );

    assert_eq!(wait_state(&queue, &flaky, "succeeded").await.attempts, 3);
    let job = wait_state(&queue, &retry, "failed").await;
    assert_eq!(
        (job.attempts, job.error_code.as_deref()),
        (3, Some("TEST.ALWAYS"))
    );
    let job = wait_state(&queue, &last, "failed").await;
    assert_eq!(
        (job.attempts, job.error_code.as_deref()),
        (1, Some("TEST.FINAL"))
    );
    let job = wait_state(&queue, &panics, "failed").await;
    assert_eq!(job.error_code.as_deref(), Some(mp_jobs::PANICKED_CODE));
    let job = wait_state(&queue, &unknown, "failed").await;
    assert_eq!(job.error_code.as_deref(), Some(mp_jobs::UNKNOWN_KIND_CODE));
    stop.cancel();
    task.await.unwrap();
}

#[tokio::test]
async fn orderly_shutdown_gives_way_and_keeps_the_job() {
    let dir = tempfile::tempdir().unwrap();
    let queue = Queue::new(open(&url(&dir)).await);
    let scan_handler = Arc::new(Cooperative {
        log: Log::default(),
        runs: AtomicUsize::new(0),
        started: tokio::sync::Notify::new(),
    });
    let runner = fast(Runner::new(queue.clone(), 1)).handler("scan", scan_handler.clone());
    let stop = CancellationToken::new();
    let task = tokio::spawn(runner.run(stop.clone()));
    let job = queue
        .enqueue("scan", Priority::Scan, serde_json::json!({}), None)
        .await
        .unwrap();
    scan_handler.started.notified().await;
    stop.cancel();
    task.await.unwrap();
    assert_eq!(queue.get(&job.id).await.unwrap().unwrap().state, "queued");
}

/// Handler in the child process: does the fast job, then dies inside the second one.
struct AbortProcess;
#[async_trait::async_trait]
impl JobHandler for AbortProcess {
    async fn run(&self, _: &JobRow, _: &JobContext) -> Result<Option<String>, JobError> {
        std::process::abort();
    }
}

/// Not a test on its own: it does nothing unless the crash test below starts it as a child.
#[tokio::test]
async fn crash_child() {
    let Ok(url) = std::env::var(CHILD_ENV) else {
        return;
    };
    let queue = Queue::new(open(&url).await);
    queue
        .enqueue("done", Priority::Playback, serde_json::json!({}), None)
        .await
        .unwrap();
    queue
        .enqueue("waiting", Priority::Low, serde_json::json!({}), None)
        .await
        .unwrap();
    queue
        .enqueue("crash", Priority::Scan, serde_json::json!({}), None)
        .await
        .unwrap();
    let runner = fast(Runner::new(queue, 1))
        .handler("done", Arc::new(Record(Log::default())))
        .handler("crash", Arc::new(AbortProcess));
    runner.run(CancellationToken::new()).await;
}

#[tokio::test]
async fn jobs_survive_a_real_process_crash() {
    let dir = tempfile::tempdir().unwrap();
    let url = url(&dir);
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "crash_child", "--nocapture", "--test-threads=1"])
        .env(CHILD_ENV, &url)
        .output()
        .unwrap();
    assert!(
        !status.status.success(),
        "the child should have died: {status:?}"
    );

    // What the crash left: one done, one mid-run, one never started.
    let db = open(&url).await;
    let queue = Queue::new(db.clone());
    let by_state = |state: &'static str| {
        let db = db.clone();
        async move { sqlx_rows(&db, state).await }
    };
    assert_eq!(by_state("succeeded").await, ["done"]);
    assert_eq!(by_state("running").await, ["crash"]);
    assert_eq!(by_state("queued").await, ["waiting"]);

    assert_eq!(queue.recover().await.unwrap(), (1, 0));
    assert_eq!(by_state("running").await, Vec::<String>::new());

    // A new runner finishes everything still owed, and doesn't repeat the finished job.
    let log = Log::default();
    let handler = Arc::new(Record(log.clone()));
    let runner = fast(Runner::new(queue.clone(), 1))
        .handler("done", handler.clone())
        .handler("crash", handler.clone())
        .handler("waiting", handler);
    let stop = CancellationToken::new();
    let task = tokio::spawn(runner.run(stop.clone()));
    let start = Instant::now();
    while by_state("succeeded").await.len() < 3 {
        assert!(start.elapsed() < Duration::from_secs(20));
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    stop.cancel();
    task.await.unwrap();
    assert_eq!(log.get(), ["crash", "waiting"]);
}

#[tokio::test]
async fn a_job_that_keeps_killing_the_server_is_eventually_given_up_on() {
    let dir = tempfile::tempdir().unwrap();
    let db = open(&url(&dir)).await;
    let queue = Queue::new(db.clone());
    let job = queue
        .enqueue("crash", Priority::Scan, serde_json::json!({}), None)
        .await
        .unwrap();
    for attempt in 1..=3 {
        assert_eq!(
            db.claim_next_job().await.unwrap().unwrap().attempts,
            attempt
        );
        queue.recover().await.unwrap();
    }
    let final_state = queue.get(&job.id).await.unwrap().unwrap();
    assert_eq!(final_state.state, "failed");
    assert_eq!(
        final_state.error_code.as_deref(),
        Some(mp_jobs::CRASHED_CODE)
    );
}

async fn sqlx_rows(db: &Db, state: &str) -> Vec<String> {
    sqlx::query_scalar::<_, String>("SELECT kind FROM jobs WHERE state = $1 ORDER BY kind")
        .bind(state.to_string())
        .fetch_all(db.pool())
        .await
        .unwrap()
}
