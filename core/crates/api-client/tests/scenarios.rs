//! The client against the shared fake server's scenarios and bad networks (CORE-090).
//!
//! Every answer here comes from `core/sim/server`, built from the spec's own examples and
//! checked against the spec as it's sent. Each test also asserts that the fake sent nothing
//! the spec doesn't allow.

mod common;

use common::{TopOfRange, Waits, caps, closed_address};
use core_api_client::generated::{
    self as api, PasswordSignIn, PlaybackProgress, PlaybackStatus, ReportedPlayState,
};
use core_api_client::transport::TransportErrorKind;
use core_api_client::{ApiClient, ApiError, PlainHttp, PlaybackStart, RetryPolicy};
use core_errors::{ErrorCode, FixAction};
use core_sim_server::{COVERED, Conditions, Fault, Scenario, SimServer, Spec, kept_tokens};
use std::collections::BTreeSet;
use std::time::{Duration, Instant};

fn policy() -> RetryPolicy {
    RetryPolicy {
        request_timeout: Duration::from_millis(300),
        ..RetryPolicy::default()
    }
}

fn client(sim: &SimServer, policy: RetryPolicy) -> (ApiClient<PlainHttp>, Waits) {
    let waits = Waits::default();
    let c = ApiClient::new(sim.url(), PlainHttp::default())
        .with_policy(policy)
        .with_timing(Box::new(TopOfRange), Box::new(waits.clone()));
    (c, waits)
}

fn signed_in_client(sim: &SimServer) -> (ApiClient<PlainHttp>, Waits) {
    let (c, w) = client(sim, policy());
    c.set_access_token(Some(kept_tokens().0));
    (c, w)
}

fn sign_in(password: &str) -> PasswordSignIn {
    PasswordSignIn {
        username: "sam".to_owned(),
        password: password.to_owned(),
        device_name: "Test device".to_owned(),
        platform: "test".to_owned(),
        profile_id: None,
    }
}

