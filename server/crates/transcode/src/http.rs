//! The HLS routes for a session. **No sign-in check here**, so nothing may mount this on a socket
//! other people can reach until it's behind the API's auth. Today only the example and tests use it,
//! on 127.0.0.1. Moving it into `mp-api` with auth and OpenAPI entries is SRV-273. Dolby Vision sessions
//! (SRV-081) come through the same routes, so they're exactly as reachable as transcode ones.

use std::sync::Arc;

use axum::Router;
use axum::extract::{Path, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get};

use crate::session::{SessionError, SessionManager};

/// `master.m3u8`, `media.m3u8`, `init.mp4` and `seg/NNNNN.m4s` under a session's name, and `DELETE`
/// on the name to stop it.
pub fn router(manager: Arc<SessionManager>) -> Router {
    Router::new()
        .route("/{id}/master.m3u8", get(master))
        .route("/{id}/media.m3u8", get(media))
        .route("/{id}/init.mp4", get(init))
        .route("/{id}/seg/{file}", get(segment))
        .route("/{id}", delete(stop))
        .with_state(manager)
}

const PLAYLIST: &str = "application/vnd.apple.mpegurl";
const VIDEO: &str = "video/mp4";

fn failed(e: &SessionError) -> Response {
    let status = match e {
        SessionError::NoSuchSegment(_) | SessionError::Stopped => StatusCode::NOT_FOUND,
        SessionError::TimedOut => StatusCode::GATEWAY_TIMEOUT,
        SessionError::Failed(_)
        | SessionError::DvFailed(_)
        | SessionError::Index(_)
        | SessionError::Plan(_)
        | SessionError::Io(_) => StatusCode::INTERNAL_SERVER_ERROR,
    };
    (status, e.to_string()).into_response()
}

async fn master(State(m): State<Arc<SessionManager>>, Path(id): Path<String>) -> Response {
    let Some(s) = m.get(&id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match s.master_playlist().await {
        Ok(text) => ([(header::CONTENT_TYPE, PLAYLIST)], text).into_response(),
        Err(e) => failed(&e),
    }
}

async fn media(State(m): State<Arc<SessionManager>>, Path(id): Path<String>) -> Response {
    match m.get(&id) {
        Some(s) => ([(header::CONTENT_TYPE, PLAYLIST)], s.media_playlist()).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn send_file(path: Result<std::path::PathBuf, SessionError>) -> Response {
    let path = match path {
        Ok(p) => p,
        Err(e) => return failed(&e),
    };
    match tokio::fs::read(path).await {
        Ok(bytes) => ([(header::CONTENT_TYPE, VIDEO)], bytes).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn init(State(m): State<Arc<SessionManager>>, Path(id): Path<String>) -> Response {
    let Some(s) = m.get(&id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    send_file(s.init_segment().await).await
}

async fn segment(
    State(m): State<Arc<SessionManager>>,
    Path((id, file)): Path<(String, String)>,
) -> Response {
    let Some(s) = m.get(&id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(n) = file.strip_suffix(".m4s").and_then(|n| n.parse().ok()) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    send_file(s.segment(n).await).await
}

async fn stop(State(m): State<Arc<SessionManager>>, Path(id): Path<String>) -> Response {
    match m.stop(&id).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => StatusCode::NOT_FOUND.into_response(),
        Err(e) => failed(&e),
    }
}
