//! Checks the generated OpenAPI document against the style guide's section 12 rules, and that the
//! copy in `server/openapi/` is current. Refresh the copy with `UPDATE_OPENAPI=1 cargo test`.
//!
//! This covers the rules without needing Node. CI also runs Spectral over the saved copy.

use std::collections::HashSet;
use std::path::PathBuf;

use mp_transcode::http::Route;
use serde_json::Value;

/// The written list of routes open to anyone (threat model RA-1). Adding to it is a security
/// decision, not a tidy-up.
const PUBLIC_ROUTES: &[&str] = &[
    "/.well-known/server",
    "/api/v1/openapi.json",
    "/api/v1/setup/status",
    "/api/v1/setup/owner",
    "/api/v1/auth/password",
    "/api/v1/auth/refresh",
    // SRV-031: signing in with a passkey, begin and finish.
    "/api/v1/auth/passkey/begin",
    "/api/v1/auth/passkey/finish",
    "/api/v1/device-codes",
    "/api/v1/device-codes/token",
    // SRV-039: a TV on the local network asks to pair. Only local addresses, only while the server
    // announces itself, limited per address, and it gets nothing until an admin approves.
    "/api/v1/device-codes/local-requests",
];
const METHODS: &[&str] = &["get", "put", "post", "delete", "patch", "head", "options"];

/// Where media lives, outside `/api/v1/` (style guide sections 2 and 10). The rest of `/media/` stays
/// unusable until someone adds it here.
const MEDIA_SESSIONS: &str = "/media/sessions/{session_id}/";
/// The original file as a download (SRV-290). The only other way into `/media/`.
const MEDIA_FILE: &str = "/media/files/{file_id}";
/// Direct play's file, a route of its session (SRV-290).
const MEDIA_SESSION_FILE: &str = "/media/sessions/{session_id}/file";
/// Routes the API has and `mp_transcode::http`'s router with no sign-in doesn't, and won't. Starting a session
/// needs a caller, and sending a file needs a library check, so none makes sense without sign-in.
const ONLY_IN_THE_API: &[(&str, &str)] = &[
    ("post", "/api/v1/playback/sessions"),
    ("get", MEDIA_FILE),
    ("get", MEDIA_SESSION_FILE),
    // SRV-292: a player says where it is. Only the session's own profile may, so it needs a caller.
    ("put", "/api/v1/playback/sessions/{session_id}/progress"),
    // SRV-023: remote control of a session, and handing one on. Each needs a caller, to check who
    // may control what.
    ("post", "/api/v1/playback/sessions/{session_id}/commands"),
    ("post", "/api/v1/playback/sessions/{session_id}/handoff"),
    // SRV-100: a session's subtitles as WebVTT. The server makes them itself, not FFmpeg's session.
    ("get", "/media/sessions/{session_id}/subtitles/{subtitle}"),
];
/// The answers a player gets on those routes as a plain status code, because it can't read a problem
/// document (style guide section 10). The other errors, sign-in above all, stay problem documents.
const MEDIA_PLAIN_ERRORS: &[&str] = &["404", "409", "416", "500", "504", "505"];

/// The problem-document rule, with the one allowance it has.
fn must_be_a_problem_document(path: &str, status: &str) -> bool {
    (status.starts_with('4') || status.starts_with('5'))
        && !((path.starts_with(MEDIA_SESSIONS) || path == MEDIA_FILE)
            && MEDIA_PLAIN_ERRORS.contains(&status))
}

fn spec() -> Value {
    serde_json::from_str(&mp_api::openapi_json()).unwrap()
}

fn operations(spec: &Value) -> Vec<(String, String, Value)> {
    let mut out = Vec::new();
    for (path, item) in spec["paths"].as_object().unwrap() {
        for method in METHODS {
            if let Some(op) = item.get(*method) {
                out.push((path.clone(), method.to_string(), op.clone()));
            }
        }
    }
    out
}

#[test]
fn saved_document_is_current() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../openapi/openapi.json");
    let generated = mp_api::openapi_json();
    if std::env::var_os("UPDATE_OPENAPI").is_some() {
        std::fs::write(&path, &generated).unwrap();
        return;
    }
    let saved = std::fs::read_to_string(&path).expect("server/openapi/openapi.json exists");
    assert!(
        saved == generated,
        "server/openapi/openapi.json is stale. Run UPDATE_OPENAPI=1 cargo test -p mp-api --test spec"
    );
}

#[test]
fn it_is_openapi_3_1() {
    assert_eq!(spec()["openapi"], "3.1.0");
    assert_eq!(spec()["info"]["version"], mp_api::SPEC_VERSION);
}

