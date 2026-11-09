//! The event channel against the fake server's WebSocket (CORE-022, CORE-090).
//!
//! Each test runs a real loopback connection: sign-in, every event type and an unknown one,
//! reconnects with their waits, the closes that end it for good, pings, the idle rule, and a
//! watch-state event that pulls sync events.

mod common;

use common::{TopOfRange, Waits};
use core_api_client::events::{
    ChannelAuth, ChannelSettings, ChannelState, DecodeError, EventChannel, EventSink, LiveEvent,
    PullOnWatchState, ReceivedEvent, StopReason, Timing,
};
use core_api_client::{ApiClient, PlainHttp};
use core_sim_server::events::{Authed, Seen as HubSeen};
use core_sim_server::{Conditions, Scenario, SimServer, kept_tokens};
use serde_json::json;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(10);

#[derive(Default)]
struct Log {
    events: Vec<ReceivedEvent>,
    states: Vec<ChannelState>,
    rejected: Vec<DecodeError>,
    pulls: u32,
}

/// Writes down everything the channel hands over.
#[derive(Default)]
struct Recorder {
    log: Mutex<Log>,
    changed: Condvar,
}

impl Recorder {
    fn wait_for(&self, test: impl Fn(&Log) -> bool) -> bool {
        let deadline = Instant::now() + WAIT;
        let mut log = self.log.lock().unwrap();
        loop {
            if test(&log) {
                return true;
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            log = self.changed.wait_timeout(log, left).unwrap().0;
        }
    }

    fn states(&self) -> Vec<ChannelState> {
        self.log.lock().unwrap().states.clone()
    }

    fn connected(&self) -> usize {
        self.states()
            .iter()
            .filter(|s| matches!(s, ChannelState::Connected { .. }))
            .count()
    }

    fn stopped(&self) -> Option<StopReason> {
        self.states().into_iter().find_map(|s| match s {
            ChannelState::Stopped(r) => Some(r),
            _ => None,
        })
    }

    fn note_pull(&self) {
        self.log.lock().unwrap().pulls += 1;
        self.changed.notify_all();
    }
}

impl EventSink for Recorder {
    fn on_event(&self, event: &ReceivedEvent) {
        self.log.lock().unwrap().events.push(event.clone());
        self.changed.notify_all();
    }

    fn on_state(&self, state: &ChannelState) {
        self.log.lock().unwrap().states.push(state.clone());
        self.changed.notify_all();
    }

    fn on_rejected(&self, error: &DecodeError) {
        self.log.lock().unwrap().rejected.push(error.clone());
        self.changed.notify_all();
    }
}

fn signed_in(sim: &SimServer) -> Arc<ApiClient<PlainHttp>> {
    let client = ApiClient::new(sim.url(), PlainHttp::default());
    client.set_access_token(Some(kept_tokens().0));
    Arc::new(client)
}

fn quick(auth: ChannelAuth) -> ChannelSettings {
    ChannelSettings {
        auth,
        first_wait: Duration::from_millis(40),
        max_wait: Duration::from_millis(160),
        handshake_timeout: Duration::from_secs(5),
        poll: Duration::from_millis(20),
        ..ChannelSettings::default()
    }
}

fn hub_waits(sim: &SimServer, test: impl Fn(&HubSeen) -> bool) -> bool {
    sim.api.events().wait_for(WAIT, test)
}

fn event_requests(sim: &SimServer) -> Vec<String> {
    sim.seen()
        .into_iter()
        .filter(|s| s.target.starts_with("/api/v1/events"))
        .map(|s| format!("{} {}", s.method, s.target))
        .collect()
}

#[test]
fn bearer_sign_in_opens_the_channel_and_every_event_type_arrives() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let rec = Arc::new(Recorder::default());
    let channel = EventChannel::open(signed_in(&sim), quick(ChannelAuth::Bearer), rec.clone());
    assert!(rec.wait_for(|l| {
        l.states
            .contains(&ChannelState::Connected { resumed: false })
    }));

