//! The client against a fake server on the loopback address (CORE-020, CORE-021).

mod common;

use common::{FakeServer, Reply, TopOfRange, Waits, closed_address, json, problem};
use core_api_client::generated::{LibraryContentType, PasswordSignIn, PlaybackStatus};
use core_api_client::transport::TransportErrorKind;
use core_api_client::{ApiClient, ApiError, PlainHttp, PlaybackStart, RetryPolicy};
use core_capabilities::{
    AudioOutputReport, AudioRoute, CAPS_SCHEMA_VERSION, DeviceCaps, DeviceClass, DeviceModel,
    DisplayCapsReport, DisplayMode, DisplaySource, DynamicRange, Fact, Provenance, SwitchPolicy,
    Tri,
};
use core_decision::UserChoice;
use core_mediainfo::Rational;
use serde_json::json as j;
use std::time::Duration;

const TOKEN: &str = "mpa_test_access_token";

fn tokens() -> serde_json::Value {
    j!({
        "access_token": TOKEN,
        "refresh_token": "mpr_test_refresh_token",
        "token_type": "bearer",
        "access_expires_in_secs": 900,
        "refresh_expires_in_secs": 7_776_000,
        "device_id": "dev_test",
        "sync_device_id": 3,
        "profile_id": "prf_test",
        "profile_sync_id": 1,
    })
}

fn sign_in_request() -> PasswordSignIn {
    PasswordSignIn {
        username: "sam".to_owned(),
        password: "a test passphrase".to_owned(),
        device_name: "Test device".to_owned(),
        platform: "test".to_owned(),
        profile_id: None,
    }
}

/// A small, made-up capability report. Its content doesn't matter here, only that it
/// arrives in `core_capabilities::DeviceCaps` serde form.
fn caps() -> DeviceCaps {
    let mode = DisplayMode {
        width: 1920,
        height: 1080,
        refresh: Rational::new(60, 1),
        dynamic_range: DynamicRange::Sdr,
    };
    DeviceCaps {
        schema_version: CAPS_SCHEMA_VERSION,
        surface: "test".to_owned(),
        device_class: DeviceClass::App,
        model: DeviceModel::default(),
        engines: vec![],
        display: DisplayCapsReport {
            hdr_accepted: vec![],
            converts_hdr_for_sdr: Fact::not_checked(),
            current: mode,
            modes: vec![mode],
            switching: SwitchPolicy::None,
            peak_nits: None,
            source: DisplaySource::Unknown,
        },
        audio_out: AudioOutputReport {
            route: AudioRoute::Speaker,
            passthrough: vec![],
            pcm_max_channels: Fact::new(2, Tri::Yes, Provenance::Probe),
            spatial: Fact::not_claimed(),
            mat_available: Fact::not_claimed(),
            latency_ms: None,
        },
        quirks_applied: vec![],
        probed_at_ms: 1_000,
        caps_version: 1,
    }
}

fn answer(status: &str, session: Option<&str>) -> serde_json::Value {
    let mut a = j!({
        "status": status,
        "plan": {
            "delivery": "DirectPlay",
            "video": "Copy",
            "audio": {"Copy": {"track": 1}},
            "subtitles": "Off",
            "expected": {"picture": "sdr", "has_atmos": false, "channels": 2},
            "ladder_step": if session.is_some() { 1 } else { 0 },
        },
        "reasons": [{"code": "TEST.REASON", "severity": "diagnostic", "message": "A test.", "params": {}}],
        "alternatives": [],
        "decision_rules_version": 5,
    });
    if let Some(id) = session {
        a["session_id"] = j!(id);
        a["mode"] = j!("direct_play");
        a["urls"] = j!({
            "kind": "file",
            "play": "/media/files/file_1",
            "signed_play": "/media/files/file_1?sig=mps_test.body.mac",
            "signed_until_ms": 1_800_014_400_000_i64,
            "stop": format!("/api/v1/playback/sessions/{id}"),
        });
    }
    a
}

fn client(url: &str, waits: &Waits) -> ApiClient<PlainHttp> {
    ApiClient::new(url, PlainHttp::default())
        .with_policy(RetryPolicy {
            request_timeout: Duration::from_millis(300),
            ..RetryPolicy::default()
        })
        .with_timing(Box::new(TopOfRange), Box::new(waits.clone()))
}

fn signed_in(url: &str, waits: &Waits) -> ApiClient<PlainHttp> {
    let c = client(url, waits);
    c.set_access_token(Some(TOKEN.to_owned()));
    c
}

