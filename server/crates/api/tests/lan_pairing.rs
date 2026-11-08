//! SRV-039: a device on the local network asks to pair and waits in an admin queue.
//!
//! A TV that found the server asks with no code typed anywhere, shows up in the queue with what it
//! claims and where it asked from, and gets its tokens once an admin approves, through the same device
//! code it polls with. Denied, expired or unanswered, it gets nothing. Only admins read or answer the
//! queue. Only local addresses may ask, and only while the server announces itself. The queue is
//! limited per address and in all. Live events for the queue are in `tests/event_channel.rs`.

mod common;

use axum::http::StatusCode;
use common::{App, assert_problem, token};
use mp_config::Layers;
use serde_json::{Value, json};

const TV_ADDRESS: &str = "192.168.1.40";
const START: &str = "/api/v1/device-codes/local-requests";
const QUEUE: &str = "/api/v1/pairing-requests";
const POLL: &str = "/api/v1/device-codes/token";

fn advertising() -> Layers {
    Layers::default()
        .with_file_text("[discovery]\nadvertise = true\n")
        .unwrap()
}

async fn app() -> App {
    common::claimed(advertising()).await
}

fn tv(name: &str) -> Value {
    json!({"device_name": name, "platform": "tvos", "model": "Apple TV 4K"})
}

/// A device asks from `address`.
async fn ask(
    app: &App,
    body: Value,
    address: Option<&str>,
) -> (StatusCode, axum::http::HeaderMap, Value) {
    app.request(App::build("POST", START, Some(body), None, address))
        .await
}

/// A device asks, and is queued.
async fn queued(app: &App, name: &str, address: &str) -> Value {
    let (status, _, started) = ask(app, tv(name), Some(address)).await;
    assert_eq!(status, StatusCode::CREATED, "{started}");
    started
}

async fn poll(app: &App, started: &Value) -> (StatusCode, axum::http::HeaderMap, Value) {
    // Polls in a test come faster than the interval, so forget the last one.
    sqlx::query("UPDATE device_codes SET last_poll_at_ms = NULL")
        .execute(app.db.pool())
        .await
        .unwrap();
    app.send(
        "POST",
        POLL,
        Some(json!({"device_code": started["device_code"]})),
        None,
    )
    .await
}

async fn queue(app: &App) -> Vec<Value> {
    let (status, _, body) = app.get(QUEUE).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body["items"].as_array().unwrap().clone()
}

async fn owner_profile(app: &App) -> Value {
    let (_, _, session) = app.call("GET", "/api/v1/auth/session", None, true).await;
    session["profile"]["id"].clone()
}

