//! The HLS routes for a session. **No sign-in check here**, so nothing may mount this on a socket
//! other people can reach until it's behind the API's auth. Today only the example and tests use it,
//! on 127.0.0.1. Moving it into `mp-api` with auth and OpenAPI entries is SRV-273. Dolby Vision sessions
//! (SRV-081) come through the same routes, so they're exactly as reachable as transcode ones, and so
//! does the Matroska stream (SRV-264).
//!
//! `GET {id}/stream.mkv?start_ms=N` is that stream. Its length isn't known, so it goes chunked, and it
//! only ends with the final chunk if the film was sent whole. Anything else cuts the connection, which a
//! player sees as an incomplete response. What it does with the rest of HTTP, and why:
//!
//! - `Accept-Ranges: none`, because there are no stable byte offsets. The stream is made as it's sent.
//! - `Range: bytes=0-` is the same as no `Range`, a plain 200. FFmpeg-based players send it first.
//! - Any other `Range` is 416. Ignoring it would answer a player resuming partway with the film's start.
//! - `HEAD` answers with the same headers and starts nothing, because it'd be a process for no bytes.
//! - HTTP/1.0 is refused with 505. It has no chunks, so a stream that fails would look like one that ended.
//! - A failure before the first frame is 500, with the same JSON as `{id}/stream/status`.

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, Method, StatusCode, Version, header};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{delete, get};
use serde::Deserialize;
use tokio_util::io::ReaderStream;

use crate::dv_matroska::DvMatroskaSession;
use crate::session::{ActiveSession, SessionError, SessionManager};

/// `master.m3u8`, `media.m3u8`, `init.mp4` and `seg/NNNNN.m4s` under a session's name for HLS,
/// `stream.mkv` and `stream/status` for a Matroska stream, and `DELETE` on the name to stop it.
pub fn router(manager: Arc<SessionManager>) -> Router {
    Router::new()
        .route("/{id}/master.m3u8", get(master))
        .route("/{id}/media.m3u8", get(media))
        .route("/{id}/init.mp4", get(init))
        .route("/{id}/seg/{file}", get(segment))
        .route("/{id}/stream.mkv", get(stream))
        .route("/{id}/stream/status", get(stream_status))
        .route("/{id}", delete(stop))
        .with_state(manager)
}

const PLAYLIST: &str = "application/vnd.apple.mpegurl";
const VIDEO: &str = "video/mp4";
const MATROSKA: &str = "video/x-matroska";
/// When the first picture shows, on the film's own clock.
const START_HEADER: &str = "x-stream-start-ms";
/// What each read from the stream's buffer holds at most, on its way to the socket.
const STREAM_READ_BYTES: usize = 256 * 1024;

fn failed(e: &SessionError) -> Response {
    let status = match e {
        SessionError::NoSuchSegment(_) | SessionError::Stopped | SessionError::OtherRoute => {
            StatusCode::NOT_FOUND
        }
        SessionError::TimedOut => StatusCode::GATEWAY_TIMEOUT,
        SessionError::Superseded => StatusCode::CONFLICT,
        SessionError::Failed(_)
        | SessionError::DvFailed(_)
        | SessionError::Stream(_)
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
    match m.get(&id).and_then(|s| s.media_playlist()) {
        Some(text) => ([(header::CONTENT_TYPE, PLAYLIST)], text).into_response(),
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

#[derive(Deserialize)]
struct StreamQuery {
    start_ms: Option<u64>,
}

fn matroska_session(m: &SessionManager, id: &str) -> Option<Arc<DvMatroskaSession>> {
    match m.get(id) {
        Some(ActiveSession::DolbyVisionMatroska(s)) => Some(s),
        _ => None,
    }
}

/// A `Range` a stream can honour: none, or from the very start.
fn range_is_the_whole_stream(headers: &HeaderMap) -> bool {
    headers
        .get(header::RANGE)
        .is_none_or(|range| range.as_bytes().eq_ignore_ascii_case(b"bytes=0-"))
}

async fn stream(
    State(m): State<Arc<SessionManager>>,
    Path(id): Path<String>,
    Query(query): Query<StreamQuery>,
    method: Method,
    version: Version,
    headers: HeaderMap,
) -> Response {
    let Some(s) = matroska_session(&m, &id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if version < Version::HTTP_11 {
        return StatusCode::HTTP_VERSION_NOT_SUPPORTED.into_response();
    }
    let common = [
        (header::CONTENT_TYPE, MATROSKA),
        (header::ACCEPT_RANGES, "none"),
        (header::CACHE_CONTROL, "no-store"),
    ];
    if !range_is_the_whole_stream(&headers) {
        return (StatusCode::RANGE_NOT_SATISFIABLE, [common[1].clone()]).into_response();
    }
    if method == Method::HEAD {
        return (common, ()).into_response();
    }
    match s
        .stream(query.start_ms.unwrap_or(s.default_start_ms()))
        .await
    {
        Ok(live) => {
            let start = live.first_picture_ms().to_string();
            (
                common,
                [(START_HEADER, start)],
                Body::from_stream(ReaderStream::with_capacity(live, STREAM_READ_BYTES)),
            )
                .into_response()
        }
        Err(SessionError::Stream(_)) => {
            (StatusCode::INTERNAL_SERVER_ERROR, Json(s.status())).into_response()
        }
        Err(e) => failed(&e),
    }
}

async fn stream_status(State(m): State<Arc<SessionManager>>, Path(id): Path<String>) -> Response {
    match matroska_session(&m, &id) {
        Some(s) => Json(s.status()).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn stop(State(m): State<Arc<SessionManager>>, Path(id): Path<String>) -> Response {
    match m.stop(&id).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => StatusCode::NOT_FOUND.into_response(),
        Err(e) => failed(&e),
    }
}
