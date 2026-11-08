//! The HLS and Matroska routes for a session. There are two ways in, and both use the functions here:
//!
//! - `mp-api` mounts them at `/media/sessions/{id}/...`, behind sign-in and a check of who owns the
//!   session (SRV-273). That's the way in for anyone but this crate's own checks.
//! - [`router`] has **no sign-in check**. It's for the examples and tests, on 127.0.0.1. Nothing may
//!   mount it on a socket other people can reach. `mp-api` doesn't nest it either: its handlers check
//!   first, then call these functions. A new route goes in [`Route`], and a test in `mp-api` fails until
//!   it's mounted there too.
//!
//! Dolby Vision sessions (SRV-081) come through the same routes as transcode ones, and so do the
//! Matroska streams, with the rewrite (SRV-264) and without it (SRV-283).
//!
//! **Nothing private goes to a client.** A failure's text can hold FFmpeg's own words, and they can hold
//! a path or a title, so a failure is a status code with no text. The server's log keeps the reason.
//! `{id}/stream/status` says which route failed, and never why.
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
use axum::routing::{MethodRouter, delete, get};
use core_decision::FailedRoute;
use serde::{Deserialize, Serialize};
use tokio_util::io::ReaderStream;

use crate::dv_matroska::{DvMatroskaSession, StreamStatus, StreamStopper};
use crate::session::{ActiveSession, SessionError, SessionManager};

/// Every route a session has. [`router`] is built from this list, and `mp-api` has a test that holds
/// its own routes to it, so a route can't be added to one and not the other.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Route {
    /// `GET {id}/master.m3u8`.
    Master,
    /// `GET {id}/media.m3u8`.
    Media,
    /// `GET {id}/init.mp4`.
    Init,
    /// `GET {id}/seg/NNNNN.m4s`.
    Segment,
    /// `GET {id}/stream.mkv`.
    Stream,
    /// `GET {id}/stream/status`.
    StreamStatus,
    /// `DELETE {id}`.
    Stop,
}

impl Route {
    /// Every route.
    pub const ALL: [Route; 7] = [
        Route::Master,
        Route::Media,
        Route::Init,
        Route::Segment,
        Route::Stream,
        Route::StreamStatus,
        Route::Stop,
    ];

    /// Its method. A `GET` here answers `HEAD` too.
    pub fn method(self) -> Method {
        match self {
            Route::Stop => Method::DELETE,
            _ => Method::GET,
        }
    }

    /// Its path in [`router`].
    pub fn path(self) -> &'static str {
        match self {
            Route::Master => "/{id}/master.m3u8",
            Route::Media => "/{id}/media.m3u8",
            Route::Init => "/{id}/init.mp4",
            Route::Segment => "/{id}/seg/{file}",
            Route::Stream => "/{id}/stream.mkv",
            Route::StreamStatus => "/{id}/stream/status",
            Route::Stop => "/{id}",
        }
    }

    fn handler(self) -> MethodRouter<Arc<SessionManager>> {
        match self {
            Route::Master => get(open_master),
            Route::Media => get(open_media),
            Route::Init => get(open_init),
            Route::Segment => get(open_segment),
            Route::Stream => get(open_stream),
            Route::StreamStatus => get(open_stream_status),
            Route::Stop => delete(open_stop),
        }
    }
}

/// All of [`Route`], with **no sign-in check**, for the examples and tests. See the top of this file.
pub fn router(manager: Arc<SessionManager>) -> Router {
    let mut router = Router::new();
    for route in Route::ALL {
        router = router.route(route.path(), route.handler());
    }
    router.with_state(manager)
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
        | SessionError::RemuxFailed(_)
        | SessionError::Stream(_)
        | SessionError::Index(_)
        | SessionError::Plan(_)
        | SessionError::Io(_) => StatusCode::INTERNAL_SERVER_ERROR,
    };
    if status.is_server_error() {
        // The log's filter takes out paths. The client gets the status and nothing else.
        tracing::warn!(status = status.as_u16(), error = %e, "a session failed a request");
    }
    status.into_response()
}