#[test]
fn sign_in_keeps_the_token_and_later_calls_send_it() {
    let server = FakeServer::start(|n, _| match n {
        0 => json(200, tokens()),
        _ => json(
            200,
            j!({
                "items": [{"id": "lib_1", "name": "Films", "content_type": "movies",
                           "created_at": "2026-11-07T12:00:00Z", "folders": []}],
                "next_cursor": "c2",
            }),
        ),
    });
    let waits = Waits::default();
    let c = client(&server.url, &waits);
    let t = c.sign_in_with_password(&sign_in_request()).unwrap();
    assert_eq!((t.access_token.as_str(), t.sync_device_id), (TOKEN, 3));
    let page = c.list_libraries(Some(10), Some("a/b c")).unwrap();
    assert_eq!(page.items[0].content_type, LibraryContentType::Movies);
    assert_eq!(page.next_cursor.as_deref(), Some("c2"));

    let seen = server.seen();
    assert_eq!(
        (seen[0].method.as_str(), seen[0].target.as_str()),
        ("POST", "/api/v1/auth/password")
    );
    assert_eq!(
        seen[0].header("authorization"),
        None,
        "sign-in needs no token"
    );
    assert_eq!(seen[0].json()["username"], "sam");
    assert_eq!(
        seen[1].target,
        "/api/v1/libraries?limit=10&cursor=a%2Fb%20c"
    );
    assert_eq!(
        seen[1].header("authorization"),
        Some(format!("Bearer {TOKEN}").as_str())
    );
    assert!(waits.taken().is_empty());
}

#[test]
fn a_call_that_needs_the_token_isnt_sent_without_one() {
    let server = FakeServer::start(|_, _| json(200, j!({})));
    let c = client(&server.url, &Waits::default());
    assert_eq!(c.session().unwrap_err(), ApiError::NotSignedIn);
    assert_eq!(c.library("lib_1").unwrap_err(), ApiError::NotSignedIn);
    assert!(server.seen().is_empty());
}

#[test]
fn refresh_swaps_the_token_and_sign_out_forgets_it() {
    let server = FakeServer::start(|n, _| match n {
        0 => {
            let mut t = tokens();
            t["access_token"] = j!("mpa_second");
            json(200, t)
        }
        _ => Reply::Answer(204, vec![], String::new()),
    });
    let c = signed_in(&server.url, &Waits::default());
    c.refresh("mpr_test_refresh_token").unwrap();
    assert_eq!(c.access_token().as_deref(), Some("mpa_second"));
    c.sign_out().unwrap();
    assert_eq!(c.access_token(), None);
    let seen = server.seen();
    assert_eq!(
        seen[0].json(),
        j!({"refresh_token": "mpr_test_refresh_token"})
    );
    assert_eq!(seen[1].header("authorization"), Some("Bearer mpa_second"));
    assert!(
        !format!("{c:?}").contains("mpa_"),
        "Debug never prints a token"
    );
}

#[test]
fn discovery_library_and_files_read_the_spec_shapes() {
    let server = FakeServer::start(|_, seen| match seen.target.as_str() {
        "/.well-known/server" => json(
            200,
            j!({
                "server_id": "srv_1", "name": "Test", "version": "0.1",
                "api_versions": ["v1"], "spec_version": "1.0.0-alpha.3",
                "auth_methods": ["password", "a_method_from_the_future"],
            }),
        ),
        "/api/v1/libraries/lib%2F1" => json(
            200,
            j!({
                "id": "lib/1", "name": "Shows", "content_type": "a_kind_from_the_future",
                "created_at": "2026-11-07T12:00:00Z",
                "folders": [{"id": "fld_1", "path": "/media", "detected_content_type": "shows",
                             "detected_confidence_pct": 90, "is_mixed": false}],
                "a_field_from_the_future": true,
            }),
        ),
        "/api/v1/libraries/lib_1/files?limit=2" => json(
            200,
            j!({
                "items": [{"id": "file_1", "folder_id": "fld_1", "relative_path": "a.mkv",
                           "size_bytes": 10, "modified_at": "2026-11-07T12:00:00Z",
                           "probe_status": "ok", "is_missing": false, "duration_ms": 60000,
                           "streams": [{"stream_index": 0, "kind": "video", "is_default": true,
                                        "is_forced": false, "codec": "hevc", "dv_profile": 8}]}],
            }),
        ),
        _ => problem(404, "TEST.NO_ROUTE", false, None),
    });
    let c = signed_in(&server.url, &Waits::default());
    let d = c.discovery().unwrap();
    assert_eq!(d.auth_methods.len(), 2);
    assert_eq!(server.seen()[0].header("authorization"), None);
    let lib = c.library("lib/1").unwrap();
    assert_eq!(
        lib.content_type,
        LibraryContentType::Other,
        "unknown values are accepted"
    );
    let files = c.list_library_files("lib_1", Some(2), None).unwrap();
    assert_eq!(files.items[0].streams[0].dv_profile, Some(8));
    assert_eq!(files.next_cursor, None);
    assert_eq!(
        c.library("").unwrap_err(),
        ApiError::BadInput("get_library needs library_id".to_owned())
    );
}

