//! The browser's store (CORE-118) through the facade, against the shared fake server, with a
//! plain map standing in for IndexedDB. A reload here is writing what the core handed out,
//! dropping the core, and starting a new one on the map alone, as `CoreHandle.open` does in the
//! browser. `core/scripts/browser-store-test.sh` runs the same rules on real IndexedDB in
//! headless Chromium.

mod common;

use common::*;
use core_api::{Action, Core, CoreConfig, KvStart, KvStore, set_aside_key};
use core_api_client::generated::PasswordSignIn;
use core_api_client::{ApiClient, PlainHttp};
use core_sim_server::{Conditions, Scenario, SimServer};
use serde_json::Value;
use std::collections::BTreeMap;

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

fn numbers_taken(sim: &SimServer) -> usize {
    sim.seen()
        .iter()
        .filter(|s| s.method == "POST" && s.target == "/api/v1/sync/device-ids")
        .count()
}

fn pushed_devices(sim: &SimServer) -> Vec<u64> {
    sim.api
        .sync_log()
        .iter()
        .map(|e: &Value| e["device_id"].as_u64().unwrap())
        .collect()
}

/// IndexedDB, as the browser host uses it: read everything at start, set it aside if it
/// can't be loaded, and write what the core hands out after each call.
#[derive(Default)]
struct Browser {
    saved: BTreeMap<String, String>,
}

impl Browser {
    fn open(&mut self, install: &str) -> Core {
        let start = match KvStore::load(self.saved.clone()) {
            Ok(store) => KvStart::Saved(store),
            Err(e) => {
                let now = SystemClock.now();
                let live: Vec<_> = self
                    .saved
                    .keys()
                    .filter(|k| !k.starts_with(core_api::SET_ASIDE_PREFIX))
                    .cloned()
                    .collect();
                for key in live {
                    let value = self.saved.remove(&key).unwrap();
                    self.saved.insert(set_aside_key(now, &key), value);
                }
                KvStart::StartedFresh { why: e.detail }
            }
        };
        let core = Core::start_on_kv(
            CoreConfig {
                install_id: install.to_owned(),
                profile_id: "profile".to_owned(),
                app_version: "0.0.1".to_owned(),
                surface: "test".to_owned(),
            },
            Box::new(SystemClock),
            start,
        )
        .unwrap();
        self.write(&core);
        core
    }

    /// What the host does after every call.
    fn write(&mut self, core: &Core) {
        core.take_kv_writes().apply_to(&mut self.saved);
    }

    fn all_text(&self) -> String {
        self.saved
            .iter()
            .map(|(k, v)| format!("{k}={v}\n"))
            .collect()
    }
}

trait Now {
    fn now(&self) -> u64;
}

impl Now for SystemClock {
    fn now(&self) -> u64 {
        core_api::TimeSource::now_ms(self)
    }
}

#[test]
fn a_reload_keeps_the_queue_the_number_the_cursor_and_the_server() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let token = token(&sim);
    let mut browser = Browser::default();
    let tab = browser.open("browser");
    progress(&tab, "film", 300);
    browser.write(&tab);
    use_server(&tab, sim.url(), &token);
    tab.dispatch(Action::SyncNow);
    browser.write(&tab);
    assert_eq!(status(&tab), (0, None));
    assert_eq!(numbers_taken(&sim), 1);
    progress(&tab, "film", 900);
    browser.write(&tab);
    drop(tab);
    assert!(browser.saved.contains_key("binding"));
    assert!(browser.saved.contains_key("cursor"));

    let tab = browser.open("browser");
    assert_eq!(status(&tab), (1, None), "still queued after the reload");
    assert_eq!(play(&tab, "film").position_secs, 900);
    use_server(&tab, sim.url(), &token);
    tab.dispatch(Action::SyncNow);
    browser.write(&tab);
    assert_eq!(status(&tab), (0, None));
    assert_eq!(numbers_taken(&sim), 1, "no new number after a reload");
    let devices = pushed_devices(&sim);
    assert_eq!(devices.len(), 2);
    assert_eq!(devices[0], devices[1], "the same number before and after");
    let pulls_from_start = sim
        .seen()
        .iter()
        .filter(|s| s.method == "GET" && s.target.starts_with("/api/v1/sync/events"))
        .filter(|s| !s.target.contains("cursor=") || s.target.contains("cursor=0&"))
        .count();
    assert_eq!(
        pulls_from_start, 1,
        "only the first round pulled from the start"
    );
    assert_eq!(sim.violations(), Vec::<String>::new());
}

#[test]
fn a_reload_still_refuses_a_different_server() {
    let first = SimServer::start(Scenario::SignedIn, Conditions::none());
    let second = SimServer::start(Scenario::SignedIn, Conditions::none());
    let mut browser = Browser::default();
    let tab = browser.open("browser");
    use_server(&tab, first.url(), &token(&first));
    progress(&tab, "film", 300);
    tab.dispatch(Action::SyncNow);
    browser.write(&tab);
    drop(tab);

    let tab = browser.open("browser");
    use_server(&tab, second.url(), &token(&second));
    browser.write(&tab);
    assert_eq!(problem_code(&tab), Some("CORE.BAD_REQUEST"));
}

