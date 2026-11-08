//! WEB-105, server half: a browser's refresh token as an `HttpOnly` cookie, with CSRF checks, and
//! native clients left as they were (threat model TOK-3).

mod common;

use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode, header};
use common::{App, PASSWORD, SETUP_CODE, assert_problem, token};
use mp_config::Layers;
use serde_json::{Value, json};

const SAME_ORIGIN: &[(&str, &str)] = &[
    ("origin", "http://127.0.0.1:8096"),
    ("sec-fetch-site", "same-origin"),
];

fn sign_in_body(username: &str) -> Value {
    json!({
        "username": username,
        "password": PASSWORD,
        "device_name": "Browser",
        "platform": "web",
    })
}

/// A request as a browser page would send it: the transport header, these other headers, and the
/// cookie when there is one.
fn browser(
    method: &str,
    uri: &str,
    body: Option<Value>,
    transport: Option<&str>,
    cookie: Option<&str>,
    headers: &[(&str, &str)],
) -> Request<Body> {
    let mut request = App::build(method, uri, body, None, None);
    let map = request.headers_mut();
    if let Some(transport) = transport {
        map.insert("x-token-transport", transport.parse().unwrap());
    }
    if let Some(cookie) = cookie {
        map.insert(
            header::COOKIE,
            format!("mp_refresh={cookie}").parse().unwrap(),
        );
    }
    for (name, value) in headers {
        map.append(
            header::HeaderName::from_bytes(name.as_bytes()).unwrap(),
            value.parse().unwrap(),
        );
    }
    request
}

fn set_cookies(headers: &HeaderMap) -> Vec<String> {
    headers
        .get_all(header::SET_COOKIE)
        .iter()
        .map(|v| v.to_str().unwrap().to_owned())
        .collect()
}

/// The cookie's value, the same on both paths.
fn cookie_value(headers: &HeaderMap) -> String {
    let all = set_cookies(headers);
    assert_eq!(all.len(), 2, "{all:?}");
    let values: Vec<String> = all
        .iter()
        .map(|c| {
            c.strip_prefix("mp_refresh=")
                .unwrap()
                .split(';')
                .next()
                .unwrap()
                .to_owned()
        })
        .collect();
    assert_eq!(values[0], values[1]);
    assert!(!values[0].is_empty());
    values[0].clone()
}

fn assert_cleared(headers: &HeaderMap) {
    let all = set_cookies(headers);
    assert_eq!(all.len(), 2, "{all:?}");
    for c in all {
        assert!(c.starts_with("mp_refresh=;"), "{c}");
        assert!(c.contains("Max-Age=0"), "{c}");
    }
}

async fn app_with_member() -> App {
    let app = common::claimed(Layers::default()).await;
    app.create_user("sam", "member").await;
    app
}

async fn browser_sign_in(app: &App, transport: &str) -> (HeaderMap, Value) {
    let (status, headers, body) = app
        .request(browser(
            "POST",
            "/api/v1/auth/password",
            Some(sign_in_body("sam")),
            Some(transport),
            None,
            SAME_ORIGIN,
        ))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    (headers, body)
}

async fn cookie_refresh(app: &App, cookie: &str) -> (StatusCode, HeaderMap, Value) {
    app.request(browser(
        "POST",
        "/api/v1/auth/refresh",
        None,
        Some("cookie"),
        Some(cookie),
        SAME_ORIGIN,
    ))
    .await
}

async fn session_status(app: &App, access: &str) -> StatusCode {
    app.send("GET", "/api/v1/auth/session", None, Some(access))
        .await
        .0
}

async fn audit_actions(app: &App) -> Vec<String> {
    let (status, _, body) = app.get("/api/v1/admin/audit-events?limit=200").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["action"].as_str().unwrap().to_owned())
        .collect()
}

async fn refresh_asking_for(app: &App, cookie: &str, transport: &str) -> (HeaderMap, Value) {
    let (status, headers, body) = app
        .request(browser(
            "POST",
            "/api/v1/auth/refresh",
            None,
            Some(transport),
            Some(cookie),
            SAME_ORIGIN,
        ))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    (headers, body)
}

