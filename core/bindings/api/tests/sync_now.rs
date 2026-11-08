//! `Action::UseServer` and `Action::SyncNow` (CORE-159), against the shared fake server, which
//! stores pushes, serves pulls by cursor and refuses numbers it didn't give, like the server.
//! `sync_real_server.rs` runs the same round against the real server binary.

mod common;

use common::*;
use core_api::{Action, ChannelSettings, ScreenId, open_event_channel};
use core_api_client::generated::PasswordSignIn;
use core_api_client::{ApiClient, PlainHttp};
use core_sim_server::{Conditions, Scenario, SimServer, closed_address};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

/// A fresh sign-in: the fake gives each one its own device and sync number.
fn token(sim: &SimServer) -> String {
    let client = ApiClient::new(sim.url(), PlainHttp::default());
    client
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

fn linked(sim: &SimServer, install: &str) -> core_api::Core {
    let core = device(install);
    use_server(&core, sim.url(), &token(sim));
    core
}

fn no_violations(sim: &SimServer) {
    assert_eq!(sim.violations(), Vec::<String>::new());
}

#[test]
fn a_change_on_one_device_reaches_another_through_the_server() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let phone = linked(&sim, "phone");
    let tv = linked(&sim, "tv");

    progress(&phone, "film", 1200);
    phone.dispatch(Action::MarkWatched {
        item: "other".to_owned(),
    });
    assert_eq!(status(&phone).0, 2);
    phone.take_changes();
    phone.dispatch(Action::SyncNow);
    assert_eq!(status(&phone), (0, None), "pushed and acknowledged");
    let screens: Vec<ScreenId> = phone.take_changes().into_iter().map(|c| c.screen).collect();
    assert_eq!(
        screens,
        [ScreenId::SyncStatus],
        "its own events change no item"
    );

    // The server holds them under the numbers it gave, not the core's own.
    let log = sim.api.sync_log();
    assert_eq!(log.len(), 2);
    let device = log[0]["device_id"].as_u64().unwrap();
    assert!(
        device > 3 && device < 100,
        "a number the fake gave: {device}"
    );
    assert_eq!(log[0]["profile_sync_id"], 1);
    assert_eq!(log[0]["kind"], "progress");

    assert_eq!(play(&tv, "film").position_secs, 0);
    tv.dispatch(Action::SyncNow);
    assert_eq!(play(&tv, "film").position_secs, 1200);
    assert_eq!(play(&tv, "other").watched, Some(true));
    let screens: Vec<ScreenId> = tv.take_changes().into_iter().map(|c| c.screen).collect();
    for item in ["film", "other"] {
        assert!(
            screens.contains(&ScreenId::PlayState {
                item: item.to_owned()
            }),
            "{screens:?}"
        );
    }
    assert_eq!(status(&tv), (0, None));

    // A second round sends nothing again and changes nothing.
    phone.dispatch(Action::SyncNow);
    tv.dispatch(Action::SyncNow);
    assert_eq!(sim.api.sync_log().len(), 2);
    assert_eq!(play(&tv, "film").position_secs, 1200);
    no_violations(&sim);
}

#[test]
fn changes_made_before_the_first_sync_keep_their_meaning_under_the_new_number() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let phone = device("phone");
    // Offline, before any server: some progress, then Start over, which clears it.
    progress(&phone, "film", 600);
    phone.dispatch(Action::StartOver {
        item: "film".to_owned(),
    });
    progress(&phone, "show", 90);
    use_server(&phone, sim.url(), &token(&sim));
    phone.dispatch(Action::SyncNow);
    assert_eq!(status(&phone), (0, None));

    let log = sim.api.sync_log();
    assert_eq!(log.len(), 3);
    let device = &log[0]["device_id"];
    assert!(log.iter().all(|e| &e["device_id"] == device));
    // The reset's mark moved to the new number with its events.
    assert_eq!(log[1]["kind"], "reset");
    assert_eq!(log[1]["seen"][0]["device_id"], *device);

    let tv = linked(&sim, "tv");
    tv.dispatch(Action::SyncNow);
    assert_eq!(play(&tv, "film").position_secs, 0, "Start over still holds");
    assert_eq!(play(&tv, "show").position_secs, 90);
    assert_eq!(play(&phone, "film").position_secs, 0);
    no_violations(&sim);
}

