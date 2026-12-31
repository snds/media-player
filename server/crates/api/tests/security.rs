//! Proof that refused actions are refused: wrong role, revoked token, lockout, another profile's
//! data, and an unclaimed server. Each test performs the attack through the real router.

mod common;

use std::time::Duration;

use axum::http::{StatusCode, header};
use common::{App, OWNER_PASSWORD, PASSWORD, SETUP_CODE, assert_problem, token};
use mp_api::RegisterError;
use mp_auth::MediaTarget;
use mp_config::Layers;
use serde_json::{Value, json};

async fn app() -> App {
    common::claimed(Layers::default()).await
}

/// Settings for the tests that walk every route with refused callers. They make far more refused
/// requests from one address than a minute's rate limit allows, so it's raised here; the limit itself
/// is tested in `rate_limits.rs` (SRV-026).
fn walk_every_route() -> Layers {
    Layers::default()
        .with_file_text("[limits]\nanonymous_per_address = 1000000")
        .unwrap()
}

fn owner_token(app: &App) -> String {
    token(app.owner.as_ref().unwrap()).to_string()
}

async fn sign_in_from(
    app: &App,
    username: &str,
    password: &str,
    address: &str,
) -> (StatusCode, axum::http::HeaderMap, Value) {
    app.request(App::build(
        "POST",
        "/api/v1/auth/password",
        Some(json!({
            "username": username,
            "password": password,
            "device_name": "Phone",
            "platform": "ios",
        })),
        None,
        Some(address),
    ))
    .await
}

// --- First run (threat model SET-1) ---

#[tokio::test]
async fn an_unclaimed_server_is_closed_except_for_discovery_and_setup() {
    let app = common::unclaimed(Layers::default()).await;
    let (status, _, body) = app.send("GET", "/.well-known/server", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["auth_methods"], json!([]));
    let (status, _, body) = app.send("GET", "/api/v1/setup/status", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["is_setup_required"], true);

    for (method, uri) in [
        ("GET", "/api/v1/libraries"),
        ("GET", "/api/v1/users"),
        ("POST", "/api/v1/auth/password"),
        ("POST", "/api/v1/auth/refresh"),
        ("POST", "/api/v1/device-codes"),
        ("POST", "/api/v1/device-codes/token"),
        ("POST", "/api/v1/sync/events"),
        ("GET", "/api/v1/nothing-here"),
    ] {
        let (status, headers, body) = app.send(method, uri, Some(json!({})), None).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri}");
        assert_problem(&headers, &body, status, "SETUP.REQUIRED");
    }
}

