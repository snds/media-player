//! The browser app, served from the same origin as the API (SRV-228, first slice: plain HTTP on the
//! server's own listener).
//!
//! The app's build is a folder (`web.root`), read whole into memory once at start. A request can only
//! ever name a file that was found there, so there's no path on disk to escape from and no folder to
//! list. Dotfiles and links are skipped while reading.
//!
//! Which answer a `GET` gets:
//! - Paths under `/api`, `/media` and `/.well-known` belong to the server. They never get the app, so
//!   an unknown API path still gets the API's 404 problem.
//! - A file from the build gets that file. Files under `assets/` have a content hash in their names,
//!   so browsers may keep them for a year. Every other file, `index.html` among them, is checked
//!   each time (`no-cache` with an `ETag`).
//! - Any other path, from a browser asking for a page (`Accept` has `text/html`), gets `index.html`,
//!   so the app's own addresses, such as `/link?code=…`, open the app. Anything else gets the API's 404.
//!
//! Every answer carries a Content-Security-Policy the app works under, `nosniff`, no referrer, and
//! refuses to be framed.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use axum::body::{Body, Bytes};
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use sha2::{Digest, Sha256};

use crate::AppState;
use crate::problem;

/// The most a build may hold. The app is a few megabytes; this stops a mistaken `web.root` (a home
/// folder, say) being read into memory.
const MAX_TOTAL_BYTES: u64 = 256 * 1024 * 1024;
/// The most files a build may hold, for the same reason.
const MAX_FILES: usize = 10_000;
/// How deep the build's folders may go.
const MAX_DEPTH: usize = 16;
/// Vite writes the hashed files here, and only those.
const HASHED_DIR: &str = "assets/";
const IMMUTABLE: &str = "public, max-age=31536000, immutable";
const REVALIDATE: &str = "no-cache";

/// One file from the build.
#[derive(Debug, Clone)]
struct Asset {
    body: Bytes,
    content_type: &'static str,
    etag: HeaderValue,
    cache_control: &'static str,
}

/// The browser app's build, or why there isn't one.
#[derive(Debug, Clone)]
pub struct WebApp {
    files: HashMap<String, Asset>,
    /// Set when there's no usable build: a plain reason, for the log.
    missing: Option<String>,
}

impl WebApp {
    /// No web app. The server still runs; its front page says the app isn't installed.
    pub fn not_installed(reason: impl Into<String>) -> Self {
        Self {
            files: HashMap::new(),
            missing: Some(reason.into()),
        }
    }

    /// Reads the build in `root`. A folder that's missing, unreadable, too big or without an
    /// `index.html` gives [`WebApp::not_installed`] with the reason, never an error: the server
    /// starts either way.
    pub fn load(root: &Path) -> Self {
        let mut files = HashMap::new();
        let mut total = 0u64;
        if let Err(reason) = read_folder(root, root, 0, &mut files, &mut total) {
            return Self::not_installed(reason);
        }
        if !files.contains_key("index.html") {
            return Self::not_installed(format!(
                "{} has no index.html, so it isn't a build of the web app",
                root.display()
            ));
        }
        Self {
            files,
            missing: None,
        }
    }

    /// Reads the build `web.root` names, or the one in the `web` folder beside this program when
    /// it's empty.
    pub fn from_config(config: &mp_config::Config) -> Self {
        match Self::root(config.web_root.as_deref()) {
            Some(root) => Self::load(&root),
            None => Self::not_installed("the server program's own folder isn't known"),
        }
    }

    /// The folder `web.root` names, or the `web` folder beside this program when it's empty.
    pub fn root(configured: Option<&Path>) -> Option<PathBuf> {
        if let Some(root) = configured {
            return Some(root.to_path_buf());
        }
        let program = std::env::current_exe().ok()?;
        Some(program.parent()?.join("web"))
    }

    /// Why there's no app, if there isn't.
    pub fn missing_reason(&self) -> Option<&str> {
        self.missing.as_deref()
    }

    /// How many files the build has.
    pub fn file_count(&self) -> usize {
        self.files.len()
    }
}