#[test]
fn a_failed_round_shows_its_problem_and_loses_nothing() {
    let core = device("phone");
    progress(&core, "film", 300);
    core.dispatch(Action::SyncNow);
    assert_eq!(problem_code(&core), Some("API.NOT_SIGNED_IN"));

    use_server(&core, &closed_address(), "mpa_any");
    core.dispatch(Action::SyncNow);
    assert_eq!(problem_code(&core), Some("NET.SERVER_UNREACHABLE"));
    assert_eq!(status(&core).0, 1, "still queued");
    let log = core.logs_json_lines();
    assert!(log.contains("NET.SERVER_UNREACHABLE"), "{log}");
    assert!(!log.contains("mpa_any"), "the token never reaches the log");

    // The same core, pointed at a server that works, catches up.
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    use_server(&core, sim.url(), &token(&sim));
    core.dispatch(Action::SyncNow);
    assert_eq!(status(&core), (0, None));
    assert_eq!(sim.api.sync_log().len(), 1);
    no_violations(&sim);
}

#[test]
fn a_refused_token_shows_as_a_sign_in_problem_and_a_new_token_fixes_it() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let core = device("phone");
    use_server(&core, sim.url(), "mpa_not_a_token");
    progress(&core, "film", 30);
    core.dispatch(Action::SyncNow);
    assert_eq!(problem_code(&core), Some("AUTH.TOKEN_INVALID"));
    use_server(&core, sim.url(), &token(&sim));
    core.dispatch(Action::SyncNow);
    assert_eq!(status(&core), (0, None));
    no_violations(&sim);
}

#[test]
fn once_synced_the_core_wont_switch_servers() {
    let first = SimServer::start(Scenario::SignedIn, Conditions::none());
    let second = SimServer::start(Scenario::SignedIn, Conditions::none());
    let core = linked(&first, "phone");
    progress(&core, "film", 30);
    core.dispatch(Action::SyncNow);
    assert_eq!(status(&core), (0, None));
    use_server(&core, second.url(), &token(&second));
    assert_eq!(problem_code(&core), Some("CORE.BAD_REQUEST"));
    progress(&core, "film", 60);
    core.dispatch(Action::SyncNow);
    assert_eq!(
        first.api.sync_log().len(),
        2,
        "it still syncs with the first"
    );
    assert!(second.api.sync_log().is_empty());
}

#[test]
fn a_pull_runs_page_after_page_until_caught_up() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let phone = linked(&sim, "phone");
    for i in 0..450u32 {
        progress(&phone, &format!("ep{i}"), i + 1);
    }
    phone.dispatch(Action::SyncNow);
    assert_eq!(sim.api.sync_log().len(), 450);
    let tv = linked(&sim, "tv");
    tv.dispatch(Action::SyncNow);
    let pulls = sim
        .seen()
        .iter()
        .filter(|s| s.method == "GET" && s.target.starts_with("/api/v1/sync/events"))
        .count();
    // Each device pulls 200, 200 and 50, then an empty page. The phone gets its own events
    // back, which is how a pull acknowledges what a lost push reply didn't.
    assert_eq!(pulls, 8);
    assert_eq!(play(&tv, "ep0").position_secs, 1);
    assert_eq!(play(&tv, "ep449").position_secs, 450);
    no_violations(&sim);
}

#[test]
fn the_cores_own_channel_pulls_when_another_device_changes_watch_state() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let phone = linked(&sim, "phone");
    let tv = Arc::new(linked(&sim, "tv"));
    let told = Arc::new(AtomicU32::new(0));
    let counter = Arc::clone(&told);
    let after = Arc::new(move || {
        counter.fetch_add(1, Ordering::SeqCst);
    });
    let settings = ChannelSettings {
        poll: Duration::from_millis(20),
        ..ChannelSettings::default()
    };
    let channel = open_event_channel(Arc::clone(&tv), settings, after).unwrap();
    assert!(wait_until(|| sim.api.events().seen().live == 1));

    progress(&phone, "film", 2400);
    phone.dispatch(Action::SyncNow);
    // The fake tells every channel, as `watch_state.changed`; the TV pulls by itself.
    assert!(wait_until(|| play(&tv, "film").position_secs == 2400));
    // The screen change is named when the round ends, a moment after the position lands,
    // so wait for it rather than read it once.
    let film = ScreenId::PlayState {
        item: "film".to_owned(),
    };
    let screens = std::sync::Mutex::new(Vec::new());
    assert!(
        wait_until(|| {
            let mut seen = screens.lock().unwrap();
            seen.extend(tv.take_changes().into_iter().map(|c| c.screen));
            seen.contains(&film) && told.load(Ordering::SeqCst) > 0
        }),
        "the film's screen changed and the host heard of it: {:?}",
        screens.lock().unwrap()
    );
    channel.close();
    no_violations(&sim);
}

#[test]
fn the_channel_needs_a_server_first() {
    let core = Arc::new(device("phone"));
    let err = open_event_channel(core, ChannelSettings::default(), Arc::new(|| {})).unwrap_err();
    let core_api::CoreError::Failed { code, .. } = err;
    assert_eq!(core_errors::ErrorCode::from(code).id(), "API.NOT_SIGNED_IN");
}
