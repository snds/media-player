//! SRV-221: scripts, tools and plugins get least-privilege, revocable scoped tokens, and never a
//! person's own token.
//!
//! Each test here stands behind one guard, named in its comment, so taking that guard out fails it.

mod common;

use axum::http::StatusCode;
use common::{App, assert_problem, token};
use mp_config::Layers;
use serde_json::{Value, json};

/// The title of the refusal for a route none of a token's scopes opens.
const OUTSIDE_SCOPES: &str = "This token's scopes don't allow that.";

/// Makes a token as this caller. Returns the status and the answer.
async fn make(app: &App, bearer: &str, body: Value) -> (StatusCode, Value) {
    let (status, _, body) = app
        .send("POST", "/api/v1/scoped-tokens", Some(body), Some(bearer))
        .await;
    (status, body)
}

/// Makes a token as this caller, which must work. Returns its secret and ID.
async fn made(app: &App, bearer: &str, body: Value) -> (String, String) {
    let (status, body) = make(app, bearer, body).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    (
        body["secret"].as_str().unwrap().to_owned(),
        body["token"]["id"].as_str().unwrap().to_owned(),
    )
}

fn owner(app: &App) -> &str {
    token(app.owner.as_ref().unwrap())
}

async fn user_id_of(app: &App, bearer: &str) -> String {
    let (status, _, session) = app
        .send("GET", "/api/v1/auth/session", None, Some(bearer))
        .await;
    assert_eq!(status, StatusCode::OK, "{session}");
    session["user_id"].as_str().unwrap().to_owned()
}

/// Guards: the secret is stored only as its hash (`create_scoped_token` in `mp-auth`), and a revoked
/// token is refused (`authenticate_scoped`: `row.revoked_at_ms.is_some()`).
#[tokio::test]
async fn an_owner_makes_lists_reads_and_revokes_a_token_and_the_revoked_one_fails_at_once() {
    let app = common::claimed(Layers::default()).await;
    let (status, headers, created) = app
        .send(
            "POST",
            "/api/v1/scoped-tokens",
            Some(json!({"name": "Dashboard", "scopes": ["library_read"]})),
            Some(owner(&app)),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let secret = created["secret"].as_str().unwrap().to_owned();
    let id = created["token"]["id"].as_str().unwrap().to_owned();
    assert!(secret.starts_with("mps_"), "{secret}");
    assert!(id.starts_with("stk_"));
    assert_eq!(headers["location"], format!("/api/v1/scoped-tokens/{id}"));
    assert_eq!(headers["cache-control"], "no-store");
    assert_eq!(created["token"]["scopes"], json!(["library_read"]));
    assert_eq!(created["token"]["is_revoked"], false);
    // 90 days unless asked.
    let (made_at, ends): (i64, i64) =
        sqlx::query_as("SELECT created_at_ms, expires_at_ms FROM scoped_tokens")
            .fetch_one(app.db.pool())
            .await
            .unwrap();
    assert_eq!(ends - made_at, 90 * 24 * 60 * 60 * 1000);

    // Only the hash is stored: no column of any row holds the secret.
    let rows: Vec<(String, String, String)> =
        sqlx::query_as("SELECT id, token_hash, scopes FROM scoped_tokens")
            .fetch_all(app.db.pool())
            .await
            .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].1, mp_auth::secret::hash_token(&secret));
    assert!(!format!("{rows:?}").contains(&secret[4..]));

    // It works, and it's listed and read without its secret.
    let (status, _, _) = app
        .send("GET", "/api/v1/libraries", None, Some(&secret))
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, list) = app
        .send("GET", "/api/v1/scoped-tokens", None, Some(owner(&app)))
        .await;
    assert_eq!(status, StatusCode::OK, "{list}");
    assert_eq!(list["items"].as_array().unwrap().len(), 1);
    assert_eq!(list["items"][0]["id"], id.as_str());
    assert!(list["items"][0]["last_used_at"].is_string(), "{list}");
    let (status, _, one) = app
        .send(
            "GET",
            &format!("/api/v1/scoped-tokens/{id}"),
            None,
            Some(owner(&app)),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{one}");
    for answer in [&list, &one] {
        assert!(!answer.to_string().contains(&secret[4..]), "{answer}");
        assert!(answer.to_string().find("secret").is_none(), "{answer}");
    }

    // Revoked: the very next request fails, and revoking again is fine.
    let revoke = format!("/api/v1/scoped-tokens/{id}/revoke");
    let (status, _, _) = app.send("POST", &revoke, None, Some(owner(&app))).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, headers, body) = app
        .send("GET", "/api/v1/libraries", None, Some(&secret))
        .await;
    assert_problem(
        &headers,
        &body,
        StatusCode::UNAUTHORIZED,
        "AUTH.TOKEN_REVOKED",
    );
    assert_eq!(body["title"], "This token was revoked.");
    let (status_again, _, _) = app.send("POST", &revoke, None, Some(owner(&app))).await;
    assert_eq!(status_again, StatusCode::NO_CONTENT);
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (_, _, one) = app
        .send(
            "GET",
            &format!("/api/v1/scoped-tokens/{id}"),
            None,
            Some(owner(&app)),
        )
        .await;
    assert_eq!(one["is_revoked"], true);

    // Made and revoked are each logged once, with who, what and no secret.
    let (status, _, log) = app
        .send("GET", "/api/v1/admin/audit-events", None, Some(owner(&app)))
        .await;
    assert_eq!(status, StatusCode::OK);
    let events = log["items"].as_array().unwrap();
    let of =
        |action: &str| -> Vec<&Value> { events.iter().filter(|e| e["action"] == action).collect() };
    let created_events = of("scoped_token.created");
    assert_eq!(created_events.len(), 1, "{log}");
    assert_eq!(created_events[0]["target_id"], id.as_str());
    assert_eq!(created_events[0]["detail"]["name"], "Dashboard");
    assert_eq!(
        created_events[0]["detail"]["scopes"],
        json!(["library_read"])
    );
    assert_eq!(created_events[0]["detail"]["expires_in_days"], 90);
    assert!(created_events[0]["actor_user_id"].is_string());
    let revoked_events = of("scoped_token.revoked");
    assert_eq!(revoked_events.len(), 1, "{log}");
    assert_eq!(revoked_events[0]["target_id"], id.as_str());
    let text = log.to_string();
    assert!(
        !text.contains(&secret[4..]),
        "the secret is in the audit log"
    );
    assert!(!text.contains(&rows[0].1), "the hash is in the audit log");
    assert!(!text.contains("mps_"), "{text}");
}