#[test]
fn start_playback_sends_device_caps_and_reads_both_answers() {
    let server = FakeServer::start(|n, _| match n {
        0 => Reply::Answer(
            201,
            vec![("location", "/api/v1/playback/sessions/ses_1".to_owned())],
            answer("ready", Some("ses_1")).to_string(),
        ),
        1 => json(200, answer("unplayable", None)),
        _ => Reply::Answer(204, vec![], String::new()),
    });
    let c = signed_in(&server.url, &Waits::default());
    let caps = caps();
    let choice = UserChoice {
        convert_audio: true,
        ..UserChoice::default()
    };
    let started = c
        .start_playback(&PlaybackStart {
            file_id: "file_1",
            caps: &caps,
            choice: Some(&choice),
            start_ms: 90_000,
            measured_kbps: Some(20_000),
        })
        .unwrap();
    assert!(started.created);
    assert_eq!(started.answer.status, PlaybackStatus::Ready);
    assert_eq!(
        started.location.as_deref(),
        Some("/api/v1/playback/sessions/ses_1")
    );
    let urls = started.answer.urls.unwrap();
    assert_eq!(urls.play, "/media/files/file_1");

    let none = c
        .start_playback(&PlaybackStart {
            file_id: "file_1",
            caps: &caps,
            choice: None,
            start_ms: 0,
            measured_kbps: None,
        })
        .unwrap();
    assert!(!none.created);
    assert_eq!(none.answer.status, PlaybackStatus::Unplayable);
    assert_eq!(none.answer.session_id, None);

    c.stop_playback("ses_1").unwrap();

    let seen = server.seen();
    let body = seen[0].json();
    // The server reads this with the same crate, so it must come back as the same value.
    let sent: DeviceCaps = serde_json::from_value(body["capabilities"].clone()).unwrap();
    assert_eq!(sent, caps);
    let sent_choice: UserChoice = serde_json::from_value(body["choice"].clone()).unwrap();
    assert_eq!(sent_choice, choice);
    assert_eq!(
        (body["file_id"].clone(), body["start_ms"].clone()),
        (j!("file_1"), j!(90_000))
    );
    assert_eq!(body["measured_kbps"], j!(20_000));
    assert!(
        seen[1].json().get("choice").is_none(),
        "no choice means leave it out"
    );
    assert_eq!(seen[0].header("content-type"), Some("application/json"));
    assert_eq!(
        (seen[2].method.as_str(), seen[2].target.as_str()),
        ("DELETE", "/api/v1/playback/sessions/ses_1")
    );
}

#[test]
fn a_problem_comes_back_with_its_code_and_isnt_retried() {
    let server = FakeServer::start(|_, _| problem(404, "LIBRARY.NOT_FOUND", false, None));
    let waits = Waits::default();
    let c = signed_in(&server.url, &waits);
    let e = c.library("lib_9").unwrap_err();
    assert_eq!(e.code(), Some("LIBRARY.NOT_FOUND"));
    assert_eq!(server.seen().len(), 1);
    assert!(waits.taken().is_empty());
}

#[test]
fn a_get_is_retried_after_a_busy_server_and_waits_as_told() {
    let server = FakeServer::start(|n, _| match n {
        0 => problem(503, "SERVER.STARTING", true, Some(1)),
        1 => Reply::Answer(502, vec![], "bad gateway".to_owned()),
        _ => json(200, j!({"items": []})),
    });
    let waits = Waits::default();
    let c = signed_in(&server.url, &waits);
    assert!(c.list_libraries(None, None).unwrap().items.is_empty());
    assert_eq!(server.seen().len(), 3);
    // Retry-After first, then the client's own backoff for the second retry.
    assert_eq!(
        waits.taken(),
        [Duration::from_secs(1), Duration::from_millis(500)]
    );
}

