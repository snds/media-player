//! Request-wide behaviour: correlation IDs, the request log and the `Host` check.

use std::time::Instant;

use axum::extract::{ConnectInfo, MatchedPath, Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use tracing::Instrument;

use crate::AppState;
use crate::connection::Peer;
use crate::problem::ApiError;

tokio::task_local! {
    static CORRELATION_ID: String;
}

/// The current request's correlation ID.
pub(crate) fn current_correlation_id() -> String {
    CORRELATION_ID.try_with(Clone::clone).unwrap_or_default()
}

/// Gives each request a correlation ID and logs one line for it.
///
/// The line carries the route pattern, never the real URI, whose query could hold a secret and
/// whose path could name a file. The ID is always ours, so a client can't write into the log.
///
/// A connection accepted through [`crate::connection::Listener`] also gives each request its peer's
/// address, as the rest of the server reads it, and what closes the connection.
pub(crate) async fn request_context(mut request: Request, next: Next) -> Response {
    if let Some(ConnectInfo(peer)) = request.extensions().get::<ConnectInfo<Peer>>().cloned() {
        request.extensions_mut().insert(ConnectInfo(peer.addr()));
        request.extensions_mut().insert(peer.closer());
    }
    let id = format!("req_{}", ulid::Ulid::generate());
    let method = request.method().clone();
    let route = request
        .extensions()
        .get::<MatchedPath>()
        .map_or("unmatched", MatchedPath::as_str)
        .to_string();
    let started = Instant::now();
    let span = tracing::info_span!("request", correlation_id = %id);
    let mut response = CORRELATION_ID
        .scope(id.clone(), next.run(request))
        .instrument(span.clone())
        .await;
    if let Ok(value) = HeaderValue::from_str(&id) {
        response.headers_mut().insert("x-correlation-id", value);
    }
    let _guard = span.enter();
    tracing::info!(
        method = %method,
        route = %route,
        status = response.status().as_u16(),
        latency_ms = started.elapsed().as_millis() as u64,
        "request handled"
    );
    response
}

/// Refuses requests addressed to any name but this computer, which stops a web page using DNS
/// rebinding to reach the server through a visitor's browser (threat model RA-6). When the server
/// can bind beyond loopback, this list has to come from its known names.
pub(crate) async fn require_known_host(request: Request, next: Next) -> Response {
    let host = request
        .headers()
        .get(header::HOST)
        .and_then(|h| h.to_str().ok());
    if host.is_some_and(is_known_host) {
        next.run(request).await
    } else {
        ApiError::new(
            StatusCode::BAD_REQUEST,
            "REQUEST.HOST_NOT_ALLOWED",
            "This server doesn't answer to that address.",
        )
        .into_response()
    }
}

/// Until an owner exists, nothing is open but identifying the server and completing setup (threat
/// model SET-1). Sign-in and pairing stay shut, and nothing else has a token to offer anyway.
pub(crate) async fn require_setup_done(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Response {
    let path = request.uri().path();
    // The web app is open too, so a browser on this computer can load the setup page (SRV-228).
    let open_before_setup = path == "/.well-known/server"
        || path == "/api/v1/openapi.json"
        || path.starts_with("/api/v1/setup/")
        || crate::web_app::is_app_request(request.method(), path);
    if state.setup.has_owner() || open_before_setup {
        next.run(request).await
    } else {
        ApiError::new(
            StatusCode::FORBIDDEN,
            "SETUP.REQUIRED",
            "This server has no owner yet. Finish setup first.",
        )
        .into_response()
    }
}

fn is_known_host(host: &str) -> bool {
    let name = if let Some(rest) = host.strip_prefix('[') {
        rest.split(']').next().map(|inner| format!("[{inner}]"))
    } else {
        host.split(':').next().map(str::to_string)
    };
    name.is_some_and(|n| {
        let n = n.to_ascii_lowercase();
        n == "localhost" || n == "127.0.0.1" || n == "[::1]"
    })
}

#[cfg(test)]
mod tests {
    use super::is_known_host;

    #[test]
    fn host_names() {
        for good in [
            "localhost",
            "localhost:8096",
            "LOCALHOST:1",
            "127.0.0.1:8096",
            "[::1]:8096",
            "[::1]",
        ] {
            assert!(is_known_host(good), "{good}");
        }
        for bad in [
            "evil.example",
            "evil.example:8096",
            "127.0.0.1.evil.example",
            "localhost.evil.example",
            "[::2]:80",
            "",
        ] {
            assert!(!is_known_host(bad), "{bad}");
        }
    }
}
