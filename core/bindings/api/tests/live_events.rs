//! Events reaching the UI layer through the facade (CORE-022): from a host that holds the
//! WebSocket (`Action::ServerEvent`), and from the core's own channel through `EventSink`.

use core_api::{
    Action, ChangedItemView, Core, CoreConfig, EventChannelState, ScanProgressView, ScanStateView,
    ScreenId, TimeSource, ViewState,
};
use core_api_client::events::{ChannelAuth, ChannelSettings, EventChannel};
use core_api_client::{ApiClient, PlainHttp};
use core_sim_server::{Conditions, Scenario, SimServer, kept_tokens};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::{Duration, Instant};

struct FixedTime;

impl TimeSource for FixedTime {
    fn now_ms(&self) -> u64 {
        1_800_000_000_000
    }
}

fn core() -> Core {
    let config = CoreConfig {
        install_id: "install".to_owned(),
        profile_id: "profile".to_owned(),
        app_version: "0.0.1".to_owned(),
        surface: "test".to_owned(),
    };
    Core::start(config, Box::new(FixedTime)).unwrap()
}

fn event(event_type: &str, member: &str, data: Value) -> Action {
    Action::ServerEvent {
        text: json!({
            "type": event_type, "version": 1, "id": "evt_1", "occurred_at_ms": 1,
            "data": { member: data },
        })
        .to_string(),
    }
}

struct Live {
    channel: EventChannelState,
    scans: Vec<ScanProgressView>,
    changed_items: Vec<ChangedItemView>,
    sync_pulls_wanted: u32,
    ignored_events: u32,
    rejected_events: u32,
}

fn live(core: &Core) -> Live {
    match core.snapshot(ScreenId::LiveEvents) {
        ViewState::LiveEvents {
            channel,
            scans,
            changed_items,
            sync_pulls_wanted,
            ignored_events,
            rejected_events,
        } => Live {
            channel,
            scans,
            changed_items,
            sync_pulls_wanted,
            ignored_events,
            rejected_events,
        },
        other => panic!("wrong screen: {other:?}"),
    }
}

fn changed_screens(core: &Core) -> Vec<ScreenId> {
    core.take_changes().into_iter().map(|c| c.screen).collect()
}

#[test]
fn a_hosts_events_reach_the_live_events_screen() {
    let core = core();
    let before = live(&core);
    assert_eq!(before.channel, EventChannelState::Offline);
    assert!(before.scans.is_empty() && before.changed_items.is_empty());

    core.dispatch(event(
        "library.scan_progressed",
        "scan",
        json!({"library_id": "lib_1", "state": "running", "files_seen": 10, "files_done": 2}),
    ));
    core.dispatch(event(
        "library.scan_progressed",
        "scan",
        json!({"library_id": "lib_1", "state": "finished", "files_seen": 10, "files_done": 10}),
    ));
    assert_eq!(
        changed_screens(&core),
        [ScreenId::LiveEvents, ScreenId::LiveEvents]
    );
    core.dispatch(event(
        "library.items_changed",
        "items",
        json!({"library_id": "lib_1", "items": [
            {"id": "itm_1", "kind": "movie", "change": "added"},
            {"id": "itm_2", "kind": "hologram", "change": "updated", "parent_id": "itm_0"}
        ]}),
    ));
    let state = live(&core);
    assert_eq!(
        state.scans,
        [ScanProgressView {
            library_id: "lib_1".to_owned(),
            state: ScanStateView::Finished,
            files_seen: 10,
            files_done: 10,
        }]
    );
    assert_eq!(state.changed_items.len(), 2);
    assert_eq!(
        state.changed_items[1].kind, "other",
        "a kind from the future"
    );
    assert!(state.changed_items[0].added && !state.changed_items[1].added);
    assert_eq!(state.sync_pulls_wanted, 0);
    changed_screens(&core);

    // Another device changed watch state: the core wants a pull, and sync status changes.
    core.dispatch(event(
        "watch_state.changed",
        "watch_state",
        json!({"profile_id": "prf_1", "by_device_id": "dev_2"}),
    ));
    assert_eq!(live(&core).sync_pulls_wanted, 1);
    assert_eq!(
        changed_screens(&core),
        [ScreenId::LiveEvents, ScreenId::SyncStatus]
    );

    // An unknown type is counted and skipped; a broken message is counted and logged.
    core.dispatch(event("playlist.shared", "playlist", json!({"id": "pl_1"})));
    core.dispatch(Action::ServerEvent {
        text: "{\"type\": \"watch_state.changed\", \"secret\": \"itm_hidden\"".to_owned(),
    });
    let state = live(&core);
    assert_eq!((state.ignored_events, state.rejected_events), (1, 1));
    assert_eq!(state.sync_pulls_wanted, 1, "a broken event pulls nothing");
    let logs = core.logs_json_lines();
    assert_eq!(logs.matches("event channel could not be read").count(), 1);
    assert!(
        !logs.contains("itm_hidden"),
        "none of the message is logged"
    );
}

