//! An access token never shows: not in `Debug`, not in the core's log, not in a problem's text,
//! not in an error from the JSON router. The token here has no `mpa_` prefix on purpose, so the
//! log ring's own pattern-based blanking can't be what hides it.

mod common;

use common::*;
use core_api::{Action, CoreError, ScreenId, ViewState, router};
use core_diagnostics::{Level, LogEntry, LogRing};
use core_sim_server::closed_address;

const TOKEN: &str = "s3cret-Token-Value-9f8e7d";

fn use_server_action() -> Action {
    Action::UseServer {
        server_url: "http://192.168.1.20:8096".to_owned(),
        access_token: TOKEN.to_owned(),
    }
}

fn run<T>(future: impl Future<Output = T>) -> T {
    let mut future = std::pin::pin!(future);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    match future.as_mut().poll(&mut cx) {
        std::task::Poll::Ready(v) => v,
        std::task::Poll::Pending => panic!("did not finish"),
    }
}

#[test]
fn debug_output_never_shows_the_token() {
    let action = use_server_action();
    for text in [format!("{action:?}"), format!("{action:#?}")] {
        assert!(!text.contains(TOKEN), "{text}");
        assert!(text.contains("[redacted]"), "{text}");
        assert!(
            text.contains("192.168.1.20"),
            "the rest still shows: {text}"
        );
    }
    // Inside anything else that prints with `Debug`, too.
    let text = format!("{:?}", vec![Some(action)]);
    assert!(!text.contains(TOKEN), "{text}");
    // The token still crosses the boundary: only printing blanks it.
    let json = serde_json::to_string(&use_server_action()).unwrap();
    assert!(json.contains(TOKEN));
}

#[test]
fn the_cores_log_and_problems_never_show_the_token() {
    let core = device("phone");
    // A line from before a restart that held the token. The host gives it back after starting.
    let mut ring = LogRing::default();
    let before = LogEntry::new(
        core_api::TimeSource::now_ms(&SystemClock),
        Level::Warn,
        "host",
        &format!("an old line that quoted {TOKEN}"),
    );
    ring.push(before);
    core.restore_logs(ring.to_json_lines());
    progress(&core, "film", 30);
    core.dispatch(Action::UseServer {
        server_url: closed_address(),
        access_token: TOKEN.to_owned(),
    });
    core.dispatch(Action::SyncNow);
    assert_eq!(problem_code(&core), Some("NET.SERVER_UNREACHABLE"));

    let log = core.logs_json_lines();
    assert!(log.contains("NET.SERVER_UNREACHABLE"), "{log}");
    assert!(log.contains("an old line that quoted"), "{log}");
    assert!(!log.contains(TOKEN), "{log}");
    let ViewState::SyncStatus {
        problem: Some(CoreError::Failed { user_text, .. }),
        ..
    } = core.snapshot(ScreenId::SyncStatus)
    else {
        panic!("a problem shows");
    };
    assert!(!user_text.contains(TOKEN), "{user_text}");
}

#[test]
fn a_router_error_never_quotes_what_it_was_given() {
    let core = device("phone");
    // A token where an action should be: the parse error would quote it.
    let reply = run(router::invoke(
        &core,
        "dispatch",
        &format!(r#"["{TOKEN}"]"#),
    ));
    assert!(reply.contains(r#""code":"badRequest""#), "{reply}");
    assert!(!reply.contains(TOKEN), "{reply}");
    // A token in a field of the wrong type.
    let args = format!(r#"[{{"type":"reportProgress","item":"film","positionSecs":"{TOKEN}"}}]"#);
    let reply = run(router::invoke(&core, "dispatch", &args));
    assert!(reply.contains(r#""code":"badRequest""#), "{reply}");
    assert!(!reply.contains(TOKEN), "{reply}");
}
