//! WEB-105: no line of the log holds a refresh cookie or any part of one. In a file of its own, for
//! the reason `media_logs.rs` gives: a log capture with `set_default` can miss lines if another
//! thread logs first.

mod common;

use std::sync::{Arc, Mutex};

use axum::http::{StatusCode, header};
use common::{App, PASSWORD};
use mp_config::Layers;
use serde_json::json;

fn browser(
    uri: &str,
    body: Option<serde_json::Value>,
    cookie: Option<&str>,
    origin: &str,
) -> axum::http::Request<axum::body::Body> {
    let mut request = App::build("POST", uri, body, None, None);
    let headers = request.headers_mut();
    headers.insert("x-token-transport", "cookie".parse().unwrap());
    headers.insert(header::ORIGIN, origin.parse().unwrap());
    if let Some(cookie) = cookie {
        headers.insert(
            header::COOKIE,
            format!("mp_refresh={cookie}").parse().unwrap(),
        );
    }
    request
}

fn value_of(headers: &axum::http::HeaderMap) -> String {
    headers[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .strip_prefix("mp_refresh=")
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned()
}

#[tokio::test]
async fn refresh_cookies_never_reach_the_log() {
    let sink = Arc::new(Mutex::new(Vec::<u8>::new()));
    let (subscriber, _) = mp_diagnostics::subscriber("trace", sink.clone());
    let _guard = tracing::subscriber::set_default(subscriber);

    let app = common::claimed(Layers::default()).await;
    app.create_user("sam", "member").await;
    let here = "http://127.0.0.1:8096";
    let sign_in = json!({
        "username": "sam",
        "password": PASSWORD,
        "device_name": "Browser",
        "platform": "web",
    });
    let (status, headers, _) = app
        .request(browser("/api/v1/auth/password", Some(sign_in), None, here))
        .await;
    assert_eq!(status, StatusCode::OK);
    let first = value_of(&headers);
    let (status, headers, _) = app
        .request(browser("/api/v1/auth/refresh", None, Some(&first), here))
        .await;
    assert_eq!(status, StatusCode::OK);
    let second = value_of(&headers);
    // Refused from another site, then reused, which logs a warning, then a sign-out.
    let (status, _, _) = app
        .request(browser(
            "/api/v1/auth/refresh",
            None,
            Some(&second),
            "http://evil.example",
        ))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _, _) = app
        .request(browser("/api/v1/auth/refresh", None, Some(&first), here))
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, _) = app
        .request(browser("/api/v1/auth/sign-out", None, Some(&second), here))
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let log = String::from_utf8(sink.lock().unwrap().clone()).unwrap();
    // The capture worked: the request lines and the reuse warning are there.
    assert!(log.contains("/api/v1/auth/refresh"), "{log}");
    assert!(log.contains("refresh token came back"), "{log}");
    for secret in [&first, &second] {
        // Any 12 characters in a row of the random part would be a leak.
        let random = secret.strip_prefix("mpr_").unwrap();
        for start in (0..random.len().saturating_sub(12)).step_by(6) {
            let piece = &random[start..start + 12];
            assert!(
                !log.contains(piece),
                "a piece of a refresh cookie is in the log"
            );
        }
    }
    assert!(!log.contains("mpr_"), "{log}");
    assert!(!log.to_ascii_lowercase().contains("mp_refresh"), "{log}");
}