#[test]
fn a_post_is_retried_only_when_the_server_refused_before_starting() {
    let start = |c: &ApiClient<PlainHttp>| {
        c.start_playback(&PlaybackStart {
            file_id: "file_1",
            caps: &caps(),
            choice: None,
            start_ms: 0,
            measured_kbps: None,
        })
    };

    // A 500 may mean it half ran: never retried.
    let server = FakeServer::start(|_, _| problem(500, "PLAYBACK.START_FAILED", true, None));
    let c = signed_in(&server.url, &Waits::default());
    assert_eq!(start(&c).unwrap_err().code(), Some("PLAYBACK.START_FAILED"));
    assert_eq!(server.seen().len(), 1);

    // Too many streams is not worth repeating, and the server says so.
    let server =
        FakeServer::start(|_, _| problem(429, "PLAYBACK.TOO_MANY_STREAMS", false, Some(1)));
    let c = signed_in(&server.url, &Waits::default());
    assert_eq!(
        start(&c).unwrap_err().code(),
        Some("PLAYBACK.TOO_MANY_STREAMS")
    );
    assert_eq!(server.seen().len(), 1);

    // A 429 with no problem document gives nothing to go on: not retried either.
    let server = FakeServer::start(|_, _| {
        Reply::Answer(429, vec![("retry-after", "1".to_owned())], String::new())
    });
    let c = signed_in(&server.url, &Waits::default());
    assert_eq!(start(&c).unwrap_err(), ApiError::Status { status: 429 });
    assert_eq!(server.seen().len(), 1);

    // Still testing what it can do: refused before any work, so trying again is safe.
    let server = FakeServer::start(|n, _| match n {
        0 => problem(503, "PLAYBACK.SERVER_PROBING", true, Some(2)),
        _ => Reply::Answer(201, vec![], answer("ready", Some("ses_2")).to_string()),
    });
    let waits = Waits::default();
    let c = signed_in(&server.url, &waits);
    assert!(start(&c).unwrap().created);
    assert_eq!(server.seen().len(), 2);
    assert_eq!(waits.taken(), [Duration::from_secs(2)]);
}

#[test]
fn a_timeout_retries_a_get_but_never_a_post() {
    let server = FakeServer::start(|_, _| Reply::Silent(Duration::from_millis(600)));
    let waits = Waits::default();
    let c = signed_in(&server.url, &waits);
    match c.session().unwrap_err() {
        ApiError::Transport(e) => assert_eq!(e.kind, TransportErrorKind::Timeout),
        other => panic!("expected a timeout, got {other:?}"),
    }
    assert_eq!(server.seen().len(), 3, "three tries in all");
    assert_eq!(
        waits.taken(),
        [Duration::from_millis(250), Duration::from_millis(500)]
    );

    let server = FakeServer::start(|_, _| Reply::HangUp);
    let c = signed_in(&server.url, &Waits::default());
    let e = c
        .start_playback(&PlaybackStart {
            file_id: "file_1",
            caps: &caps(),
            choice: None,
            start_ms: 0,
            measured_kbps: None,
        })
        .unwrap_err();
    assert!(
        matches!(e, ApiError::Transport(ref t) if t.kind == TransportErrorKind::Broken),
        "{e:?}"
    );
    assert_eq!(
        server.seen().len(),
        1,
        "a POST that may have run is not sent again"
    );
}

#[test]
fn no_connection_is_retried_for_every_method_then_reported() {
    let url = closed_address();
    let waits = Waits::default();
    let c = signed_in(&url, &waits);
    let e = c.sign_in_with_password(&sign_in_request()).unwrap_err();
    assert!(
        matches!(e, ApiError::Transport(ref t) if t.kind == TransportErrorKind::Connect),
        "{e:?}"
    );
    assert_eq!(
        waits.taken(),
        [Duration::from_millis(250), Duration::from_millis(500)]
    );
}

#[test]
fn a_long_retry_after_is_reported_at_once() {
    let server = FakeServer::start(|_, _| problem(503, "SERVER.MIGRATING", true, Some(120)));
    let waits = Waits::default();
    let c = signed_in(&server.url, &waits);
    match c.session().unwrap_err() {
        ApiError::Problem {
            retry_after,
            problem,
            ..
        } => {
            assert_eq!(retry_after, Some(Duration::from_secs(120)));
            assert_eq!(problem.code, "SERVER.MIGRATING");
        }
        other => panic!("expected the problem, got {other:?}"),
    }
    assert_eq!(server.seen().len(), 1);
    assert!(waits.taken().is_empty());
}

#[test]
fn answers_that_break_the_spec_are_errors_not_guesses() {
    let server = FakeServer::start(|n, _| match n {
        0 => json(200, j!({"items": "not a list"})),
        1 => json(202, j!({"items": []})),
        _ => Reply::Answer(418, vec![], "teapot".to_owned()),
    });
    let c = signed_in(&server.url, &Waits::default());
    assert!(matches!(
        c.list_libraries(None, None).unwrap_err(),
        ApiError::Unexpected { status: 200, .. }
    ));
    assert!(matches!(
        c.list_libraries(None, None).unwrap_err(),
        ApiError::Unexpected { status: 202, .. }
    ));
    assert_eq!(
        c.list_libraries(None, None).unwrap_err(),
        ApiError::Status { status: 418 }
    );
}

#[test]
fn https_is_refused_rather_than_sent_in_the_clear() {
    let c = signed_in("https://example.invalid", &Waits::default());
    match c.session().unwrap_err() {
        ApiError::Transport(e) => assert_eq!(e.kind, TransportErrorKind::Unsupported),
        other => panic!("{other:?}"),
    }
}