/// Each kind of browser sign-in says whether it's a shared-computer one, and every refresh says the
/// same, read from the cookie. A refresh that asks for the other kind can't change it, in either
/// direction, and neither can a field in the sign-in body.
#[tokio::test]
async fn the_answer_says_whether_the_sign_in_is_on_a_shared_computer_and_a_refresh_keeps_it() {
    let app = app_with_member().await;
    for (sign_in_with, shared, other) in [
        ("cookie", false, "session-cookie"),
        ("session-cookie", true, "cookie"),
    ] {
        let (headers, body) = browser_sign_in(&app, sign_in_with).await;
        assert_eq!(body["shared_computer"], shared, "{sign_in_with}: {body}");
        let mut cookie = cookie_value(&headers);
        // Several refreshes, asking for the same kind, then for the other kind, then the same again.
        for (round, ask) in [sign_in_with, other, other, sign_in_with, other]
            .into_iter()
            .enumerate()
        {
            let (headers, body) = refresh_asking_for(&app, &cookie, ask).await;
            assert_eq!(
                body["shared_computer"], shared,
                "{sign_in_with}, refresh {round} asking for {ask}: {body}"
            );
            assert!(body.get("refresh_token").is_none(), "{body}");
            let next = cookie_value(&headers);
            assert_ne!(next, cookie);
            assert_eq!(next.starts_with("shared."), shared, "{next}");
            for c in set_cookies(&headers) {
                assert_eq!(!c.contains("Max-Age"), shared, "{c}");
            }
            cookie = next;
        }
    }

    // The body can't ask for it either: the field is the server's to fill.
    let mut body = sign_in_body("sam");
    body["shared_computer"] = json!(false);
    let (status, _, answer) = app
        .request(browser(
            "POST",
            "/api/v1/auth/password",
            Some(body),
            Some("session-cookie"),
            None,
            SAME_ORIGIN,
        ))
        .await;
    if status == StatusCode::OK {
        assert_eq!(answer["shared_computer"], true, "{answer}");
    } else {
        assert_eq!(status, StatusCode::BAD_REQUEST, "{answer}");
    }
}

#[tokio::test]
async fn a_browser_sign_in_gets_the_refresh_token_only_as_an_http_only_cookie() {
    let app = app_with_member().await;
    let (headers, body) = browser_sign_in(&app, "cookie").await;
    assert!(body.get("refresh_token").is_none(), "{body}");
    assert!(body["access_token"].as_str().unwrap().starts_with("mpa_"));
    assert_eq!(body["refresh_expires_in_secs"], 7_776_000);
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");

    let all = set_cookies(&headers);
    let value = cookie_value(&headers);
    assert!(value.starts_with("mpr_"), "{value}");
    let mut paths: Vec<&str> = all
        .iter()
        .map(|c| {
            c.split("; ")
                .find_map(|part| part.strip_prefix("Path="))
                .unwrap()
        })
        .collect();
    paths.sort_unstable();
    assert_eq!(paths, ["/api/v1/auth/refresh", "/api/v1/auth/sign-out"]);
    for c in &all {
        for attribute in ["HttpOnly", "Secure", "SameSite=Strict", "Max-Age=7776000"] {
            assert!(c.split("; ").any(|p| p == attribute), "{attribute} in {c}");
        }
        assert!(!c.contains("Domain="), "{c}");
    }
    assert_eq!(session_status(&app, token(&body)).await, StatusCode::OK);
}

#[tokio::test]
async fn a_shared_computer_cookie_ends_with_the_browser_and_stays_that_way_after_a_refresh() {
    let app = app_with_member().await;
    let (headers, body) = browser_sign_in(&app, "session-cookie").await;
    assert!(body.get("refresh_token").is_none(), "{body}");
    let first = cookie_value(&headers);
    for c in set_cookies(&headers) {
        assert!(!c.contains("Max-Age") && !c.contains("Expires"), "{c}");
        assert!(c.contains("HttpOnly") && c.contains("Secure") && c.contains("SameSite=Strict"));
    }
    // The page asks for a lasting cookie on refresh, and still gets a session cookie.
    let (status, headers, body) = cookie_refresh(&app, &first).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let second = cookie_value(&headers);
    assert_ne!(first, second);
    for c in set_cookies(&headers) {
        assert!(!c.contains("Max-Age") && !c.contains("Expires"), "{c}");
    }
}