#[test]
fn a_damaged_store_starts_fresh_with_a_new_number_and_keeps_the_old_entries_aside() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let token = token(&sim);
    let mut browser = Browser::default();
    let tab = browser.open("browser");
    use_server(&tab, sim.url(), &token);
    progress(&tab, "film", 300);
    tab.dispatch(Action::SyncNow);
    browser.write(&tab);
    drop(tab);

    browser
        .saved
        .insert("clock".to_owned(), "not json".to_owned());
    let tab = browser.open("browser");
    assert_eq!(problem_code(&tab), Some("CORE.STORE_RESET"));
    assert!(tab.logs_json_lines().contains("CORE.STORE_RESET"));
    let aside: Vec<_> = browser
        .saved
        .keys()
        .filter(|k| k.starts_with("unreadable-"))
        .cloned()
        .collect();
    assert!(aside.iter().any(|k| k.ends_with("/clock")), "{aside:?}");
    assert!(
        !browser.saved.contains_key("binding"),
        "the live entries were moved"
    );

    progress(&tab, "show", 60);
    use_server(&tab, sim.url(), &token);
    tab.dispatch(Action::SyncNow);
    browser.write(&tab);
    assert_eq!(status(&tab), (0, None));
    assert_eq!(numbers_taken(&sim), 2);
    let devices = pushed_devices(&sim);
    assert_ne!(devices[0], devices[1], "a new number after starting fresh");
    assert_eq!(play(&tab, "film").position_secs, 300, "pulled back");
    drop(tab);

    let tab = browser.open("browser");
    assert_eq!(status(&tab), (0, None), "the fresh store loads cleanly");
    assert_eq!(sim.violations(), Vec::<String>::new());
}

#[test]
fn a_lost_clock_with_a_server_counts_as_damaged() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let token = token(&sim);
    let mut browser = Browser::default();
    let tab = browser.open("browser");
    use_server(&tab, sim.url(), &token);
    progress(&tab, "film", 300);
    tab.dispatch(Action::SyncNow);
    browser.write(&tab);
    drop(tab);

    browser.saved.remove("clock");
    let tab = browser.open("browser");
    assert_eq!(problem_code(&tab), Some("CORE.STORE_RESET"));
    progress(&tab, "film", 400);
    use_server(&tab, sim.url(), &token);
    tab.dispatch(Action::SyncNow);
    let devices = pushed_devices(&sim);
    assert_ne!(devices[0], devices[1], "a new number, not the lost one");
}

#[test]
fn signing_out_clears_every_entry_and_the_next_server_is_accepted() {
    let first = SimServer::start(Scenario::SignedIn, Conditions::none());
    let second = SimServer::start(Scenario::SignedIn, Conditions::none());
    let first_token = token(&first);
    let mut browser = Browser::default();
    let tab = browser.open("browser");
    use_server(&tab, first.url(), &first_token);
    progress(&tab, "a-secret-film", 300);
    tab.dispatch(Action::SyncNow);
    browser.write(&tab);
    browser
        .saved
        .insert(set_aside_key(1, "clock"), "an old copy".to_owned());

    tab.dispatch(Action::SignOut {
        forget_unsent: false,
    });
    browser.write(&tab);
    let text = browser.all_text();
    for gone in [
        "a-secret-film",
        first.url(),
        first_token.as_str(),
        "binding",
        "unreadable-",
        "queue/",
        "log/",
        "cursor",
    ] {
        assert!(!text.contains(gone), "{gone} is still saved:\n{text}");
    }
    drop(tab);

    let tab = browser.open("browser");
    assert_eq!(status(&tab), (0, None));
    assert_eq!(play(&tab, "a-secret-film").position_secs, 0);
    use_server(&tab, second.url(), &token(&second));
    progress(&tab, "film", 60);
    tab.dispatch(Action::SyncNow);
    browser.write(&tab);
    assert_eq!(status(&tab), (0, None), "another server is accepted");
    assert_eq!(second.api.sync_log().len(), 1);
}

#[test]
fn forgetting_a_server_clears_the_entries_too() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let mut browser = Browser::default();
    let tab = browser.open("browser");
    use_server(&tab, sim.url(), &token(&sim));
    tab.dispatch(Action::SyncNow);
    progress(&tab, "film", 300);
    browser.write(&tab);
    tab.dispatch(Action::ForgetServer);
    browser.write(&tab);
    let keys: Vec<_> = browser.saved.keys().cloned().collect();
    assert_eq!(keys, ["clock", "format"], "only this install's fresh clock");
}

#[test]
fn a_write_that_fails_is_shown_kept_and_written_next_time() {
    let mut browser = Browser::default();
    let tab = browser.open("browser");
    progress(&tab, "film", 300);
    let failed = tab.take_kv_writes();
    assert!(!failed.is_empty());
    tab.kv_writes_failed(failed, "QuotaExceededError");
    assert_eq!(problem_code(&tab), Some("CORE.STORE_FAILED"));
    progress(&tab, "film", 400);
    browser.write(&tab);
    assert_eq!(
        problem_code(&tab),
        None,
        "the next action that saves clears it"
    );
    drop(tab);

    let tab = browser.open("browser");
    assert_eq!(status(&tab).0, 2, "both changes reached the store");
    assert_eq!(play(&tab, "film").position_secs, 400);
}

#[test]
fn memory_only_runs_and_says_why() {
    let tab = Core::start_on_kv(
        CoreConfig {
            install_id: "browser".to_owned(),
            profile_id: "profile".to_owned(),
            app_version: "0.0.1".to_owned(),
            surface: "test".to_owned(),
        },
        Box::new(SystemClock),
        KvStart::MemoryOnly {
            why: "this app is open in another tab".to_owned(),
        },
    )
    .unwrap();
    assert_eq!(problem_code(&tab), Some("CORE.STORE_FAILED"));
    let (_, problem) = status(&tab);
    let Some(core_api::CoreError::Failed { user_text, .. }) = problem else {
        panic!("a problem shows")
    };
    assert!(user_text.contains("another tab"), "{user_text}");
    progress(&tab, "film", 300);
    assert!(tab.take_kv_writes().is_empty(), "memory hands nothing out");
    assert_eq!(play(&tab, "film").position_secs, 300);
}