/// Guard: a scoped token is held to its scopes' routes (`bearer_principal` in `authn.rs`, with
/// `scoped_tokens::opens`). Every route in the API document is called with a token holding every
/// scope: each one no scope lists answers 403 with the scopes refusal, before its handler runs; each
/// one a scope lists gets past that. And no answer holds a person's token.
#[tokio::test]
async fn a_scoped_token_reaches_only_the_routes_its_scopes_list_through_the_whole_api() {
    let app = common::claimed(Layers::default()).await;
    let folder = tempfile::tempdir().unwrap();
    let library = app.create_library("Films", folder.path()).await;
    let library_id = library["id"].as_str().unwrap();
    let (secret, token_id) = made(
        &app,
        owner(&app),
        json!({"name": "Everything", "scopes": ["library_read", "library_scan", "playback_read"]}),
    )
    .await;
    let person_tokens = app.owner.as_ref().unwrap();
    let access = person_tokens["access_token"].as_str().unwrap();
    let refresh = person_tokens["refresh_token"].as_str().unwrap();

    let doc: Value = serde_json::to_value(mp_api::openapi_document()).unwrap();
    let mut listed = 0;
    let mut refused = 0;
    for (path, item) in doc["paths"].as_object().unwrap() {
        for (method, op) in item.as_object().unwrap() {
            let security = op["security"].as_array().unwrap();
            if security
                .iter()
                .any(|s| s.as_object().is_some_and(|o| o.is_empty()))
            {
                continue; // Public: a token changes nothing there.
            }
            let opened = security.iter().any(|s| s.get("scoped_token").is_some());
            assert_eq!(opened, op.get("x-token-scope").is_some(), "{method} {path}");
            let uri = path
                .replace("{library_id}", library_id)
                .replace("{token_id}", &token_id)
                .replace("{profile_id}", "prf_x")
                .replace("{user_id}", "usr_x")
                .replace("{session_id}", "ses_x")
                .replace("{item_id}", "itm_x")
                .replace("{file_id}", "fil_x")
                .replace("{device_id}", "dev_x")
                .replace("{job_id}", "job_x")
                .replace("{folder_id}", "fld_x")
                .replace("{request_id}", "pair_x")
                .replace("{command_id}", "cmd_x")
                .replace("{file}", "00000.m4s")
                .replace("{subtitle}", "0.vtt");
            let uri = if path == "/api/v1/search" {
                format!("{uri}?q=a")
            } else {
                uri
            };
            let body = (method != "get").then(|| json!({}));
            let (status, _, answer) = app
                .send(&method.to_uppercase(), &uri, body, Some(&secret))
                .await;
            let text = answer.to_string();
            for person in [access, refresh] {
                assert!(
                    !text.contains(person),
                    "{method} {path} gave a person's token"
                );
            }
            assert!(
                !text.contains("mpa_") && !text.contains("mpr_"),
                "{method} {path}: {text}"
            );
            if opened {
                listed += 1;
                assert!(
                    answer["title"] != OUTSIDE_SCOPES,
                    "{method} {path} is listed but refused: {answer}"
                );
                assert!(
                    status.is_success() || status == StatusCode::NOT_FOUND,
                    "{method} {path}: {status} {answer}"
                );
            } else {
                refused += 1;
                assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path}: {answer}");
                assert_eq!(answer["code"], "AUTH.FORBIDDEN", "{method} {path}");
                assert_eq!(answer["title"], OUTSIDE_SCOPES, "{method} {path}: {answer}");
            }
        }
    }
    assert_eq!(listed, 8, "every route on the list is in the document");
    assert!(refused > 60, "{refused}");

    // The token is still fine: refusals don't revoke it, and it made nothing.
    let (status, _, _) = app
        .send("GET", "/api/v1/libraries", None, Some(&secret))
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, _, list) = app
        .send("GET", "/api/v1/scoped-tokens", None, Some(owner(&app)))
        .await;
    assert_eq!(
        list["items"].as_array().unwrap().len(),
        1,
        "it made no token"
    );
}