#[tokio::test]
async fn a_cookie_refresh_rotates_and_a_spent_cookie_signs_the_device_out() {
    let app = app_with_member().await;
    let (headers, first_tokens) = browser_sign_in(&app, "cookie").await;
    let first = cookie_value(&headers);

    let (status, headers, second_tokens) = cookie_refresh(&app, &first).await;
    assert_eq!(status, StatusCode::OK, "{second_tokens}");
    assert!(second_tokens.get("refresh_token").is_none());
    assert_eq!(second_tokens["device_id"], first_tokens["device_id"]);
    let second = cookie_value(&headers);
    assert_ne!(first, second);
    for c in set_cookies(&headers) {
        assert!(c.contains("Max-Age=7776000"), "{c}");
    }

    // The first cookie comes back: someone else may hold it.
    let (status, headers, body) = cookie_refresh(&app, &first).await;
    assert_problem(
        &headers,
        &body,
        StatusCode::UNAUTHORIZED,
        "AUTH.TOKEN_REVOKED",
    );
    assert_cleared(&headers);
    // The whole device is out: its newest cookie and its access token too.
    let (status_after, _, body) = cookie_refresh(&app, &second).await;
    assert_eq!(status_after, StatusCode::UNAUTHORIZED, "{body}");
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(
        session_status(&app, token(&second_tokens)).await,
        StatusCode::UNAUTHORIZED
    );
    assert!(
        audit_actions(&app)
            .await
            .contains(&"auth.refresh_reused".to_owned())
    );
}