    let hub = sim.api.events();
    hub.send(
        "library.scan_progressed",
        "scan",
        json!({"library_id": "lib_1", "job_id": "job_1", "state": "running", "files_seen": 12, "files_done": 4}),
    );
    hub.send(
        "library.items_changed",
        "items",
        json!({"library_id": "lib_1", "items": [
            {"id": "itm_1", "kind": "movie", "change": "added", "parent_id": null},
            {"id": "itm_2", "kind": "episode", "change": "updated", "parent_id": "itm_0"}
        ]}),
    );
    hub.send(
        "watch_state.changed",
        "watch_state",
        json!({"profile_id": "prf_1", "by_device_id": "dev_other"}),
    );
    // A type from a later server, which the spec's checker would also accept untouched.
    hub.send_raw(
        &json!({"type": "playlist.shared", "version": 1, "id": "evt_x", "occurred_at_ms": 1,
                "data": {"playlist": {"id": "pl_1"}}})
        .to_string(),
    );
    // A malformed frame: dropped, and the connection carries on.
    hub.send_raw("{\"type\": \"watch_state.changed\", \"version\": 1}");
    hub.send(
        "watch_state.changed",
        "watch_state",
        json!({"profile_id": "prf_1", "by_device_id": "dev_third"}),
    );
    assert!(rec.wait_for(|l| l.events.len() == 6));
    let log = rec.log.lock().unwrap();
    let kinds: Vec<&str> = log
        .events
        .iter()
        .map(|e| match &e.event {
            LiveEvent::Ready(_) => "ready",
            LiveEvent::Closing(_) => "closing",
            LiveEvent::ScanProgressed(_) => "scan",
            LiveEvent::ItemsChanged(_) => "items",
            LiveEvent::WatchStateChanged(_) => "watch",
            LiveEvent::LibraryChanged(_) => "library",
            LiveEvent::Unknown { .. } => "unknown",
        })
        .collect();
    assert_eq!(
        kinds,
        ["ready", "scan", "items", "watch", "unknown", "watch"]
    );
    assert!(matches!(&log.events[1].event, LiveEvent::ScanProgressed(s) if s.files_seen == 12));
    assert!(matches!(&log.events[2].event, LiveEvent::ItemsChanged(i) if i.items.len() == 2));
    assert_eq!(log.rejected.len(), 1, "{:?}", log.rejected);
    drop(log);

    assert_eq!(sim.api.events().seen().opened, [Authed::Bearer]);
    let upgrade = sim
        .seen()
        .into_iter()
        .find(|s| s.target.starts_with("/api/v1/events"))
        .unwrap();
    assert_eq!(
        upgrade.target, "/api/v1/events",
        "no ticket, no token in the URL"
    );
    assert_eq!(
        upgrade.header("authorization"),
        Some(format!("Bearer {}", kept_tokens().0).as_str())
    );
    channel.close();
    assert_eq!(rec.stopped(), Some(StopReason::Closed));
    assert!(hub_waits(&sim, |s| s.client_closes == [Some(1000)] && s.live == 0));
    assert_eq!(sim.violations(), Vec::<String>::new());
}

