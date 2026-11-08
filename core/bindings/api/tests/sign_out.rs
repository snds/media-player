//! Sign-out and forgetting a server (CORE-169), against the shared fake server. A sign-out sends
//! what hasn't reached the server first, or refuses; tells the server; stops the event channel
//! and live progress; and forgets the token, the server, the device number, the cursor and the
//! watch history, on disk too, so another server is accepted. `sync_real_server.rs` checks
//! against the real server that the device's refresh token stops working.

mod common;

use common::*;
use core_api::{
    Action, ChannelSettings, Core, CoreError, EventChannelState, ScreenId, ViewState,
    open_event_channel,
};
use core_api_client::generated::PasswordSignIn;
use core_api_client::{ApiClient, PlainHttp};
use core_sim_server::{Conditions, FakeApi, FakeServer, Reply, Scenario, Seen, SimServer};
use core_store::SqliteStore;
use core_sync::SyncStore;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const STORE_FILE: &str = "sync.sqlite3";

/// An item id no other part of the files could hold by chance, to look for in their bytes.
const ITEM: &str = "item-only-in-this-test-7c1d";

/// A fresh sign-in's access token: the fake gives each one its own device.
fn token(url: &str) -> String {
    ApiClient::new(url, PlainHttp::default())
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

fn sign_out(core: &Core, forget_unsent: bool) {
    core.dispatch(Action::SignOut { forget_unsent });
}

/// What the store file holds: (server binding, the device number in the clock state, queue,
/// log, cursor).
fn store_contents(dir: &std::path::Path) -> (Option<String>, Option<u64>, usize, usize, u64) {
    let store = SqliteStore::open(dir.join(STORE_FILE)).unwrap();
    (
        store.server_binding().unwrap().map(|(url, _)| url),
        store.load_clock().unwrap().map(|c| c.device.0),
        store.queue().unwrap().len(),
        store.all_events().unwrap().len(),
        store.load_cursor().unwrap().0,
    )
}

/// The device number the server gave, as the file holds it.
fn device_number(dir: &std::path::Path) -> u64 {
    store_contents(dir).1.expect("a clock state")
}

/// The file holds nothing of the server: no binding, its device number gone, and no queue,
/// log or cursor. The clock state left is this install's own, as on a first start.
fn assert_forgotten(dir: &std::path::Path, server_number: u64) {
    let (binding, device, queue, log, cursor) = store_contents(dir);
    assert_eq!((binding, queue, log, cursor), (None, 0, 0, 0));
    assert_ne!(device, Some(server_number), "the server's number is gone");
}

/// Every byte of every file in `dir`: the store, its write-ahead log and anything set aside.
fn all_bytes(dir: &std::path::Path) -> Vec<u8> {
    let mut bytes = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        bytes.extend(std::fs::read(entry.unwrap().path()).unwrap_or_default());
    }
    bytes
}

fn holds(haystack: &[u8], needle: &str) -> bool {
    haystack
        .windows(needle.len())
        .any(|w| w == needle.as_bytes())
}

fn requests(seen: &[Seen], method: &str, target: &str) -> usize {
    seen.iter()
        .filter(|s| s.method == method && s.target.starts_with(target))
        .count()
}

fn problem_text(core: &Core) -> String {
    match status(core).1 {
        Some(CoreError::Failed { user_text, .. }) => user_text,
        None => String::new(),
    }
}

/// A fake server whose network can be cut: while `down`, every request is hung up on.
fn cuttable() -> (FakeServer, Arc<AtomicBool>) {
    let down = Arc::new(AtomicBool::new(false));
    let api = FakeApi::new(Scenario::SignedIn);
    let cut = Arc::clone(&down);
    let server = FakeServer::start(move |_, seen| {
        if cut.load(Ordering::SeqCst) {
            Reply::HangUp
        } else {
            api.answer(seen).into_reply()
        }
    });
    (server, down)
}