fn read_folder(
    root: &Path,
    folder: &Path,
    depth: usize,
    files: &mut HashMap<String, Asset>,
    total: &mut u64,
) -> Result<(), String> {
    if depth > MAX_DEPTH {
        return Err(format!(
            "{} has folders more than {MAX_DEPTH} deep, so it isn't a build of the web app",
            root.display()
        ));
    }
    let entries =
        fs::read_dir(folder).map_err(|e| format!("{} can't be read: {e}", folder.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("{} can't be read: {e}", folder.display()))?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        // Dotfiles (.env, .git, .DS_Store) are never part of the app.
        if name.starts_with('.') || !is_plain_segment(name) {
            continue;
        }
        // Links are skipped, so nothing outside the folder is ever read.
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if kind.is_dir() {
            read_folder(root, &path, depth + 1, files, total)?;
        } else if kind.is_file() {
            let body =
                fs::read(&path).map_err(|e| format!("{} can't be read: {e}", path.display()))?;
            *total += body.len() as u64;
            if *total > MAX_TOTAL_BYTES || files.len() >= MAX_FILES {
                return Err(format!(
                    "{} holds more than a web app's build would, so it wasn't read",
                    root.display()
                ));
            }
            let Ok(relative) = path.strip_prefix(root) else {
                continue;
            };
            // Stored with `/` on every system.
            let key = relative
                .components()
                .filter_map(|c| c.as_os_str().to_str())
                .collect::<Vec<_>>()
                .join("/");
            files.insert(key.clone(), asset(&key, body));
        }
    }
    Ok(())
}

fn asset(key: &str, body: Vec<u8>) -> Asset {
    let hash = Sha256::digest(&body);
    let tag: String = hash[..16].iter().map(|b| format!("{b:02x}")).collect();
    Asset {
        content_type: content_type(key),
        etag: HeaderValue::from_str(&format!("\"{tag}\"")).expect("hex is a valid header"),
        cache_control: if key.starts_with(HASHED_DIR) {
            IMMUTABLE
        } else {
            REVALIDATE
        },
        body: Bytes::from(body),
    }
}

fn content_type(key: &str) -> &'static str {
    let extension = key.rsplit_once('.').map_or("", |(_, e)| e);
    match extension.to_ascii_lowercase().as_str() {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json",
        "webmanifest" => "application/manifest+json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "wasm" => "application/wasm",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// Whether `path` is one of the server's own: the API, media, and `/.well-known`. These never get
/// the app.
pub(crate) fn is_server_path(path: &str) -> bool {
    ["/api", "/media", "/.well-known"]
        .iter()
        .any(|prefix| match path.strip_prefix(prefix) {
            Some(rest) => rest.is_empty() || rest.starts_with('/'),
            None => false,
        })
}

/// Whether this request is for the web app: a read of a path that isn't the server's own. Rate
/// limits don't count these, and they're open before setup, so the setup page can load.
pub(crate) fn is_app_request(method: &Method, path: &str) -> bool {
    (method == Method::GET || method == Method::HEAD) && !is_server_path(path)
}

/// A name that is safe as one part of a path: not empty, not `.` or `..` or any other dotfile, and
/// free of separators and control characters.
fn is_plain_segment(segment: &str) -> bool {
    !segment.is_empty()
        && !segment.starts_with('.')
        && !segment
            .chars()
            .any(|c| c == '/' || c == '\\' || c == ':' || c.is_control())
}

/// The build's name for the file at `path`, if `path` could name one. `None` for anything with an
/// empty, dot or dotfile part, or an encoding that doesn't decode, even after percent-decoding.
fn file_key(path: &str) -> Option<String> {
    let decoded = percent_decode(path.strip_prefix('/')?)?;
    if decoded.is_empty() {
        return Some("index.html".into());
    }
    decoded.split('/').all(is_plain_segment).then_some(decoded)
}

/// Whether some part of `path` is `.`, `..` or a dotfile, or the path doesn't decode. Such a request
/// is never the app's own address, so it gets a 404 rather than the app.
fn is_suspicious(path: &str) -> bool {
    let Some(decoded) = path.strip_prefix('/').and_then(percent_decode) else {
        return true;
    };
    decoded
        .split('/')
        .any(|s| s.starts_with('.') || s.contains('\\') || s.chars().any(char::is_control))
}

fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn accepts_html(headers: &HeaderMap) -> bool {
    headers
        .get_all(header::ACCEPT)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .any(|v| v.to_ascii_lowercase().contains("text/html"))
}

/// The policy for the app's pages. Scripts, styles, fonts and pictures come only from this server.
/// The app plays through hls.js, which feeds the `<video>` element a `blob:` URL (Media Source) and
/// may run its worker from one. It calls only this origin, and the event channel is a WebSocket to
/// it, named outright for browsers whose `'self'` doesn't cover `ws:`. No WebAssembly runs in the app
/// yet (the core comes with WEB-015), so `'wasm-unsafe-eval'` isn't granted; add it then.
fn content_security_policy(host: Option<&str>) -> String {
    let mut connect = String::from("'self'");
    if let Some(host) = host.filter(|h| is_plain_host(h)) {
        connect.push_str(&format!(" ws://{host} wss://{host}"));
    }
    format!(
        "default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data: blob:; \
         media-src 'self' blob:; worker-src 'self' blob:; font-src 'self'; connect-src {connect}; \
         object-src 'none'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'"
    )
}

/// A `Host` safe to repeat inside the policy: a name or address and a port, nothing that could end
/// the directive. The `Host` check only looks at the name, so the port part is checked here.
fn is_plain_host(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 255
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '[' | ']'))
}

