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

/// One device: the facade, started as an app starts it.
pub fn device(install: &str) -> Core {
    let config = CoreConfig {
        install_id: install.to_owned(),
        profile_id: "profile".to_owned(),
        app_version: "0.0.1".to_owned(),
        surface: "test".to_owned(),
    };
    Core::start(config, Box::new(SystemClock)).unwrap()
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
