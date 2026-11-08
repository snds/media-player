//! The facade's store on disk (CORE-161), against the shared fake server: what a restart keeps,
//! and what happens when the saved file can't be read. A restart here is dropping the core and
//! starting it again on the same folder, as an app does. `sync_real_server.rs` restarts against
//! the real server binary too.

mod common;

use common::*;
use core_api::{Action, ScreenId};
use core_api_client::generated::PasswordSignIn;
use core_api_client::{ApiClient, PlainHttp};
use core_sim_server::{Conditions, Scenario, SimServer};
use core_store::SqliteStore;
use core_sync::SyncStore;
use serde_json::Value;

const STORE_FILE: &str = "sync.sqlite3";

/// A fresh sign-in. An app keeps its token across a restart, so the tests do too.
fn token(sim: &SimServer) -> String {
    ApiClient::new(sim.url(), PlainHttp::default())
        .sign_in_with_password(&PasswordSignIn {
            username: "sam".to_owned(),
            password: "a long passphrase here".to_owned(),
            device_name: "test".to_owned(),
            platform: "test".to_owned(),
            profile_id: None,
        })
        .unwrap()
        .access_token
}

/// How many device numbers the fake has handed out.
fn numbers_taken(sim: &SimServer) -> usize {
    sim.seen()
        .iter()
        .filter(|s| s.method == "POST" && s.target == "/api/v1/sync/device-ids")
        .count()
}

/// The device number each pushed event carries, in the order the fake stored them.
fn pushed_devices(sim: &SimServer) -> Vec<u64> {
    sim.api
        .sync_log()
        .iter()
        .map(|e: &Value| e["device_id"].as_u64().unwrap())
        .collect()
}

/// The cursor of each pull, in order.
fn pull_cursors(sim: &SimServer) -> Vec<String> {
    sim.seen()
        .iter()
        .filter(|s| s.method == "GET" && s.target.starts_with("/api/v1/sync/events"))
        .map(|s| {
            s.target
                .split(['?', '&'])
                .find_map(|p| p.strip_prefix("cursor="))
                .unwrap_or("none")
                .to_owned()
        })
        .collect()
}

#[test]
fn a_change_queued_offline_survives_a_restart_and_is_pushed_after_it() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let dir = TempDir::new("offline");
    let phone = device_in("phone", &dir.0);
    // Offline, before any server, then the app closes.
    progress(&phone, "film", 600);
    phone.dispatch(Action::StartOver {
        item: "film".to_owned(),
    });
    progress(&phone, "show", 90);
    assert_eq!(status(&phone), (3, None));
    drop(phone);

    let phone = device_in("phone", &dir.0);
    assert_eq!(status(&phone), (3, None), "all three are still queued");
    assert_eq!(play(&phone, "show").position_secs, 90);
    use_server(&phone, sim.url(), &token(&sim));
    phone.dispatch(Action::SyncNow);
    assert_eq!(status(&phone), (0, None));
    let log = sim.api.sync_log();
    assert_eq!(log.len(), 3, "pushed after the restart");
    assert_eq!(log[1]["kind"], "reset");
    assert_eq!(log[1]["seen"][0]["device_id"], log[0]["device_id"]);

    let tv = device("tv");
    use_server(&tv, sim.url(), &token(&sim));
    tv.dispatch(Action::SyncNow);
    assert_eq!(play(&tv, "film").position_secs, 0, "Start over still holds");
    assert_eq!(play(&tv, "show").position_secs, 90);
    assert_eq!(sim.violations(), Vec::<String>::new());
}

#[test]
fn a_restart_keeps_the_device_number_and_the_queue_and_pushes_later() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let dir = TempDir::new("number");
    let token = token(&sim);
    let phone = device_in("phone", &dir.0);
    use_server(&phone, sim.url(), &token);
    progress(&phone, "film", 300);
    phone.dispatch(Action::SyncNow);
    assert_eq!(status(&phone), (0, None));
    assert_eq!(numbers_taken(&sim), 1);
    // Watched some more offline, then the app closed.
    progress(&phone, "film", 900);
    drop(phone);

    let phone = device_in("phone", &dir.0);
    assert_eq!(status(&phone), (1, None), "still queued after the restart");
    assert_eq!(play(&phone, "film").position_secs, 900);
    use_server(&phone, sim.url(), &token);
    phone.dispatch(Action::SyncNow);
    assert_eq!(status(&phone), (0, None));
    assert_eq!(numbers_taken(&sim), 1, "no new number after a restart");
    let devices = pushed_devices(&sim);
    assert_eq!(devices.len(), 2);
    assert_eq!(devices[0], devices[1], "the same number before and after");
    assert_eq!(sim.violations(), Vec::<String>::new());
}

#[test]
fn the_cursor_survives_so_a_restart_does_not_pull_everything_again() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let phone = device("phone");
    use_server(&phone, sim.url(), &token(&sim));
    for i in 0..30u32 {
        progress(&phone, &format!("ep{i}"), i + 1);
    }
    phone.dispatch(Action::SyncNow);

    let dir = TempDir::new("cursor");
    let token = token(&sim);
    let tv = device_in("tv", &dir.0);
    use_server(&tv, sim.url(), &token);
    tv.dispatch(Action::SyncNow);
    assert_eq!(play(&tv, "ep29").position_secs, 30);
    drop(tv);
    let before = pull_cursors(&sim).len();

    let tv = device_in("tv", &dir.0);
    assert_eq!(play(&tv, "ep29").position_secs, 30, "the log survived too");
    use_server(&tv, sim.url(), &token);
    tv.dispatch(Action::SyncNow);
    let after = &pull_cursors(&sim)[before..];
    assert_eq!(after.len(), 1, "one empty page: {after:?}");
    assert_ne!(after[0], "0", "it carried on from its saved cursor");
    assert_eq!(status(&tv), (0, None));
    assert_eq!(sim.violations(), Vec::<String>::new());
}

