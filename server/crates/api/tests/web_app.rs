//! The server serves the browser app on its own origin (SRV-228, first slice): the app's files with
//! the right cache headers, `index.html` for the app's own addresses, a security policy on all of it,
//! the API's 404 for unknown server paths, nothing outside the build, and a plain page when there's
//! no build at all.

mod common;

use std::path::Path;

use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode, header};
use common::{App, assert_problem};
use mp_config::Layers;
use serde_json::Value;
use tower::ServiceExt;

const INDEX: &str = "<!doctype html><title>Media player</title><script type=\"module\" src=\"/assets/index-AbC123xy.js\"></script>";
const SCRIPT: &str = "console.log('the app')";
const SECRET: &str = "outside the build";
const DOTFILE: &str = "SECRET_KEY=dotfile";
const HTML: &str = "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8";

/// A build in `root/build`, with a secret file beside it, a dotfile and a dot folder in it, and on
/// Unix a link from inside it to the secret. Returns the build folder.
fn write_build(root: &Path) -> std::path::PathBuf {
    let build = root.join("build");
    std::fs::create_dir_all(build.join("assets")).unwrap();
    std::fs::create_dir_all(build.join(".git")).unwrap();
    std::fs::write(build.join("index.html"), INDEX).unwrap();
    std::fs::write(build.join("assets/index-AbC123xy.js"), SCRIPT).unwrap();
    std::fs::write(build.join("favicon.svg"), "<svg/>").unwrap();
    std::fs::write(build.join(".env"), DOTFILE).unwrap();
    std::fs::write(build.join(".git/config"), DOTFILE).unwrap();
    std::fs::write(root.join("secret.txt"), SECRET).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(root.join("secret.txt"), build.join("linked.txt")).unwrap();
    build
}

fn layers(build: &Path, extra: &str) -> Layers {
    Layers::default()
        .with_file_text(&format!(
            "[web]\nroot = {:?}\n{extra}",
            build.display().to_string()
        ))
        .unwrap()
}

/// An app whose owner exists, serving the build in a fresh folder. The folder lives as long as the
/// returned guard.
async fn served(extra: &str) -> (App, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let build = write_build(dir.path());
    (common::claimed(layers(&build, extra)).await, dir)
}

async fn get(app: &App, uri: &str, headers: &[(&str, &str)]) -> (StatusCode, HeaderMap, String) {
    fetch(app, "GET", uri, headers).await
}

async fn fetch(
    app: &App,
    method: &str,
    uri: &str,
    headers: &[(&str, &str)],
) -> (StatusCode, HeaderMap, String) {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::HOST, "127.0.0.1:8096");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let response = app
        .router
        .clone()
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let (status, headers) = (response.status(), response.headers().clone());
    let bytes = axum::body::to_bytes(response.into_body(), 1024 * 1024)
        .await
        .unwrap();
    (
        status,
        headers,
        String::from_utf8_lossy(&bytes).into_owned(),
    )
}

fn header<'a>(headers: &'a HeaderMap, name: &str) -> &'a str {
    headers
        .get(name)
        .map_or("", |v| v.to_str().unwrap_or_default())
}

fn is_problem(status: StatusCode, headers: &HeaderMap, body: &str, code: &str) {
    let json: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    assert_problem(headers, &json, status, code);
}

fn assert_secured(headers: &HeaderMap) {
    let policy = header(headers, "content-security-policy");
    for part in [
        "default-src 'self'",
        "script-src 'self';",
        "frame-ancestors 'none'",
        "object-src 'none'",
        "connect-src 'self' ws://127.0.0.1:8096 wss://127.0.0.1:8096;",
    ] {
        assert!(policy.contains(part), "{part} in {policy}");
    }
    assert!(!policy.contains("unsafe-inline"), "{policy}");
    assert_eq!(header(headers, "x-content-type-options"), "nosniff");
    assert_eq!(header(headers, "referrer-policy"), "no-referrer");
    assert_eq!(header(headers, "x-frame-options"), "DENY");
}