#[test]
fn paths_have_the_prefix_and_are_kebab_case() {
    for path in spec()["paths"].as_object().unwrap().keys() {
        assert!(
            path.starts_with("/api/v1/")
                || PUBLIC_ROUTES.contains(&path.as_str())
                || path.starts_with(MEDIA_SESSIONS)
                || path == MEDIA_FILE,
            "{path}"
        );
        for segment in path.split('/').filter(|s| !s.is_empty()) {
            if segment.starts_with('{') {
                continue;
            }
            let fine = segment
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '.');
            assert!(fine, "{path}");
        }
    }
}

#[test]
fn operation_ids_are_present_unique_and_verb_noun() {
    let mut seen = HashSet::new();
    for (path, method, op) in operations(&spec()) {
        let id = op["operationId"]
            .as_str()
            .unwrap_or_else(|| panic!("{method} {path} has no ID"));
        assert!(seen.insert(id.to_string()), "duplicate {id}");
        assert!(
            id.contains('_')
                && id
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c == '_' || c.is_ascii_digit()),
            "{id}"
        );
    }
}

#[test]
fn every_route_declares_security_and_only_the_list_is_public() {
    for (path, method, op) in operations(&spec()) {
        let security = op["security"]
            .as_array()
            .unwrap_or_else(|| panic!("{method} {path} declares no security"));
        let is_public = security
            .iter()
            .any(|s| s.as_object().is_some_and(|o| o.is_empty()));
        assert_eq!(
            is_public,
            PUBLIC_ROUTES.contains(&path.as_str()),
            "{method} {path}"
        );
    }
}

#[test]
fn errors_are_problem_documents_with_a_code() {
    let spec = spec();
    let required = spec["components"]["schemas"]["Problem"]["required"]
        .as_array()
        .unwrap();
    assert!(required.contains(&Value::from("code")));
    for (path, method, op) in operations(&spec) {
        for (status, response) in op["responses"].as_object().unwrap() {
            if must_be_a_problem_document(&path, status) {
                let schema = &response["content"]["application/problem+json"]["schema"]["$ref"];
                assert_eq!(
                    schema, "#/components/schemas/Problem",
                    "{method} {path} {status}"
                );
            }
        }
    }
}

#[test]
fn the_media_allowance_covers_only_media_and_never_sign_in() {
    let media = "/media/sessions/{session_id}/stream.mkv";
    assert!(!must_be_a_problem_document(media, "404"));
    assert!(!must_be_a_problem_document(media, "505"));
    assert!(must_be_a_problem_document(media, "401"));
    assert!(must_be_a_problem_document(media, "403"));
    assert!(!must_be_a_problem_document(media, "200"));
    assert!(!must_be_a_problem_document(MEDIA_FILE, "404"));
    assert!(!must_be_a_problem_document(MEDIA_FILE, "416"));
    assert!(must_be_a_problem_document(MEDIA_FILE, "401"));
    assert!(must_be_a_problem_document(MEDIA_FILE, "403"));
    for elsewhere in [
        "/api/v1/playback/sessions/{session_id}",
        "/api/v1/playback/sessions",
        "/api/v1/libraries",
        "/media/other",
        "/media/sessions",
        "/media/files",
        "/media/files/{file_id}/more",
    ] {
        assert!(must_be_a_problem_document(elsewhere, "404"), "{elsewhere}");
    }
}

/// Where each of `mp_transcode::http`'s routes must be in this API. Only stopping isn't media.
fn in_the_api(route: Route) -> (String, String) {
    let method = route.method().as_str().to_ascii_lowercase();
    let path = match route {
        Route::Stop => "/api/v1/playback/sessions/{session_id}".to_string(),
        other => {
            let tail = other.path().strip_prefix("/{id}/").unwrap();
            format!("{MEDIA_SESSIONS}{tail}")
        }
    };
    (method, path)
}

/// A route added to the router with no sign-in, or to the API, fails here until it's in both.
#[test]
fn the_api_and_the_router_without_sign_in_have_the_same_routes() {
    let spec = spec();
    let mut api: Vec<(String, String)> = operations(&spec)
        .into_iter()
        .filter(|(path, _, _)| path.starts_with("/media/") || path.starts_with("/api/v1/playback/"))
        .map(|(path, method, _)| (method, path))
        .filter(|(method, path)| !ONLY_IN_THE_API.contains(&(method.as_str(), path.as_str())))
        .collect();
    let mut router: Vec<(String, String)> = Route::ALL.into_iter().map(in_the_api).collect();
    api.sort();
    router.sort();
    assert_eq!(api, router);
}

