//! SRV-048: the admin health route, which holds the file watching card.
//!
//! Only those who manage the server may read it. It gives what the watcher last found, with the fix
//! in plain words when Linux's watch limit is too low. The security walk in `security.rs` covers the
//! route for every role too.

mod common;

use std::time::Duration;

use axum::http::StatusCode;
use common::{assert_problem, token};
use mp_scanner::watch_limit::{InotifyLimits, LimitSource, LimitStatus, Measured, Refusal, assess};
use serde_json::json;

const HEALTH: &str = "/api/v1/admin/health";

#[tokio::test]
async fn only_those_who_manage_the_server_may_read_its_health() {
    let app = common::claimed(Default::default()).await;
    let (admin, _) = app.user("ada", "admin").await;
    let (status, _, body) = app.send("GET", HEALTH, None, Some(token(&admin))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // Nothing has checked yet, and it says so.
    assert_eq!(body["file_watching"]["status"], "not_checked", "{body}");
    assert!(body["file_watching"].get("fix").is_none(), "{body}");

    for role in ["curator", "member", "guest"] {
        let (tokens, _) = app.user(&format!("{role}1"), role).await;
        let (status, headers, body) = app.send("GET", HEALTH, None, Some(token(&tokens))).await;
        assert_problem(&headers, &body, StatusCode::FORBIDDEN, "AUTH.FORBIDDEN");
        assert_eq!(status, StatusCode::FORBIDDEN, "{role}");
    }
    let (status, _, _) = app.send("GET", HEALTH, None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_refused_watch_comes_with_the_numbers_and_the_fix_for_the_host() {
    let app = common::claimed(Default::default()).await;
    let fake = tempfile::tempdir().unwrap();
    let measured = Measured {
        watching: true,
        limits: InotifyLimits {
            max_user_watches: Some(8192),
            max_user_instances: Some(128),
        },
        folders: Some(9100),
        refused_folders: 1,
        refusal: Some(Refusal::Watches),
        in_container: true,
        ..Measured::default()
    };
    let report = assess(
        &LimitSource::Inotify {
            root: fake.path().to_path_buf(),
        },
        &measured,
        Duration::from_secs(900),
    );
    assert_eq!(report.status, LimitStatus::Refused);
    app.state.watch_health.update(report, None);

    let (status, _, body) = app.get(HEALTH).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let card = &body["file_watching"];
    assert_eq!(card["status"], "refused");
    assert_eq!(card["backend"], "inotify");
    assert_eq!(card["max_user_watches"], 8192);
    assert_eq!(card["max_user_instances"], 128);
    assert_eq!(card["folders"], 9100);
    assert_eq!(card["watches_needed"], 11375);
    assert_eq!(card["refused_folders"], 1);
    assert_eq!(card["refusal"], "watches");
    assert_eq!(card["in_container"], true);
    assert_eq!(
        card["reconcile"],
        json!({"every_secs": 900, "covering": true})
    );
    assert_eq!(
        card["summary"],
        "Linux refused to watch 1 library folder, because its watch limit was reached. Changes \
         there are found by the full scan every 15 minutes until it's raised."
    );
    let fix = &card["fix"];
    assert_eq!(fix["on_host"], true);
    assert_eq!(
        fix["file_path"],
        "/etc/sysctl.d/60-media-server-inotify.conf"
    );
    assert_eq!(
        fix["file_lines"],
        json!(["fs.inotify.max_user_watches = 524288"])
    );
    assert_eq!(
        fix["apply_command"],
        "sudo sysctl -p /etc/sysctl.d/60-media-server-inotify.conf"
    );
    let steps = fix["steps"].as_array().unwrap();
    assert_eq!(steps.len(), 4, "{fix}");
    assert!(steps[0].as_str().unwrap().contains("host"), "{fix}");
    assert!(card["checked_at_ms"].as_i64().unwrap() > 0);
}