#[tokio::test]
async fn reaching_an_unclaimed_server_is_not_enough_to_own_it() {
    let app = common::unclaimed(Layers::default()).await;
    let attempt = |code: &str| {
        json!({
            "setup_code": code,
            "username": "attacker",
            "password": "attacker passphrase",
            "device_name": "x",
            "platform": "x",
        })
    };
    let (status, headers, body) = app
        .send("POST", "/api/v1/setup/owner", Some(attempt("WRONG")), None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_problem(&headers, &body, status, "SETUP.CODE_WRONG");
    assert!(!app.db.owner_exists().await.unwrap());

    // No code at all isn't a way in either.
    let (status, _, _) = app
        .send(
            "POST",
            "/api/v1/setup/owner",
            Some(json!({"username": "a", "password": "b"})),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Guessing is limited, even though the code is far too long to guess.
    for _ in 0..9 {
        app.send("POST", "/api/v1/setup/owner", Some(attempt("WRONG")), None)
            .await;
    }
    let (status, headers, _) = app
        .send(
            "POST",
            "/api/v1/setup/owner",
            Some(attempt(SETUP_CODE)),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert!(headers.contains_key(header::RETRY_AFTER));
    assert!(!app.db.owner_exists().await.unwrap());
}

#[tokio::test]
async fn the_setup_code_works_once_and_a_second_setup_is_refused() {
    let app = app().await;
    let (status, _, body) = app.send("GET", "/api/v1/setup/status", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["is_setup_required"], false);
    let (status, headers, body) = app
        .send(
            "POST",
            "/api/v1/setup/owner",
            Some(json!({
                "setup_code": SETUP_CODE,
                "username": "second",
                "password": "second owner passphrase",
                "device_name": "x",
                "platform": "x",
            })),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_problem(&headers, &body, status, "SETUP.ALREADY_DONE");
    assert_eq!(app.db.users_page(None, 10).await.unwrap().len(), 1);
}

#[tokio::test]
async fn weak_owner_passwords_are_refused_and_the_code_still_works() {
    let app = common::unclaimed(Layers::default()).await;
    let mut body = json!({
        "setup_code": SETUP_CODE,
        "username": "sam",
        "password": "short",
        "device_name": "x",
        "platform": "x",
    });
    let (status, _, problem) = app
        .send("POST", "/api/v1/setup/owner", Some(body.clone()), None)
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(problem["errors"][0]["code"], "AUTH.PASSWORD_TOO_SHORT");
    body["password"] = json!("a good long passphrase");
    let (status, _, _) = app
        .send("POST", "/api/v1/setup/owner", Some(body), None)
        .await;
    assert_eq!(status, StatusCode::CREATED);
}

// --- Roles (SRV-030, SRV-036) ---

#[tokio::test]
async fn all_eight_roles_can_be_created() {
    let app = app().await;
    let (_, _, session) = app.call("GET", "/api/v1/auth/session", None, true).await;
    assert_eq!(session["account_role"], "owner");
    assert_eq!(session["effective_role"], "owner");
    for role in [
        "admin",
        "curator",
        "member",
        "guest",
        "child",
        "device",
        "automation",
    ] {
        let (user, profile) = app.create_user(&format!("a-{role}"), role).await;
        assert_eq!(user["role"], role);
        assert_eq!(user.get("password_hash"), None, "hashes never appear");
        assert_eq!(profile["is_primary"], true);
        assert_eq!(profile["is_child"], role == "child");
    }
    let (_, _, users) = app.get("/api/v1/users").await;
    assert_eq!(users["items"].as_array().unwrap().len(), 8);
}

#[tokio::test]
async fn nobody_can_make_a_second_owner() {
    let app = app().await;
    let (status, _, _) = app
        .call(
            "POST",
            "/api/v1/users",
            Some(json!({"username": "x", "role": "owner", "password": PASSWORD})),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (user, _) = app.create_user("m", "member").await;
    let uri = format!("/api/v1/users/{}", user["id"].as_str().unwrap());
    let (status, _, _) = app
        .call("PATCH", &uri, Some(json!({"role": "owner"})), true)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

/// A valid body for each operation, so that a refusal comes from policy and not from validation.
fn sample_body(method: &str, path: &str) -> Option<Value> {
    if method == "get" {
        return None;
    }
    Some(match path {
        "/api/v1/libraries" => json!({"name": "x", "folders": ["/x"]}),
        "/api/v1/libraries/{library_id}" => json!({"name": "x"}),
        "/api/v1/libraries/{library_id}/folders" => json!({"path": "/x"}),
        "/api/v1/items/{item_id}/fix-match" | "/api/v1/items/{item_id}/fix-match/preview" => {
            json!({"action": "edit", "title": "x"})
        }
        "/api/v1/items/bulk-edit" | "/api/v1/items/bulk-edit/preview" => {
            json!({"item_ids": ["itm_x"], "set": {"year": 2001}})
        }
        "/api/v1/users" => json!({"username": "new", "role": "guest", "password": PASSWORD}),
        "/api/v1/users/{user_id}" => json!({"is_disabled": true}),
        "/api/v1/users/{user_id}/profiles" => json!({"name": "x"}),
        "/api/v1/profiles/{profile_id}/library-access" => {
            json!({"all_libraries": true, "library_ids": []})
        }
        "/api/v1/device-codes/lookup" | "/api/v1/device-codes/deny" => {
            json!({"user_code": "BCDF-GHJK"})
        }
        "/api/v1/device-codes/approve" => {
            json!({"user_code": "BCDF-GHJK", "profile_id": "prf_x"})
        }
        "/api/v1/pairing-requests/{request_id}/approve" => json!({"profile_id": "prf_x"}),
        "/api/v1/admin/config" => json!({"settings": {}}),
        "/api/v1/sync/events" => json!({"events": []}),
        "/api/v1/playback/sessions" => {
            common::playback::start_body("file_x", &common::playback::hdr10_tv())
        }
        "/api/v1/playback/sessions/{session_id}/progress" => {
            json!({"position_ms": 1000, "state": "playing"})
        }
        "/api/v1/playback/sessions/{session_id}/commands" => json!({"action": "pause"}),
        "/api/v1/playback/sessions/{session_id}/handoff" => json!({"target_device_id": "dev_x"}),
        "/api/v1/remote/commands/{command_id}/answer" => json!({"result": "done"}),
        "/api/v1/profiles/{profile_id}/pin" => json!({"pin": "1234"}),
        "/api/v1/profiles/{profile_id}/time-windows" => json!({"time_windows": null}),
        "/api/v1/profiles/{profile_id}/settings" => json!({
            "version": 1,
            "subtitles": {"size": "medium", "colour": "white", "background": "see_through", "edge": "none"},
        }),
        "/api/v1/auth/session/profile" => json!({"profile_id": "prf_x"}),
        "/api/v1/auth/confirm" => json!({"password": "wrong"}),
        "/api/v1/auth/change-password" => {
            json!({"current_password": "wrong", "new_password": "a new long passphrase"})
        }
        _ => json!({}),
    })
}

/// Every operation in the API document, with real IDs in its path.
fn operations(owner_id: &str, profile_id: &str, library_id: &str) -> Vec<(String, String, String)> {
    operations_on(owner_id, profile_id, library_id, "ses_x")
}

/// The same, naming this playback session. A `GET` under `/media/` comes twice, because it answers
/// `HEAD` as well, and that has to be refused just the same.
fn operations_on(
    owner_id: &str,
    profile_id: &str,
    library_id: &str,
    session_id: &str,
) -> Vec<(String, String, String)> {
    let spec: Value = serde_json::from_str(&mp_api::openapi_json()).unwrap();
    let mut out = Vec::new();
    for (path, item) in spec["paths"].as_object().unwrap() {
        for (method, op) in item.as_object().unwrap() {
            if !op.is_object() || op.get("operationId").is_none() {
                continue;
            }
            let is_public = op["security"]
                .as_array()
                .unwrap()
                .iter()
                .any(|s| s.as_object().unwrap().is_empty());
            if is_public {
                continue;
            }
            let uri = path
                .replace("{user_id}", owner_id)
                .replace("{profile_id}", profile_id)
                .replace("{library_id}", library_id)
                .replace("{folder_id}", "fld_x")
                .replace("{job_id}", "job_x")
                .replace("{device_id}", "dev_x")
                .replace("{request_id}", "pair_x")
                .replace("{command_id}", "cmd_x")
                .replace("{session_id}", session_id)
                .replace("{file_id}", "file_x")
                .replace("{item_id}", "itm_x")
                .replace("{file}", "00000.m4s")
                .replace("{subtitle}", "0.vtt");
            out.push((
                op["operationId"].as_str().unwrap().to_string(),
                method.clone(),
                path.clone() + "|" + &uri,
            ));
            if path.starts_with("/media/") && method == "get" {
                out.push((
                    op["operationId"].as_str().unwrap().to_string(),
                    "head".to_string(),
                    path.clone() + "|" + &uri,
                ));
            }
        }
    }
    assert!(out.len() > 20, "the list reads the document");
    out
}

/// Walks every signed-in route in the document, so a new route is covered without being listed.
/// Anything not on `allowed` must be refused. 404 counts, because the style guide hides what a
/// caller may not know exists. Signing out is left out, so one token lasts the whole walk, and
/// other tests cover it. A wrong password on a route the caller may use isn't a refusal by role.
async fn only_these_may_succeed(
    app: &App,
    bearer: &str,
    allowed: &[&str],
    who: &str,
    owner_id: &str,
    owner_profile: &str,
    library_id: &str,
) {
    for (operation, method, both) in operations(owner_id, owner_profile, library_id) {
        if operation == "sign_out" {
            continue;
        }
        let (path, uri) = both.split_once('|').unwrap();
        let (status, _, body) = app
            .send(
                &method.to_uppercase(),
                uri,
                sample_body(&method, path),
                Some(bearer),
            )
            .await;
        if allowed.contains(&operation.as_str()) {
            let fine = status != StatusCode::FORBIDDEN
                && (status != StatusCode::UNAUTHORIZED || body["code"] == "AUTH.BAD_CREDENTIALS");
            assert!(fine, "{who} should reach {operation}: {status} {body}");
        } else {
            assert!(
                status == StatusCode::FORBIDDEN || status == StatusCode::NOT_FOUND,
                "{who} must not reach {operation}: {status} {body}"
            );
        }
    }
}

#[tokio::test]
async fn no_token_reaches_any_signed_in_route() {
    let app = common::claimed(walk_every_route()).await;
    for (operation, method, both) in operations("usr_x", "prf_x", "lib_x") {
        let (path, uri) = both.split_once('|').unwrap();
        for bearer in [None, Some("garbage"), Some("mpa_not_a_real_token")] {
            let (status, headers, body) = app
                .send(
                    &method.to_uppercase(),
                    uri,
                    sample_body(&method, path),
                    bearer,
                )
                .await;
            assert_eq!(
                status,
                StatusCode::UNAUTHORIZED,
                "{method} {operation}: {body}"
            );
            if method != "head" {
                assert_problem(&headers, &body, status, "AUTH.TOKEN_INVALID");
            }
            assert_eq!(headers[header::WWW_AUTHENTICATE], "Bearer");
        }
    }
}

/// `uri` with a query added to whatever it has.
fn with_query(uri: &str, query: &str) -> String {
    let joiner = if uri.contains('?') { '&' } else { '?' };
    format!("{uri}{joiner}{query}")
}

/// Walks every signed-in route, as `no_token_reaches_any_signed_in_route` does, for each other way of
/// not being allowed in. The session here is real and its owner is signed in, so a refusal can't be
/// down to there being nothing to reach, and at the end its owner gets in, so the refusals can't be down
/// to the session being broken.
#[tokio::test]
async fn no_refused_caller_reaches_any_signed_in_route() {
    let fixture = common::playback_with_no_ffmpeg();
    let app = common::claimed_with(walk_every_route(), fixture.playback).await;
    let session = common::matroska_session(&app, fixture.folder.path()).await;
    let (owner, _) = app.user("viewer", "member").await;
    app.playback
        .register_session(&session, &app.principal(&owner).await)
        .unwrap();
    let walk = operations_on("usr_x", "prf_x", "lib_x", &session);
    let media_routes = walk.iter().filter(|(_, _, both)| both.contains("/media/"));
    assert_eq!(
        media_routes.count(),
        18,
        "nine routes, with GET and HEAD each"
    );

    // No token from the URL counts, even a good one, and even where a signed link goes.
    let good = token(&owner).to_string();
    for (operation, method, both) in &walk {
        let (path, uri) = both.split_once('|').unwrap();
        for query in [
            "access_token",
            "token",
            "api_key",
            "bearer",
            "authorization",
            "sig",
        ] {
            let uri = with_query(uri, &format!("{query}={good}"));
            let body = sample_body(method, path);
            let (status, _, body) = app.send(&method.to_uppercase(), &uri, body, None).await;
            assert_eq!(
                status,
                StatusCode::UNAUTHORIZED,
                "{method} {operation}: {body}"
            );
        }
    }

    // A signed link only counts on `GET` and `HEAD` under `/media/sessions/`, and only for what it names
    // (SRV-223). This session's own link, for its owner's device, opens nothing else, the download
    // included (SRV-290). One for another session opens nothing here at all.
    let links = app.auth.media_links();
    let now = mp_db::now_ms();
    let device = owner["device_id"].as_str().unwrap();
    let own_link = links
        .sign(MediaTarget::Session, &session, device, now + 60_000, now)
        .unwrap();
    let other_session = links
        .sign(MediaTarget::Session, "ses_other", device, now + 60_000, now)
        .unwrap();
    let expired = links
        .sign(MediaTarget::Session, &session, device, now - 1, now)
        .unwrap();
    for (operation, method, both) in &walk {
        let (path, uri) = both.split_once('|').unwrap();
        let on_this_session = path.starts_with("/media/sessions/");
        let mut tries = vec![(&other_session, "AUTH.TOKEN_INVALID")];
        if on_this_session {
            tries.push((&expired, "AUTH.TOKEN_EXPIRED"));
        } else {
            tries.push((&own_link, "AUTH.TOKEN_INVALID"));
        }
        for (link, code) in tries {
            let uri = with_query(uri, &format!("sig={link}"));
            let body = sample_body(method, path);
            let (status, headers, body) = app.send(&method.to_uppercase(), &uri, body, None).await;
            assert_eq!(
                status,
                StatusCode::UNAUTHORIZED,
                "{method} {operation}: {body}"
            );
            if method != "head" {
                assert_problem(&headers, &body, status, code);
            }
        }
    }

    // A foreign `Host`, with a good token. The router refuses before anything else.
    for (operation, method, both) in &walk {
        let (path, uri) = both.split_once('|').unwrap();
        let mut request = App::build(
            &method.to_uppercase(),
            uri,
            sample_body(method, path),
            Some(&good),
            None,
        );
        request
            .headers_mut()
            .insert(header::HOST, "evil.example:8096".parse().unwrap());
        let (status, _, body) = app.request(request).await;
        assert_eq!(
            status,
            StatusCode::BAD_REQUEST,
            "{method} {operation}: {body}"
        );
    }

    // An expired token, then a revoked device, then a disabled user, each their own account.
    let (expired_user, _) = app.user("expired", "member").await;
    sqlx::query("UPDATE device_tokens SET expires_at_ms = 1 WHERE device_id = $1")
        .bind(expired_user["device_id"].as_str().unwrap())
        .execute(app.db.pool())
        .await
        .unwrap();
    let (revoked, _) = app.user("revoked", "member").await;
    let revoke = format!(
        "/api/v1/devices/{}/revoke",
        revoked["device_id"].as_str().unwrap()
    );
    let (status, _, _) = app.call("POST", &revoke, None, true).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (disabled_user, _) = app.create_user("disabled", "member").await;
    let disabled = app.sign_in("disabled").await;
    let disable = format!("/api/v1/users/{}", disabled_user["id"].as_str().unwrap());
    let (status, _, _) = app
        .call("PATCH", &disable, Some(json!({"is_disabled": true})), true)
        .await;
    assert_eq!(status, StatusCode::OK);
    // A link made for a device that was then signed out, or whose account was then disabled, is refused
    // just as its token is. These links were made after, as if signed before and used now.
    for (who, tokens) in [("revoked", &revoked), ("disabled", &disabled)] {
        let device = tokens["device_id"].as_str().unwrap();
        let link = links
            .sign(MediaTarget::Session, &session, device, now + 60_000, now)
            .unwrap();
        for (operation, method, both) in walk
            .iter()
            .filter(|(_, _, both)| both.contains("/media/sessions/"))
        {
            let (_, uri) = both.split_once('|').unwrap();
            let uri = with_query(uri, &format!("sig={link}"));
            let (status, headers, body) = app.send(&method.to_uppercase(), &uri, None, None).await;
            assert_eq!(
                status,
                StatusCode::UNAUTHORIZED,
                "{who} {method} {operation}: {body}"
            );
            if method != "head" {
                assert_problem(&headers, &body, status, "AUTH.TOKEN_REVOKED");
            }
        }
    }
    for (who, tokens, code) in [
        ("expired", &expired_user, "AUTH.TOKEN_EXPIRED"),
        ("revoked", &revoked, "AUTH.TOKEN_REVOKED"),
        ("disabled", &disabled, "AUTH.TOKEN_REVOKED"),
    ] {
        for (operation, method, both) in &walk {
            let (path, uri) = both.split_once('|').unwrap();
            let (status, headers, body) = app
                .send(
                    &method.to_uppercase(),
                    uri,
                    sample_body(method, path),
                    Some(token(tokens)),
                )
                .await;
            assert_eq!(
                status,
                StatusCode::UNAUTHORIZED,
                "{who} {method} {operation}: {body}"
            );
            if method != "head" {
                assert_problem(&headers, &body, status, code);
            }
        }
    }

    // Its owner still gets in, on the routes a session that hasn't streamed can answer.
    let status_uri = format!("/media/sessions/{session}/stream/status");
    let (status, _, body) = app.send("GET", &status_uri, None, Some(&good)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["running"], false);
    let stream_uri = format!("/media/sessions/{session}/stream.mkv");
    let (status, headers, _) = app.send("HEAD", &stream_uri, None, Some(&good)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE], "video/x-matroska");
    assert_eq!(headers[header::ACCEPT_RANGES], "none");
    // And with its own link, and no header at all.
    let (status, _, body) = app
        .send(
            "GET",
            &with_query(&status_uri, &format!("sig={own_link}")),
            None,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn an_unclaimed_server_refuses_every_media_route() {
    let fixture = common::playback_with_no_ffmpeg();
    let app = common::unclaimed_with(Layers::default(), fixture.playback).await;
    let session = common::matroska_session(&app, fixture.folder.path()).await;
    for (operation, method, both) in operations_on("usr_x", "prf_x", "lib_x", &session) {
        let (path, uri) = both.split_once('|').unwrap();
        if !path.starts_with("/media/") && !path.starts_with("/api/v1/playback/") {
            continue;
        }
        let (status, headers, body) = app
            .send(
                &method.to_uppercase(),
                uri,
                sample_body(&method, path),
                None,
            )
            .await;
        assert_eq!(
            status,
            StatusCode::FORBIDDEN,
            "{method} {operation}: {body}"
        );
        if method != "head" {
            assert_problem(&headers, &body, status, "SETUP.REQUIRED");
        }
    }
}

// --- Whose playback session it is (SRV-273) ---

/// What everyone but its owner gets on a session. It's the same as for a session that doesn't exist.
async fn looks_like_nothing(app: &App, session: &str, bearer: &str, who: &str) {
    cant_fetch_its_media(app, session, bearer, who).await;
    cant_stop_it(app, session, bearer, who).await;
}

/// What everyone but its owner gets from a session's media routes: a plain 404, as for a session that
/// doesn't exist. That's the owner and admins too, who may stop it (SRV-286) but never watch it.
async fn cant_fetch_its_media(app: &App, session: &str, bearer: &str, who: &str) {
    for uri in [
        format!("/media/sessions/{session}/master.m3u8"),
        format!("/media/sessions/{session}/media.m3u8"),
        format!("/media/sessions/{session}/init.mp4"),
        format!("/media/sessions/{session}/seg/00000.m4s"),
        format!("/media/sessions/{session}/stream.mkv"),
        format!("/media/sessions/{session}/stream/status"),
        format!("/media/sessions/{session}/subtitles/0.vtt"),
    ] {
        for method in ["GET", "HEAD"] {
            let (status, headers, body) = app.send(method, &uri, None, Some(bearer)).await;
            assert_eq!(
                status,
                StatusCode::NOT_FOUND,
                "{who} {method} {uri}: {body}"
            );
            assert_eq!(body, Value::Null, "{who} {method} {uri}: a plain status");
            assert_eq!(
                headers.get(header::CONTENT_TYPE),
                None,
                "{who} {method} {uri}"
            );
        }
    }
}

/// Stopping is an ordinary API call. For someone with no say over the session, it reads just as it does
/// for a made-up ID.
async fn cant_stop_it(app: &App, session: &str, bearer: &str, who: &str) {
    let (status, headers, mut body) = app
        .send(
            "DELETE",
            &format!("/api/v1/playback/sessions/{session}"),
            None,
            Some(bearer),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{who}: {body}");
    assert_problem(&headers, &body, status, "PLAYBACK.SESSION_NOT_FOUND");
    let (_, _, mut made_up) = app
        .send(
            "DELETE",
            "/api/v1/playback/sessions/01KMADEUPMADEUPMADEUPMADEU",
            None,
            Some(bearer),
        )
        .await;
    body["correlation_id"] = Value::Null;
    made_up["correlation_id"] = Value::Null;
    assert_eq!(body, made_up, "{who}: an ID must reveal nothing");
}

#[tokio::test]
async fn only_the_account_and_profile_that_own_a_session_reach_it() {
    let fixture = common::playback_with_no_ffmpeg();
    let app = common::claimed_with(Layers::default(), fixture.playback).await;
    let session = common::matroska_session(&app, fixture.folder.path()).await;
    let (viewer_user, viewer_profile) = app.create_user("viewer", "member").await;
    let viewer = app.sign_in("viewer").await;
    let (status, _, _) = app
        .send(
            "GET",
            &format!("/media/sessions/{session}/stream/status"),
            None,
            Some(token(&viewer)),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "not registered yet");
    app.playback
        .register_session(&session, &app.principal(&viewer).await)
        .unwrap();

    let status_uri = format!("/media/sessions/{session}/stream/status");
    let (status, _, body) = app
        .send("GET", &status_uri, None, Some(token(&viewer)))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    // Another account.
    let (stranger, _) = app.user("stranger", "member").await;
    looks_like_nothing(&app, &session, token(&stranger), "another account").await;

    // The same account, on another profile.
    let uri = format!(
        "/api/v1/users/{}/profiles",
        viewer_user["id"].as_str().unwrap()
    );
    let (status, _, kids) = app
        .send(
            "POST",
            &uri,
            Some(json!({"name": "Kids"})),
            Some(token(&viewer)),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{kids}");
    let tablet = app
        .pair(token(&viewer), kids["id"].as_str().unwrap(), false)
        .await;
    looks_like_nothing(&app, &session, token(&tablet), "another profile").await;

    // The server's owner and an admin can't fetch it. They could stop it, which `tests/admin_sessions.rs`
    // covers (SRV-286), so that isn't tried here.
    cant_fetch_its_media(&app, &session, &owner_token(&app), "the server's owner").await;
    let (admin, _) = app.user("admin", "admin").await;
    cant_fetch_its_media(&app, &session, token(&admin), "an admin").await;

    // After all that it's still there, and any device on the same profile reaches it.
    let tv = app
        .pair(
            token(&viewer),
            viewer_profile["id"].as_str().unwrap(),
            false,
        )
        .await;
    let second_phone = app.sign_in("viewer").await;
    for (who, tokens) in [("a TV", &tv), ("a second phone", &second_phone)] {
        let (status, _, body) = app
            .send("GET", &status_uri, None, Some(token(tokens)))
            .await;
        assert_eq!(status, StatusCode::OK, "{who}: {body}");
    }

    // Any of them can stop it, and then it's gone for everyone.
    let stop = format!("/api/v1/playback/sessions/{session}");
    let (status, _, body) = app.send("DELETE", &stop, None, Some(token(&tv))).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    looks_like_nothing(&app, &session, token(&viewer), "its owner, afterwards").await;
    assert!(app.playback.manager().unwrap().get(&session).is_none());
}

#[tokio::test]
async fn a_session_never_registered_is_unreachable_for_everyone() {
    let fixture = common::playback_with_no_ffmpeg();
    let app = common::claimed_with(Layers::default(), fixture.playback).await;
    let session = common::matroska_session(&app, fixture.folder.path()).await;
    let (member, _) = app.user("member", "member").await;
    let (admin, _) = app.user("admin", "admin").await;
    for (who, bearer) in [
        ("the server's owner", owner_token(&app)),
        ("an admin", token(&admin).to_string()),
        ("a member", token(&member).to_string()),
    ] {
        looks_like_nothing(&app, &session, &bearer, who).await;
    }
    assert!(
        app.playback.manager().unwrap().get(&session).is_some(),
        "nobody could stop it either"
    );
}

#[tokio::test]
async fn registering_a_session_is_once_only_and_needs_a_real_session() {
    let fixture = common::playback_with_no_ffmpeg();
    let app = common::claimed_with(Layers::default(), fixture.playback).await;
    let session = common::matroska_session(&app, fixture.folder.path()).await;
    let (first, _) = app.user("first", "member").await;
    let (second, _) = app.user("second", "member").await;
    let first_who = app.principal(&first).await;
    let second_who = app.principal(&second).await;
    assert_eq!(
        app.playback.register_session("made-up", &first_who),
        Err(RegisterError::NoSuchSession)
    );
    app.playback.register_session(&session, &first_who).unwrap();
    assert_eq!(
        app.playback.register_session(&session, &second_who),
        Err(RegisterError::AlreadyOwned)
    );
    looks_like_nothing(&app, &session, token(&second), "the one who lost").await;

    // Once it's gone, its owner is forgotten too, so the record can't grow without end.
    assert_eq!(app.playback.reap_idle(Duration::ZERO).await, 1);
    looks_like_nothing(&app, &session, token(&first), "its owner, once reaped").await;
}

#[tokio::test]
async fn a_server_with_no_ffmpeg_answers_as_if_no_session_exists() {
    let app = app().await;
    let (member, _) = app.user("member", "member").await;
    assert_eq!(
        app.playback
            .register_session("any", &app.principal(&member).await),
        Err(RegisterError::NoSuchSession)
    );
    looks_like_nothing(&app, "any", token(&member), "a member").await;
    let (status, headers, body) = app
        .send("GET", "/media/sessions/any/stream/status", None, None)
        .await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "sign-in still comes first"
    );
    assert_problem(&headers, &body, status, "AUTH.TOKEN_INVALID");
    // Nothing else minds.
    let (status, _, _) = app.get("/api/v1/libraries").await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn each_role_reaches_only_what_the_matrix_allows() {
    let app = app().await;
    let library = app.create_library("Films", &app.media).await;
    let library_id = library["id"].as_str().unwrap().to_string();
    let (_, _, session) = app.call("GET", "/api/v1/auth/session", None, true).await;
    let owner_id = session["user_id"].as_str().unwrap().to_string();
    let owner_profile = session["profile"]["id"].as_str().unwrap().to_string();

    // What every signed-in person with a full device may do to themselves. These go on the walk
    // with the owner's IDs, so a route naming someone else's data still has to refuse: the owner's
    // profile settings (SRV-294) are left off, since no one below the owner may read them.
    let signed_in = [
        "get_session",
        "list_libraries",
        "get_library",
        "list_library_items",
        "get_item",
        "search_items",
        "get_home",
        "push_sync_events",
        "pull_sync_events",
        "create_sync_device_id",
        "list_devices",
        "revoke_device",
        // The account's own scoped tokens (SRV-221): none here, but anyone may list and revoke theirs.
        "list_scoped_tokens",
        "confirm_password",
        "change_password",
        "list_passkeys",
        "begin_passkey_registration",
        "finish_passkey_registration",
        "remove_passkey",
        "create_event_ticket",
        "open_event_channel",
        "switch_profile",
        // Lists only the account's own devices (SRV-023): commands to the owner's made-up session
        // stay refused.
        "list_remote_targets",
    ];

    for (name, role, extra) in [
        ("curator", "curator", &[][..]),
        (
            "member",
            "member",
            &[
                "look_up_device_code",
                "approve_device_code",
                "deny_device_code",
            ][..],
        ),
    ] {
        let (tokens, _) = app.user(name, role).await;
        let allowed: Vec<&str> = signed_in.iter().chain(extra).copied().collect();
        only_these_may_succeed(
            &app,
            token(&tokens),
            &allowed,
            name,
            &owner_id,
            &owner_profile,
            &library_id,
        )
        .await;
    }

    // A guest can't approve devices, and reaches no library until one is granted.
    let (tokens, _) = app.user("guest", "guest").await;
    let guest_allowed: Vec<&str> = signed_in
        .iter()
        .filter(|op| **op != "get_library")
        .copied()
        .collect();
    only_these_may_succeed(
        &app,
        token(&tokens),
        &guest_allowed,
        "guest",
        &owner_id,
        &owner_profile,
        &library_id,
    )
    .await;
}

/// Stores a file and matches it to a film with this youngest age, or no known rating. Returns the item.
async fn rated_item(app: &App, library: &Value, name: &str, min_age: Option<i64>) -> String {
    use mp_db::{ContentRating, FieldSource, FileMatch, ItemFacts, MatchTarget, Sourced};

    let library_id = library["id"].as_str().unwrap();
    let file_id = app
        .db
        .upsert_probed_file(mp_db::ProbedFile {
            library_id: library_id.into(),
            folder_id: library["folders"][0]["id"].as_str().unwrap().into(),
            relative_path: format!("{name}.mkv"),
            size_bytes: 1,
            modified_at_ms: 0,
            scan_id: "s".into(),
            probed_at_ms: 0,
            probe_error_code: None,
            fingerprint: None,
            embedded_tags_json: None,
            container: None,
            duration_ms: None,
            bit_rate_kbps: None,
            streams: Vec::new(),
        })
        .await
        .unwrap();
    app.db
        .apply_file_match(&FileMatch {
            file_id,
            library_id: library_id.into(),
            signature: format!("m-{name}"),
            edition: None,
            target: MatchTarget::Movie(ItemFacts {
                keys: vec![format!("t:{name}:")],
                external_ids: Vec::new(),
                title: Sourced::new(name.into(), FieldSource::Filename),
                sort_title: None,
                original_title: None,
                year: None,
                overview: None,
                content_rating: Some(Sourced::new(
                    ContentRating {
                        text: min_age.map_or("NR".to_owned(), |a| format!("age {a}")),
                        min_age,
                    },
                    FieldSource::Nfo,
                )),
                season_number: None,
                episode_number: None,
                air_date: None,
                match_source: FieldSource::Filename,
                confidence_pct: 60,
            }),
        })
        .await
        .unwrap()
}

/// SRV-036 and SRV-291, walked with real items, since the walk above uses made-up IDs, where a 404
/// also counts. Every role that may browse reads items in the libraries it reaches, and a profile with
/// a ceiling sees only what it allows. Anything else is the same 404 as an item that doesn't exist.
#[tokio::test]
async fn each_role_reads_only_the_items_its_libraries_and_ceiling_allow() {
    let app = app().await;
    let library = app.create_library("Films", &app.media).await;
    let library_id = library["id"].as_str().unwrap().to_owned();
    let for_all = rated_item(&app, &library, "for-all", Some(0)).await;
    let grown = rated_item(&app, &library, "grown", Some(16)).await;
    let unrated = rated_item(&app, &library, "unrated", None).await;
    let owner = owner_token(&app);
    let (_, _, session) = app.call("GET", "/api/v1/auth/session", None, true).await;
    let owner_profile = session["profile"]["id"].as_str().unwrap().to_owned();

    let (admin, _) = app.user("admin", "admin").await;
    let (curator, _) = app.user("curator", "curator").await;
    let (member, _) = app.user("member", "member").await;
    let (guest, _) = app.user("guest", "guest").await;
    let (granted_guest, granted_profile) = app.user("granted", "guest").await;
    let (status, _, _) = app
        .call(
            "PUT",
            &format!(
                "/api/v1/profiles/{}/library-access",
                granted_profile["id"].as_str().unwrap()
            ),
            Some(json!({"all_libraries": false, "library_ids": [library_id]})),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, kid_profile) = app.create_user("kid", "child").await;
    let kid_profile = kid_profile["id"].as_str().unwrap();
    let (status, _, _) = app
        .call(
            "PUT",
            &format!("/api/v1/profiles/{kid_profile}/library-access"),
            Some(json!({"all_libraries": false, "library_ids": [library_id]})),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let kid_tv = app.pair(&owner, kid_profile, false).await;
    let kiosk = app.pair(&owner, &owner_profile, true).await;

    // Who, what they may read by ID and see listed, and how a library they can't reach reads.
    let every = [&for_all, &grown, &unrated];
    let none: [&String; 0] = [];
    let cases: Vec<(&str, &str, Vec<&String>)> = vec![
        ("the owner", &owner, every.to_vec()),
        ("an admin", token(&admin), every.to_vec()),
        ("a curator", token(&curator), every.to_vec()),
        ("a member", token(&member), every.to_vec()),
        ("an unattended kiosk", token(&kiosk), every.to_vec()),
        ("a granted guest", token(&granted_guest), every.to_vec()),
        ("a guest with no grant", token(&guest), none.to_vec()),
        ("a child, ceiling 10", token(&kid_tv), vec![&for_all]),
    ];
    let list = format!("/api/v1/libraries/{library_id}/items");
    for (who, bearer, may_read) in cases {
        let (status, headers, body) = app.send("GET", &list, None, Some(bearer)).await;
        if may_read.is_empty() {
            assert_problem(&headers, &body, status, "LIBRARY.NOT_FOUND");
        } else {
            assert_eq!(status, StatusCode::OK, "{who}: {body}");
            let mut listed: Vec<&str> = body["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|i| i["id"].as_str().unwrap())
                .collect();
            listed.sort_unstable();
            let mut wanted: Vec<&str> = may_read.iter().map(|s| s.as_str()).collect();
            wanted.sort_unstable();
            assert_eq!(listed, wanted, "{who}");
        }
        for item in every {
            let uri = format!("/api/v1/items/{item}");
            for method in ["GET", "HEAD"] {
                let (status, headers, body) = app.send(method, &uri, None, Some(bearer)).await;
                if may_read.contains(&item) {
                    assert_eq!(status, StatusCode::OK, "{who} {method} {item}: {body}");
                } else {
                    assert_eq!(status, StatusCode::NOT_FOUND, "{who} {method} {item}");
                    if method == "GET" {
                        assert_problem(&headers, &body, status, "ITEM.NOT_FOUND");
                    }
                }
            }
        }
    }
}

/// SRV-055 and SRV-056, walked with a real item, since the walk above uses made-up IDs, where a 404
/// also counts. Fix match and bulk edit need `ManageLibraries`: every role without it, a paired TV
/// and a child included, is refused with 403 on an item it can read, and nothing changes; an admin
/// and the owner get through.
#[tokio::test]
async fn only_roles_that_manage_libraries_reach_fix_match() {
    let app = app().await;
    let library = app.create_library("Films", &app.media).await;
    let film = rated_item(&app, &library, "for-all", Some(0)).await;
    let (_, _, session) = app.call("GET", "/api/v1/auth/session", None, true).await;
    let profile = session["profile"]["id"].as_str().unwrap().to_owned();
    let tv = app.pair(&owner_token(&app), &profile, false).await;
    let child = {
        let (tokens, _) = app.user("parent", "member").await;
        let parent_id = app.principal(&tokens).await.user_id.clone();
        let (status, _, child) = app
            .send(
                "POST",
                &format!("/api/v1/users/{parent_id}/profiles"),
                Some(json!({"name": "Mia", "is_child": true, "rating_ceiling_age": 10})),
                Some(token(&tokens)),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{child}");
        app.pair(token(&tokens), child["id"].as_str().unwrap(), false)
            .await
    };
    let calls = |title: &str| {
        let body = json!({"action": "edit", "title": title});
        let bulk = json!({"item_ids": [film], "set": {"sort_title": title}});
        [
            (
                "GET",
                format!("/api/v1/items/{film}/match-candidates"),
                None,
            ),
            (
                "POST",
                format!("/api/v1/items/{film}/fix-match/preview"),
                Some(body.clone()),
            ),
            (
                "POST",
                format!("/api/v1/items/{film}/fix-match"),
                Some(body),
            ),
            (
                "POST",
                "/api/v1/items/bulk-edit/preview".to_owned(),
                Some(bulk.clone()),
            ),
            ("POST", "/api/v1/items/bulk-edit".to_owned(), Some(bulk)),
        ]
    };
    let mut refused = vec![
        ("tv", token(&tv).to_owned()),
        ("child", token(&child).to_owned()),
    ];
    for role in ["curator", "member", "guest"] {
        let (tokens, _) = app.user(&format!("a-{role}"), role).await;
        refused.push((role, token(&tokens).to_owned()));
    }
    for (who, bearer) in &refused {
        // Each of them may read the item, so a refusal here is the role's, not a hidden item's.
        if ["curator", "member", "tv"].contains(who) {
            let (status, _, body) = app
                .send("GET", &format!("/api/v1/items/{film}"), None, Some(bearer))
                .await;
            assert_eq!(status, StatusCode::OK, "{who} reads it: {body}");
        }
        for (method, uri, body) in calls(who) {
            let (status, _, problem) = app.send(method, &uri, body, Some(bearer)).await;
            assert_eq!(
                status,
                StatusCode::FORBIDDEN,
                "{who} {method} {uri}: {problem}"
            );
            assert_eq!(problem["code"], "AUTH.FORBIDDEN");
        }
    }
    let (_, _, item) = app.get(&format!("/api/v1/items/{film}")).await;
    assert_eq!(item["title"], "for-all", "nothing changed");
    assert_eq!(item["sort_title"], "for-all", "nothing changed");

    let (admin, _) = app.user("a-admin", "admin").await;
    for (who, bearer) in [
        ("admin", token(&admin).to_owned()),
        ("owner", owner_token(&app)),
    ] {
        for (method, uri, body) in calls(who) {
            let (status, _, answer) = app.send(method, &uri, body, Some(&bearer)).await;
            assert_eq!(status, StatusCode::OK, "{who} {method} {uri}: {answer}");
        }
        let (_, _, item) = app.get(&format!("/api/v1/items/{film}")).await;
        assert_eq!(item["title"], who);
        assert_eq!(item["sort_title"], who);
    }
}

#[tokio::test]
async fn a_paired_tv_has_no_admin_rights_even_when_the_owner_paired_it() {
    let app = app().await;
    let library = app.create_library("Films", &app.media).await;
    let (_, _, session) = app.call("GET", "/api/v1/auth/session", None, true).await;
    let owner_id = session["user_id"].as_str().unwrap();
    let profile = session["profile"]["id"].as_str().unwrap();
    let tv = app.pair(&owner_token(&app), profile, false).await;
    only_these_may_succeed(
        &app,
        token(&tv),
        &[
            "get_session",
            "list_libraries",
            "get_library",
            "list_library_items",
            "get_item",
            "search_items",
            "get_home",
            "push_sync_events",
            "pull_sync_events",
            "create_sync_device_id",
            "list_user_profiles",
            "revoke_device",
            "create_event_ticket",
            "open_event_channel",
            "switch_profile",
            // Its own profile's settings: the TV is on the owner's profile (SRV-294).
            "get_profile_settings",
            "set_profile_settings",
            // The account's own devices it may control (SRV-023).
            "list_remote_targets",
        ],
        "tv",
        owner_id,
        profile,
        library["id"].as_str().unwrap(),
    )
    .await;
}

#[tokio::test]
async fn a_child_profile_on_a_members_account_has_only_child_rights() {
    let app = app().await;
    let lib_a = app.media.join("a");
    let lib_b = app.media.join("b");
    std::fs::create_dir_all(&lib_a).unwrap();
    std::fs::create_dir_all(&lib_b).unwrap();
    let granted = app.create_library("Kids", &lib_a).await;
    let hidden = app.create_library("Adults", &lib_b).await;
    let (granted_id, hidden_id) = (
        granted["id"].as_str().unwrap(),
        hidden["id"].as_str().unwrap(),
    );

    let (parent, parent_profile) = app.user("parent", "member").await;
    let parent_id = parent_profile["user_id"].as_str().unwrap();
    let (status, _, child) = app
        .send(
            "POST",
            &format!("/api/v1/users/{parent_id}/profiles"),
            Some(json!({"name": "Mia", "is_child": true, "rating_ceiling_age": 10})),
            Some(token(&parent)),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{child}");
    let child_id = child["id"].as_str().unwrap();

    // A ceiling is required, and "all libraries" is still refused for a child (SRV-291 left it so).
    let (status, _, _) = app
        .send(
            "POST",
            &format!("/api/v1/users/{parent_id}/profiles"),
            Some(json!({"name": "Leo", "is_child": true})),
            Some(token(&parent)),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let access = format!("/api/v1/profiles/{child_id}/library-access");
    let (status, _, problem) = app
        .send(
            "PUT",
            &access,
            Some(json!({"all_libraries": true, "library_ids": []})),
            Some(token(&parent)),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        problem["errors"][0]["code"],
        "POLICY.CHILD_NEEDS_NAMED_LIBRARIES"
    );

    // Before a grant, the child's device reaches no library at all.
    let tv = app.pair(token(&parent), child_id, false).await;
    let bearer = token(&tv);
    let (status, _, list) = app
        .send("GET", "/api/v1/libraries", None, Some(bearer))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list["items"], json!([]));

    let (status, _, _) = app
        .send(
            "PUT",
            &access,
            Some(json!({"all_libraries": false, "library_ids": [granted_id]})),
            Some(token(&parent)),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    let (_, _, session) = app
        .send("GET", "/api/v1/auth/session", None, Some(bearer))
        .await;
    assert_eq!(session["effective_role"], "child");
    assert_eq!(session["account_role"], "member");

    // The grant shows. The other library looks like it doesn't exist, in lists and by ID.
    let (_, _, list) = app
        .send("GET", "/api/v1/libraries", None, Some(bearer))
        .await;
    let items = list["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["id"], granted_id);
    assert_eq!(items[0]["folders"], json!([]), "paths reach admins only");
    let (status, _, _) = app
        .send(
            "GET",
            &format!("/api/v1/libraries/{granted_id}"),
            None,
            Some(bearer),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, headers, body) = app
        .send(
            "GET",
            &format!("/api/v1/libraries/{hidden_id}"),
            None,
            Some(bearer),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_problem(&headers, &body, status, "LIBRARY.NOT_FOUND");

    // The files list is for admins only, since it shows paths. A child browses items instead.
    for library in [granted_id, hidden_id] {
        let (status, _, _) = app
            .send(
                "GET",
                &format!("/api/v1/libraries/{library}/files"),
                None,
                Some(bearer),
            )
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }

    // It can't climb back to the parent's rights, or see their other profiles.
    let (status, _, body) = app
        .send(
            "GET",
            &format!("/api/v1/users/{parent_id}/profiles"),
            None,
            Some(bearer),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let seen = body["items"].as_array().unwrap();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0]["id"], child_id);
    let (status, _, _) = app
        .send(
            "POST",
            "/api/v1/device-codes/lookup",
            Some(json!({"user_code": "BCDF-GHJK"})),
            Some(bearer),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn an_admin_cannot_climb_to_admin_or_touch_the_owner() {
    let app = app().await;
    let (admin, _) = app.user("adm", "admin").await;
    let bearer = token(&admin);
    let (_, _, session) = app.call("GET", "/api/v1/auth/session", None, true).await;
    let owner_id = session["user_id"].as_str().unwrap();

    let (status, _, _) = app
        .send(
            "POST",
            "/api/v1/users",
            Some(json!({"username": "adm2", "role": "admin", "password": PASSWORD})),
            Some(bearer),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    for change in [json!({"is_disabled": true}), json!({"role": "guest"})] {
        let (status, _, _) = app
            .send(
                "PATCH",
                &format!("/api/v1/users/{owner_id}"),
                Some(change),
                Some(bearer),
            )
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }
    let (status, _, session) = app.call("GET", "/api/v1/auth/session", None, true).await;
    assert_eq!(status, StatusCode::OK, "the owner still works: {session}");

    // It can manage people below admin, and promote them only as far as below itself.
    let (member, _) = app.create_user("mem", "member").await;
    let uri = format!("/api/v1/users/{}", member["id"].as_str().unwrap());
    let (status, _, _) = app
        .send("PATCH", &uri, Some(json!({"role": "admin"})), Some(bearer))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _, body) = app
        .send(
            "PATCH",
            &uri,
            Some(json!({"role": "curator"})),
            Some(bearer),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn risky_changes_need_a_recent_password_check() {
    let app = app().await;
    let (user, _) = app.create_user("m", "member").await;
    let uri = format!("/api/v1/users/{}", user["id"].as_str().unwrap());
    // Age the owner's check past the limit.
    sqlx::query("UPDATE devices SET fresh_auth_at_ms = 0")
        .execute(app.db.pool())
        .await
        .unwrap();
    let (status, headers, body) = app
        .call("PATCH", &uri, Some(json!({"is_disabled": true})), true)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_problem(&headers, &body, status, "AUTH.FRESH_CHECK_REQUIRED");
    assert_eq!(body["fix"], "confirm_password");
    let (_, _, read) = app.get(&uri).await;
    assert_eq!(read["is_disabled"], false, "nothing changed");

    let (status, _, _) = app
        .call(
            "POST",
            "/api/v1/auth/confirm",
            Some(json!({"password": "the wrong password"})),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, _) = app
        .call(
            "POST",
            "/api/v1/auth/confirm",
            Some(json!({"password": OWNER_PASSWORD})),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _, read) = app
        .call("PATCH", &uri, Some(json!({"is_disabled": true})), true)
        .await;
    assert_eq!(status, StatusCode::OK, "{read}");
    assert_eq!(read["is_disabled"], true);
}

// --- Tokens (SRV-035) ---

#[tokio::test]
async fn a_revoked_device_fails_its_very_next_request() {
    let app = app().await;
    let (member, _) = app.user("m", "member").await;
    let device = member["device_id"].as_str().unwrap();
    let uri = "/api/v1/auth/session";
    let (status, _, _) = app.send("GET", uri, None, Some(token(&member))).await;
    assert_eq!(status, StatusCode::OK);

    // Another member can't revoke it. To them, it doesn't exist.
    let (other, _) = app.user("other", "member").await;
    let revoke = format!("/api/v1/devices/{device}/revoke");
    let (status, _, _) = app.send("POST", &revoke, None, Some(token(&other))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = app.send("GET", uri, None, Some(token(&member))).await;
    assert_eq!(status, StatusCode::OK, "still signed in");

    let (status, _, _) = app.call("POST", &revoke, None, true).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, headers, body) = app.send("GET", uri, None, Some(token(&member))).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_problem(&headers, &body, status, "AUTH.TOKEN_REVOKED");
    assert_eq!(body["fix"], "sign_in");

    // Its refresh token died with it.
    let (status, headers, body) = app
        .send(
            "POST",
            "/api/v1/auth/refresh",
            Some(json!({"refresh_token": member["refresh_token"]})),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_problem(&headers, &body, status, "AUTH.TOKEN_REVOKED");
}

#[tokio::test]
async fn revoking_one_device_leaves_the_others_signed_in() {
    let app = app().await;
    let (phone, _) = app.user("m", "member").await;
    let laptop = app.sign_in("m").await;
    let revoke = format!(
        "/api/v1/devices/{}/revoke",
        phone["device_id"].as_str().unwrap()
    );
    let (status, _, _) = app.send("POST", &revoke, None, Some(token(&laptop))).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "own devices are allowed");
    let uri = "/api/v1/auth/session";
    assert_eq!(
        app.send("GET", uri, None, Some(token(&phone))).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        app.send("GET", uri, None, Some(token(&laptop))).await.0,
        StatusCode::OK
    );
}

#[tokio::test]
async fn a_refresh_token_works_once_and_a_replay_signs_the_device_out() {
    let app = app().await;
    let (first, _) = app.user("m", "member").await;
    let refresh = |t: &Value| json!({"refresh_token": t["refresh_token"]});
    let (status, _, second) = app
        .send("POST", "/api/v1/auth/refresh", Some(refresh(&first)), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{second}");
    assert_ne!(first["access_token"], second["access_token"]);
    assert_ne!(first["refresh_token"], second["refresh_token"]);
    assert_eq!(first["device_id"], second["device_id"]);
    let uri = "/api/v1/auth/session";
    assert_eq!(
        app.send("GET", uri, None, Some(token(&first))).await.0,
        StatusCode::UNAUTHORIZED,
        "the old access token ended with the swap"
    );
    assert_eq!(
        app.send("GET", uri, None, Some(token(&second))).await.0,
        StatusCode::OK
    );

    // A thief replays the old one, and both parties are signed out.
    let (status, headers, body) = app
        .send("POST", "/api/v1/auth/refresh", Some(refresh(&first)), None)
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_problem(&headers, &body, status, "AUTH.TOKEN_REVOKED");
    assert_eq!(
        app.send("GET", uri, None, Some(token(&second))).await.0,
        StatusCode::UNAUTHORIZED
    );
    let (_, _, audit) = app.get("/api/v1/admin/audit-events").await;
    let actions: Vec<_> = audit["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["action"].as_str().unwrap())
        .collect();
    assert!(actions.contains(&"auth.refresh_reused"), "{actions:?}");
}

#[tokio::test]
async fn tokens_are_not_interchangeable_and_never_work_in_a_url() {
    let app = app().await;
    let (member, _) = app.user("m", "member").await;
    let uri = "/api/v1/auth/session";
    let (status, _, _) = app
        .send(
            "GET",
            uri,
            None,
            Some(member["refresh_token"].as_str().unwrap()),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "a refresh token isn't access"
    );
    let (status, _, _) = app
        .send(
            "POST",
            "/api/v1/auth/refresh",
            Some(json!({"refresh_token": member["access_token"]})),
            None,
        )
        .await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "an access token can't refresh"
    );
    let (status, _, _) = app
        .request({
            let mut request = App::build("GET", uri, None, None, None);
            request.headers_mut().insert(
                header::AUTHORIZATION,
                format!("bearer {}", token(&member)).parse().unwrap(),
            );
            request
        })
        .await;
    assert_eq!(status, StatusCode::OK, "the scheme's case doesn't matter");
    for query in ["token", "access_token", "api_key"] {
        let (status, _, _) = app
            .send(
                "GET",
                &format!("{uri}?{query}={}", token(&member)),
                None,
                None,
            )
            .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{query}");
    }
}

#[tokio::test]
async fn an_expired_access_token_is_refused_and_says_to_refresh() {
    let app = app().await;
    let (member, _) = app.user("m", "member").await;
    sqlx::query("UPDATE device_tokens SET expires_at_ms = 1 WHERE kind = 'access'")
        .execute(app.db.pool())
        .await
        .unwrap();
    let (status, headers, body) = app
        .send("GET", "/api/v1/auth/session", None, Some(token(&member)))
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_problem(&headers, &body, status, "AUTH.TOKEN_EXPIRED");
    assert_eq!(body["fix"], "refresh");
    let (status, _, _) = app
        .send(
            "POST",
            "/api/v1/auth/refresh",
            Some(json!({"refresh_token": member["refresh_token"]})),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn an_expired_refresh_token_is_refused() {
    let app = app().await;
    let (member, _) = app.user("m", "member").await;
    sqlx::query("UPDATE device_tokens SET expires_at_ms = 1 WHERE kind = 'refresh'")
        .execute(app.db.pool())
        .await
        .unwrap();
    let (status, headers, body) = app
        .send(
            "POST",
            "/api/v1/auth/refresh",
            Some(json!({"refresh_token": member["refresh_token"]})),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_problem(&headers, &body, status, "AUTH.TOKEN_EXPIRED");
}

#[tokio::test]
async fn disabling_a_user_or_lowering_their_role_applies_at_once() {
    let app = app().await;
    let (admin_user, _) = app.create_user("a", "admin").await;
    let admin = app.sign_in("a").await;
    let uri = format!("/api/v1/users/{}", admin_user["id"].as_str().unwrap());
    let users = "/api/v1/users";
    assert_eq!(
        app.send("GET", users, None, Some(token(&admin))).await.0,
        StatusCode::OK
    );
    let (status, _, _) = app
        .call("PATCH", &uri, Some(json!({"role": "member"})), true)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        app.send("GET", users, None, Some(token(&admin))).await.0,
        StatusCode::FORBIDDEN,
        "the role change applies to the token already issued"
    );
    let (status, _, _) = app
        .call("PATCH", &uri, Some(json!({"is_disabled": true})), true)
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, headers, body) = app.send("GET", users, None, Some(token(&admin))).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_problem(&headers, &body, status, "AUTH.TOKEN_REVOKED");
    let (status, _, _) = sign_in_from(&app, "a", PASSWORD, "10.0.0.1").await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "a disabled user can't sign in"
    );
}

#[tokio::test]
async fn only_hashes_of_secrets_reach_the_database() {
    let app = app().await;
    let (member, _) = app.user("m", "member").await;
    let tv = app
        .pair(
            &owner_token(&app),
            member_profile(&app, "m").await.as_str(),
            false,
        )
        .await;
    let hashes: Vec<String> = sqlx::query_scalar("SELECT token_hash FROM device_tokens")
        .fetch_all(app.db.pool())
        .await
        .unwrap();
    assert!(hashes.len() >= 6);
    for secret in [
        member["access_token"].as_str().unwrap(),
        member["refresh_token"].as_str().unwrap(),
        tv["access_token"].as_str().unwrap(),
        tv["refresh_token"].as_str().unwrap(),
    ] {
        assert!(!hashes.iter().any(|h| h == secret));
    }
    let passwords: Vec<String> =
        sqlx::query_scalar("SELECT password_hash FROM users WHERE password_hash IS NOT NULL")
            .fetch_all(app.db.pool())
            .await
            .unwrap();
    for stored in passwords {
        assert!(stored.starts_with("$argon2id$"), "{stored}");
        assert!(!stored.contains(PASSWORD));
    }
    let codes: Vec<String> = sqlx::query_scalar("SELECT device_code_hash FROM device_codes")
        .fetch_all(app.db.pool())
        .await
        .unwrap();
    assert!(codes.iter().all(|c| !c.starts_with("mpd_")));
}

async fn member_profile(app: &App, username: &str) -> String {
    let user = app.db.user_by_username(username).await.unwrap().unwrap();
    app.db.primary_profile(&user.id).await.unwrap().unwrap().id
}

#[tokio::test]
async fn changing_a_password_signs_out_the_other_devices() {
    let app = app().await;
    let (phone, _) = app.user("m", "member").await;
    let laptop = app.sign_in("m").await;
    let change = |current: &str| json!({"current_password": current, "new_password": "the new long passphrase"});
    let uri = "/api/v1/auth/change-password";
    let (status, _, _) = app
        .send(
            "POST",
            uri,
            Some(change("the wrong one")),
            Some(token(&laptop)),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, _) = app
        .send("POST", uri, Some(change(PASSWORD)), Some(token(&laptop)))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let session = "/api/v1/auth/session";
    assert_eq!(
        app.send("GET", session, None, Some(token(&phone))).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        app.send("GET", session, None, Some(token(&laptop))).await.0,
        StatusCode::OK
    );
    assert_eq!(
        sign_in_from(&app, "m", PASSWORD, "10.0.0.1").await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        sign_in_from(&app, "m", "the new long passphrase", "10.0.0.1")
            .await
            .0,
        StatusCode::OK
    );
}

// --- Lockout (SRV-032, threat model TOK-10) ---

#[tokio::test]
async fn ten_failures_lock_for_15_minutes_and_the_right_password_is_refused_during_the_lock() {
    let app = app().await;
    app.create_user("m", "member").await;
    let attacker = "203.0.113.9";
    for i in 0..10 {
        let (status, headers, body) = sign_in_from(&app, "m", "wrong password", attacker).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "attempt {i}");
        assert_problem(&headers, &body, status, "AUTH.BAD_CREDENTIALS");
    }
    let (status, headers, body) = sign_in_from(&app, "m", PASSWORD, attacker).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_problem(&headers, &body, status, "AUTH.LOCKED");
    let wait: u64 = headers[header::RETRY_AFTER]
        .to_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!((14 * 60..=15 * 60).contains(&wait), "{wait}");

    // The lock is in the database, so it can be aged past 15 minutes, and sign-in works again.
    sqlx::query("UPDATE auth_throttle SET locked_until_ms = 1 WHERE locked_until_ms > 1")
        .execute(app.db.pool())
        .await
        .unwrap();
    let (status, _, _) = sign_in_from(&app, "m", PASSWORD, attacker).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn a_lockout_from_one_address_does_not_lock_the_real_person_out() {
    let app = app().await;
    app.create_user("m", "member").await;
    for _ in 0..11 {
        sign_in_from(&app, "m", "wrong password", "203.0.113.9").await;
    }
    let (status, _, _) = sign_in_from(&app, "m", PASSWORD, "203.0.113.9").await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    let (status, _, _) = sign_in_from(&app, "m", PASSWORD, "192.168.1.20").await;
    assert_eq!(status, StatusCode::OK, "someone elsewhere still gets in");
}

#[tokio::test]
async fn a_lockout_covers_the_whole_ipv6_slash_64_and_no_more() {
    let app = app().await;
    app.create_user("m", "member").await;
    // Ten wrong passwords, each from a different address in one /64 (SRV-262).
    for i in 1..=10 {
        let (status, _, _) =
            sign_in_from(&app, "m", "wrong password", &format!("2001:db8:1:2::{i:x}")).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "attempt {i}");
    }
    let (status, _, body) = sign_in_from(&app, "m", PASSWORD, "2001:db8:1:2::ffff").await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{body}");
    assert_eq!(body["code"], "AUTH.LOCKED");
    let (status, _, body) = sign_in_from(&app, "m", PASSWORD, "2001:db8:1:3::1").await;
    assert_eq!(status, StatusCode::OK, "another /64 still gets in: {body}");
}

#[tokio::test]
async fn a_forged_forwarded_header_does_not_dodge_the_limit() {
    let app = app().await;
    app.create_user("m", "member").await;
    let attempt = |i: u32| {
        let mut request = App::build(
            "POST",
            "/api/v1/auth/password",
            Some(json!({
                "username": "m",
                "password": "wrong password",
                "device_name": "x",
                "platform": "x",
            })),
            None,
            Some("203.0.113.9"),
        );
        request.headers_mut().insert(
            "x-forwarded-for",
            format!("198.51.100.{i}").parse().unwrap(),
        );
        request
    };
    for i in 0..10 {
        let (status, _, _) = app.request(attempt(i)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    let (status, _, _) = app.request(attempt(99)).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn many_addresses_still_hit_an_account_wide_cap() {
    let app = app().await;
    app.create_user("m", "member").await;
    for i in 0..50 {
        let (status, _, _) =
            sign_in_from(&app, "m", "wrong password", &format!("198.51.100.{i}")).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "attempt {i}");
    }
    let (status, _, _) = sign_in_from(&app, "m", PASSWORD, "198.51.100.200").await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn a_lockout_is_reported_once_in_the_audit_log() {
    let app = app().await;
    let (user, _) = app.create_user("m", "member").await;
    for _ in 0..25 {
        sign_in_from(&app, "m", "wrong password", "203.0.113.9").await;
    }
    let (_, _, audit) = app.get("/api/v1/admin/audit-events?limit=200").await;
    let locks: Vec<_> = audit["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["action"] == "auth.locked_out")
        .collect();
    assert_eq!(locks.len(), 1, "one notice per lock: {audit}");
    assert_eq!(locks[0]["target_id"], user["id"]);
}

#[tokio::test]
async fn unknown_usernames_get_the_same_answers_as_real_ones() {
    let app = app().await;
    app.create_user("real", "member").await;
    let (real_status, _, real) = sign_in_from(&app, "real", "wrong password", "10.0.0.2").await;
    let (ghost_status, _, ghost) = sign_in_from(&app, "ghost", "wrong password", "10.0.0.2").await;
    assert_eq!(real_status, ghost_status);
    assert_eq!(real["code"], ghost["code"]);
    assert_eq!(real["title"], ghost["title"]);
    // A role with no password can't be signed in to, and gives the same answer.
    app.create_user("kiosk", "device").await;
    let (status, _, body) = sign_in_from(&app, "kiosk", "", "10.0.0.2").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["code"], "AUTH.BAD_CREDENTIALS");
    for _ in 0..12 {
        sign_in_from(&app, "ghost", "wrong password", "10.0.0.3").await;
    }
    let (status, _, _) = sign_in_from(&app, "ghost", "wrong password", "10.0.0.3").await;
    assert_eq!(
        status,
        StatusCode::TOO_MANY_REQUESTS,
        "made-up names lock too"
    );
}

#[tokio::test]
async fn usernames_ignore_case() {
    let app = app().await;
    app.create_user("Sam", "member").await;
    let (status, _, _) = sign_in_from(&app, "SAM", PASSWORD, "10.0.0.1").await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = app
        .call(
            "POST",
            "/api/v1/users",
            Some(json!({"username": "sam", "role": "member", "password": PASSWORD})),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
}

// --- Device codes (SRV-033, threat model TOK-5) ---

#[tokio::test]
async fn the_device_code_flow_follows_rfc_8628() {
    let app = app().await;
    let (status, _, started) = app
        .send(
            "POST",
            "/api/v1/device-codes",
            Some(json!({"device_name": "Living Room TV", "platform": "tvos"})),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let user_code = started["user_code"].as_str().unwrap();
    assert_eq!(user_code.len(), 9);
    assert_eq!(
        started["verification_uri_complete"],
        format!("http://127.0.0.1:8096/link?code={user_code}")
    );
    assert_eq!(started["interval_secs"], 5);
    assert_eq!(started["expires_in_secs"], 600);

    let poll = json!({"device_code": started["device_code"]});
    let uri = "/api/v1/device-codes/token";
    let (status, headers, body) = app.send("POST", uri, Some(poll.clone()), None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_problem(&headers, &body, status, "DEVICE.AUTHORIZATION_PENDING");
    assert_eq!(body["retryable"], true);

    // Too soon: told to slow down, and the interval grows.
    let (status, headers, body) = app.send("POST", uri, Some(poll.clone()), None).await;
    assert_problem(&headers, &body, status, "DEVICE.SLOW_DOWN");
    let interval: i64 = sqlx::query_scalar("SELECT poll_interval_secs FROM device_codes")
        .fetch_one(app.db.pool())
        .await
        .unwrap();
    assert_eq!(interval, 10);

    // A signed-in person looks at the code, typed badly, and sees what's asking.
    let (status, _, details) = app
        .call(
            "POST",
            "/api/v1/device-codes/lookup",
            Some(json!({"user_code": user_code.to_lowercase().replace('-', " ")})),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{details}");
    assert_eq!(details["device_name"], "Living Room TV");
    assert_eq!(
        details["advice_code"],
        "DEVICE.ONLY_APPROVE_WHAT_YOU_CAN_SEE"
    );

    let (_, _, session) = app.call("GET", "/api/v1/auth/session", None, true).await;
    let (status, _, _) = app
        .call(
            "POST",
            "/api/v1/device-codes/approve",
            Some(json!({"user_code": user_code, "profile_id": session["profile"]["id"]})),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (_, headers, body) = app.send("POST", uri, Some(poll.clone()), None).await;
    assert_problem(&headers, &body, StatusCode::BAD_REQUEST, "DEVICE.SLOW_DOWN");
    sqlx::query("UPDATE device_codes SET last_poll_at_ms = 1")
        .execute(app.db.pool())
        .await
        .unwrap();
    let (status, _, tokens) = app.send("POST", uri, Some(poll.clone()), None).await;
    assert_eq!(status, StatusCode::OK, "{tokens}");
    assert_eq!(tokens["profile_id"], session["profile"]["id"]);
    let (_, _, tv) = app
        .send("GET", "/api/v1/auth/session", None, Some(token(&tokens)))
        .await;
    assert_eq!(tv["device_access"], "viewing");

    // The tokens came once.
    sqlx::query("UPDATE device_codes SET last_poll_at_ms = 1")
        .execute(app.db.pool())
        .await
        .unwrap();
    let (status, headers, body) = app.send("POST", uri, Some(poll), None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_problem(&headers, &body, status, "DEVICE.CODE_EXPIRED");
}

#[tokio::test]
async fn a_denied_or_expired_code_gives_no_tokens() {
    let app = app().await;
    let start = || async {
        app.send(
            "POST",
            "/api/v1/device-codes",
            Some(json!({"device_name": "TV", "platform": "tvos"})),
            None,
        )
        .await
        .2
    };
    let denied = start().await;
    let (status, _, _) = app
        .call(
            "POST",
            "/api/v1/device-codes/deny",
            Some(json!({"user_code": denied["user_code"]})),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, headers, body) = app
        .send(
            "POST",
            "/api/v1/device-codes/token",
            Some(json!({"device_code": denied["device_code"]})),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_problem(&headers, &body, status, "DEVICE.ACCESS_DENIED");

    let late = start().await;
    sqlx::query("UPDATE device_codes SET expires_at_ms = 1")
        .execute(app.db.pool())
        .await
        .unwrap();
    let (_, _, session) = app.call("GET", "/api/v1/auth/session", None, true).await;
    let (status, _, _) = app
        .call(
            "POST",
            "/api/v1/device-codes/approve",
            Some(json!({"user_code": late["user_code"], "profile_id": session["profile"]["id"]})),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "too late to approve");
    let (status, headers, body) = app
        .send(
            "POST",
            "/api/v1/device-codes/token",
            Some(json!({"device_code": late["device_code"]})),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_problem(&headers, &body, status, "DEVICE.CODE_EXPIRED");

    let (status, headers, body) = app
        .send(
            "POST",
            "/api/v1/device-codes/token",
            Some(json!({"device_code": "mpd_madeup"})),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_problem(&headers, &body, status, "DEVICE.CODE_EXPIRED");
}

#[tokio::test]
async fn pairing_is_limited_to_your_own_profiles_and_guests_cannot_pair() {
    let app = app().await;
    let (member, member_profile) = app.user("m", "member").await;
    let (other, other_profile) = app.user("o", "member").await;
    let (guest, guest_profile) = app.user("g", "guest").await;
    let (_, _, owner_session) = app.call("GET", "/api/v1/auth/session", None, true).await;
    let (_, _, started) = app
        .send(
            "POST",
            "/api/v1/device-codes",
            Some(json!({"device_name": "TV", "platform": "tvos"})),
            None,
        )
        .await;
    let approve =
        |profile: &Value| json!({"user_code": started["user_code"], "profile_id": profile["id"]});
    let uri = "/api/v1/device-codes/approve";

    // A member can't land it on someone else's profile, or the owner's. It looks like no such
    // profile, so this can't be used to find profile IDs.
    for target in [&other_profile, &owner_session["profile"]] {
        let (status, _, _) = app
            .send("POST", uri, Some(approve(target)), Some(token(&member)))
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    // A guest can't approve even for themselves (threat model INV-5).
    let (status, _, _) = app
        .send(
            "POST",
            uri,
            Some(approve(&guest_profile)),
            Some(token(&guest)),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    // The code is still good for someone who may.
    let (status, _, _) = app
        .send(
            "POST",
            uri,
            Some(approve(&other_profile)),
            Some(token(&other)),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let _ = member_profile;
}

#[tokio::test]
async fn wrong_short_codes_lock_out_quickly() {
    let app = app().await;
    let (member, _) = app.user("m", "member").await;
    let uri = "/api/v1/device-codes/lookup";
    let body = json!({"user_code": "BCDF-GHJK"});
    for _ in 0..10 {
        let (status, _, _) = app
            .send("POST", uri, Some(body.clone()), Some(token(&member)))
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    let (status, headers, _) = app
        .send("POST", uri, Some(body), Some(token(&member)))
        .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert!(headers.contains_key(header::RETRY_AFTER));
}

#[tokio::test]
async fn an_automation_account_cannot_be_paired_as_a_device() {
    let app = app().await;
    let (_, profile) = app.create_user("bot", "automation").await;
    let (_, _, started) = app
        .send(
            "POST",
            "/api/v1/device-codes",
            Some(json!({"device_name": "TV", "platform": "tvos"})),
            None,
        )
        .await;
    let (status, _, _) = app
        .call(
            "POST",
            "/api/v1/device-codes/approve",
            Some(json!({"user_code": started["user_code"], "profile_id": profile["id"]})),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_parent_can_bind_a_device_to_their_childs_account_but_a_stranger_cannot() {
    let app = app().await;
    let (parent, _) = app.user("parent", "member").await;
    let (stranger, _) = app.user("stranger", "member").await;
    let parent_id = app.db.user_by_username("parent").await.unwrap().unwrap().id;
    let (status, _, child) = app
        .call(
            "POST",
            "/api/v1/users",
            Some(json!({
                "username": "mia",
                "role": "child",
                "parent_user_id": parent_id,
                "rating_ceiling_age": 7,
            })),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{child}");
    let child_id = child["id"].as_str().unwrap();
    let (_, _, profiles) = app.get(&format!("/api/v1/users/{child_id}/profiles")).await;
    let profile = profiles["items"][0]["id"].as_str().unwrap();

    let (_, _, started) = app
        .send(
            "POST",
            "/api/v1/device-codes",
            Some(json!({"device_name": "TV", "platform": "tvos"})),
            None,
        )
        .await;
    let body = json!({"user_code": started["user_code"], "profile_id": profile});
    let uri = "/api/v1/device-codes/approve";
    let (status, _, _) = app
        .send("POST", uri, Some(body.clone()), Some(token(&stranger)))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = app
        .send("POST", uri, Some(body), Some(token(&parent)))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    // A role change can't turn a child's account into an adult's.
    let (status, _, _) = app
        .call(
            "PATCH",
            &format!("/api/v1/users/{child_id}"),
            Some(json!({"role": "device"})),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn expired_sign_in_records_get_cleaned_up_and_live_ones_stay() {
    let app = app().await;
    let (member, _) = app.user("m", "member").await;
    app.send(
        "POST",
        "/api/v1/device-codes",
        Some(json!({"device_name": "TV", "platform": "tvos"})),
        None,
    )
    .await;
    sqlx::query("UPDATE device_codes SET expires_at_ms = 1")
        .execute(app.db.pool())
        .await
        .unwrap();
    sqlx::query("UPDATE device_tokens SET expires_at_ms = 1 WHERE kind = 'refresh'")
        .execute(app.db.pool())
        .await
        .unwrap();
    for _ in 0..2 {
        sign_in_from(&app, "m", "wrong password", "10.0.0.5").await;
    }
    sqlx::query("UPDATE auth_throttle SET window_started_ms = 1")
        .execute(app.db.pool())
        .await
        .unwrap();
    let removed = mp_auth::Auth::new(app.db.clone()).cleanup().await.unwrap();
    assert!(removed >= 4, "{removed}");
    let codes: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM device_codes")
        .fetch_one(app.db.pool())
        .await
        .unwrap();
    assert_eq!(codes, 0);
    let (status, _, _) = app
        .send("GET", "/api/v1/auth/session", None, Some(token(&member)))
        .await;
    assert_eq!(status, StatusCode::OK, "the live access token stays");
}

#[tokio::test]
async fn an_unattended_device_acts_as_r7() {
    let app = app().await;
    let (tokens, profile) = app.user("m", "member").await;
    let kiosk = app
        .pair(token(&tokens), profile["id"].as_str().unwrap(), true)
        .await;
    let (_, _, session) = app
        .send("GET", "/api/v1/auth/session", None, Some(token(&kiosk)))
        .await;
    assert_eq!(session["effective_role"], "device");
    assert_eq!(session["device_access"], "unattended");

    // An account with the R7 role gets it without being asked.
    let (_, device_profile) = app.create_user("den", "device").await;
    let tv = app
        .pair(
            &owner_token(&app),
            device_profile["id"].as_str().unwrap(),
            false,
        )
        .await;
    let (_, _, session) = app
        .send("GET", "/api/v1/auth/session", None, Some(token(&tv)))
        .await;
    assert_eq!(session["effective_role"], "device");
}

// --- Another profile's data ---

fn progress(tokens: &Value, seq: u64, position: u32) -> Value {
    json!({
        "device_id": tokens["sync_device_id"],
        "seq": seq,
        "time": {"wall_ms": mp_db::now_ms(), "counter": 0},
        "profile_sync_id": tokens["profile_sync_id"],
        "kind": "progress",
        "item_id": "film",
        "position_secs": position,
    })
}

async fn push(app: &App, tokens: &Value, events: Vec<Value>) -> (StatusCode, Value) {
    let (status, _, body) = app
        .send(
            "POST",
            "/api/v1/sync/events",
            Some(json!({"events": events})),
            Some(token(tokens)),
        )
        .await;
    (status, body)
}

async fn pull(app: &App, tokens: &Value) -> Value {
    let (status, _, body) = app
        .send("GET", "/api/v1/sync/events", None, Some(token(tokens)))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body
}

#[tokio::test]
async fn one_profile_can_never_read_or_write_anothers_watch_state() {
    let app = app().await;
    let (alice, _) = app.user("alice", "member").await;
    let (bob, _) = app.user("bob", "member").await;
    let (status, reply) = push(&app, &alice, vec![progress(&alice, 0, 1234)]).await;
    assert_eq!(status, StatusCode::OK, "{reply}");

    // Bob sees nothing, and no parameter changes that: the profile comes from his token.
    assert_eq!(pull(&app, &bob).await["events"], json!([]));
    for query in [
        format!("?profile_sync_id={}", alice["profile_sync_id"]),
        format!("?profile_id={}", alice["profile_id"].as_str().unwrap()),
        format!("?device_id={}", alice["sync_device_id"]),
        "?cursor=0".to_string(),
    ] {
        let (status, _, body) = app
            .send(
                "GET",
                &format!("/api/v1/sync/events{query}"),
                None,
                Some(token(&bob)),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["events"], json!([]), "{query}");
    }

    // Writing with Alice's profile number is refused.
    let mut forged = progress(&bob, 0, 9999);
    forged["profile_sync_id"] = alice["profile_sync_id"].clone();
    let (status, body) = push(&app, &bob, vec![forged]).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["code"], "SYNC.WRONG_PROFILE");

    // As is writing under Alice's device number, into Bob's own profile.
    let mut forged = progress(&bob, 0, 9999);
    forged["device_id"] = alice["sync_device_id"].clone();
    let (status, body) = push(&app, &bob, vec![forged]).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["code"], "SYNC.WRONG_DEVICE");

    // One bad event stops the whole batch, so nothing of it is stored.
    let mut bad = progress(&bob, 1, 5);
    bad["profile_sync_id"] = alice["profile_sync_id"].clone();
    let (status, _) = push(&app, &bob, vec![progress(&bob, 0, 5), bad]).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(pull(&app, &bob).await["events"], json!([]));

    let events = pull(&app, &alice).await;
    assert_eq!(events["events"].as_array().unwrap().len(), 1);
    assert_eq!(events["events"][0]["position_secs"], 1234);
}

#[tokio::test]
async fn a_childs_device_sees_only_the_child_profile() {
    let app = app().await;
    let (parent, _) = app.user("p", "member").await;
    let user = app.db.user_by_username("p").await.unwrap().unwrap();
    let (_, _, child) = app
        .send(
            "POST",
            &format!("/api/v1/users/{}/profiles", user.id),
            Some(json!({"name": "Mia", "is_child": true, "rating_ceiling_age": 7})),
            Some(token(&parent)),
        )
        .await;
    push(&app, &parent, vec![progress(&parent, 0, 3000)]).await;
    let tv = app
        .pair(token(&parent), child["id"].as_str().unwrap(), false)
        .await;
    assert_eq!(pull(&app, &tv).await["events"], json!([]));
    assert_ne!(tv["profile_sync_id"], parent["profile_sync_id"]);
    let (status, _) = push(&app, &tv, vec![progress(&tv, 0, 60)]).await;
    assert_eq!(status, StatusCode::OK);
    let mut forged = progress(&tv, 1, 60);
    forged["profile_sync_id"] = parent["profile_sync_id"].clone();
    assert_eq!(push(&app, &tv, vec![forged]).await.0, StatusCode::FORBIDDEN);
    let parents = pull(&app, &parent).await;
    assert_eq!(parents["events"].as_array().unwrap().len(), 1);
    assert_eq!(parents["events"][0]["position_secs"], 3000);
}

#[tokio::test]
async fn a_new_sync_number_belongs_to_the_device_that_asked() {
    let app = app().await;
    let (alice, _) = app.user("alice", "member").await;
    let (bob, _) = app.user("bob", "member").await;
    let uri = "/api/v1/sync/device-ids";
    let (status, _, new_id) = app.send("POST", uri, None, Some(token(&alice))).await;
    assert_eq!(status, StatusCode::CREATED);
    let number = new_id["sync_device_id"].clone();
    assert_ne!(number, alice["sync_device_id"]);

    let mut mine = progress(&alice, 0, 5);
    mine["device_id"] = number.clone();
    assert_eq!(push(&app, &alice, vec![mine]).await.0, StatusCode::OK);

    let mut stolen = progress(&bob, 0, 5);
    stolen["device_id"] = number;
    assert_eq!(
        push(&app, &bob, vec![stolen]).await.0,
        StatusCode::FORBIDDEN
    );
}

#[tokio::test]
async fn a_revoked_device_can_neither_push_nor_pull() {
    let app = app().await;
    let (alice, _) = app.user("alice", "member").await;
    let keep = app.sign_in("alice").await;
    let (status, _, _) = app
        .send(
            "POST",
            &format!(
                "/api/v1/devices/{}/revoke",
                alice["device_id"].as_str().unwrap()
            ),
            None,
            Some(token(&keep)),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        push(&app, &alice, vec![progress(&alice, 0, 1)]).await.0,
        StatusCode::UNAUTHORIZED
    );
    let (status, _, _) = app
        .send("GET", "/api/v1/sync/events", None, Some(token(&alice)))
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn bad_sync_requests_are_refused_by_name() {
    let app = app().await;
    let (alice, _) = app.user("alice", "member").await;
    let bearer = token(&alice);
    for query in ["limit=0", "limit=201", "cursor=abc", "cursor=-1"] {
        let (status, _, _) = app
            .send(
                "GET",
                &format!("/api/v1/sync/events?{query}"),
                None,
                Some(bearer),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{query}");
    }
    let mut no_position = progress(&alice, 0, 1);
    no_position.as_object_mut().unwrap().remove("position_secs");
    let (status, body) = push(&app, &alice, vec![no_position]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["errors"][0]["field"], "events[0]");

    let mut unknown = progress(&alice, 0, 1);
    unknown["kind"] = json!("explode");
    let (status, body) = push(&app, &alice, vec![unknown]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "REQUEST.INVALID_BODY");

    let too_many: Vec<Value> = (0..2001).map(|i| json!({"device_id": 1, "seq": i, "time": {"wall_ms": 1, "counter": 0}, "profile_sync_id": 1, "kind": "play_counted", "item_id": "x"})).collect();
    let (status, body) = push(&app, &alice, too_many).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["errors"][0]["field"], "events");
}