/// That list can't quietly hold a route that doesn't exist, or one with its sign-in left off.
#[test]
fn the_routes_only_in_the_api_exist_and_are_signed_in() {
    let spec = spec();
    for (method, path) in ONLY_IN_THE_API {
        let op = &spec["paths"][path][method];
        assert_eq!(
            op["security"],
            security_for(method, path),
            "{method} {path}"
        );
    }
}

/// What each media or playback route takes: the bearer token, and on a `GET` of a session's route a signed
/// media link as the one other way in (SRV-223). The download is the app's, so it takes only the token.
fn security_for(method: &str, path: &str) -> Value {
    if method == "get" && path.starts_with(MEDIA_SESSIONS) {
        serde_json::json!([{"access_token": []}, {"media_link": []}])
    } else {
        serde_json::json!([{"access_token": []}])
    }
}

/// A signed media link is a secret in a URL, which the style guide allows only for media. So it's only on
/// `GET` of a session's routes, and it's the one query value anywhere that opens anything.
#[test]
fn only_media_gets_take_a_signed_link() {
    let spec = spec();
    let scheme = &spec["components"]["securitySchemes"]["media_link"];
    assert_eq!(scheme["type"], "apiKey");
    assert_eq!(scheme["in"], "query");
    assert_eq!(scheme["name"], "sig");
    let mut seen = 0;
    for (path, method, op) in operations(&spec) {
        let takes_a_link = op["security"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s.get("media_link").is_some());
        let media_get = method == "get" && path.starts_with(MEDIA_SESSIONS);
        assert_eq!(takes_a_link, media_get, "{method} {path}");
        seen += usize::from(takes_a_link);
    }
    // The router's routes but stopping, which is six, direct play's file and the subtitles. Not the download.
    assert_eq!(seen, 8);
    assert_eq!(
        Route::ALL.len(),
        7,
        "a new media route needs this count looked at"
    );
    let schemes = spec["components"]["securitySchemes"].as_object().unwrap();
    assert_eq!(schemes.len(), 5, "{schemes:?}");
}

/// SRV-022, threat model TOK-1: the event channel's one-time ticket is the only other secret in a URL. It
/// opens the channel and nothing else, and the ticket route itself takes only the bearer token.
#[test]
fn only_the_event_channel_takes_a_ticket() {
    let spec = spec();
    let scheme = &spec["components"]["securitySchemes"]["event_ticket"];
    assert_eq!(scheme["type"], "apiKey");
    assert_eq!(scheme["in"], "query");
    assert_eq!(scheme["name"], "ticket");
    for (path, method, op) in operations(&spec) {
        let takes_it = op["security"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s.get("event_ticket").is_some());
        let expected = method == "get" && path == "/api/v1/events";
        assert_eq!(takes_it, expected, "{method} {path}");
    }
    let channel = &spec["paths"]["/api/v1/events"]["get"];
    assert_eq!(
        channel["security"],
        serde_json::json!([{"access_token": []}, {"event_ticket": []}])
    );
    assert_eq!(
        channel["responses"]["101"]["content"]["application/json"]["schema"]["$ref"],
        "#/components/schemas/ServerEvent"
    );
    assert_eq!(
        spec["paths"]["/api/v1/events/tickets"]["post"]["security"],
        serde_json::json!([{"access_token": []}])
    );
}

