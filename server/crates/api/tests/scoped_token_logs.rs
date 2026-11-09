//! SRV-221, threat model PLG-9 and TOK-7: no line of the log holds a scoped token's secret or any part
//! of it, when it's made, used, refused, revoked or made up. In a file of its own, for the reason
//! `media_logs.rs` gives: a log capture with `set_default` can miss lines if another thread logs first.

mod common;

use std::sync::{Arc, Mutex};

use axum::http::StatusCode;
use common::token;
use mp_config::Layers;
use serde_json::json;

#[tokio::test]
async fn scoped_token_secrets_never_reach_the_log() {
    let sink = Arc::new(Mutex::new(Vec::<u8>::new()));
    let (subscriber, _) = mp_diagnostics::subscriber("trace", sink.clone());
    let _guard = tracing::subscriber::set_default(subscriber);

    let app = common::claimed(Layers::default()).await;
    let owner = token(app.owner.as_ref().unwrap()).to_owned();
    let (status, _, created) = app
        .send(
            "POST",
            "/api/v1/scoped-tokens",
            Some(json!({"name": "Tool", "scopes": ["library_read"]})),
            Some(&owner),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let secret = created["secret"].as_str().unwrap().to_owned();
    let id = created["token"]["id"].as_str().unwrap().to_owned();
    // Used, refused outside its scopes, revoked, used again, and a made-up one.
    let (status, _, _) = app
        .send("GET", "/api/v1/libraries", None, Some(&secret))
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = app.send("GET", "/api/v1/users", None, Some(&secret)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _, _) = app
        .send(
            "POST",
            &format!("/api/v1/scoped-tokens/{id}/revoke"),
            None,
            Some(&owner),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _, _) = app
        .send("GET", "/api/v1/libraries", None, Some(&secret))
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let made_up = format!("mps_{}", "Q".repeat(43));
    let (status, _, _) = app
        .send("GET", "/api/v1/libraries", None, Some(&made_up))
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let log = String::from_utf8(sink.lock().unwrap().clone()).unwrap();
    // The capture worked: the request lines are there.
    assert!(log.contains("/api/v1/scoped-tokens"), "{log}");
    assert!(log.contains("/api/v1/libraries"), "{log}");
    let hash = mp_auth::secret::hash_token(&secret);
    assert!(!log.contains(&hash), "the secret's hash is in the log");
    let random = secret.strip_prefix("mps_").unwrap();
    // Any 12 characters in a row of the random part would be a leak.
    for start in (0..random.len().saturating_sub(12)).step_by(6) {
        let piece = &random[start..start + 12];
        assert!(
            !log.contains(piece),
            "a piece of a scoped token is in the log"
        );
    }
    assert!(!log.contains("mps_"), "{log}");
}
