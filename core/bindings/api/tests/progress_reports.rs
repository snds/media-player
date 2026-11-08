//! Live progress for the admin view (SRV-292), against the shared fake server: a change of state
//! goes at once, a position at most every 10 s, one request at a time with only the latest sent,
//! a failure waits longer each time, and a session that answers `404` gets nothing more.
//! `progress_real_server.rs` runs a session against the real server binary.
//!
//! The core's clock here is one the test moves by hand, so the 10 s steps and the waits after a
//! failure take no real time.

mod common;

use common::wait_until;
use core_api::{Action, Core, CoreConfig, PlayerEvent, ScreenId, TimeSource, ViewState};
use core_api_client::{HttpRequest, PlainHttp, Transport};
use core_sim_server::{
    Conditions, FakeApi, FakeServer, Reply, Scenario, Seen, SimServer, kept_tokens,
};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

const ITEM: &str = "film";

/// A clock the test moves.
#[derive(Clone)]
struct HandClock(Arc<AtomicU64>);

impl HandClock {
    fn new() -> HandClock {
        HandClock(Arc::new(AtomicU64::new(1_800_000_000_000)))
    }

    fn advance_secs(&self, secs: u64) {
        self.0.fetch_add(secs * 1000, Ordering::SeqCst);
    }
}