#[test]
fn an_unreadable_file_starts_fresh_with_a_new_number_and_the_app_still_runs() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let dir = TempDir::new("corrupt");
    let token = token(&sim);
    let phone = device_in("phone", &dir.0);
    use_server(&phone, sim.url(), &token);
    progress(&phone, "film", 300);
    phone.dispatch(Action::SyncNow);
    drop(phone);

    let garbage = vec![0x5a_u8; 8192];
    std::fs::write(dir.0.join(STORE_FILE), &garbage).unwrap();
    let phone = device_in("phone", &dir.0);
    // A warning that it started fresh, not the blocking "can't save" failure.
    assert_eq!(problem_code(&phone), Some("CORE.STORE_RESET"));
    let Some(core_api::CoreError::Failed {
        severity,
        fix,
        user_text,
        ..
    }) = status(&phone).1
    else {
        panic!("a problem shows");
    };
    assert_eq!(severity, core_api::Severity::Warn);
    assert_eq!(fix, None);
    assert!(
        user_text
            .starts_with("Your unsent changes on this device may have been lost; syncing again."),
        "{user_text}"
    );
    let log = phone.logs_json_lines();
    assert!(log.contains("CORE.STORE_RESET"), "and it's in the log");
    assert!(!log.contains("CORE.STORE_FAILED"), "{log}");
    // The damaged file is kept for a look, not deleted.
    let kept: Vec<_> = std::fs::read_dir(&dir.0)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("sync.sqlite3.unreadable-") && !n.ends_with("-wal"))
        .filter(|n| !n.ends_with("-shm"))
        .collect();
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!(std::fs::read(dir.0.join(&kept[0])).unwrap(), garbage);

    // A fresh store: it works, and it syncs under a new number, never the old one.
    progress(&phone, "show", 60);
    use_server(&phone, sim.url(), &token);
    phone.dispatch(Action::SyncNow);
    assert_eq!(status(&phone), (0, None));
    assert_eq!(numbers_taken(&sim), 2);
    let devices = pushed_devices(&sim);
    assert_eq!(devices.len(), 2);
    assert_ne!(devices[0], devices[1], "a new number after starting fresh");
    assert_eq!(play(&phone, "film").position_secs, 300, "pulled back");
    drop(phone);

    // And the fresh file is a good one: the next start has no problem.
    let phone = device_in("phone", &dir.0);
    assert_eq!(status(&phone), (0, None));
    assert_eq!(sim.violations(), Vec::<String>::new());
}

#[test]
fn a_store_that_lost_its_clock_never_reuses_a_number() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let dir = TempDir::new("clock");
    let token = token(&sim);
    let phone = device_in("phone", &dir.0);
    use_server(&phone, sim.url(), &token);
    progress(&phone, "film", 300);
    phone.dispatch(Action::SyncNow);
    drop(phone);

    let mut store = SqliteStore::open(dir.0.join(STORE_FILE)).unwrap();
    assert!(store.server_binding().unwrap().is_some());
    store.forget_clock().unwrap();
    assert_eq!(store.load_clock().unwrap(), None);
    drop(store);

    let phone = device_in("phone", &dir.0);
    assert_eq!(problem_code(&phone), Some("CORE.STORE_RESET"));
    progress(&phone, "film", 400);
    use_server(&phone, sim.url(), &token);
    phone.dispatch(Action::SyncNow);
    assert_eq!(status(&phone), (0, None));
    let devices = pushed_devices(&sim);
    assert_ne!(devices[0], devices[1], "a new number, not the lost one");
    assert_eq!(sim.violations(), Vec::<String>::new());
}

#[test]
fn a_restart_still_refuses_a_different_server() {
    let first = SimServer::start(Scenario::SignedIn, Conditions::none());
    let second = SimServer::start(Scenario::SignedIn, Conditions::none());
    let dir = TempDir::new("other");
    let phone = device_in("phone", &dir.0);
    use_server(&phone, first.url(), &token(&first));
    progress(&phone, "film", 30);
    phone.dispatch(Action::SyncNow);
    drop(phone);

    let phone = device_in("phone", &dir.0);
    use_server(&phone, second.url(), &token(&second));
    assert_eq!(problem_code(&phone), Some("CORE.BAD_REQUEST"));
    phone.dispatch(Action::SyncNow);
    assert_eq!(problem_code(&phone), Some("API.NOT_SIGNED_IN"));
    assert!(second.api.sync_log().is_empty());
}

#[test]
fn a_folder_that_cant_be_made_runs_in_memory_and_says_so() {
    let dir = TempDir::new("blocked");
    let blocked = dir.0.join("a-file");
    std::fs::write(&blocked, b"not a folder").unwrap();
    let phone = device_in("phone", &blocked);
    assert_eq!(problem_code(&phone), Some("CORE.STORE_FAILED"));
    progress(&phone, "film", 30);
    assert_eq!(play(&phone, "film").position_secs, 30, "it still works");
    let changed: Vec<ScreenId> = phone.take_changes().into_iter().map(|c| c.screen).collect();
    assert!(changed.contains(&ScreenId::SyncStatus));
}