#[tokio::test]
async fn a_tv_on_the_lan_appears_in_the_queue_and_pairs_once_an_admin_approves() {
    let app = app().await;
    let started = queued(&app, "Living Room TV", TV_ADDRESS).await;
    let request_id = started["request_id"].as_str().unwrap();
    assert!(request_id.starts_with("pair_"), "{started}");
    assert!(started["device_code"].as_str().unwrap().starts_with("mpd_"));
    assert_eq!(started["user_code"].as_str().unwrap().len(), 9);
    assert_eq!(started["expires_in_secs"], 600);
    assert_eq!(started["interval_secs"], 5);

    // Unanswered, it gets nothing.
    let (status, headers, body) = poll(&app, &started).await;
    assert_problem(&headers, &body, status, "DEVICE.AUTHORIZATION_PENDING");

    // The admin sees what it claims, where it asked from and its short code, and never its secret.
    let (status, _, page) = app.get(QUEUE).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let items = page["items"].as_array().unwrap();
    assert_eq!(items.len(), 1, "{page}");
    let request = &items[0];
    assert_eq!(request["id"], request_id);
    assert_eq!(request["device_name"], "Living Room TV");
    assert_eq!(request["platform"], "tvos");
    assert_eq!(request["model"], "Apple TV 4K");
    assert_eq!(request["address"], TV_ADDRESS);
    assert_eq!(request["user_code"], started["user_code"]);
    assert_eq!(request["same_name_count"], 0);
    assert_eq!(
        request["advice_code"],
        "DEVICE.ONLY_APPROVE_WHAT_YOU_CAN_SEE"
    );
    assert!(request["requested_at"].as_str().unwrap().ends_with('Z'));
    assert!(request["expires_at"].as_str().unwrap() > request["requested_at"].as_str().unwrap());
    assert!(
        !page
            .to_string()
            .contains(started["device_code"].as_str().unwrap()),
        "the queue never shows the device's secret"
    );

    let profile = owner_profile(&app).await;
    let (status, _, body) = app
        .call(
            "POST",
            &format!("{QUEUE}/{request_id}/approve"),
            Some(json!({"profile_id": profile})),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    assert!(
        queue(&app).await.is_empty(),
        "an answered request leaves the queue"
    );

    // The device polls as in the code flow, and gets tokens once.
    let (status, _, tokens) = poll(&app, &started).await;
    assert_eq!(status, StatusCode::OK, "{tokens}");
    assert_eq!(tokens["profile_id"], profile);
    let (_, _, session) = app
        .send("GET", "/api/v1/auth/session", None, Some(token(&tokens)))
        .await;
    assert_eq!(
        session["device_access"], "viewing",
        "none of the admin's rights"
    );
    let (status, headers, body) = poll(&app, &started).await;
    assert_problem(&headers, &body, status, "DEVICE.CODE_EXPIRED");

    // Approving again finds nothing.
    let (status, _, _) = app
        .call(
            "POST",
            &format!("{QUEUE}/{request_id}/approve"),
            Some(json!({"profile_id": profile})),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_denied_or_expired_request_gets_nothing() {
    let app = app().await;
    let profile = owner_profile(&app).await;
    let denied = queued(&app, "TV", TV_ADDRESS).await;
    let uri = format!("{QUEUE}/{}/deny", denied["request_id"].as_str().unwrap());
    let (status, _, body) = app.call("POST", &uri, None, true).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let (status, headers, body) = poll(&app, &denied).await;
    assert_problem(&headers, &body, status, "DEVICE.ACCESS_DENIED");
    assert!(queue(&app).await.is_empty());
    let approve = format!("{QUEUE}/{}/approve", denied["request_id"].as_str().unwrap());
    let (status, _, _) = app
        .call("POST", &approve, Some(json!({"profile_id": profile})), true)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "a no stays a no");

    let late = queued(&app, "TV", TV_ADDRESS).await;
    sqlx::query("UPDATE device_codes SET expires_at_ms = 1 WHERE request_id = $1")
        .bind(late["request_id"].as_str().unwrap())
        .execute(app.db.pool())
        .await
        .unwrap();
    assert!(
        queue(&app).await.is_empty(),
        "an expired request leaves the queue"
    );
    let approve = format!("{QUEUE}/{}/approve", late["request_id"].as_str().unwrap());
    let (status, _, _) = app
        .call("POST", &approve, Some(json!({"profile_id": profile})), true)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "too late to approve");
    let (status, headers, body) = poll(&app, &late).await;
    assert_problem(&headers, &body, status, "DEVICE.CODE_EXPIRED");

    let (status, _, _) = app
        .call("POST", &format!("{QUEUE}/pair_madeup/deny"), None, true)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn only_admins_read_or_answer_the_queue() {
    let app = app().await;
    let started = queued(&app, "TV", TV_ADDRESS).await;
    let request_id = started["request_id"].as_str().unwrap();
    let (member, member_profile) = app.user("m", "member").await;
    let approve = format!("{QUEUE}/{request_id}/approve");
    let deny = format!("{QUEUE}/{request_id}/deny");

    for (method, uri, body) in [
        ("GET", QUEUE.to_string(), None),
        (
            "POST",
            approve.clone(),
            Some(json!({"profile_id": member_profile["id"]})),
        ),
        ("POST", deny.clone(), None),
    ] {
        let (status, headers, problem) = app
            .send(method, &uri, body.clone(), Some(token(&member)))
            .await;
        assert_problem(&headers, &problem, StatusCode::FORBIDDEN, "AUTH.FORBIDDEN");
        assert_eq!(status, StatusCode::FORBIDDEN, "a member: {method} {uri}");
        let (status, _, _) = app.send(method, &uri, body, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "nobody: {method} {uri}");
    }
    let (status, headers, body) = poll(&app, &started).await;
    assert_problem(&headers, &body, status, "DEVICE.AUTHORIZATION_PENDING");

    // An admin who isn't the owner may answer, onto a profile they may bind.
    let (admin, admin_profile) = app.user("a", "admin").await;
    let (status, _, page) = app.send("GET", QUEUE, None, Some(token(&admin))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page["items"].as_array().unwrap().len(), 1);
    let (status, _, body) = app
        .send(
            "POST",
            &approve,
            Some(json!({"profile_id": admin_profile["id"], "is_unattended": true})),
            Some(token(&admin)),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let (status, _, tokens) = poll(&app, &started).await;
    assert_eq!(status, StatusCode::OK, "{tokens}");
    let (_, _, session) = app
        .send("GET", "/api/v1/auth/session", None, Some(token(&tokens)))
        .await;
    assert_eq!(session["device_access"], "unattended");
}

#[tokio::test]
async fn an_admin_cannot_bind_a_profile_they_have_no_say_over() {
    let app = app().await;
    let (admin, _) = app.user("a", "admin").await;
    let started = queued(&app, "TV", TV_ADDRESS).await;
    let profile = owner_profile(&app).await;
    let uri = format!(
        "{QUEUE}/{}/approve",
        started["request_id"].as_str().unwrap()
    );
    let (status, _, body) = app
        .send(
            "POST",
            &uri,
            Some(json!({"profile_id": profile})),
            Some(token(&admin)),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "the owner's profile: {body}");
    assert_eq!(queue(&app).await.len(), 1, "still waiting");
}

#[tokio::test]
async fn only_local_addresses_may_ask_and_only_while_the_server_announces_itself() {
    let quiet = common::claimed(Layers::default()).await;
    let (status, headers, body) = ask(&quiet, tv("TV"), Some(TV_ADDRESS)).await;
    assert_problem(
        &headers,
        &body,
        StatusCode::FORBIDDEN,
        "DEVICE.LAN_PAIRING_UNAVAILABLE",
    );
    assert_eq!(status, StatusCode::FORBIDDEN);

    let app = app().await;
    for address in [
        "203.0.113.9",
        "100.64.0.1",
        "8.8.8.8",
        "2001:db8::1",
        "::ffff:8.8.8.8",
    ] {
        let (status, headers, body) = ask(&app, tv("TV"), Some(address)).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{address}: {body}");
        assert_problem(&headers, &body, status, "DEVICE.LAN_PAIRING_UNAVAILABLE");
    }
    let (status, _, body) = ask(&app, tv("TV"), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "an unknown address: {body}");
    assert!(queue(&app).await.is_empty(), "none of those was queued");

    for address in [
        "127.0.0.1",
        "10.1.2.3",
        "172.16.0.9",
        "169.254.3.4",
        "fd00::7",
        "fe80::1",
        "::1",
        "::ffff:192.168.1.9",
    ] {
        let (status, _, body) = ask(&app, tv("TV"), Some(address)).await;
        assert_eq!(status, StatusCode::CREATED, "{address}: {body}");
    }
    assert_eq!(queue(&app).await.len(), 8);
}

/// SRV-262: an IPv6 /64 is one caller, so a device can't fill the queue by changing its address.
#[tokio::test]
async fn addresses_in_one_ipv6_slash_64_share_one_place_in_the_queue() {
    let app = app().await;
    for n in 0..mp_auth::MAX_QUEUED_PER_ADDRESS {
        queued(&app, "TV", &format!("fd00:1:2:3::{}", n + 1)).await;
    }
    let (status, headers, body) = ask(&app, tv("TV"), Some("fd00:1:2:3:ffff::9")).await;
    assert_problem(
        &headers,
        &body,
        StatusCode::TOO_MANY_REQUESTS,
        "DEVICE.TOO_MANY_PENDING",
    );
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    // Another /64 is another caller, and the queue still shows each device's own address.
    queued(&app, "TV", "fd00:1:2:4::1").await;
    let addresses: Vec<String> = queue(&app)
        .await
        .iter()
        .map(|r| r["address"].as_str().unwrap().to_owned())
        .collect();
    assert!(
        addresses.contains(&"fd00:1:2:3::2".to_owned()),
        "{addresses:?}"
    );
}

#[tokio::test]
async fn the_queue_holds_a_few_per_address_and_a_score_in_all() {
    let app = app().await;
    for _ in 0..mp_auth::MAX_QUEUED_PER_ADDRESS {
        queued(&app, "TV", TV_ADDRESS).await;
    }
    let (status, headers, body) = ask(&app, tv("TV"), Some(TV_ADDRESS)).await;
    assert_problem(
        &headers,
        &body,
        StatusCode::TOO_MANY_REQUESTS,
        "DEVICE.TOO_MANY_PENDING",
    );
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    queued(&app, "TV", "192.168.1.41").await;

    // Answering one makes room for that address again.
    let first = queue(&app).await[0]["id"].as_str().unwrap().to_owned();
    let (status, _, _) = app
        .call("POST", &format!("{QUEUE}/{first}/deny"), None, true)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    queued(&app, "TV", TV_ADDRESS).await;

    // Fill the queue from many addresses: past its size, nobody else gets in.
    let mut waiting = queue(&app).await.len() as i64;
    let mut host = 50;
    while waiting < mp_auth::MAX_QUEUED_REQUESTS {
        queued(&app, "TV", &format!("192.168.1.{host}")).await;
        host += 1;
        waiting += 1;
    }
    let (status, headers, body) = ask(&app, tv("TV"), Some("192.168.1.200")).await;
    assert_problem(
        &headers,
        &body,
        StatusCode::TOO_MANY_REQUESTS,
        "DEVICE.TOO_MANY_PENDING",
    );
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);

    // The queue pages, oldest first, with no request twice.
    let (status, _, first_page) = app.get(&format!("{QUEUE}?limit=15")).await;
    assert_eq!(status, StatusCode::OK);
    let cursor = first_page["next_cursor"].as_str().unwrap();
    let (_, _, second_page) = app.get(&format!("{QUEUE}?limit=15&cursor={cursor}")).await;
    assert!(second_page.get("next_cursor").is_none());
    let ids: Vec<&str> = first_page["items"]
        .as_array()
        .unwrap()
        .iter()
        .chain(second_page["items"].as_array().unwrap())
        .map(|r| r["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids.len() as i64, mp_auth::MAX_QUEUED_REQUESTS);
    let mut sorted = ids.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted, ids);
}

#[tokio::test]
async fn the_queue_counts_others_with_the_same_name() {
    let app = app().await;
    let profile = owner_profile(&app).await;
    // `pair` names its TV "Living Room TV".
    app.pair(
        token(app.owner.as_ref().unwrap()),
        profile.as_str().unwrap(),
        false,
    )
    .await;
    queued(&app, "Living Room TV", TV_ADDRESS).await;
    queued(&app, "Living Room TV", "192.168.1.66").await;
    queued(&app, "Kitchen", "192.168.1.67").await;
    let mut counts: Vec<(String, i64)> = queue(&app)
        .await
        .iter()
        .map(|r| {
            (
                r["device_name"].as_str().unwrap().to_owned(),
                r["same_name_count"].as_i64().unwrap(),
            )
        })
        .collect();
    // Requests in the same millisecond can come in either order.
    counts.sort();
    assert_eq!(
        counts,
        [
            ("Kitchen".to_owned(), 0),
            ("Living Room TV".to_owned(), 2),
            ("Living Room TV".to_owned(), 2),
        ]
    );
}

#[tokio::test]
async fn a_queued_request_answered_by_its_typed_code_leaves_the_queue() {
    let app = app().await;
    let started = queued(&app, "TV", TV_ADDRESS).await;
    let (status, _, _) = app
        .call(
            "POST",
            "/api/v1/device-codes/approve",
            Some(
                json!({"user_code": started["user_code"], "profile_id": owner_profile(&app).await}),
            ),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(queue(&app).await.is_empty());
    let (status, _, tokens) = poll(&app, &started).await;
    assert_eq!(status, StatusCode::OK, "{tokens}");
}

#[tokio::test]
async fn bad_fields_are_refused() {
    let app = app().await;
    let (status, _, body) = ask(
        &app,
        json!({"device_name": "  ", "platform": "tvos"}),
        Some(TV_ADDRESS),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let (status, _, body) = ask(
        &app,
        json!({"device_name": "TV", "platform": "tvos", "model": "x".repeat(101)}),
        Some(TV_ADDRESS),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    // The model is optional.
    let (status, _, _) = ask(
        &app,
        json!({"device_name": "TV", "platform": "tvos"}),
        Some(TV_ADDRESS),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(queue(&app).await[0]["model"], Value::Null);
}