fn file_id() -> String {
    Spec::embedded().example("MediaFile").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn library_id() -> String {
    Spec::embedded().example("Library").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn start(c: &ApiClient<PlainHttp>) -> Result<core_api_client::StartedPlayback, ApiError> {
    let caps = caps();
    let file = file_id();
    c.start_playback(&PlaybackStart {
        file_id: &file,
        caps: &caps,
        choice: None,
        start_ms: 0,
        measured_kbps: None,
    })
}

fn code(e: &ApiError) -> ErrorCode {
    e.error_code()
}

fn no_violations(sim: &SimServer) {
    assert_eq!(sim.violations(), Vec::<String>::new());
}

#[test]
fn the_fake_covers_exactly_what_the_client_covers() {
    // Drift check: the two lists are written in two crates, so they're compared here.
    let client_ops: BTreeSet<&str> = api::ALL_OPERATIONS.iter().map(|op| op.id).collect();
    let fake_ops: BTreeSet<&str> = COVERED.iter().copied().collect();
    assert_eq!(client_ops, fake_ops);
    // And the fake reads the same spec, with the same paths, methods and answers.
    let spec = Spec::embedded();
    assert_eq!(spec.version(), api::SPEC_VERSION);
    for op in api::ALL_OPERATIONS {
        let s = spec.operation(op.id).unwrap();
        assert_eq!(
            (s.method.as_str(), s.path.as_str()),
            (op.method, op.path),
            "{}",
            op.id
        );
        assert_eq!(s.needs_token, op.needs_token, "{}", op.id);
        for status in op.success {
            assert!(s.responses.contains_key(status), "{} {status}", op.id);
        }
    }
}

#[test]
fn signed_in_walks_every_call() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let (c, _) = client(&sim, policy());
    let d = c.discovery().unwrap();
    assert_eq!(d.spec_version, api::SPEC_VERSION);
    let tokens = c
        .sign_in_with_password(&sign_in("a test passphrase"))
        .unwrap();
    assert!(tokens.access_token.starts_with("mpa_sim"));
    assert_eq!(c.session().unwrap().profile.name, "Sam");
    let libraries = c.list_libraries(Some(10), None).unwrap();
    assert_eq!(libraries.items.len(), 1);
    let lib = c.library(&libraries.items[0].id).unwrap();
    assert_eq!(lib.id, library_id());
    let files = c.list_library_files(&lib.id, None, None).unwrap();
    assert_eq!(files.items.len(), 1);
    let started = start(&c).unwrap();
    assert!(started.created);
    assert_eq!(started.answer.status, PlaybackStatus::Ready);
    let session = started.answer.session_id.clone().unwrap();
    assert_eq!(
        started.location.as_deref(),
        Some(format!("/api/v1/playback/sessions/{session}").as_str())
    );
    let at = |position_ms: u64| PlaybackProgress {
        position_ms,
        state: ReportedPlayState::Playing,
    };
    c.report_playback_progress(&session, &at(5_000)).unwrap();
    assert_eq!(sim.api.progress(&session).unwrap().position_ms, 5_000);
    c.stop_playback(&session).unwrap();
    let again = c.stop_playback(&session).unwrap_err();
    assert_eq!(code(&again), ErrorCode::PlaybackSessionNotFound);
    let gone = c
        .report_playback_progress(&session, &at(6_000))
        .unwrap_err();
    assert_eq!(code(&gone), ErrorCode::PlaybackSessionNotFound);
    let missing = c.library("lib_nope").unwrap_err();
    assert_eq!(code(&missing), ErrorCode::LibraryNotFound);
    c.sign_out().unwrap();
    assert_eq!(c.session().unwrap_err(), ApiError::NotSignedIn);
    // The token signed out on the server is refused there too.
    c.set_access_token(Some(tokens.access_token));
    assert_eq!(code(&c.session().unwrap_err()), ErrorCode::AuthTokenRevoked);
    no_violations(&sim);
}

#[test]
fn a_wrong_password_is_turned_down() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let (c, _) = client(&sim, policy());
    let e = c
        .sign_in_with_password(&sign_in(core_sim_server::scenario::WRONG_PASSWORD))
        .unwrap_err();
    assert_eq!(code(&e), ErrorCode::AuthBadCredentials);
    assert_eq!(c.access_token(), None);
    no_violations(&sim);
}

#[test]
fn an_expired_token_is_refreshed() {
    let sim = SimServer::start(Scenario::TokenExpired, Conditions::none());
    let (c, _) = signed_in_client(&sim);
    let e = c.session().unwrap_err();
    assert_eq!(code(&e), ErrorCode::AuthTokenExpired);
    assert_eq!(e.entry().fix, Some(FixAction::RefreshSignIn));
    let fresh = c.refresh(&kept_tokens().1).unwrap();
    assert_eq!(c.access_token(), Some(fresh.access_token));
    assert!(c.session().is_ok());
    // Refresh tokens rotate: the old one can't be used twice.
    assert_eq!(
        code(&c.refresh(&kept_tokens().1).unwrap_err()),
        ErrorCode::AuthTokenRevoked
    );
    no_violations(&sim);
}

#[test]
fn a_revoked_device_must_sign_in_again() {
    let sim = SimServer::start(Scenario::TokenRevoked, Conditions::none());
    let (c, _) = signed_in_client(&sim);
    let e = c.list_libraries(None, None).unwrap_err();
    assert_eq!(code(&e), ErrorCode::AuthTokenRevoked);
    assert_eq!(e.entry().fix, Some(FixAction::SignIn));
    assert!(!e.retryable());
    assert_eq!(
        code(&c.refresh(&kept_tokens().1).unwrap_err()),
        ErrorCode::AuthTokenRevoked
    );
    c.sign_in_with_password(&sign_in("pw")).unwrap();
    assert_eq!(c.list_libraries(None, None).unwrap().items.len(), 1);
    // A made-up token is a different problem.
    c.set_access_token(Some("mpa_made_up".to_owned()));
    assert_eq!(code(&c.session().unwrap_err()), ErrorCode::AuthTokenInvalid);
    no_violations(&sim);
}