#[tokio::test]
async fn the_front_page_is_the_app_checked_each_time_and_secured() {
    let (app, _dir) = served("").await;
    let (status, headers, body) = get(&app, "/", &[("accept", HTML)]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, INDEX);
    assert_eq!(header(&headers, "content-type"), "text/html; charset=utf-8");
    assert_eq!(header(&headers, "cache-control"), "no-cache");
    assert!(header(&headers, "etag").starts_with('"'));
    assert_secured(&headers);

    // Asked again with its tag, it hasn't changed.
    let tag = header(&headers, "etag").to_string();
    let (status, again, body) = get(&app, "/", &[("if-none-match", &tag)]).await;
    assert_eq!(status, StatusCode::NOT_MODIFIED);
    assert!(body.is_empty());
    assert_eq!(header(&again, "etag"), tag);
    let (status, _, _) = get(&app, "/", &[("if-none-match", "\"other\"")]).await;
    assert_eq!(status, StatusCode::OK);

    // HEAD answers with the same headers and no body.
    let (status, headers, body) = fetch(&app, "HEAD", "/index.html", &[]).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.is_empty());
    assert_eq!(header(&headers, "cache-control"), "no-cache");
}

#[tokio::test]
async fn hashed_files_are_kept_for_a_year_and_others_are_checked() {
    let (app, _dir) = served("").await;
    let (status, headers, body) = get(&app, "/assets/index-AbC123xy.js", &[]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, SCRIPT);
    assert_eq!(
        header(&headers, "content-type"),
        "text/javascript; charset=utf-8"
    );
    assert_eq!(
        header(&headers, "cache-control"),
        "public, max-age=31536000, immutable"
    );
    assert_secured(&headers);

    let (status, headers, _) = get(&app, "/favicon.svg", &[]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(header(&headers, "content-type"), "image/svg+xml");
    assert_eq!(header(&headers, "cache-control"), "no-cache");
}

#[tokio::test]
async fn the_apps_own_addresses_open_the_app_for_a_browser() {
    let (app, _dir) = served("").await;
    for uri in [
        "/link?code=BCDF-GHJK",
        "/link",
        "/items/abc",
        "/link/",
        "/assets/",
    ] {
        let (status, headers, body) = get(&app, uri, &[("accept", HTML)]).await;
        assert_eq!(status, StatusCode::OK, "{uri}");
        assert_eq!(body, INDEX, "{uri}");
        assert_eq!(header(&headers, "cache-control"), "no-cache", "{uri}");
        assert_secured(&headers);
    }
    // A script, a fetch or a missing file asked for without wanting a page gets a 404, not the page:
    // a missing asset must not come back as HTML.
    for uri in ["/link", "/assets/gone-12345678.js", "/assets/"] {
        let (status, headers, body) = get(&app, uri, &[("accept", "*/*")]).await;
        is_problem(status, &headers, &body, "REQUEST.NOT_FOUND");
    }
    // Only reads: anything else the API doesn't know is its 404.
    let (status, headers, body) = fetch(&app, "POST", "/link", &[("accept", HTML)]).await;
    is_problem(status, &headers, &body, "REQUEST.NOT_FOUND");
}

#[tokio::test]
async fn unknown_server_paths_get_the_apis_404_never_the_app() {
    let (app, _dir) = served("").await;
    for uri in [
        "/api",
        "/api/",
        "/api/v1/nope",
        "/api/v2/libraries",
        "/media/nope",
        "/media",
        "/.well-known/nope",
    ] {
        let (status, headers, body) = get(&app, uri, &[("accept", HTML)]).await;
        is_problem(status, &headers, &body, "REQUEST.NOT_FOUND");
        assert!(!body.contains("Media player"), "{uri}");
    }
    // The API itself is unchanged.
    let (status, _, body) = get(&app, "/.well-known/server", &[("accept", HTML)]).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("server_id"));
}