/// The master playlist.
pub async fn master(m: &SessionManager, id: &str) -> Response {
    let Some(s) = m.get(id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match s.master_playlist().await {
        Ok(text) => ([(header::CONTENT_TYPE, PLAYLIST)], text).into_response(),
        Err(e) => failed(&e),
    }
}

/// The media playlist.
pub fn media(m: &SessionManager, id: &str) -> Response {
    match m.get(id).and_then(|s| s.media_playlist()) {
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

/// The init segment.
pub async fn init(m: &SessionManager, id: &str) -> Response {
    let Some(s) = m.get(id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    send_file(s.init_segment().await).await
}

/// One segment, by its file name in the playlist. Anything but `NNNNN.m4s` doesn't exist.
pub async fn segment(m: &SessionManager, id: &str, file: &str) -> Response {
    let Some(s) = m.get(id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(n) = file.strip_suffix(".m4s").and_then(|n| n.parse().ok()) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    // The segment cache may delete it between being found and being read (SRV-078). Asking again makes
    // it again.
    for _ in 0..SEGMENT_TRIES {
        let path = match s.segment(n).await {
            Ok(p) => p,
            Err(e) => return failed(&e),
        };
        match tokio::fs::read(path).await {
            Ok(bytes) => return ([(header::CONTENT_TYPE, VIDEO)], bytes).into_response(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        }
    }
    tracing::warn!(
        segment = n,
        "a segment kept being deleted before it could be sent"
    );
    StatusCode::INTERNAL_SERVER_ERROR.into_response()
}

/// How many times a segment is asked for before giving up, if it keeps going before it's read.
const SEGMENT_TRIES: usize = 3;

fn matroska_session(m: &SessionManager, id: &str) -> Option<Arc<DvMatroskaSession>> {
    match m.get(id) {
        Some(ActiveSession::DolbyVisionMatroska(s) | ActiveSession::PlainMatroska(s)) => Some(s),
        _ => None,
    }
}

/// A `Range` a stream can honour: none, or from the very start.
fn range_is_the_whole_stream(headers: &HeaderMap) -> bool {
    headers
        .get(header::RANGE)
        .is_none_or(|range| range.as_bytes().eq_ignore_ascii_case(b"bytes=0-"))
}

/// What a request for the stream asked.
pub struct StreamRequest {
    /// `start_ms` from the query. With none, the session's own start.
    pub start_ms: Option<u64>,
    /// `GET` or `HEAD`.
    pub method: Method,
    /// The request's HTTP version.
    pub version: Version,
    /// The request's headers. Only `Range` is read.
    pub headers: HeaderMap,
}

/// The Matroska stream. When a stream started, it comes with what stops that stream from outside, so
/// the caller can cut it off later. `mp-api` does that when a device is signed out mid-film.
pub async fn stream(
    m: &SessionManager,
    id: &str,
    request: &StreamRequest,
) -> (Response, Option<StreamStopper>) {
    let Some(s) = matroska_session(m, id) else {
        return (StatusCode::NOT_FOUND.into_response(), None);
    };
    if request.version < Version::HTTP_11 {
        return (StatusCode::HTTP_VERSION_NOT_SUPPORTED.into_response(), None);
    }
    let common = [
        (header::CONTENT_TYPE, MATROSKA),
        (header::ACCEPT_RANGES, "none"),
        (header::CACHE_CONTROL, "no-store"),
    ];
    if !range_is_the_whole_stream(&request.headers) {
        let refused = (StatusCode::RANGE_NOT_SATISFIABLE, [common[1].clone()]).into_response();
        return (refused, None);
    }
    if request.method == Method::HEAD {
        return ((common, ()).into_response(), None);
    }
    match s
        .stream(request.start_ms.unwrap_or(s.default_start_ms()))
        .await
    {
        Ok(live) => {
            let start = live.first_picture_ms().to_string();
            let stopper = live.stopper();
            let response = (
                common,
                [(START_HEADER, start)],
                Body::from_stream(ReaderStream::with_capacity(live, STREAM_READ_BYTES)),
            )
                .into_response();
            (response, Some(stopper))
        }
        Err(SessionError::Stream(_)) => {
            let body = Json(ClientStatus::from(s.status()));
            (
                (StatusCode::INTERNAL_SERVER_ERROR, body).into_response(),
                None,
            )
        }
        Err(e) => (failed(&e), None),
    }
}

/// [`StreamStatus`], as a client may see it. The route is what its decision engine needs. The reason
/// stays in the log, because it can hold FFmpeg's own words.
#[derive(Clone, Debug, Serialize)]
pub struct ClientStatus {
    /// A run is going.
    pub running: bool,
    /// The latest stream reached the film's end and was all handed over.
    pub ended_whole: bool,
    /// Frames converted in the latest stream.
    pub frames: u64,
    /// Sound blocks copied in the latest stream.
    pub sound_blocks: u64,
    /// RASL frames left out at its start, by DR-60's rule.
    pub rasl_left_out: u64,
    /// The latest show time of any frame it has handed over.
    pub latest_frame_ms: Option<i64>,
    /// Bytes handed to the buffer, in the latest stream.
    pub bytes: u64,
    /// Which route failed, if it failed.
    pub failure: Option<ClientFailure>,
}

/// The part of a stream's failure a client may see.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct ClientFailure {
    /// The route to put in `UserChoice::excluded_routes`.
    pub route: FailedRoute,
}

impl From<StreamStatus> for ClientStatus {
    fn from(s: StreamStatus) -> ClientStatus {
        ClientStatus {
            running: s.running,
            ended_whole: s.ended_whole,
            frames: s.frames,
            sound_blocks: s.sound_blocks,
            rasl_left_out: s.rasl_left_out,
            latest_frame_ms: s.latest_frame_ms,
            bytes: s.bytes,
            failure: s.failure.map(|f| ClientFailure { route: f.route }),
        }
    }
}

/// How the session's latest stream stands.
pub fn stream_status(m: &SessionManager, id: &str) -> Response {
    match matroska_session(m, id) {
        Some(s) => Json(ClientStatus::from(s.status())).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// Stops a session and forgets it. `false` means there was none.
pub async fn stop(m: &SessionManager, id: &str) -> Result<bool, SessionError> {
    m.stop(id).await
}

// What follows is the router with no sign-in check, on top of the functions above.

#[derive(Deserialize)]
struct StreamQuery {
    start_ms: Option<u64>,
}

async fn open_master(State(m): State<Arc<SessionManager>>, Path(id): Path<String>) -> Response {
    master(&m, &id).await
}

async fn open_media(State(m): State<Arc<SessionManager>>, Path(id): Path<String>) -> Response {
    media(&m, &id)
}

async fn open_init(State(m): State<Arc<SessionManager>>, Path(id): Path<String>) -> Response {
    init(&m, &id).await
}

async fn open_segment(
    State(m): State<Arc<SessionManager>>,
    Path((id, file)): Path<(String, String)>,
) -> Response {
    segment(&m, &id, &file).await
}

async fn open_stream(
    State(m): State<Arc<SessionManager>>,
    Path(id): Path<String>,
    Query(query): Query<StreamQuery>,
    method: Method,
    version: Version,
    headers: HeaderMap,
) -> Response {
    let request = StreamRequest {
        start_ms: query.start_ms,
        method,
        version,
        headers,
    };
    stream(&m, &id, &request).await.0
}

async fn open_stream_status(
    State(m): State<Arc<SessionManager>>,
    Path(id): Path<String>,
) -> Response {
    stream_status(&m, &id)
}

async fn open_stop(State(m): State<Arc<SessionManager>>, Path(id): Path<String>) -> Response {
    match stop(&m, &id).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => StatusCode::NOT_FOUND.into_response(),
        Err(e) => failed(&e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dv_matroska::StreamFailure;

    /// `Route::ALL` is the whole router only while nothing adds a route another way.
    #[test]
    fn the_router_has_only_the_listed_routes() {
        let source = include_str!("http.rs");
        let code = source.split("#[cfg(test)]").next().unwrap();
        assert_eq!(code.matches(".route(").count(), 1);
    }

    #[tokio::test]
    async fn a_failure_is_a_status_with_no_words() {
        let words = "said by FFmpeg: /films/Secret Title (2026).mkv";
        for (e, status) in [
            (
                SessionError::Failed(words.into()),
                StatusCode::INTERNAL_SERVER_ERROR,
            ),
            (
                SessionError::DvFailed(words.into()),
                StatusCode::INTERNAL_SERVER_ERROR,
            ),
            (
                SessionError::Index(words.into()),
                StatusCode::INTERNAL_SERVER_ERROR,
            ),
            (
                SessionError::Io(std::io::Error::other(words)),
                StatusCode::INTERNAL_SERVER_ERROR,
            ),
            (SessionError::TimedOut, StatusCode::GATEWAY_TIMEOUT),
            (SessionError::Superseded, StatusCode::CONFLICT),
            (SessionError::NoSuchSegment(9), StatusCode::NOT_FOUND),
        ] {
            let response = failed(&e);
            assert_eq!(response.status(), status, "{e}");
            let body = axum::body::to_bytes(response.into_body(), 1024)
                .await
                .unwrap();
            assert!(body.is_empty(), "{e} sent {body:?}");
        }
    }

    #[test]
    fn a_client_sees_the_route_and_never_the_reason() {
        let status = StreamStatus {
            running: false,
            ended_whole: false,
            frames: 1,
            sound_blocks: 2,
            rasl_left_out: 0,
            latest_frame_ms: None,
            bytes: 3,
            failure: Some(StreamFailure {
                route: FailedRoute::DvRewrite,
                why: "/films/Secret Title (2026).mkv".into(),
            }),
        };
        let text = serde_json::to_string(&ClientStatus::from(status)).unwrap();
        assert!(text.contains("DvRewrite"), "{text}");
        assert!(!text.contains("Secret") && !text.contains("why"), "{text}");
    }
}