#[test]
fn a_ticket_works_once_and_each_attempt_asks_for_a_new_one() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let rec = Arc::new(Recorder::default());
    let channel = EventChannel::open(signed_in(&sim), quick(ChannelAuth::Ticket), rec.clone());
    assert!(rec.wait_for(|l| {
        l.states
            .contains(&ChannelState::Connected { resumed: false })
    }));
    sim.api.events().hang_up();
    assert!(rec.wait_for(|l| {
        l.states
            .contains(&ChannelState::Connected { resumed: true })
    }));
    channel.close();

    let seen = sim.seen();
    let tickets = seen
        .iter()
        .filter(|s| s.method == "POST" && s.target == "/api/v1/events/tickets")
        .count();
    let upgrades = event_requests(&sim)
        .into_iter()
        .filter(|r| r.starts_with("GET"))
        .collect::<Vec<_>>();
    assert_eq!(tickets, 2);
    assert_eq!(upgrades.len(), 2);
    assert_ne!(upgrades[0], upgrades[1], "a fresh ticket each time");
    let token = kept_tokens().0;
    for s in seen
        .iter()
        .filter(|s| s.target.starts_with("/api/v1/events?"))
    {
        assert!(s.target.starts_with("/api/v1/events?ticket=mpe_sim"));
        assert!(!s.target.contains(&token));
        assert_eq!(s.header("authorization"), None, "the ticket alone signs in");
    }
    assert_eq!(
        sim.api.events().seen().opened,
        [Authed::Ticket, Authed::Ticket]
    );
    assert_eq!(sim.violations(), Vec::<String>::new());
}

#[test]
fn a_refused_token_stops_the_channel_without_retrying() {
    let sim = SimServer::start(Scenario::TokenRevoked, Conditions::none());
    let rec = Arc::new(Recorder::default());
    let channel = EventChannel::open(signed_in(&sim), quick(ChannelAuth::Bearer), rec.clone());
    assert!(rec.wait_for(|l| {
        l.states
            .iter()
            .any(|s| matches!(s, ChannelState::Stopped(_)))
    }));
    assert_eq!(rec.stopped(), Some(StopReason::NotSignedIn));
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(event_requests(&sim).len(), 1);
    assert!(!channel.is_running());

    // No token at all stops it before anything is sent.
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let rec = Arc::new(Recorder::default());
    let client = Arc::new(ApiClient::new(sim.url(), PlainHttp::default()));
    let _channel = EventChannel::open(client.clone(), quick(ChannelAuth::Bearer), rec.clone());
    assert!(rec.wait_for(|l| {
        l.states
            .iter()
            .any(|s| matches!(s, ChannelState::Stopped(_)))
    }));
    assert_eq!(rec.stopped(), Some(StopReason::NotSignedIn));
    let _ticketed = EventChannel::open(client, quick(ChannelAuth::Ticket), rec.clone());
    assert!(rec.wait_for(|l| {
        l.states
            .iter()
            .filter(|s| **s == ChannelState::Stopped(StopReason::NotSignedIn))
            .count()
            == 2
    }));
    assert!(sim.seen().is_empty());
}

#[test]
fn drops_are_retried_with_doubling_capped_waits_that_restart_after_ready() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    sim.api.events().hang_up_next(4);
    let rec = Arc::new(Recorder::default());
    let waits = Waits::default();
    let settings = ChannelSettings {
        first_wait: Duration::from_secs(1),
        max_wait: Duration::from_secs(4),
        ..quick(ChannelAuth::Bearer)
    };
    let timing = Timing {
        jitter: Box::new(TopOfRange),
        sleeper: Some(Box::new(waits.clone())),
    };
    let channel = EventChannel::open_with(signed_in(&sim), settings, rec.clone(), timing);
    assert!(rec.wait_for(|l| {
        l.states
            .contains(&ChannelState::Connected { resumed: false })
    }));
    let secs = |w: Vec<Duration>| w.iter().map(Duration::as_secs).collect::<Vec<_>>();
    assert_eq!(secs(waits.taken()), [1, 2, 4, 4]);
    let attempts: Vec<u32> = rec
        .states()
        .iter()
        .filter_map(|s| match s {
            ChannelState::Connecting { attempt } => Some(*attempt),
            _ => None,
        })
        .collect();
    assert_eq!(attempts, [0, 1, 2, 3, 4]);

    // After a connection that got as far as ready, the count starts again.
    sim.api.events().hang_up();
    assert!(rec.wait_for(|l| {
        l.states
            .contains(&ChannelState::Connected { resumed: true })
    }));
    assert_eq!(secs(waits.taken()), [1, 2, 4, 4, 1]);
    channel.close();
    assert_eq!(sim.violations(), Vec::<String>::new());
}