fn security_headers(headers: &mut HeaderMap, host: Option<&str>) {
    if let Ok(policy) = HeaderValue::from_str(&content_security_policy(host)) {
        headers.insert(header::CONTENT_SECURITY_POLICY, policy);
    }
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    // The app's addresses can carry a pairing code (`/link?code=…`); nothing it links to needs them.
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
}

fn serve_asset(asset: &Asset, request_headers: &HeaderMap, host: Option<&str>) -> Response {
    let unchanged = request_headers
        .get_all(header::IF_NONE_MATCH)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .any(|tag| {
            let tag = tag.trim();
            tag == "*" || tag.trim_start_matches("W/") == asset.etag.to_str().unwrap_or_default()
        });
    let mut response = if unchanged {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        let mut response = Response::new(Body::from(asset.body.clone()));
        response.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static(asset.content_type),
        );
        response
    };
    let headers = response.headers_mut();
    headers.insert(header::ETAG, asset.etag.clone());
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static(asset.cache_control),
    );
    security_headers(headers, host);
    response
}

const NOT_INSTALLED_PAGE: &str = "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
<title>Web app not installed</title>\n</head>\n<body>\n\
<h1>The web app isn't installed on this server</h1>\n\
<p>The server is running, and apps can still connect to it. To use it in a browser, put a build of \
the web app in the folder the <code>web.root</code> setting names (or a folder called <code>web</code> \
beside the server program), then restart the server.</p>\n</body>\n</html>\n";

fn not_installed(host: Option<&str>) -> Response {
    let mut response = (
        StatusCode::SERVICE_UNAVAILABLE,
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/html; charset=utf-8"),
            ),
            (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
        ],
        NOT_INSTALLED_PAGE,
    )
        .into_response();
    security_headers(response.headers_mut(), host);
    response
}

/// The router's fallback: anything no API route matched.
pub(crate) async fn fallback(State(state): State<AppState>, request: Request) -> Response {
    let path = request.uri().path();
    if !is_app_request(request.method(), path) || is_suspicious(path) {
        return problem::not_found().await.into_response();
    }
    let headers = request.headers();
    let host = headers.get(header::HOST).and_then(|h| h.to_str().ok());
    let web = &state.web;
    if let Some(asset) = file_key(path).and_then(|key| web.files.get(&key)) {
        return serve_asset(asset, headers, host);
    }
    if !accepts_html(headers) {
        return problem::not_found().await.into_response();
    }
    match web.files.get("index.html") {
        Some(shell) => serve_asset(shell, headers, host),
        None => not_installed(host),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_paths_are_whole_segments() {
        for path in [
            "/api",
            "/api/",
            "/api/v1/nope",
            "/media/x",
            "/.well-known/server",
        ] {
            assert!(is_server_path(path), "{path}");
        }
        for path in [
            "/",
            "/link",
            "/apis",
            "/api-docs",
            "/mediaplayer",
            "/assets/a.js",
        ] {
            assert!(!is_server_path(path), "{path}");
        }
    }

    #[test]
    fn file_keys_refuse_dots_and_bad_encodings() {
        assert_eq!(file_key("/").as_deref(), Some("index.html"));
        assert_eq!(file_key("/assets/a-1.js").as_deref(), Some("assets/a-1.js"));
        assert_eq!(file_key("/a%20b.txt").as_deref(), Some("a b.txt"));
        for bad in [
            "/../secret",
            "/assets/../index.html",
            "/%2e%2e/secret",
            "/%2E%2E%2Fsecret",
            "/.env",
            "/assets/.hidden",
            "/assets//a.js",
            "/assets/",
            "/a%5cb",
            "/a%00b",
            "/a%zz",
            "/%ff",
        ] {
            assert_eq!(file_key(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_policy_names_the_host_only_when_it_is_plain() {
        let policy = content_security_policy(Some("127.0.0.1:8096"));
        assert!(policy.contains("connect-src 'self' ws://127.0.0.1:8096 wss://127.0.0.1:8096;"));
        let policy = content_security_policy(Some("localhost:1;script-src *"));
        assert!(policy.contains("connect-src 'self';"), "{policy}");
        assert!(!policy.contains("script-src *"));
    }
}
