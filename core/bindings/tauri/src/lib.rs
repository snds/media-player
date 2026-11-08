//! Two commands and one event, so a new facade call needs no change here. The generated
//! `CoreClient` in TypeScript is the same one the WebAssembly build uses.
//!
//! The core runs natively inside the Tauri process (core/01 section 5.2).

use core_api::router;
use core_api::{Core, CoreError, TimeSource};
use std::time::{SystemTime, UNIX_EPOCH};

/// The event carrying `ScreenChange[]` as JSON.
pub const CHANGES_EVENT: &str = "core://changes";

struct SystemClock;

impl TimeSource for SystemClock {
    fn now_ms(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64)
    }
}

/// The transport without Tauri itself, so its logic is testable anywhere.
#[derive(Debug)]
pub struct Bridge {
    core: Core,
}

impl Bridge {
    pub fn start(config_json: &str) -> Result<Bridge, CoreError> {
        let config = router::parse_config(config_json)?;
        Ok(Bridge {
            core: Core::start(config, Box::new(SystemClock))?,
        })
    }

    /// As [`Bridge::start`], with the core's sync state kept in `data_dir` (CORE-161), so
    /// changes not yet synced, the pull cursor and the sync device number survive a restart.
    pub fn start_in(config_json: &str, data_dir: &std::path::Path) -> Result<Bridge, CoreError> {
        let config = router::parse_config(config_json)?;
        Ok(Bridge {
            core: Core::start_in(config, Box::new(SystemClock), data_dir)?,
        })
    }

    /// The system's credential store, where the core keeps the refresh token (CORE-024): the
    /// desktop app passes one over the Keychain, Credential Manager or the Secret Service.
    pub fn use_secure_store(&self, store: std::sync::Arc<dyn core_api::SecureStore>) {
        self.core.use_secure_store(store);
    }

    /// Returns the reply, and the changes as JSON if any screen changed.
    pub async fn invoke(&self, method: &str, args_json: &str) -> (String, Option<String>) {
        let reply = router::invoke(&self.core, method, args_json).await;
        let changes = self.core.take_changes();
        let event = (!changes.is_empty()).then(|| router::changes_json(&changes));
        (reply, event)
    }
}

#[cfg(feature = "host")]
pub mod host {
    use super::{Bridge, CHANGES_EVENT};
    use std::sync::OnceLock;
    use tauri::{Emitter, Manager, Runtime};

    #[derive(Default)]
    pub struct CoreState(OnceLock<Bridge>);

    #[tauri::command]
    pub async fn core_start<R: Runtime>(
        config_json: String,
        app: tauri::AppHandle<R>,
    ) -> Result<(), String> {
        // The core keeps its sync state in the app's own data folder (CORE-161). A system
        // with no such folder still starts, with the state in memory.
        let bridge = match app.path().app_data_dir() {
            Ok(dir) => Bridge::start_in(&config_json, &dir.join("core")),
            Err(_) => Bridge::start(&config_json),
        }
        .map_err(|e| e.to_string())?;
        let state = app.state::<CoreState>();
        state
            .0
            .set(bridge)
            .map_err(|_| "core already started".to_owned())
    }

    #[tauri::command]
    pub async fn core_invoke<R: Runtime>(
        method: String,
        args_json: String,
        app: tauri::AppHandle<R>,
    ) -> Result<String, String> {
        let state = app.state::<CoreState>();
        let bridge = state.0.get().ok_or("core not started")?;
        let (reply, changes) = bridge.invoke(&method, &args_json).await;
        if let Some(json) = changes {
            app.emit(CHANGES_EVENT, json).map_err(|e| e.to_string())?;
        }
        Ok(reply)
    }

    /// What the desktop app calls when it builds its Tauri app.
    pub fn register<R: Runtime>(builder: tauri::Builder<R>) -> tauri::Builder<R> {
        builder
            .manage(CoreState::default())
            .invoke_handler(tauri::generate_handler![core_start, core_invoke])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIG: &str = r#"{"installId":"i","profileId":"p","appVersion":"0","surface":"linux"}"#;

    /// A future here never really waits, so one poll is enough.
    fn run<T>(future: impl Future<Output = T>) -> T {
        let mut future = std::pin::pin!(future);
        let waker = std::task::Waker::noop();
        let mut cx = std::task::Context::from_waker(waker);
        match future.as_mut().poll(&mut cx) {
            std::task::Poll::Ready(v) => v,
            std::task::Poll::Pending => panic!("did not finish"),
        }
    }

    #[test]
    fn calls_go_through_the_json_router_and_report_changes() {
        let bridge = Bridge::start(CONFIG).unwrap();
        let action = r#"[{"type":"reportProgress","item":"film","positionSecs":3000}]"#;
        let (reply, changes) = run(bridge.invoke("dispatch", action));
        assert_eq!(reply, r#"{"ok":null}"#);
        assert!(changes.unwrap().contains("playState"));

        let screen = r#"[{"type":"playState","item":"film"}]"#;
        let (reply, changes) = run(bridge.invoke("snapshot", screen));
        assert!(reply.contains(r#""positionSecs":3000"#), "{reply}");
        assert!(changes.is_none());
    }

    #[test]
    fn errors_arrive_typed() {
        let bridge = Bridge::start(CONFIG).unwrap();
        let args = r#"[{"type":"validateServerAddress","address":"nope"}]"#;
        let (reply, _) = run(bridge.invoke("call", args));
        assert!(reply.contains(r#""code":"badServerAddress""#), "{reply}");
        assert!(reply.starts_with(r#"{"err""#), "{reply}");
        let (reply, _) = run(bridge.invoke("nothing", "null"));
        assert!(reply.contains(r#""code":"badRequest""#), "{reply}");
    }

    #[test]
    fn the_abi_version_is_reachable() {
        let bridge = Bridge::start(CONFIG).unwrap();
        let (reply, _) = run(bridge.invoke("abi_version", "null"));
        assert_eq!(reply, format!(r#"{{"ok":"{}"}}"#, core_api::CORE_ABI));
    }

    #[test]
    fn with_a_data_folder_a_change_survives_a_restart() {
        let dir = std::env::temp_dir().join(format!("core-tauri-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let action = r#"[{"type":"reportProgress","item":"film","positionSecs":3000}]"#;
        let bridge = Bridge::start_in(CONFIG, &dir).unwrap();
        run(bridge.invoke("dispatch", action));
        drop(bridge);
        let bridge = Bridge::start_in(CONFIG, &dir).unwrap();
        let screen = r#"[{"type":"playState","item":"film"}]"#;
        let (reply, _) = run(bridge.invoke("snapshot", screen));
        assert!(reply.contains(r#""positionSecs":3000"#), "{reply}");
        let (reply, _) = run(bridge.invoke("snapshot", r#"[{"type":"syncStatus"}]"#));
        assert!(reply.contains(r#""queuedEvents":1"#), "{reply}");
        drop(bridge);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