#[test]
fn a_reconnect_wants_a_pull_but_the_first_connect_does_not() {
    let core = core();
    for state in [
        EventChannelState::Connecting,
        EventChannelState::Connected,
        EventChannelState::Connected,
    ] {
        core.dispatch(Action::EventChannel { state });
    }
    assert_eq!(live(&core).sync_pulls_wanted, 0);
    core.dispatch(Action::EventChannel {
        state: EventChannelState::Reconnecting,
    });
    core.dispatch(Action::EventChannel {
        state: EventChannelState::Connected,
    });
    let state = live(&core);
    assert_eq!(state.channel, EventChannelState::Connected);
    assert_eq!(state.sync_pulls_wanted, 1);
    core.dispatch(Action::EventChannel {
        state: EventChannelState::SignedOut,
    });
    assert_eq!(live(&core).channel, EventChannelState::SignedOut);
}

#[test]
fn the_changed_items_list_keeps_the_newest_hundred() {
    let core = core();
    for batch in 0..3 {
        let items: Vec<Value> = (0..50)
            .map(
                |i| json!({"id": format!("itm_{batch}_{i}"), "kind": "episode", "change": "added"}),
            )
            .collect();
        core.dispatch(event(
            "library.items_changed",
            "items",
            json!({"library_id": "lib_1", "items": items}),
        ));
    }
    let state = live(&core);
    assert_eq!(state.changed_items.len(), 100);
    assert_eq!(state.changed_items[0].item_id, "itm_1_0");
    assert_eq!(state.changed_items[99].item_id, "itm_2_49");
}

fn wait_until(core: &Core, test: impl Fn(&Live) -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if test(&live(core)) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

#[test]
fn the_cores_own_channel_feeds_the_facade() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let client = ApiClient::new(sim.url(), PlainHttp::default());
    client.set_access_token(Some(kept_tokens().0));
    let client = Arc::new(client);
    let core = Arc::new(core());
    let settings = ChannelSettings {
        auth: ChannelAuth::Bearer,
        poll: Duration::from_millis(20),
        ..ChannelSettings::default()
    };
    let channel = EventChannel::open(client.clone(), settings, core.clone());
    assert!(wait_until(&core, |l| l.channel == EventChannelState::Connected));

    sim.api.events().send(
        "watch_state.changed",
        "watch_state",
        json!({"profile_id": "prf_1", "by_device_id": "dev_2"}),
    );
    sim.api.events().send(
        "library.items_changed",
        "items",
        json!({"library_id": "lib_1", "items": [{"id": "itm_1", "kind": "movie", "change": "added"}]}),
    );
    assert!(wait_until(&core, |l| l.sync_pulls_wanted == 1
        && l.changed_items.len() == 1));
    let screens = changed_screens(&core);
    assert!(screens.contains(&ScreenId::LiveEvents));
    assert!(screens.contains(&ScreenId::SyncStatus));

    client.sign_out().unwrap();
    assert!(wait_until(&core, |l| l.channel == EventChannelState::SignedOut));
    assert!(!channel.is_running());
    assert_eq!(sim.violations(), Vec::<String>::new());
}