#[test]
fn signing_out_with_nothing_unsent_forgets_the_server_and_the_next_one_is_accepted() {
    let first = SimServer::start(Scenario::SignedIn, Conditions::none());
    let dir = TempDir::new("sign-out");
    let phone = device_in("phone", &dir.0);
    use_server(&phone, first.url(), &token(first.url()));
    progress(&phone, ITEM, 600);
    phone.dispatch(Action::SyncNow);
    assert_eq!(status(&phone), (0, None));
    assert_eq!(store_contents(&dir.0).0.as_deref(), Some(first.url()));
    let number = device_number(&dir.0);

    sign_out(&phone, false);
    assert_eq!(status(&phone), (0, None), "signed out, with no problem");
    assert_eq!(
        requests(&first.seen(), "POST", "/api/v1/auth/sign-out"),
        1,
        "the server was told"
    );
    assert_eq!(
        requests(&first.seen(), "POST", "/api/v1/sync/events"),
        1,
        "nothing more to push"
    );
    assert_eq!(play(&phone, ITEM).position_secs, 0, "no history left here");
    assert_forgotten(&dir.0, number);
    let changes = phone.take_changes();
    assert!(
        changes.iter().any(|c| c.screen
            == ScreenId::PlayState {
                item: ITEM.to_owned()
            }),
        "the item's screen hears of it: {changes:?}"
    );

    // Even across a restart, another server is accepted, and gives a fresh number.
    drop(phone);
    let phone = device_in("phone", &dir.0);
    assert_eq!(status(&phone), (0, None));
    let second = SimServer::start(Scenario::SignedIn, Conditions::none());
    use_server(&phone, second.url(), &token(second.url()));
    progress(&phone, "film", 30);
    phone.dispatch(Action::SyncNow);
    assert_eq!(status(&phone), (0, None), "not refused as another server");
    assert_eq!(second.api.sync_log().len(), 1);
    assert_eq!(
        requests(&second.seen(), "POST", "/api/v1/sync/device-ids"),
        1,
        "a fresh number"
    );
    assert_eq!(store_contents(&dir.0).0.as_deref(), Some(second.url()));
    assert_eq!(first.violations(), Vec::<String>::new());
    assert_eq!(second.violations(), Vec::<String>::new());
}

#[test]
fn unsent_changes_are_synced_before_signing_out() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let phone = device("phone");
    use_server(&phone, sim.url(), &token(sim.url()));
    progress(&phone, ITEM, 300);
    phone.dispatch(Action::SyncNow);
    // Watched on, then signed out before syncing again.
    progress(&phone, ITEM, 900);
    phone.dispatch(Action::MarkWatched {
        item: ITEM.to_owned(),
    });
    assert_eq!(status(&phone).0, 2);

    sign_out(&phone, false);
    assert_eq!(status(&phone), (0, None));
    let log = sim.api.sync_log();
    assert_eq!(log.len(), 3, "both went before the sign-out: {log:?}");
    assert_eq!(log[1]["position_secs"], 900);
    assert_eq!(log[2]["kind"], "watched");
    assert_eq!(requests(&sim.seen(), "POST", "/api/v1/auth/sign-out"), 1);

    // Another device of the same person still sees it all: it stays on the server.
    let tv = device("tv");
    use_server(&tv, sim.url(), &token(sim.url()));
    tv.dispatch(Action::SyncNow);
    assert_eq!(
        play(&tv, ITEM),
        Play {
            position_secs: 900,
            watched: Some(true),
            rating: None
        }
    );
    assert_eq!(sim.violations(), Vec::<String>::new());
}

