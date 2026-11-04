//! CORE-002 spike: async calls, callback streams, pull streams and error mapping
//! across UniFFI. Throwaway code. Nothing here is product code.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tokio::runtime::Runtime;
use tokio::sync::{mpsc, watch, Mutex};
use tokio::task::AbortHandle;

uniffi::setup_scaffolding!();

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum CoreError {
    #[error("not found: {id}")]
    NotFound { id: String },
    #[error("offline")]
    Offline,
    #[error("cancelled")]
    Cancelled,
    // Not `message`: that field name breaks the generated Kotlin (spike finding).
    #[error("server error {code}: {detail}")]
    Server { code: u16, detail: String },
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct MediaItem {
    pub id: String,
    pub title: String,
    pub duration_ms: u64,
    pub tags: Vec<String>,
    pub rating: Option<f32>,
}

#[derive(Debug, Clone, uniffi::Enum)]
pub enum CoreEvent {
    Progress { seq: u32 },
    Item { item: MediaItem },
    Failed { message: String },
    Done,
}

#[uniffi::export(with_foreign)]
pub trait EventListener: Send + Sync {
    fn on_event(&self, event: CoreEvent);
}

fn runtime() -> &'static Runtime {
    static RT: OnceLock<Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_time()
            .build()
            .expect("tokio runtime")
    })
}

static DROPPED: AtomicU64 = AtomicU64::new(0);

/// Proves a foreign-side cancel reached Rust: the future is dropped mid-await.
struct DropGuard;
impl Drop for DropGuard {
    fn drop(&mut self) {
        DROPPED.fetch_add(1, Ordering::SeqCst);
    }
}

#[derive(uniffi::Object)]
pub struct Subscription {
    abort: AbortHandle,
}

#[uniffi::export]
impl Subscription {
    pub fn cancel(&self) {
        self.abort.abort();
    }
}

#[derive(uniffi::Object)]
pub struct EventStream {
    rx: Mutex<mpsc::Receiver<CoreEvent>>,
}

#[uniffi::export(async_runtime = "tokio")]
impl EventStream {
    /// Pull the next event. `None` means the stream ended.
    pub async fn next(&self) -> Option<CoreEvent> {
        self.rx.lock().await.recv().await
    }
}

/// UniFFI's Swift bindings never cancel the Rust future, so Swift callers pass
/// one of these and cancel it from `withTaskCancellationHandler`.
#[derive(uniffi::Object)]
pub struct CancelToken {
    tx: watch::Sender<bool>,
}

#[uniffi::export]
impl CancelToken {
    #[uniffi::constructor]
    pub fn new() -> Arc<Self> {
        Arc::new(CancelToken { tx: watch::channel(false).0 })
    }

    pub fn cancel(&self) {
        self.tx.send_replace(true);
    }
}

#[derive(uniffi::Object)]
pub struct Core;

fn sample_item(id: &str) -> MediaItem {
    MediaItem {
        id: id.to_string(),
        title: format!("Title for {id}"),
        duration_ms: 7_200_000,
        tags: vec!["hdr10".into(), "atmos".into()],
        rating: Some(8.5),
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl Core {
    #[uniffi::constructor]
    pub fn new() -> Arc<Self> {
        Arc::new(Core)
    }

    /// Async call with typed errors. The id picks the outcome.
    pub async fn fetch_item(&self, id: String) -> Result<MediaItem, CoreError> {
        tokio::time::sleep(Duration::from_millis(5)).await;
        match id.as_str() {
            "missing" => Err(CoreError::NotFound { id }),
            "offline" => Err(CoreError::Offline),
            "server" => Err(CoreError::Server { code: 503, detail: "busy".into() }),
            _ => Ok(sample_item(&id)),
        }
    }

    /// Waits a long time so the caller can cancel it.
    pub async fn slow_call(&self, seconds: u64) -> Result<(), CoreError> {
        let _guard = DropGuard;
        tokio::time::sleep(Duration::from_secs(seconds)).await;
        Ok(())
    }

    /// The same long wait, but it stops as soon as the token is cancelled.
    pub async fn slow_call_cancellable(
        &self,
        seconds: u64,
        token: Arc<CancelToken>,
    ) -> Result<(), CoreError> {
        let mut rx = token.tx.subscribe();
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_secs(seconds)) => Ok(()),
            _ = rx.wait_for(|cancelled| *cancelled) => Err(CoreError::Cancelled),
        }
    }

    pub fn dropped_futures(&self) -> u64 {
        DROPPED.load(Ordering::SeqCst)
    }

    /// Push stream: Rust calls the foreign listener from a worker thread.
    pub fn subscribe(
        &self,
        count: u32,
        interval_ms: u64,
        listener: Arc<dyn EventListener>,
    ) -> Arc<Subscription> {
        let handle = runtime().spawn(async move {
            for seq in 0..count {
                listener.on_event(CoreEvent::Progress { seq });
                if interval_ms > 0 {
                    tokio::time::sleep(Duration::from_millis(interval_ms)).await;
                }
            }
            listener.on_event(CoreEvent::Item { item: sample_item("last") });
            listener.on_event(CoreEvent::Done);
        });
        Arc::new(Subscription { abort: handle.abort_handle() })
    }

    /// Pull stream with backpressure: a bounded channel.
    pub fn open_stream(&self, count: u32) -> Arc<EventStream> {
        let (tx, rx) = mpsc::channel(16);
        runtime().spawn(async move {
            for seq in 0..count {
                if tx.send(CoreEvent::Progress { seq }).await.is_err() {
                    return;
                }
            }
        });
        Arc::new(EventStream { rx: Mutex::new(rx) })
    }

    /// Cheap sync call, to measure the cost of crossing the boundary.
    pub fn ping(&self, value: u64) -> u64 {
        value.wrapping_add(1)
    }

    /// A Rust panic must surface as a catchable error, not kill the app.
    pub fn trigger_panic(&self) -> Result<(), CoreError> {
        panic!("deliberate spike panic");
    }
}