#[test]
fn closes_that_can_recover_reconnect() {
    for (code, closing) in [
        (4003, None),
        (4004, Some("idle")),
        (1001, Some("server_stopping")),
    ] {
        let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
        let rec = Arc::new(Recorder::default());
        let channel = EventChannel::open(signed_in(&sim), quick(ChannelAuth::Bearer), rec.clone());
        assert!(rec.wait_for(|l| {
            !l.states.is_empty()
                && l.states
                    .contains(&ChannelState::Connected { resumed: false })
        }));
        sim.api.events().close(code, "bye", closing);
        assert!(
            rec.wait_for(|l| l
                .states
                .contains(&ChannelState::Connected { resumed: true })),
            "{code}"
        );
        assert_eq!(sim.api.events().seen().opened.len(), 2, "{code}");
        // It answered the server's close with the same code.
        assert!(hub_waits(&sim, |s| s.client_closes.first() == Some(&Some(code))));
        channel.close();
        assert_eq!(sim.violations(), Vec::<String>::new());
    }
}

#[test]
fn a_sign_out_or_replaced_close_is_final() {
    // Signing out through the API: the fake closes with 4001 after connection.closing, and
    // the token no longer works anyway.
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let rec = Arc::new(Recorder::default());
    let client = signed_in(&sim);
    let channel = EventChannel::open(client.clone(), quick(ChannelAuth::Bearer), rec.clone());
    assert!(rec.wait_for(|l| {
        l.states
            .contains(&ChannelState::Connected { resumed: false })
    }));
    client.sign_out().unwrap();
    assert!(rec.wait_for(|l| {
        l.states
            .iter()
            .any(|s| matches!(s, ChannelState::Stopped(_)))
    }));
    assert_eq!(rec.stopped(), Some(StopReason::SignedOut));
    assert!(rec.wait_for(|l| {
        l.events
            .iter()
            .any(|e| matches!(e.event, LiveEvent::Closing(_)))
    }));
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(sim.api.events().seen().opened.len(), 1);
    assert_eq!(event_requests(&sim).len(), 1, "no second attempt");
    assert!(!channel.is_running());

    // The close code alone, with the token still good, also ends it: reconnecting would
    // succeed here, so only the rule stops it.
    for (code, closing, reason) in [
        (4001, None, StopReason::SignedOut),
        (4002, None, StopReason::Replaced),
        (4002, Some("replaced"), StopReason::Replaced),
    ] {
        let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
        let rec = Arc::new(Recorder::default());
        let channel = EventChannel::open(signed_in(&sim), quick(ChannelAuth::Bearer), rec.clone());
        assert!(rec.wait_for(|l| {
            l.states
                .contains(&ChannelState::Connected { resumed: false })
        }));
        sim.api.events().close(code, "bye", closing);
        assert!(rec.wait_for(|l| {
            l.states
                .iter()
                .any(|s| matches!(s, ChannelState::Stopped(_)))
        }));
        assert_eq!(rec.stopped(), Some(reason), "{code}");
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(sim.api.events().seen().opened.len(), 1, "{code}");
        assert!(!channel.is_running());
        assert_eq!(sim.violations(), Vec::<String>::new());
    }
}

#[test]
fn pings_are_answered_with_their_payload() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let rec = Arc::new(Recorder::default());
    let channel = EventChannel::open(signed_in(&sim), quick(ChannelAuth::Bearer), rec.clone());
    assert!(rec.wait_for(|l| {
        l.states
            .contains(&ChannelState::Connected { resumed: false })
    }));
    sim.api.events().ping(b"hb-1");
    sim.api.events().ping(b"");
    assert!(hub_waits(&sim, |s| s.pongs.len() == 2));
    assert_eq!(sim.api.events().seen().pongs, [b"hb-1".to_vec(), vec![]]);
    channel.close();
    // Every frame the client sent was masked and under 4 KiB, or the fake would say.
    assert_eq!(sim.violations(), Vec::<String>::new());
}