impl TimeSource for HandClock {
    fn now_ms(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

fn device(clock: &HandClock) -> Core {
    let config = CoreConfig {
        install_id: "tv".to_owned(),
        profile_id: "profile".to_owned(),
        app_version: "0.0.1".to_owned(),
        surface: "test".to_owned(),
    };
    Core::start(config, Box::new(clock.clone())).unwrap()
}

/// A device signed in to `url` with the kept token, the one the fake's sessions belong to.
fn linked(url: &str, clock: &HandClock) -> Core {
    let core = device(clock);
    core.dispatch(Action::UseServer {
        server_url: url.to_owned(),
        access_token: kept_tokens().0,
    });
    core
}

fn player(core: &Core, position_secs: u32, event: PlayerEvent) {
    core.dispatch(Action::Player {
        item: ITEM.to_owned(),
        position_secs,
        event,
    });
}

fn name_session(core: &Core, session_id: &str) {
    core.dispatch(Action::ServerSession {
        item: ITEM.to_owned(),
        session_id: session_id.to_owned(),
    });
}

/// Sends one request to the fake, signed in with the kept token.
fn call(url: &str, method: &'static str, path: &str, body: Option<Value>) -> (u16, Value) {
    let mut headers = vec![(
        "authorization".to_owned(),
        format!("Bearer {}", kept_tokens().0),
    )];
    if body.is_some() {
        headers.push(("content-type".to_owned(), "application/json".to_owned()));
    }
    let reply = PlainHttp::default()
        .send(&HttpRequest {
            method,
            url: format!("{url}{path}"),
            headers,
            body: body.map(|b| b.to_string().into_bytes()),
            timeout: Duration::from_secs(5),
        })
        .unwrap();
    let json = serde_json::from_slice(&reply.body).unwrap_or(Value::Null);
    (reply.status, json)
}

/// Starts a playback session on the fake, as the host does, and returns its id.
fn start_session(url: &str) -> String {
    let file = core_sim_server::Spec::embedded()
        .example("MediaFile")
        .unwrap()["id"]
        .clone();
    let (status, answer) = call(
        url,
        "POST",
        "/api/v1/playback/sessions",
        Some(json!({"file_id": file, "capabilities": {}})),
    );
    assert_eq!(status, 201);
    answer["session_id"].as_str().unwrap().to_owned()
}

/// The progress reports a server got, in order, as `(position_ms, state)`.
fn reports(seen: &[Seen]) -> Vec<(u64, String)> {
    seen.iter()
        .filter(|s| s.method == "PUT" && s.target.ends_with("/progress"))
        .map(|s| {
            let body = s.json();
            (
                body["position_ms"].as_u64().unwrap(),
                body["state"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

/// Waits for exactly `n` reports: `n` arrive, and no more come in a while after.
fn exactly(seen: impl Fn() -> Vec<Seen>, n: usize) -> Vec<(u64, String)> {
    assert!(
        wait_until(|| reports(&seen()).len() >= n),
        "{n} reports arrived: {:?}",
        reports(&seen())
    );
    std::thread::sleep(Duration::from_millis(300));
    let got = reports(&seen());
    assert_eq!(got.len(), n, "no more than {n}: {got:?}");
    got
}

fn at(secs: u64, state: &str) -> (u64, String) {
    (secs * 1000, state.to_owned())
}

#[test]
fn a_position_goes_at_most_every_ten_seconds_and_the_end_goes_once() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let clock = HandClock::new();
    let tv = linked(sim.url(), &clock);
    let session = start_session(sim.url());
    // Named before playback starts, as a host that starts the session first does.
    name_session(&tv, &session);
    player(&tv, 0, PlayerEvent::Started);
    exactly(|| sim.seen(), 1);
    for s in 1..=25u32 {
        clock.advance_secs(1);
        player(&tv, s, PlayerEvent::Tick);
        if s % 10 == 0 {
            exactly(|| sim.seen(), 1 + s as usize / 10);
        }
    }
    clock.advance_secs(1);
    player(&tv, 26, PlayerEvent::Stopped);
    let got = exactly(|| sim.seen(), 4);
    assert_eq!(
        got,
        [
            at(0, "playing"),
            at(10, "playing"),
            at(20, "playing"),
            at(26, "paused"),
        ],
        "ticks every second, a position every 10 s, and the stop's last position"
    );
    let kept = sim.api.progress(&session).unwrap();
    assert_eq!((kept.position_ms, kept.state.as_str()), (26_000, "paused"));
    // A stopped session sends nothing more.
    clock.advance_secs(20);
    player(&tv, 40, PlayerEvent::Tick);
    exactly(|| sim.seen(), 4);
    assert_eq!(sim.violations(), Vec::<String>::new());
}

#[test]
fn a_change_of_state_goes_at_once() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let clock = HandClock::new();
    let tv = linked(sim.url(), &clock);
    player(&tv, 30, PlayerEvent::Started);
    // Named after playback started: it reports where the player is at once.
    let session = start_session(sim.url());
    clock.advance_secs(1);
    player(&tv, 31, PlayerEvent::Tick);
    assert!(reports(&sim.seen()).is_empty(), "nothing before it's named");
    name_session(&tv, &session);
    exactly(|| sim.seen(), 1);
    let steps = [
        (PlayerEvent::Paused, 32, "paused"),
        (PlayerEvent::Resumed, 32, "playing"),
        (PlayerEvent::Stalled, 33, "buffering"),
        (PlayerEvent::StallEnded, 33, "playing"),
    ];
    for (n, (event, position, _)) in steps.iter().enumerate() {
        clock.advance_secs(1);
        player(&tv, *position, *event);
        exactly(|| sim.seen(), n + 2);
    }
    let got = reports(&sim.seen());
    let mut want = vec![at(31, "playing")];
    want.extend(steps.iter().map(|(_, p, s)| at(u64::from(*p), s)));
    assert_eq!(got, want, "each within a second of the one before");
    assert_eq!(sim.violations(), Vec::<String>::new());
}

#[test]
fn one_request_at_a_time_and_only_the_latest_is_sent() {
    // A server that holds the first report until the test lets it go.
    let api = Arc::new(FakeApi::new(Scenario::SignedIn));
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let (now, most) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicU32::new(0)));
    let server = {
        let (api, gate, now, most) = (api.clone(), gate.clone(), now.clone(), most.clone());
        FakeServer::start(move |_, seen| {
            let report = seen.method == "PUT";
            if report {
                most.fetch_max(now.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                let (open, wake) = &*gate;
                let mut open = open.lock().unwrap();
                while !*open {
                    open = wake.wait(open).unwrap();
                }
            }
            let reply = api.answer(seen).into_reply();
            if report {
                now.fetch_sub(1, Ordering::SeqCst);
            }
            reply
        })
    };
    let clock = HandClock::new();
    let tv = linked(&server.url, &clock);
    let session = start_session(&server.url);
    name_session(&tv, &session);
    player(&tv, 0, PlayerEvent::Started);
    assert!(wait_until(|| reports(&server.seen()).len() == 1));
    // Three changes while the first is on its way.
    for event in [
        PlayerEvent::Paused,
        PlayerEvent::Resumed,
        PlayerEvent::Stalled,
    ] {
        clock.advance_secs(1);
        player(&tv, 1, event);
    }
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(
        reports(&server.seen()).len(),
        1,
        "nothing more is sent while one is on its way"
    );
    {
        let (open, wake) = &*gate;
        *open.lock().unwrap() = true;
        wake.notify_all();
    }
    let got = exactly(|| server.seen(), 2);
    assert_eq!(
        got,
        [at(0, "playing"), at(1, "buffering")],
        "the paused and playing in between were replaced, never sent"
    );
    assert_eq!(most.load(Ordering::SeqCst), 1, "never two at once");
    assert_eq!(api.progress(&session).unwrap().state, "buffering");
    assert_eq!(api.violations(), Vec::<String>::new());
}

#[test]
fn a_session_that_answers_404_gets_nothing_more() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let clock = HandClock::new();
    let tv = linked(sim.url(), &clock);
    let session = start_session(sim.url());
    name_session(&tv, &session);
    player(&tv, 0, PlayerEvent::Started);
    exactly(|| sim.seen(), 1);
    // The session ends on the server, such as by an admin or going idle.
    let (status, _) = call(
        sim.url(),
        "DELETE",
        &format!("/api/v1/playback/sessions/{session}"),
        None,
    );
    assert_eq!(status, 204);
    clock.advance_secs(1);
    player(&tv, 1, PlayerEvent::Paused);
    exactly(|| sim.seen(), 2);
    // Nothing more to that session, whatever the player does.
    for (s, event) in [
        (2, PlayerEvent::Resumed),
        (3, PlayerEvent::Stalled),
        (3, PlayerEvent::StallEnded),
        (20, PlayerEvent::Tick),
        (30, PlayerEvent::Tick),
    ] {
        clock.advance_secs(10);
        player(&tv, s, event);
    }
    exactly(|| sim.seen(), 2);
    // Playback and its watch history carry on as before.
    let ViewState::PlayState { position_secs, .. } = tv.snapshot(ScreenId::PlayState {
        item: ITEM.to_owned(),
    }) else {
        panic!("wrong screen");
    };
    assert_eq!(position_secs, 30);
    // A new start that the host names again reports again.
    let again = start_session(sim.url());
    name_session(&tv, &again);
    let got = exactly(|| sim.seen(), 3);
    assert_eq!(got[2], at(30, "playing"));
    assert_eq!(sim.violations(), Vec::<String>::new());
}

#[test]
fn a_failure_waits_five_seconds_then_longer_each_time() {
    // A server whose progress route always hangs up.
    let failing = Arc::new(Mutex::new(true));
    let server = {
        let failing = failing.clone();
        let api = FakeApi::new(Scenario::SignedIn);
        FakeServer::start(move |_, seen| {
            if seen.method == "PUT" && *failing.lock().unwrap() {
                Reply::HangUp
            } else {
                api.answer(seen).into_reply()
            }
        })
    };
    let clock = HandClock::new();
    let tv = linked(&server.url, &clock);
    let session = start_session(&server.url);
    name_session(&tv, &session);
    player(&tv, 0, PlayerEvent::Started);
    exactly(|| server.seen(), 1);
    // Within 5 s of the failure, changes wait.
    clock.advance_secs(1);
    player(&tv, 1, PlayerEvent::Paused);
    clock.advance_secs(3);
    player(&tv, 1, PlayerEvent::Resumed);
    exactly(|| server.seen(), 1);
    // At 5 s the latest goes, and fails again: now the wait is 10 s.
    clock.advance_secs(1);
    player(&tv, 2, PlayerEvent::Tick);
    let got = exactly(|| server.seen(), 2);
    assert_eq!(got[1], at(1, "playing"), "the latest, not the pause");
    clock.advance_secs(9);
    player(&tv, 11, PlayerEvent::Paused);
    exactly(|| server.seen(), 2);
    // The server is back. At 10 s the latest goes and is taken; after that, no wait.
    *failing.lock().unwrap() = false;
    clock.advance_secs(1);
    player(&tv, 12, PlayerEvent::Tick);
    exactly(|| server.seen(), 3);
    clock.advance_secs(1);
    player(&tv, 12, PlayerEvent::Resumed);
    let got = exactly(|| server.seen(), 4);
    assert_eq!(&got[2..], [at(11, "paused"), at(12, "playing")]);
}

#[test]
fn nothing_is_sent_without_a_server_session_or_a_server() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let clock = HandClock::new();
    // Signed in, but the host names no server session.
    let tv = linked(sim.url(), &clock);
    player(&tv, 0, PlayerEvent::Started);
    for s in 1..=30 {
        clock.advance_secs(1);
        player(&tv, s, PlayerEvent::Tick);
    }
    player(&tv, 30, PlayerEvent::Paused);
    player(&tv, 30, PlayerEvent::Stopped);
    // A session, but no server: offline.
    let session = start_session(sim.url());
    let offline = device(&clock);
    name_session(&offline, &session);
    player(&offline, 0, PlayerEvent::Started);
    clock.advance_secs(11);
    player(&offline, 11, PlayerEvent::Paused);
    std::thread::sleep(Duration::from_millis(300));
    assert!(reports(&sim.seen()).is_empty());
    // Watch history is the same either way: progress reports add nothing to the sync queue.
    let queued = |core: &Core| match core.snapshot(ScreenId::SyncStatus) {
        ViewState::SyncStatus { queued_events, .. } => queued_events,
        _ => unreachable!(),
    };
    let plain = device(&clock);
    player(&plain, 0, PlayerEvent::Started);
    clock.advance_secs(11);
    player(&plain, 11, PlayerEvent::Paused);
    assert_eq!(queued(&offline), queued(&plain));
    // Once there is a server, the named session reports.
    offline.dispatch(Action::UseServer {
        server_url: sim.url().to_owned(),
        access_token: kept_tokens().0,
    });
    clock.advance_secs(1);
    player(&offline, 11, PlayerEvent::Resumed);
    let got = exactly(|| sim.seen(), 1);
    assert_eq!(got, [at(11, "playing")]);
}