#[tokio::test]
async fn nothing_outside_the_build_nor_any_dotfile_is_served() {
    let (app, _dir) = served("").await;
    for uri in [
        "/../secret.txt",
        "/assets/../../secret.txt",
        "/%2e%2e/secret.txt",
        "/%2E%2E%2Fsecret.txt",
        "/assets/..%2F..%2Fsecret.txt",
        "/..%5Csecret.txt",
        "/.env",
        "/%2eenv",
        "/.git/config",
        "/assets/.%2e/index.html",
    ] {
        for accept in [HTML, "*/*"] {
            let (status, headers, body) = get(&app, uri, &[("accept", accept)]).await;
            is_problem(status, &headers, &body, "REQUEST.NOT_FOUND");
            assert!(!body.contains(SECRET) && !body.contains(DOTFILE), "{uri}");
        }
    }
    // A link inside the build to a file outside it was never read.
    let (status, headers, body) = get(&app, "/linked.txt", &[("accept", "*/*")]).await;
    if cfg!(unix) {
        is_problem(status, &headers, &body, "REQUEST.NOT_FOUND");
    }
    assert!(!body.contains(SECRET));
    // Folders aren't listed: a browser gets the app, anything else a 404.
    for uri in ["/assets", "/assets/"] {
        let (_, _, body) = get(&app, uri, &[("accept", HTML)]).await;
        assert_eq!(body, INDEX, "{uri}");
        let (status, headers, body) = get(&app, uri, &[("accept", "*/*")]).await;
        is_problem(status, &headers, &body, "REQUEST.NOT_FOUND");
    }
}

#[tokio::test]
async fn with_no_build_the_server_runs_and_says_so_plainly() {
    let dir = tempfile::tempdir().unwrap();
    let app = common::claimed(layers(&dir.path().join("nothing-here"), "")).await;
    let (status, headers, body) = get(&app, "/", &[("accept", HTML)]).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert!(
        body.contains("The web app isn't installed on this server"),
        "{body}"
    );
    assert_eq!(header(&headers, "cache-control"), "no-store");
    assert_secured(&headers);
    let (status, _, body) = get(&app, "/link?code=BCDF-GHJK", &[("accept", HTML)]).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert!(body.contains("isn't installed"));
    // The API works as ever.
    let (status, _, _) = get(&app, "/.well-known/server", &[]).await;
    assert_eq!(status, StatusCode::OK);
    let (status, headers, body) = get(&app, "/api/v1/nope", &[("accept", HTML)]).await;
    is_problem(status, &headers, &body, "REQUEST.NOT_FOUND");

    // A folder with no index.html isn't a build either.
    std::fs::create_dir_all(dir.path().join("empty/assets")).unwrap();
    std::fs::write(dir.path().join("empty/assets/a.js"), SCRIPT).unwrap();
    let app = common::claimed(layers(&dir.path().join("empty"), "")).await;
    let (status, _, body) = get(&app, "/", &[("accept", HTML)]).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert!(body.contains("isn't installed"));
    let (status, _, _) = get(&app, "/assets/a.js", &[]).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_app_loads_before_setup_while_the_api_stays_shut() {
    let dir = tempfile::tempdir().unwrap();
    let build = write_build(dir.path());
    let app = common::unclaimed(layers(&build, "")).await;
    let (status, _, body) = get(&app, "/", &[("accept", HTML)]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, INDEX);
    let (status, _, _) = get(&app, "/assets/index-AbC123xy.js", &[]).await;
    assert_eq!(status, StatusCode::OK);
    let (status, headers, body) = get(&app, "/api/v1/libraries", &[]).await;
    is_problem(status, &headers, &body, "SETUP.REQUIRED");
    // Writes to app paths are still shut before setup.
    let (status, headers, body) = fetch(&app, "POST", "/link", &[]).await;
    is_problem(status, &headers, &body, "SETUP.REQUIRED");
}

#[tokio::test]
async fn loading_the_app_isnt_counted_by_the_rate_limit() {
    let (app, _dir) = served("[limits]\nanonymous_per_address = 2\n").await;
    for _ in 0..10 {
        let (status, _, _) = get(&app, "/", &[("accept", HTML)]).await;
        assert_eq!(status, StatusCode::OK);
        let (status, _, _) = get(&app, "/assets/index-AbC123xy.js", &[]).await;
        assert_eq!(status, StatusCode::OK);
    }
    // Anonymous API calls still are.
    let mut limited = false;
    for _ in 0..4 {
        let (status, _, _) = get(&app, "/api/v1/nope", &[]).await;
        limited |= status == StatusCode::TOO_MANY_REQUESTS;
    }
    assert!(limited);
}

#[tokio::test]
async fn a_host_header_cant_write_into_the_policy() {
    let (app, _dir) = served("").await;
    let response = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/")
                .header(header::HOST, "localhost:1;script-src *")
                .header("accept", HTML)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let policy = header(response.headers(), "content-security-policy");
    assert!(policy.contains("connect-src 'self';"), "{policy}");
    assert!(!policy.contains("script-src *"), "{policy}");
}
