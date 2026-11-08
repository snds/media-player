//! What the sync tests share: a device made of the facade, and ways to read its screens.

#![allow(dead_code)]

use core_api::{Action, Core, CoreConfig, CoreError, ScreenId, TimeSource, ViewState};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The real clock, as an app's host passes it.
pub struct SystemClock;

impl TimeSource for SystemClock {
    fn now_ms(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64)
    }
}

fn config(install: &str) -> CoreConfig {
    CoreConfig {
        install_id: install.to_owned(),
        profile_id: "profile".to_owned(),
        app_version: "0.0.1".to_owned(),
        surface: "test".to_owned(),
    }
}

/// One device: the facade, started as an app starts it, with its state in memory.
pub fn device(install: &str) -> Core {
    Core::start(config(install), Box::new(SystemClock)).unwrap()
}

/// One device that keeps its state in `dir`, as an app with a data folder starts it. Starting
/// it again on the same folder is a restart.
pub fn device_in(install: &str, dir: &std::path::Path) -> Core {
    Core::start_in(config(install), Box::new(SystemClock), dir).unwrap()
}

/// A new empty folder under the system's temporary folder, removed when dropped.
pub struct TempDir(pub std::path::PathBuf);

impl TempDir {
    pub fn new(name: &str) -> TempDir {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let path = std::env::temp_dir().join(format!(
            "core-api-{name}-{}-{n}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).unwrap();
        TempDir(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn use_server(core: &Core, url: &str, token: &str) {
    core.dispatch(Action::UseServer {
        server_url: url.to_owned(),
        access_token: token.to_owned(),
    });
}

pub fn progress(core: &Core, item: &str, position_secs: u32) {
    core.dispatch(Action::ReportProgress {
        item: item.to_owned(),
        position_secs,
    });
}

#[derive(Debug, PartialEq)]
pub struct Play {
    pub position_secs: u32,
    pub watched: Option<bool>,
    pub rating: Option<u8>,
}

pub fn play(core: &Core, item: &str) -> Play {
    match core.snapshot(ScreenId::PlayState {
        item: item.to_owned(),
    }) {
        ViewState::PlayState {
            position_secs,
            watched,
            rating,
            ..
        } => Play {
            position_secs,
            watched,
            rating,
        },
        other => panic!("wrong screen: {other:?}"),
    }
}

/// Queued events, and the problem `SyncStatus` shows.
pub fn status(core: &Core) -> (u32, Option<CoreError>) {
    match core.snapshot(ScreenId::SyncStatus) {
        ViewState::SyncStatus {
            queued_events,
            problem,
            ..
        } => (queued_events, problem),
        other => panic!("wrong screen: {other:?}"),
    }
}

/// The catalogue id of the problem `SyncStatus` shows, if any.
pub fn problem_code(core: &Core) -> Option<&'static str> {
    status(core)
        .1
        .map(|CoreError::Failed { code, .. }| core_errors::ErrorCode::from(code).id())
}

pub fn wait_until(what: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if what() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}