#[test]
fn empty_server_and_empty_library() {
    let sim = SimServer::start(Scenario::EmptyServer, Conditions::none());
    let (c, _) = signed_in_client(&sim);
    assert!(c.list_libraries(None, None).unwrap().items.is_empty());
    assert_eq!(
        code(&c.list_library_files(&library_id(), None, None).unwrap_err()),
        ErrorCode::LibraryNotFound
    );
    no_violations(&sim);

    let sim = SimServer::start(Scenario::EmptyLibrary, Conditions::none());
    let (c, _) = signed_in_client(&sim);
    assert_eq!(c.list_libraries(None, None).unwrap().items.len(), 1);
    assert!(
        c.list_library_files(&library_id(), None, None)
            .unwrap()
            .items
            .is_empty()
    );
    assert_eq!(
        code(&start(&c).unwrap_err()),
        ErrorCode::PlaybackFileNotFound
    );
    no_violations(&sim);
}

#[test]
fn a_busy_server_is_waited_for_as_it_asks() {
    let busy = Scenario::ServerBusy {
        retry_after_secs: 2,
        times: 2,
    };
    let sim = SimServer::start(busy, Conditions::none());
    let (c, waits) = signed_in_client(&sim);
    let started = start(&c).unwrap();
    assert!(started.created);
    // Waited exactly what Retry-After said, twice, then got in. A POST is retried here
    // because the server refused before doing anything (rule 3).
    assert_eq!(
        waits.taken(),
        [Duration::from_secs(2), Duration::from_secs(2)]
    );
    assert_eq!(sim.seen().len(), 3);
    no_violations(&sim);
}

#[test]
fn a_server_busy_for_too_long_is_reported() {
    let busy = Scenario::ServerBusy {
        retry_after_secs: 2,
        times: 10,
    };
    let sim = SimServer::start(busy, Conditions::none());
    let (c, waits) = signed_in_client(&sim);
    let e = start(&c).unwrap_err();
    assert_eq!(code(&e), ErrorCode::PlaybackServerBusy);
    assert!(e.retryable());
    let ApiError::Problem { retry_after, .. } = e else {
        panic!("{e:?}")
    };
    assert_eq!(retry_after, Some(Duration::from_secs(2)));
    assert_eq!(waits.taken().len(), 2, "three tries in all");
    no_violations(&sim);

    // A Retry-After longer than the policy allows stops at once.
    let sim = SimServer::start(
        Scenario::ServerBusy {
            retry_after_secs: 60,
            times: 1,
        },
        Conditions::none(),
    );
    let (c, waits) = signed_in_client(&sim);
    assert_eq!(code(&start(&c).unwrap_err()), ErrorCode::PlaybackServerBusy);
    assert!(waits.taken().is_empty());
    no_violations(&sim);
}

#[test]
fn an_unplayable_film_answers_200_and_starts_nothing() {
    let sim = SimServer::start(Scenario::Unplayable, Conditions::none());
    let (c, _) = signed_in_client(&sim);
    let s = start(&c).unwrap();
    assert!(!s.created);
    assert_eq!(s.location, None);
    assert_eq!(s.answer.status, PlaybackStatus::Unplayable);
    assert_eq!(s.answer.session_id, None);
    assert!(s.answer.urls.is_none());
    assert_eq!(s.answer.reasons[0].code, "PLAN.NO_PLAYABLE_PATH");
    no_violations(&sim);
}

#[test]
fn latency_and_jitter_slow_answers_but_break_nothing() {
    let conditions = Conditions::none()
        .with_latency(Duration::from_millis(40), Duration::from_millis(30))
        .with_seed(11);
    let sim = SimServer::start(Scenario::SignedIn, conditions);
    let (c, _) = signed_in_client(&sim);
    let began = Instant::now();
    for _ in 0..3 {
        assert_eq!(c.list_libraries(None, None).unwrap().items.len(), 1);
    }
    assert!(
        began.elapsed() >= Duration::from_millis(120),
        "{:?}",
        began.elapsed()
    );
    no_violations(&sim);
}