#[test]
fn a_connection_quiet_for_the_idle_limit_is_opened_again() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    // The fake never pings, and says it would close after 1 s of silence.
    sim.api.events().set_keepalive(1, 1);
    let rec = Arc::new(Recorder::default());
    let started = Instant::now();
    let channel = EventChannel::open(signed_in(&sim), quick(ChannelAuth::Bearer), rec.clone());
    assert!(rec.wait_for(|l| {
        l.states
            .contains(&ChannelState::Connected { resumed: true })
    }));
    let took = started.elapsed();
    assert!(took >= Duration::from_millis(900), "{took:?}");
    assert!(sim.api.events().seen().opened.len() >= 2);

    // Pings keep it open: with one every 300 ms for 1.5 s, there's no second reconnect.
    let opened = sim.api.events().seen().opened.len();
    for _ in 0..5 {
        std::thread::sleep(Duration::from_millis(300));
        sim.api.events().ping(b"alive");
    }
    assert_eq!(sim.api.events().seen().opened.len(), opened);
    channel.close();
    assert_eq!(sim.violations(), Vec::<String>::new());
}

#[test]
fn an_event_over_the_size_limit_ends_the_connection_and_it_reconnects() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let rec = Arc::new(Recorder::default());
    let settings = ChannelSettings {
        max_event_bytes: 512,
        ..quick(ChannelAuth::Bearer)
    };
    let channel = EventChannel::open(signed_in(&sim), settings, rec.clone());
    assert!(rec.wait_for(|l| {
        l.states
            .contains(&ChannelState::Connected { resumed: false })
    }));
    sim.api.events().send_raw(&"x".repeat(2_000));
    assert!(rec.wait_for(|l| {
        l.states
            .contains(&ChannelState::Connected { resumed: true })
    }));
    assert!(hub_waits(&sim, |s| s.client_closes.first() == Some(&Some(1009))));
    assert_eq!(rec.log.lock().unwrap().rejected.len(), 0);
    channel.close();
}

#[test]
fn a_watch_state_event_pulls_sync_events_and_so_does_a_reconnect() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let client = signed_in(&sim);
    let rec = Arc::new(Recorder::default());
    let puller = Arc::clone(&client);
    let noted = Arc::clone(&rec);
    let sink = Arc::new(PullOnWatchState::new(rec.clone(), move || {
        let page = puller
            .pull_sync_events(None, Some(50))
            .expect("the fake answers");
        // Nothing was pushed, so the fake's log is empty and its cursor at the start.
        assert!(page.events.is_empty());
        assert_eq!(page.next_cursor, "0");
        noted.note_pull();
    }));
    let channel = EventChannel::open(client, quick(ChannelAuth::Bearer), sink);
    assert!(rec.wait_for(|l| {
        l.states
            .contains(&ChannelState::Connected { resumed: false })
    }));
    let pulls = || {
        sim.seen()
            .iter()
            .filter(|s| s.method == "GET" && s.target.starts_with("/api/v1/sync/events"))
            .count()
    };
    assert_eq!(pulls(), 0, "nothing to pull yet");

    // Library events don't pull.
    sim.api.events().send(
        "library.scan_progressed",
        "scan",
        json!({"library_id": "lib_1", "state": "finished", "files_seen": 1, "files_done": 1}),
    );
    sim.api.events().send(
        "watch_state.changed",
        "watch_state",
        json!({"profile_id": "prf_1", "by_device_id": "dev_other"}),
    );
    assert!(rec.wait_for(|l| l.pulls == 1));
    assert_eq!(pulls(), 1);
    let target = sim
        .seen()
        .into_iter()
        .find(|s| s.target.starts_with("/api/v1/sync/events"))
        .unwrap()
        .target;
    assert_eq!(target, "/api/v1/sync/events?limit=50");

    // Events sent while disconnected are lost, so a reconnect pulls too.
    sim.api.events().hang_up();
    assert!(rec.wait_for(|l| l.pulls == 2));
    assert_eq!(pulls(), 2);
    channel.close();
    assert_eq!(sim.violations(), Vec::<String>::new());
}

