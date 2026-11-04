//! Host for Swift and Kotlin: a single-writer actor on tokio, plus the core/01 §5.1 facade.
use crate::model::*;
use crate::update::{canonical_json, digest, update, AppState, Effect, Msg};
use std::sync::{Arc, Mutex, RwLock};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc;

#[uniffi::export(with_foreign)]
pub trait ChangeListener: Send + Sync {
    /// Names what changed. The surface re-reads that screen (core/01 §4.1).
    fn on_changed(&self, screen: ScreenId, version: u64);
}

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum CoreError {
    #[error("unreachable: {detail}")]
    Unreachable { detail: String },
}

struct Published {
    version: u64,
    home: HomeState,
}

#[derive(uniffi::Object)]
pub struct Core {
    tx: mpsc::UnboundedSender<Msg>,
    published: Arc<RwLock<Arc<Published>>>,
    listener: Arc<Mutex<Option<Arc<dyn ChangeListener>>>>,
    config: CoreConfig,
    rt: tokio::runtime::Runtime,
}

#[uniffi::export]
impl Core {
    #[uniffi::constructor]
    pub fn new(config: CoreConfig) -> Arc<Self> {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("tokio runtime");
        let (tx, mut rx) = mpsc::unbounded_channel();
        let first = Arc::new(Published { version: 0, home: AppState::new().home });
        let published = Arc::new(RwLock::new(first));
        let listener: Arc<Mutex<Option<Arc<dyn ChangeListener>>>> = Arc::new(Mutex::new(None));

        let (p, l, loop_tx, cfg) = (published.clone(), listener.clone(), tx.clone(), config.clone());
        rt.spawn(async move {
            let mut state = AppState::new();
            let mut version = 0u64;
            while let Some(msg) = rx.recv().await {
                let before = state.home.clone();
                let (next, effects) = update(msg, state);
                state = next;
                for fx in effects {
                    let (cfg, tx) = (cfg.clone(), loop_tx.clone());
                    tokio::spawn(async move {
                        let _ = tx.send(run_effect(&cfg, fx).await);
                    });
                }
                if state.home != before {
                    version += 1;
                    *p.write().unwrap() = Arc::new(Published { version, home: state.home.clone() });
                    let target = l.lock().unwrap().clone();
                    if let Some(target) = target {
                        target.on_changed(ScreenId::Home, version);
                    }
                }
            }
        });
        Arc::new(Self { tx, published, listener, config, rt })
    }

    /// Returns immediately and never fails.
    pub fn dispatch(&self, action: Action) {
        let _ = self.tx.send(Msg::User(action));
    }

    pub fn subscribe(&self, listener: Arc<dyn ChangeListener>) {
        *self.listener.lock().unwrap() = Some(listener);
    }

    /// Never waits on the actor. The Rust side only clones an Arc, but the foreign
    /// binding then serialises the whole record: that is what the benchmark measures.
    pub fn snapshot(&self) -> HomeSnapshot {
        let p = self.published.read().unwrap().clone();
        HomeSnapshot { version: p.version, state: p.home.clone() }
    }

    pub fn snapshot_json(&self) -> String {
        canonical_json(&self.published.read().unwrap().clone().home)
    }

    pub fn snapshot_digest(&self) -> String {
        digest(&self.published.read().unwrap().clone().home)
    }

    /// The rare request/response path: a real async call across the binding.
    pub async fn ping_server(&self) -> Result<String, CoreError> {
        let cfg = self.config.clone();
        self.rt
            .spawn(async move { http(&cfg.server_url, "GET", "/api/ping").await })
            .await
            .map_err(|e| CoreError::Unreachable { detail: e.to_string() })?
            .map_err(|detail| CoreError::Unreachable { detail })
    }
}

async fn run_effect(cfg: &CoreConfig, fx: Effect) -> Msg {
    match fx {
        Effect::FetchHome { generation } => {
            let result = http(&cfg.server_url, "GET", &crate::home_path(&cfg.scenario))
                .await
                .and_then(|b| serde_json::from_str::<WireHome>(&b).map_err(|e| e.to_string()));
            Msg::HomeFetched { generation, result }
        }
        Effect::PostRemove { item_id } => {
            let result = http(&cfg.server_url, "POST", &crate::remove_path(&item_id)).await.map(|_| ());
            Msg::RemoveDone { item_id, result }
        }
    }
}

/// Just enough HTTP/1.1 for a spike. On native targets networking lives in the core (core/05 §3.7).
async fn http(base: &str, method: &str, path: &str) -> Result<String, String> {
    let host = base.trim_start_matches("http://").trim_end_matches('/');
    let work = async {
        let mut sock = tokio::net::TcpStream::connect(host).await.map_err(|e| e.to_string())?;
        let req = format!("{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\nContent-Length: 0\r\n\r\n");
        sock.write_all(req.as_bytes()).await.map_err(|e| e.to_string())?;
        let mut buf = vec![];
        sock.read_to_end(&mut buf).await.map_err(|e| e.to_string())?;
        let text = String::from_utf8(buf).map_err(|e| e.to_string())?;
        let (head, body) = text.split_once("\r\n\r\n").ok_or("bad response")?;
        if !head.starts_with("HTTP/1.1 2") {
            return Err(head.lines().next().unwrap_or("bad status").to_string());
        }
        Ok(body.to_string())
    };
    tokio::time::timeout(std::time::Duration::from_secs(5), work)
        .await
        .map_err(|_| "timed out".to_string())?
}