/// The browser's refresh cookie (WEB-105) is a scheme of its own, and only refresh and sign-out take it.
/// Refresh stays public, for native clients with the token in the body, so its body isn't required.
#[test]
fn only_refresh_and_sign_out_take_the_refresh_cookie() {
    let spec = spec();
    let scheme = &spec["components"]["securitySchemes"]["refresh_cookie"];
    assert_eq!(scheme["type"], "apiKey");
    assert_eq!(scheme["in"], "cookie");
    assert_eq!(scheme["name"], "mp_refresh");
    for (path, method, op) in operations(&spec) {
        let takes_it = op["security"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s.get("refresh_cookie").is_some());
        let expected = method == "post"
            && ["/api/v1/auth/refresh", "/api/v1/auth/sign-out"].contains(&path.as_str());
        assert_eq!(takes_it, expected, "{method} {path}");
    }
    let refresh = &spec["paths"]["/api/v1/auth/refresh"]["post"];
    assert_eq!(refresh["requestBody"]["required"], false);
    assert_eq!(
        refresh["requestBody"]["content"]["application/json"]["schema"]["$ref"],
        "#/components/schemas/RefreshRequest"
    );
    let token_set = &spec["components"]["schemas"]["TokenSet"];
    let required: Vec<&str> = token_set["required"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert!(!required.contains(&"refresh_token"), "{required:?}");
    assert!(required.contains(&"access_token"), "{required:?}");
}

/// A started session gives each URL twice, once with a signed link, and says until when it works.
#[test]
fn a_started_session_has_signed_urls_beside_the_others() {
    let spec = spec();
    let urls = &spec["components"]["schemas"]["PlaybackUrls"];
    let required: Vec<&str> = urls["required"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    for field in ["play", "signed_play", "signed_until_ms", "stop", "kind"] {
        assert!(required.contains(&field), "{field}");
    }
    assert!(urls["properties"]["signed_stream_status"].is_object());
}

/// A start's answer is a typed object at the top, and only the parts core owns are free-form.
#[test]
fn starting_a_session_has_typed_schemas_at_the_top() {
    let spec = spec();
    let op = &spec["paths"]["/api/v1/playback/sessions"]["post"];
    assert_eq!(
        op["requestBody"]["content"]["application/json"]["schema"]["$ref"],
        "#/components/schemas/StartPlaybackRequest"
    );
    for status in ["200", "201"] {
        assert_eq!(
            op["responses"][status]["content"]["application/json"]["schema"]["$ref"],
            "#/components/schemas/PlaybackAnswer",
            "{status}"
        );
    }
    let request = &spec["components"]["schemas"]["StartPlaybackRequest"]["properties"];
    for field in [
        "file_id",
        "capabilities",
        "choice",
        "start_ms",
        "measured_kbps",
    ] {
        assert!(request[field].is_object(), "{field}");
    }
    assert!(
        request["capabilities"]["description"]
            .as_str()
            .unwrap()
            .contains("core_capabilities::DeviceCaps")
    );
    assert!(
        request["choice"]["description"]
            .as_str()
            .unwrap()
            .contains("core_decision::UserChoice")
    );
}

/// Every media route takes the normal token, a `GET` takes a signed link too, and each says what a refusal
/// looks like. None is public.
#[test]
fn media_routes_are_all_signed_in() {
    assert!(
        !PUBLIC_ROUTES
            .iter()
            .any(|route| route.starts_with("/media") || route.contains("playback")),
        "media can't be public"
    );
    let spec = spec();
    let mut seen = 0;
    for (path, method, op) in operations(&spec) {
        if !path.starts_with("/media/") && !path.starts_with("/api/v1/playback/") {
            continue;
        }
        seen += 1;
        assert_eq!(
            op["security"],
            security_for(&method, &path),
            "{method} {path}"
        );
        assert_eq!(
            op["responses"]["401"]["content"]["application/problem+json"]["schema"]["$ref"],
            "#/components/schemas/Problem",
            "{method} {path}"
        );
    }
    assert_eq!(seen, Route::ALL.len() + ONLY_IN_THE_API.len());
}

#[test]
fn parameters_follow_the_paging_and_token_rules() {
    for (path, method, op) in operations(&spec()) {
        for param in op["parameters"].as_array().unwrap_or(&Vec::new()) {
            let name = param["name"].as_str().unwrap();
            assert!(
                !["offset", "page"].contains(&name),
                "{method} {path}: {name}"
            );
            if param["in"] == "query" {
                assert!(!name.contains("token"), "{method} {path}: {name}");
            }
            if name == "limit" {
                assert_eq!(param["schema"]["maximum"], 200, "{method} {path}");
            }
        }
    }
}

#[test]
fn schemas_are_named_with_examples_and_snake_case_fields() {
    let spec = spec();
    for (name, schema) in spec["components"]["schemas"].as_object().unwrap() {
        if schema.get("enum").is_some() {
            for value in schema["enum"].as_array().unwrap() {
                let text = value.as_str().unwrap();
                assert!(
                    text.chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'),
                    "{name}: {text}"
                );
            }
            continue;
        }
        let top_is_object = schema["type"] == "object";
        assert!(top_is_object, "{name} must be an object at the top level");
        assert!(
            schema.get("example").is_some() || schema.get("examples").is_some(),
            "{name} has no example"
        );
        for field in schema["properties"].as_object().unwrap().keys() {
            let snake = field
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
            assert!(snake, "{name}.{field}");
            assert!(
                !["default", "class", "in"].contains(&field.as_str()),
                "{name}.{field} is a reserved word"
            );
        }
    }
}

#[test]
fn list_responses_have_items_and_next_cursor() {
    let spec = spec();
    for name in [
        "LibraryList",
        "MediaFileList",
        "UserList",
        "ProfileList",
        "DeviceList",
        "AuditEventList",
        "PlaybackSessionList",
        "ScopedTokenList",
    ] {
        let properties = &spec["components"]["schemas"][name]["properties"];
        assert!(properties["items"].is_object(), "{name}");
        assert!(properties["next_cursor"].is_object(), "{name}");
    }
}

/// The privacy filter keeps media route patterns readable in the request log (SRV-288) only if it knows
/// them. Its list and the API's `/media/` routes must be the same, so a new route can't log as `[path]`
/// and an old one can't be left in the list.
#[test]
fn the_log_filter_knows_every_media_route_and_no_other() {
    let spec = spec();
    let mut in_the_api: Vec<&str> = spec["paths"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .filter(|path| path.starts_with("/media/"))
        .collect();
    in_the_api.sort_unstable();
    let mut in_the_filter = mp_diagnostics::redact::MEDIA_ROUTE_PATTERNS.to_vec();
    in_the_filter.sort_unstable();
    assert_eq!(in_the_api, in_the_filter);
    for path in in_the_api {
        assert_eq!(mp_diagnostics::redact::scrub(path), path);
    }
}

/// SRV-026: every route but a media read can answer `429` for a rate limit, as a problem document with
/// `Retry-After`. Media reads are never counted, so they don't list one for it.
#[test]
fn every_route_but_media_reads_lists_a_rate_limit_with_retry_after() {
    for (path, method, op) in operations(&spec()) {
        let media_read = path.starts_with("/media/") && (method == "get" || method == "head");
        let limited = &op["responses"]["429"];
        if media_read {
            assert!(limited.is_null(), "{method} {path} is never rate limited");
            continue;
        }
        assert_eq!(
            limited["content"]["application/problem+json"]["schema"]["$ref"],
            "#/components/schemas/Problem",
            "{method} {path}"
        );
        assert!(
            limited["description"]
                .as_str()
                .unwrap()
                .contains("REQUEST.RATE_LIMITED"),
            "{method} {path}"
        );
        assert_eq!(
            limited["headers"]["Retry-After"]["schema"]["type"], "integer",
            "{method} {path}"
        );
    }
}

/// SRV-221: a scoped token is a bearer token of its own scheme. Exactly the routes its scopes open list
/// it, with no OAuth scopes (Spectral allows those only for OAuth), each naming in `x-token-scope` the
/// one scope that opens it, beside the access token, and none of them is about
/// accounts, devices, sign-in, settings or tokens.
#[test]
fn only_the_listed_routes_take_a_scoped_token() {
    let spec = spec();
    let scheme = &spec["components"]["securitySchemes"]["scoped_token"];
    assert_eq!(scheme["type"], "http");
    assert_eq!(scheme["scheme"], "bearer");
    let mut found = Vec::new();
    for (path, method, op) in operations(&spec) {
        let security = op["security"].as_array().unwrap();
        let scoped: Vec<&Value> = security
            .iter()
            .filter_map(|s| s.get("scoped_token"))
            .collect();
        if scoped.is_empty() {
            continue;
        }
        assert_eq!(scoped.len(), 1, "{method} {path}");
        assert_eq!(scoped[0], &serde_json::json!([]), "{method} {path}");
        assert!(
            security.iter().any(|s| s.get("access_token").is_some()),
            "{method} {path}"
        );
        for closed in [
            "/auth",
            "/users",
            "/devices",
            "/device-codes",
            "/pairing-requests",
            "/config",
            "/scoped-tokens",
            "/profiles",
            "/sync",
            "/events",
            "/media/",
            "/audit",
        ] {
            assert!(!path.contains(closed), "{method} {path}");
        }
        found.push(format!(
            "{} {method} {path}",
            op["x-token-scope"].as_str().unwrap()
        ));
    }
    for (path, method, op) in operations(&spec) {
        let listed = op["security"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s.get("scoped_token").is_some());
        assert_eq!(op.get("x-token-scope").is_some(), listed, "{method} {path}");
    }
    found.sort();
    assert_eq!(
        found,
        [
            "library_read get /api/v1/items/{item_id}",
            "library_read get /api/v1/libraries",
            "library_read get /api/v1/libraries/{library_id}",
            "library_read get /api/v1/libraries/{library_id}/items",
            "library_read get /api/v1/search",
            "library_scan get /api/v1/jobs/{job_id}",
            "library_scan post /api/v1/libraries/{library_id}/scan",
            "playback_read get /api/v1/admin/playback-sessions",
        ]
    );
}