#[test]
fn closing_ends_a_long_wait_at_once() {
    // Nothing listens, so the channel waits; closing must not sit out the wait.
    let client = Arc::new(ApiClient::new(
        &common::closed_address(),
        PlainHttp::default(),
    ));
    client.set_access_token(Some("mpa_x".to_owned()));
    let rec = Arc::new(Recorder::default());
    let settings = ChannelSettings {
        first_wait: Duration::from_secs(60),
        ..quick(ChannelAuth::Bearer)
    };
    let channel = EventChannel::open(client, settings, rec.clone());
    assert!(rec.wait_for(|l| {
        l.states
            .iter()
            .any(|s| matches!(s, ChannelState::Waiting { .. }))
    }));
    let started = Instant::now();
    channel.close();
    assert!(started.elapsed() < Duration::from_secs(5));
    assert_eq!(rec.stopped(), Some(StopReason::Closed));
}

#[test]
fn an_address_this_transport_cannot_reach_stops_for_good() {
    let client = Arc::new(ApiClient::new(
        "https://example.invalid",
        PlainHttp::default(),
    ));
    client.set_access_token(Some("mpa_x".to_owned()));
    let rec = Arc::new(Recorder::default());
    let _channel = EventChannel::open(client, quick(ChannelAuth::Bearer), rec.clone());
    assert!(rec.wait_for(|l| {
        l.states
            .iter()
            .any(|s| matches!(s, ChannelState::Stopped(_)))
    }));
    assert!(matches!(rec.stopped(), Some(StopReason::Unsupported(_))));
    assert_eq!(rec.connected(), 0);
}

#[test]
fn an_upgrade_with_the_wrong_accept_key_is_not_trusted() {
    use core_api_client::events::{EventSocket, OpenError, SignIn};
    use core_sim_server::Upgrade;
    use core_sim_server::http::Reply;
    // A server that says 101 but didn't hash our key: maybe a proxy, maybe not a WebSocket.
    let server = core_sim_server::FakeServer::start(|_, seen| {
        let key = seen.header("sec-websocket-key").unwrap_or_default();
        let wrong = core_websocket::accept_key(&format!("{key}x"));
        Reply::Upgrade(Upgrade::new(wrong, |_, _| {}))
    });
    let opened = EventSocket::open(
        &server.url,
        SignIn::Bearer("mpa_x"),
        Duration::from_secs(5),
        1024,
    );
    assert_eq!(
        opened.err(),
        Some(OpenError::BadHandshake("the accept key doesn't match"))
    );
    // The right key opens.
    let server = core_sim_server::FakeServer::start(|_, seen| {
        let key = seen.header("sec-websocket-key").unwrap_or_default();
        Reply::Upgrade(Upgrade::new(core_websocket::accept_key(key), |_, _| {}))
    });
    let opened = EventSocket::open(
        &server.url,
        SignIn::Bearer("mpa_x"),
        Duration::from_secs(5),
        1024,
    );
    assert!(opened.is_ok(), "{opened:?}");
    // A refusal carries the server's problem.
    let server = core_sim_server::FakeServer::start(|_, _| {
        core_sim_server::http::problem(403, "AUTH.FORBIDDEN", false, None)
    });
    match EventSocket::open(
        &server.url,
        SignIn::Ticket("mpe_x"),
        Duration::from_secs(5),
        1024,
    ) {
        Err(OpenError::Refused {
            status: 403,
            problem: Some(p),
        }) => assert_eq!(p.code, "AUTH.FORBIDDEN"),
        other => panic!("{other:?}"),
    }
    assert_eq!(server.seen()[0].target, "/api/v1/events?ticket=mpe_x");
}