#[tokio::test]
async fn a_cookie_refresh_and_a_body_refresh_share_one_rotation() {
    // The same token, used once by body and once by cookie, is still one use.
    let app = app_with_member().await;
    let tokens = app.sign_in("sam").await;
    let refresh = tokens["refresh_token"].as_str().unwrap();
    let (status, _, body) = cookie_refresh(&app, refresh).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, headers, body) = app
        .send(
            "POST",
            "/api/v1/auth/refresh",
            Some(json!({"refresh_token": refresh})),
            None,
        )
        .await;
    assert_problem(
        &headers,
        &body,
        StatusCode::UNAUTHORIZED,
        "AUTH.TOKEN_REVOKED",
    );
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn the_cookie_is_not_read_without_the_header() {
    let app = app_with_member().await;
    let (headers, _) = browser_sign_in(&app, "cookie").await;
    let cookie = cookie_value(&headers);
    // A form post from anywhere carries the cookie and nothing else.
    let (status, headers, body) = app
        .request(browser(
            "POST",
            "/api/v1/auth/refresh",
            None,
            None,
            Some(&cookie),
            SAME_ORIGIN,
        ))
        .await;
    assert_problem(
        &headers,
        &body,
        StatusCode::BAD_REQUEST,
        "REQUEST.INVALID_BODY",
    );
    assert!(set_cookies(&headers).is_empty());
    let (status_signout, _, _) = app
        .request(browser(
            "POST",
            "/api/v1/auth/sign-out",
            None,
            None,
            Some(&cookie),
            SAME_ORIGIN,
        ))
        .await;
    assert_eq!(status_signout, StatusCode::UNAUTHORIZED);
    assert_eq!(status, StatusCode::BAD_REQUEST);
    // Neither touched it.
    let (status, _, body) = cookie_refresh(&app, &cookie).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn a_cookie_request_from_another_site_is_refused_and_changes_nothing() {
    let app = app_with_member().await;
    let (headers, tokens) = browser_sign_in(&app, "cookie").await;
    let cookie = cookie_value(&headers);
    let cross_site: &[&[(&str, &str)]] = &[
        &[("origin", "http://evil.example")],
        &[
            ("origin", "http://evil.example"),
            ("sec-fetch-site", "cross-site"),
        ],
        &[("sec-fetch-site", "cross-site")],
        &[("sec-fetch-site", "same-site")],
        &[("origin", "null")],
        &[("origin", "http://127.0.0.1:9999")],
        // Neither signal at all.
        &[],
    ];
    for extra in cross_site {
        for uri in ["/api/v1/auth/refresh", "/api/v1/auth/sign-out"] {
            let (status, headers, body) = app
                .request(browser(
                    "POST",
                    uri,
                    None,
                    Some("cookie"),
                    Some(&cookie),
                    extra,
                ))
                .await;
            assert_problem(
                &headers,
                &body,
                StatusCode::FORBIDDEN,
                "AUTH.COOKIE_REFUSED",
            );
            assert_eq!(status, StatusCode::FORBIDDEN);
            // Another site can't clear the cookie either.
            assert!(set_cookies(&headers).is_empty(), "{uri} {extra:?}");
        }
    }
    // An unknown transport value is refused too.
    let (_, headers, body) = app
        .request(browser(
            "POST",
            "/api/v1/auth/refresh",
            None,
            Some("yes please"),
            Some(&cookie),
            SAME_ORIGIN,
        ))
        .await;
    assert_problem(
        &headers,
        &body,
        StatusCode::FORBIDDEN,
        "AUTH.COOKIE_REFUSED",
    );
    // Still signed in, and the cookie still works.
    assert_eq!(session_status(&app, token(&tokens)).await, StatusCode::OK);
    let (status, _, body) = cookie_refresh(&app, &cookie).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn a_sign_in_asking_for_the_cookie_from_another_site_is_refused_before_the_password() {
    let app = app_with_member().await;
    for _ in 0..12 {
        let mut body = sign_in_body("sam");
        body["password"] = json!("the wrong password entirely");
        let (status, headers, body) = app
            .request(browser(
                "POST",
                "/api/v1/auth/password",
                Some(body),
                Some("cookie"),
                None,
                &[("origin", "http://evil.example")],
            ))
            .await;
        assert_problem(
            &headers,
            &body,
            StatusCode::FORBIDDEN,
            "AUTH.COOKIE_REFUSED",
        );
        assert_eq!(status, StatusCode::FORBIDDEN);
    }
    // Twelve refusals counted no failures, so no lock: the right password still works.
    browser_sign_in(&app, "cookie").await;
}

#[tokio::test]
async fn the_cookie_opens_nothing_but_refresh_and_sign_out() {
    let app = app_with_member().await;
    let (headers, _) = browser_sign_in(&app, "cookie").await;
    let cookie = cookie_value(&headers);
    for (method, uri) in [
        ("GET", "/api/v1/auth/session"),
        ("GET", "/api/v1/libraries"),
        ("GET", "/api/v1/devices"),
        ("POST", "/api/v1/auth/confirm"),
    ] {
        let body = (method == "POST").then(|| json!({"password": PASSWORD}));
        let (status, headers, body) = app
            .request(browser(
                method,
                uri,
                body,
                Some("cookie"),
                Some(&cookie),
                SAME_ORIGIN,
            ))
            .await;
        assert_problem(
            &headers,
            &body,
            StatusCode::UNAUTHORIZED,
            "AUTH.TOKEN_INVALID",
        );
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {uri}");
    }
    // A refresh token as a bearer token isn't access either.
    let (status, _, _) = app
        .send("GET", "/api/v1/auth/session", None, Some(&cookie))
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_missing_or_doubled_cookie_is_refused() {
    let app = app_with_member().await;
    let (headers, _) = browser_sign_in(&app, "cookie").await;
    let cookie = cookie_value(&headers);
    let (status, headers, body) = app
        .request(browser(
            "POST",
            "/api/v1/auth/refresh",
            None,
            Some("cookie"),
            None,
            SAME_ORIGIN,
        ))
        .await;
    assert_problem(
        &headers,
        &body,
        StatusCode::UNAUTHORIZED,
        "AUTH.TOKEN_INVALID",
    );
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    // A second cookie of the same name, as one set for a wider path would add.
    let doubled = format!("mp_refresh=mpr_planted; mp_refresh={cookie}");
    let (_, headers, body) = cookie_refresh(&app, &doubled).await;
    assert_problem(
        &headers,
        &body,
        StatusCode::UNAUTHORIZED,
        "AUTH.TOKEN_INVALID",
    );
    // Neither used it up.
    let (status, _, body) = cookie_refresh(&app, &cookie).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn signing_out_with_the_cookie_ends_the_device_and_clears_the_cookie() {
    let app = app_with_member().await;
    let (headers, tokens) = browser_sign_in(&app, "cookie").await;
    let cookie = cookie_value(&headers);
    let (status, headers, _) = app
        .request(browser(
            "POST",
            "/api/v1/auth/sign-out",
            None,
            Some("cookie"),
            Some(&cookie),
            SAME_ORIGIN,
        ))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_cleared(&headers);
    assert_eq!(
        session_status(&app, token(&tokens)).await,
        StatusCode::UNAUTHORIZED
    );
    let (_, headers, body) = cookie_refresh(&app, &cookie).await;
    assert_problem(
        &headers,
        &body,
        StatusCode::UNAUTHORIZED,
        "AUTH.TOKEN_REVOKED",
    );
    assert!(
        audit_actions(&app)
            .await
            .contains(&"device.revoked".to_owned())
    );
}

#[tokio::test]
async fn signing_out_with_a_spent_cookie_counts_as_reuse() {
    let app = app_with_member().await;
    let (headers, _) = browser_sign_in(&app, "cookie").await;
    let first = cookie_value(&headers);
    let (_, headers, refreshed) = cookie_refresh(&app, &first).await;
    let second = cookie_value(&headers);
    let (status, headers, body) = app
        .request(browser(
            "POST",
            "/api/v1/auth/sign-out",
            None,
            Some("cookie"),
            Some(&first),
            SAME_ORIGIN,
        ))
        .await;
    assert_problem(
        &headers,
        &body,
        StatusCode::UNAUTHORIZED,
        "AUTH.TOKEN_REVOKED",
    );
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_cleared(&headers);
    assert_eq!(
        session_status(&app, token(&refreshed)).await,
        StatusCode::UNAUTHORIZED
    );
    let (status, _, _) = cookie_refresh(&app, &second).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(
        audit_actions(&app)
            .await
            .contains(&"auth.refresh_reused".to_owned())
    );
}

#[tokio::test]
async fn native_clients_are_unchanged() {
    let app = app_with_member().await;
    let tokens = app.sign_in("sam").await;
    assert!(
        tokens["refresh_token"]
            .as_str()
            .unwrap()
            .starts_with("mpr_")
    );

    let (status, headers, refreshed) = app
        .send(
            "POST",
            "/api/v1/auth/refresh",
            Some(json!({"refresh_token": tokens["refresh_token"]})),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{refreshed}");
    assert!(set_cookies(&headers).is_empty());
    // Only a cookie sign-in says whether it's on a shared computer.
    assert!(tokens.get("shared_computer").is_none(), "{tokens}");
    assert!(refreshed.get("shared_computer").is_none(), "{refreshed}");
    assert!(
        refreshed["refresh_token"]
            .as_str()
            .unwrap()
            .starts_with("mpr_")
    );

    // A refresh with no body and no transport header is still a bad request.
    let (status, headers, body) = app.send("POST", "/api/v1/auth/refresh", None, None).await;
    assert_problem(
        &headers,
        &body,
        StatusCode::BAD_REQUEST,
        "REQUEST.INVALID_BODY",
    );
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // A bearer sign-out ignores the transport header and any origin beside it.
    let mut request = browser(
        "POST",
        "/api/v1/auth/sign-out",
        None,
        Some("cookie"),
        Some("mpr_whatever"),
        &[("origin", "http://evil.example")],
    );
    request.headers_mut().insert(
        header::AUTHORIZATION,
        format!("Bearer {}", token(&refreshed)).parse().unwrap(),
    );
    let (status, headers, _) = app.request(request).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(set_cookies(&headers).is_empty());
    assert_eq!(
        session_status(&app, token(&refreshed)).await,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn setup_in_a_browser_can_take_the_cookie() {
    let app = common::unclaimed(Layers::default()).await;
    let (status, headers, body) = app
        .request(browser(
            "POST",
            "/api/v1/setup/owner",
            Some(json!({
                "setup_code": SETUP_CODE,
                "username": "owner",
                "password": common::OWNER_PASSWORD,
                "device_name": "Laptop",
                "platform": "web",
            })),
            Some("cookie"),
            None,
            SAME_ORIGIN,
        ))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(headers[header::LOCATION], "/api/v1/auth/session");
    assert!(body.get("refresh_token").is_none(), "{body}");
    assert_eq!(body["shared_computer"], false, "{body}");
    let cookie = cookie_value(&headers);
    let (status, _, body) = cookie_refresh(&app, &cookie).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["shared_computer"], false, "{body}");
}

#[tokio::test]
async fn setup_asking_for_the_cookie_from_another_site_is_refused_before_the_code() {
    let app = common::unclaimed(Layers::default()).await;
    let (status, headers, body) = app
        .request(browser(
            "POST",
            "/api/v1/setup/owner",
            Some(json!({
                "setup_code": SETUP_CODE,
                "username": "owner",
                "password": common::OWNER_PASSWORD,
                "device_name": "Laptop",
                "platform": "web",
            })),
            Some("cookie"),
            None,
            &[("sec-fetch-site", "cross-site")],
        ))
        .await;
    assert_problem(
        &headers,
        &body,
        StatusCode::FORBIDDEN,
        "AUTH.COOKIE_REFUSED",
    );
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (_, _, setup) = app.send("GET", "/api/v1/setup/status", None, None).await;
    assert_eq!(setup["is_setup_required"], true);
}