#[test]
fn with_the_network_down_sign_out_is_refused_then_forgetting_unsent_changes_goes_ahead() {
    let (server, down) = cuttable();
    let dir = TempDir::new("refused");
    let phone = device_in("phone", &dir.0);
    use_server(&phone, &server.url, &token(&server.url));
    phone.dispatch(Action::SyncNow);
    assert_eq!(status(&phone), (0, None));
    let number = device_number(&dir.0);
    progress(&phone, ITEM, 1200);
    progress(&phone, "other", 60);
    down.store(true, Ordering::SeqCst);

    sign_out(&phone, false);
    assert_eq!(problem_code(&phone), Some("CORE.UNSENT_CHANGES"));
    let text = problem_text(&phone);
    assert!(
        text.starts_with("2 changes haven't reached the server yet."),
        "{text}"
    );
    let Some(CoreError::Failed { retryable, fix, .. }) = status(&phone).1 else {
        panic!("a problem shows");
    };
    assert!(retryable);
    assert_eq!(fix, Some(core_api::FixAction::Retry));
    assert_eq!(status(&phone).0, 2, "nothing was forgotten");
    assert_eq!(play(&phone, ITEM).position_secs, 1200);
    assert_eq!(
        store_contents(&dir.0).0.as_deref(),
        Some(server.url.as_str())
    );
    assert_eq!(
        requests(&server.seen(), "POST", "/api/v1/auth/sign-out"),
        0,
        "a refused sign-out doesn't sign the device out"
    );
    assert!(
        phone.logs_json_lines().contains("CORE.UNSENT_CHANGES"),
        "and it's in the log"
    );

    // The person chooses to sign out anyway. The server still can't be reached; that doesn't
    // stop it.
    let pushes = requests(&server.seen(), "POST", "/api/v1/sync/events");
    assert!(pushes >= 1, "the refused sign-out tried to send them");
    sign_out(&phone, true);
    assert_eq!(status(&phone), (0, None));
    assert_eq!(play(&phone, ITEM).position_secs, 0);
    assert_forgotten(&dir.0, number);
    assert_eq!(
        requests(&server.seen(), "POST", "/api/v1/sync/events"),
        pushes,
        "no last sync this time"
    );
    assert!(
        requests(&server.seen(), "POST", "/api/v1/auth/sign-out") >= 1,
        "it still tried to tell the server"
    );
    assert!(
        phone
            .logs_json_lines()
            .contains("The server couldn't be told about the sign-out"),
        "and logged that it couldn't"
    );
}

#[test]
fn no_token_or_history_bytes_remain_in_the_files_after_sign_out() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let dir = TempDir::new("bytes");
    let phone = device_in("phone", &dir.0);
    let token = token(sim.url());
    use_server(&phone, sim.url(), &token);
    for secs in [60, 120, 180] {
        progress(&phone, ITEM, secs);
        phone.dispatch(Action::SyncNow);
    }
    // A file set aside as unreadable earlier holds the same account's history.
    std::fs::write(
        dir.0.join(format!("{STORE_FILE}.unreadable-1")),
        format!("old copy of {ITEM}"),
    )
    .unwrap();
    assert!(
        holds(&all_bytes(&dir.0), ITEM),
        "the check can see history before the sign-out"
    );
    assert!(!holds(&all_bytes(&dir.0), &token), "never saved at all");

    sign_out(&phone, false);
    let bytes = all_bytes(&dir.0);
    assert!(!holds(&bytes, ITEM), "no history left in any file");
    assert!(!holds(&bytes, &token), "no token in any file");
    assert!(!holds(&bytes, sim.url()), "no server address either");
    assert!(
        !dir.0.join(format!("{STORE_FILE}.unreadable-1")).exists(),
        "the set-aside copy is gone"
    );
    assert!(!phone.logs_json_lines().contains(&token));
    assert_eq!(problem_code(&phone), None);

    // The core holds no token: a sync has no server to go to, and no channel can open.
    phone.dispatch(Action::SyncNow);
    assert_eq!(problem_code(&phone), Some("API.NOT_SIGNED_IN"));
    assert_eq!(sim.violations(), Vec::<String>::new());
}

#[test]
fn the_old_access_token_stops_working_on_the_server() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let phone = device("phone");
    let token = token(sim.url());
    use_server(&phone, sim.url(), &token);
    phone.dispatch(Action::SyncNow);
    sign_out(&phone, false);
    let client = ApiClient::new(sim.url(), PlainHttp::default());
    client.set_access_token(Some(token));
    assert!(client.session().is_err(), "the server refuses it now");
}