/// Guard: on a route its scopes open, a token still passes a handler's checks only with a permission
/// its scopes grant (`Principal::allows`: `scopes.grant(permission)`). An owner's `library_read` token
/// lists libraries as anyone may, without the folder paths that need `ManageLibraries`.
#[tokio::test]
async fn an_owners_read_token_reads_like_a_member_not_like_an_admin() {
    let app = common::claimed(Layers::default()).await;
    let folder = tempfile::tempdir().unwrap();
    let library = app.create_library("Films", folder.path()).await;
    let library_id = library["id"].as_str().unwrap();
    let (secret, _) = made(
        &app,
        owner(&app),
        json!({"name": "Reader", "scopes": ["library_read"]}),
    )
    .await;
    let (_, _, as_owner) = app.get("/api/v1/libraries").await;
    assert_eq!(as_owner["items"][0]["folders"].as_array().unwrap().len(), 1);
    let (status, _, as_token) = app
        .send("GET", "/api/v1/libraries", None, Some(&secret))
        .await;
    assert_eq!(status, StatusCode::OK, "{as_token}");
    assert_eq!(as_token["items"][0]["id"], library_id);
    assert_eq!(as_token["items"][0]["folders"], json!([]), "{as_token}");
    let (status, _, one) = app
        .send(
            "GET",
            &format!("/api/v1/libraries/{library_id}"),
            None,
            Some(&secret),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{one}");
    assert_eq!(one["folders"], json!([]), "{one}");
    assert!(!one.to_string().contains(folder.path().to_str().unwrap()));

    // A scan token on a listed route works, and a read token on the same route doesn't.
    let scan = format!("/api/v1/libraries/{library_id}/scan");
    let (status, _, body) = app.send("POST", &scan, None, Some(&secret)).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    let (scanner, _) = made(
        &app,
        owner(&app),
        json!({"name": "Scanner", "scopes": ["library_scan"]}),
    )
    .await;
    let (status, headers, job) = app.send("POST", &scan, None, Some(&scanner)).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{job}");
    let location = headers["location"].to_str().unwrap().to_owned();
    let (status, _, _) = app.send("GET", &location, None, Some(&scanner)).await;
    assert_eq!(status, StatusCode::OK);
    // The scan is logged as the owner's account, from the token.
    let (_, _, log) = app.get("/api/v1/admin/audit-events").await;
    let scans: Vec<&Value> = log["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["action"] == "library.scan_requested")
        .collect();
    assert!(
        scans
            .iter()
            .any(|e| e["actor_device_id"].as_str().unwrap().starts_with("stk_")),
        "{log}"
    );
    // A scan token can't do the rest of what managing libraries means, even on the same library.
    let (status, _, _) = app
        .send(
            "DELETE",
            &format!("/api/v1/libraries/{library_id}"),
            None,
            Some(&scanner),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

/// Guard: a token never holds more than its account could on its profile, checked when it's made
/// (`create_scoped_token`: `if beyond`), and its account and profile are looked up on every request,
/// so a lowered role or a disabled account counts at once.
#[tokio::test]
async fn a_token_never_does_more_than_its_account_could() {
    let app = common::claimed(Layers::default()).await;
    let folder = tempfile::tempdir().unwrap();
    let library = app.create_library("Films", folder.path()).await;
    let scan = format!("/api/v1/libraries/{}/scan", library["id"].as_str().unwrap());
    let (ada, _) = app.user("ada", "admin").await;
    let ada_id = user_id_of(&app, token(&ada)).await;
    let (secret, _) = made(
        &app,
        token(&ada),
        json!({"name": "Scanner", "scopes": ["library_scan", "library_read"]}),
    )
    .await;
    let (status, _, _) = app.send("POST", &scan, None, Some(&secret)).await;
    assert_eq!(status, StatusCode::ACCEPTED);

    // Ada becomes a member: the token can't scan from its next request, and can still read.
    let (status, _, body) = app
        .call(
            "PATCH",
            &format!("/api/v1/users/{ada_id}"),
            Some(json!({"role": "member"})),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, _, _) = app.send("POST", &scan, None, Some(&secret)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _, _) = app
        .send("GET", "/api/v1/libraries", None, Some(&secret))
        .await;
    assert_eq!(status, StatusCode::OK);
    // And disabled: refused outright.
    let (status, _, _) = app
        .call(
            "PATCH",
            &format!("/api/v1/users/{ada_id}"),
            Some(json!({"is_disabled": true})),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, headers, body) = app
        .send("GET", "/api/v1/libraries", None, Some(&secret))
        .await;
    assert_problem(&headers, &body, status, "AUTH.TOKEN_REVOKED");
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // On a child's profile of the owner's own account: no scan token at all, because a child can't scan.
    let owner_id = user_id_of(&app, owner(&app)).await;
    let (status, _, kid) = app
        .call(
            "POST",
            &format!("/api/v1/users/{owner_id}/profiles"),
            Some(json!({"name": "Kid", "is_child": true, "rating_ceiling_age": 10})),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{kid}");
    let kid_id = kid["id"].as_str().unwrap();
    let (status, body) = make(
        &app,
        owner(&app),
        json!({"name": "Kid scanner", "scopes": ["library_scan"], "profile_id": kid_id}),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["code"], "AUTH.FORBIDDEN");
    let (_, _, list) = app
        .send("GET", "/api/v1/scoped-tokens", None, Some(owner(&app)))
        .await;
    assert!(
        list["items"].as_array().unwrap().is_empty(),
        "nothing was made"
    );
}

/// Policy limits still apply through a token: a token on a child's profile sees only the child's
/// libraries, and nothing outside the child's hours. Guards: `Principal::library_scope` as SRV-036 and
/// SRV-037 built it; here it's checked that a token gets the same.
#[tokio::test]
async fn a_token_on_a_childs_profile_is_held_to_the_childs_limits() {
    let app = common::claimed(Layers::default()).await;
    let folder = tempfile::tempdir().unwrap();
    let library = app.create_library("Films", folder.path()).await;
    let library_id = library["id"].as_str().unwrap();
    let owner_id = user_id_of(&app, owner(&app)).await;
    let (_, _, kid) = app
        .call(
            "POST",
            &format!("/api/v1/users/{owner_id}/profiles"),
            Some(json!({"name": "Kid", "is_child": true, "rating_ceiling_age": 10})),
            true,
        )
        .await;
    let kid_id = kid["id"].as_str().unwrap();
    let (secret, _) = made(
        &app,
        owner(&app),
        json!({"name": "Kid's dashboard", "scopes": ["library_read"], "profile_id": kid_id}),
    )
    .await;
    // No library granted to the child, so none through the token, though the owner sees one.
    let (status, _, list) = app
        .send("GET", "/api/v1/libraries", None, Some(&secret))
        .await;
    assert_eq!(status, StatusCode::OK, "{list}");
    assert_eq!(list["items"], json!([]), "{list}");
    let (status, _, _) = app
        .send(
            "GET",
            &format!("/api/v1/libraries/{library_id}"),
            None,
            Some(&secret),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // Granted, it appears; outside the child's hours (never, here), it's refused.
    let (status, _, body) = app
        .call(
            "PUT",
            &format!("/api/v1/profiles/{kid_id}/library-access"),
            Some(json!({"all_libraries": false, "library_ids": [library_id]})),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, _, list) = app
        .send("GET", "/api/v1/libraries", None, Some(&secret))
        .await;
    assert_eq!(list["items"][0]["id"], library_id);
    let (status, _, body) = app
        .call(
            "PUT",
            &format!("/api/v1/profiles/{kid_id}/time-windows"),
            Some(json!({"time_windows": []})),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, headers, body) = app
        .send("GET", "/api/v1/libraries", None, Some(&secret))
        .await;
    assert_problem(&headers, &body, status, "POLICY.OUTSIDE_TIME_WINDOW");
}

/// Guards: making a token needs `ManageScopedTokens` (`create_scoped_token`:
/// `principal.require(Permission::ManageScopedTokens)`), which only owners and admins have and only on a
/// device they signed in on, and a recent password check (`principal.require_fresh`).
#[tokio::test]
async fn only_an_owner_or_admin_with_a_fresh_password_check_makes_tokens() {
    let app = common::claimed(Layers::default()).await;
    let body = json!({"name": "Tool", "scopes": ["library_read"]});
    for role in ["curator", "member", "guest"] {
        let (tokens, _) = app.user(&format!("a{role}"), role).await;
        let (status, answer) = make(&app, token(&tokens), body.clone()).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{role}: {answer}");
        assert_eq!(answer["code"], "AUTH.FORBIDDEN", "{role}");
    }
    // A TV the owner paired can't, even for the owner.
    let (_, _, session) = app.get("/api/v1/auth/session").await;
    let tv = app
        .pair(
            owner(&app),
            session["profile"]["id"].as_str().unwrap(),
            false,
        )
        .await;
    let (status, _) = make(&app, token(&tv), body.clone()).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    // A scoped token can't make another.
    let (secret, _) = made(&app, owner(&app), body.clone()).await;
    let (status, answer) = make(&app, &secret, body.clone()).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
    // An admin can; with a stale password check, nobody can.
    let (ada, _) = app.user("ada", "admin").await;
    let (status, _) = make(&app, token(&ada), body.clone()).await;
    assert_eq!(status, StatusCode::CREATED);
    sqlx::query("UPDATE devices SET fresh_auth_at_ms = 1")
        .execute(app.db.pool())
        .await
        .unwrap();
    let (status, answer) = make(&app, owner(&app), body.clone()).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
    assert_eq!(answer["code"], "AUTH.FRESH_CHECK_REQUIRED");
    let (status, _, _) = app
        .call(
            "POST",
            "/api/v1/auth/confirm",
            Some(json!({"password": common::OWNER_PASSWORD})),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = make(&app, owner(&app), body).await;
    assert_eq!(status, StatusCode::CREATED);
}

#[tokio::test]
async fn a_bad_request_makes_nothing() {
    let app = common::claimed(Layers::default()).await;
    let (_, other_profile) = app.user("sam", "member").await;
    for (body, field, code) in [
        (
            json!({"name": "x", "scopes": []}),
            "scopes",
            "REQUEST.MISSING",
        ),
        (
            json!({"name": " ", "scopes": ["library_read"]}),
            "name",
            "REQUEST.OUT_OF_RANGE",
        ),
        (
            json!({"name": "x", "scopes": ["library_read"], "expires_in_days": 0}),
            "expires_in_days",
            "REQUEST.OUT_OF_RANGE",
        ),
        (
            json!({"name": "x", "scopes": ["library_read"], "expires_in_days": 366}),
            "expires_in_days",
            "REQUEST.OUT_OF_RANGE",
        ),
        (
            json!({"name": "x", "scopes": ["library_read"], "profile_id": other_profile["id"]}),
            "profile_id",
            "REQUEST.NOT_FOUND",
        ),
    ] {
        let (status, answer) = make(&app, owner(&app), body.clone()).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}: {answer}");
        assert_eq!(answer["errors"][0]["field"], field, "{answer}");
        assert_eq!(answer["errors"][0]["code"], code, "{answer}");
    }
    for body in [
        json!({"name": "x", "scopes": ["root"]}),
        json!({"name": "x", "scopes": ["library_read"], "role": "owner"}),
        json!({"name": "x"}),
    ] {
        let (status, answer) = make(&app, owner(&app), body.clone()).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}: {answer}");
    }
    let (_, _, list) = app
        .send("GET", "/api/v1/scoped-tokens", None, Some(owner(&app)))
        .await;
    assert!(list["items"].as_array().unwrap().is_empty());
}

/// Guard: an expired token is refused (`authenticate_scoped`: `row.expires_at_ms <= now`), and a made-up
/// one is unknown.
#[tokio::test]
async fn an_expired_or_made_up_token_is_refused() {
    let app = common::claimed(Layers::default()).await;
    let (secret, id) = made(
        &app,
        owner(&app),
        json!({"name": "Short", "scopes": ["library_read"], "expires_in_days": 1}),
    )
    .await;
    let (status, _, _) = app
        .send("GET", "/api/v1/libraries", None, Some(&secret))
        .await;
    assert_eq!(status, StatusCode::OK);
    sqlx::query("UPDATE scoped_tokens SET expires_at_ms = $1 WHERE id = $2")
        .bind(mp_db::now_ms() - 1)
        .bind(id.as_str())
        .execute(app.db.pool())
        .await
        .unwrap();
    let (status, headers, body) = app
        .send("GET", "/api/v1/libraries", None, Some(&secret))
        .await;
    assert_problem(&headers, &body, status, "AUTH.TOKEN_EXPIRED");
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(
        body.get("fix").is_none(),
        "a scoped token can't be refreshed: {body}"
    );
    let made_up = format!("mps_{}", "A".repeat(43));
    let (status, headers, body) = app
        .send("GET", "/api/v1/libraries", None, Some(&made_up))
        .await;
    assert_problem(&headers, &body, status, "AUTH.TOKEN_INVALID");
}

/// Who may see and revoke whose tokens: your own account's, and an owner or admin those of accounts
/// they manage. Anyone else's is 404, as if it weren't there.
#[tokio::test]
async fn only_the_account_or_someone_above_it_sees_and_revokes_its_tokens() {
    let app = common::claimed(Layers::default()).await;
    let (ada, _) = app.user("ada", "admin").await;
    let (bo, _) = app.user("bo", "admin").await;
    let (sam, _) = app.user("sam", "member").await;
    let body = json!({"name": "Tool", "scopes": ["library_read"]});
    let (owners, owners_id) = made(&app, owner(&app), body.clone()).await;
    let (adas, adas_id) = made(&app, token(&ada), body.clone()).await;
    for (who, id) in [
        (token(&ada), &owners_id),
        (token(&bo), &adas_id),
        (token(&sam), &adas_id),
    ] {
        for (method, uri) in [
            ("GET", format!("/api/v1/scoped-tokens/{id}")),
            ("POST", format!("/api/v1/scoped-tokens/{id}/revoke")),
        ] {
            let (status, _, answer) = app.send(method, &uri, None, Some(who)).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri}: {answer}");
        }
    }
    let (_, _, list) = app
        .send("GET", "/api/v1/scoped-tokens", None, Some(token(&ada)))
        .await;
    assert_eq!(list["items"].as_array().unwrap().len(), 1, "only ada's own");
    assert_eq!(list["items"][0]["id"], adas_id.as_str());
    // Still working, then the owner revokes Ada's.
    for secret in [&owners, &adas] {
        let (status, _, _) = app
            .send("GET", "/api/v1/libraries", None, Some(secret))
            .await;
        assert_eq!(status, StatusCode::OK);
    }
    let (status, _, _) = app
        .call(
            "POST",
            &format!("/api/v1/scoped-tokens/{adas_id}/revoke"),
            None,
            true,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _, _) = app
        .send("GET", "/api/v1/libraries", None, Some(&adas))
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, _) = app
        .send("GET", "/api/v1/libraries", None, Some(&owners))
        .await;
    assert_eq!(status, StatusCode::OK);
}

/// Guard: `Auth::create_scoped_token` checks `ManageScopedTokens` itself, as every operation in
/// `mp-auth` checks its own policy, so nothing that calls it can skip the route's check.
#[tokio::test]
async fn the_sign_in_service_itself_refuses_a_token_to_anyone_below_admin() {
    let app = common::claimed(Layers::default()).await;
    let (sam, _) = app.user("sam", "member").await;
    let request = mp_auth::ScopedTokenRequest {
        name: "Tool".into(),
        scopes: vec!["library_read".into()],
        profile_id: None,
        expires_in_days: None,
    };
    let member = app.principal(&sam).await;
    let refused = app.auth.create_scoped_token(&member, request.clone()).await;
    assert!(
        matches!(refused, Err(mp_auth::AuthError::Forbidden)),
        "{refused:?}"
    );
    let owner = app.principal(app.owner.as_ref().unwrap()).await;
    assert!(app.auth.create_scoped_token(&owner, request).await.is_ok());
}