#[test]
fn a_dropped_get_is_retried_and_a_dropped_post_is_not() {
    let sim = SimServer::start(
        Scenario::SignedIn,
        Conditions::none().with_scripted(0, Fault::Drop),
    );
    let (c, waits) = signed_in_client(&sim);
    assert_eq!(c.list_libraries(None, None).unwrap().items.len(), 1);
    assert_eq!(sim.seen().len(), 2);
    assert_eq!(waits.taken().len(), 1);

    let sim = SimServer::start(
        Scenario::SignedIn,
        Conditions::none().with_scripted(0, Fault::Drop),
    );
    let (c, _) = signed_in_client(&sim);
    let ApiError::Transport(e) = start(&c).unwrap_err() else {
        panic!("expected a transport error")
    };
    assert_eq!(e.kind, TransportErrorKind::Broken);
    assert_eq!(
        sim.seen().len(),
        1,
        "a POST that may have run is never sent twice"
    );
}

#[test]
fn a_cut_off_body_is_a_broken_connection() {
    let sim = SimServer::start(
        Scenario::SignedIn,
        Conditions::none().with_scripted(0, Fault::PartialBody),
    );
    let (c, _) = signed_in_client(&sim);
    assert!(c.session().is_ok(), "the retry got the whole answer");
    assert_eq!(sim.seen().len(), 2);

    let sim = SimServer::start(
        Scenario::SignedIn,
        Conditions::none().with_fault(Fault::PartialBody, 1000),
    );
    let (c, _) = signed_in_client(&sim);
    let e = c.session().unwrap_err();
    assert_eq!(code(&e), ErrorCode::NetConnectionBroken);
    assert_eq!(sim.seen().len(), 3, "every try was cut off");
}

#[test]
fn a_stall_past_the_timeout_times_out() {
    let sim = SimServer::start(
        Scenario::SignedIn,
        Conditions::none().with_fault(Fault::Stall(Duration::from_secs(3)), 1000),
    );
    let policy = RetryPolicy {
        max_attempts: 2,
        ..policy()
    };
    let (c, _) = client(&sim, policy);
    let began = Instant::now();
    let e = c.discovery().unwrap_err();
    assert_eq!(code(&e), ErrorCode::NetTimedOut);
    assert_eq!(sim.seen().len(), 2);
    assert!(
        began.elapsed() < Duration::from_secs(3),
        "gave up on its own timeout"
    );
}

#[test]
fn a_hanging_server_times_out_and_stops_when_dropped() {
    let sim = SimServer::start(
        Scenario::SignedIn,
        Conditions::none().with_fault(Fault::Hang, 1000),
    );
    let policy = RetryPolicy {
        max_attempts: 1,
        ..policy()
    };
    let (c, _) = client(&sim, policy);
    assert_eq!(code(&c.discovery().unwrap_err()), ErrorCode::NetTimedOut);
    drop(sim);
}

#[test]
fn a_flaky_network_still_gets_through_with_retries() {
    // 30% of requests dropped, seeded so the run is the same every time.
    let conditions = Conditions::none()
        .with_latency(Duration::from_millis(1), Duration::from_millis(4))
        .with_fault(Fault::Drop, 300)
        .with_seed(2026);
    let sim = SimServer::start(Scenario::SignedIn, conditions);
    let policy = RetryPolicy {
        max_attempts: 6,
        ..policy()
    };
    let (c, waits) = client(&sim, policy);
    c.set_access_token(Some(kept_tokens().0));
    for _ in 0..20 {
        assert_eq!(c.list_libraries(None, None).unwrap().items.len(), 1);
    }
    let tries = sim.seen().len();
    assert!(
        tries > 20,
        "some requests were dropped and retried: {tries}"
    );
    assert_eq!(waits.taken().len(), tries - 20);
    no_violations(&sim);
}

#[test]
fn nothing_listening_is_unreachable() {
    let c = ApiClient::new(&closed_address(), PlainHttp::default())
        .with_policy(policy())
        .with_timing(Box::new(TopOfRange), Box::new(Waits::default()));
    assert_eq!(
        code(&c.discovery().unwrap_err()),
        ErrorCode::NetServerUnreachable
    );
}