#[test]
fn sign_out_stops_the_event_channel() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let tv = Arc::new(device("tv"));
    use_server(&tv, sim.url(), &token(sim.url()));
    let settings = ChannelSettings {
        poll: Duration::from_millis(20),
        ..ChannelSettings::default()
    };
    let channel = open_event_channel(Arc::clone(&tv), settings.clone(), Arc::new(|| {})).unwrap();
    let channel_state = || match tv.snapshot(ScreenId::LiveEvents) {
        ViewState::LiveEvents { channel, .. } => channel,
        other => panic!("wrong screen: {other:?}"),
    };
    assert!(wait_until(
        || channel_state() == EventChannelState::Connected
    ));

    // Forgetting the server goes over no network, so only the core can stop the channel.
    tv.dispatch(Action::ForgetServer);
    assert!(
        wait_until(|| !channel.is_running()),
        "the channel's thread ended"
    );
    assert_eq!(channel_state(), EventChannelState::Offline);
    assert!(
        open_event_channel(Arc::clone(&tv), settings, Arc::new(|| {})).is_err(),
        "no server to open one to"
    );
    channel.close();
}

#[test]
fn forgetting_a_server_goes_over_no_network_and_drops_unsent_changes() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let dir = TempDir::new("forget");
    let phone = device_in("phone", &dir.0);
    use_server(&phone, sim.url(), &token(sim.url()));
    phone.dispatch(Action::SyncNow);
    let number = device_number(&dir.0);
    progress(&phone, ITEM, 500);
    let before = sim.seen().len();

    phone.dispatch(Action::ForgetServer);
    assert_eq!(sim.seen().len(), before, "not one request");
    assert_eq!(status(&phone), (0, None));
    assert_forgotten(&dir.0, number);
    assert_eq!(play(&phone, ITEM).position_secs, 0);
}

#[test]
fn signing_out_with_no_server_named_still_forgets_the_saved_one() {
    // After a restart the app may sign out before naming the server again.
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let dir = TempDir::new("no-link");
    let phone = device_in("phone", &dir.0);
    use_server(&phone, sim.url(), &token(sim.url()));
    progress(&phone, ITEM, 500);
    phone.dispatch(Action::SyncNow);
    let number = device_number(&dir.0);
    progress(&phone, ITEM, 700);
    drop(phone);

    let phone = device_in("phone", &dir.0);
    sign_out(&phone, false);
    assert_eq!(
        problem_code(&phone),
        Some("CORE.UNSENT_CHANGES"),
        "it can't send the change without the server"
    );
    assert!(problem_text(&phone).starts_with("1 change hasn't"));
    sign_out(&phone, true);
    assert_eq!(status(&phone), (0, None));
    assert_forgotten(&dir.0, number);
}

/// Live progress stops at sign-out: a report waiting to be retried is never sent.
#[test]
fn sign_out_stops_live_progress_reports() {
    let refuse = Arc::new(Mutex::new(true));
    let server = {
        let refuse = Arc::clone(&refuse);
        let api = FakeApi::new(Scenario::SignedIn);
        FakeServer::start(move |_, seen| {
            if seen.method == "PUT" && *refuse.lock().unwrap() {
                Reply::HangUp
            } else {
                api.answer(seen).into_reply()
            }
        })
    };
    let tv = device("tv");
    use_server(&tv, &server.url, &core_sim_server::kept_tokens().0);
    tv.dispatch(Action::ServerSession {
        item: ITEM.to_owned(),
        session_id: "a-session".to_owned(),
    });
    tv.dispatch(Action::Player {
        item: ITEM.to_owned(),
        position_secs: 0,
        event: core_api::PlayerEvent::Started,
    });
    let puts = || requests(&server.seen(), "PUT", "/api/v1/playback/sessions/");
    assert!(
        wait_until(|| puts() == 1),
        "the first report went, and failed"
    );
    tv.dispatch(Action::Player {
        item: ITEM.to_owned(),
        position_secs: 5,
        event: core_api::PlayerEvent::Paused,
    });

    tv.dispatch(Action::ForgetServer);
    *refuse.lock().unwrap() = false;
    // The retry would have gone 5 s after the failure.
    std::thread::sleep(Duration::from_millis(5_500));
    assert_eq!(puts(), 1, "nothing more was sent");
}
