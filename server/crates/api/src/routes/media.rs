//! What a player fetches for its own session (SRV-273), and stopping a session.
//!
//! The media routes live at `/media/sessions/{id}/...`, outside the API's prefix, because signed URLs
//! (SRV-223) will one day be allowed there and nowhere else (style guide sections 2, 8 and 10). They
//! take the same bearer token as everything else for now. No token in a URL works here yet.
//!
//! Each handler checks first and only then calls `mp_transcode::http`:
//!
//! - **Signing in.** A missing, bad, expired or revoked token gets the normal problem document, because
//!   the app's own network layer has to read `fix: refresh`.
//! - **Whose it is.** See [`crate::playback`]. Someone else's session answers just as a missing one does.
//! - **After that, plain status codes.** Players can't read problem documents (style guide section 10).
//!
//! Every `GET` here answers `HEAD` too, with the same checks. axum does that, and `tests/security.rs`
//! walks it. OpenAPI lists only the `GET`, because the two would need one operation ID each for the
//! same thing.
//!
//! **A stream can't outlive its sign-out.** `stream.mkv` is one request that can run for hours, so a
//! check at its start isn't enough. While it runs, [`watch_stream`] asks every 30 seconds whether the
//! device is still signed in and the account still enabled, and cuts the stream as an incomplete
//! response if not. The access token running out doesn't cut it, because a running request has no way
//! to refresh. A client that has stopped reading has its reader stopped at once, and it finds out when
//! it reads again, after what the socket already holds. The socket itself stays open until then, since
//! nothing here can close it from outside.

use std::time::Duration;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, Method, StatusCode, Version};
use axum::response::{IntoResponse, Response};
use mp_auth::Auth;
use mp_transcode::{StreamStopper, http};
use serde::Deserialize;
use utoipa::ToSchema;

use crate::AppState;
use crate::authn::Signed;
use crate::problem::{ApiError, Problem};

/// Checks that went wrong this many times in a row count as a sign-out, which keeps SRV-035's 60 seconds
/// true when the database can't answer.
const FAILED_CHECKS_ALLOWED: u32 = 1;

fn no_such_session() -> Response {
    StatusCode::NOT_FOUND.into_response()
}

/// Get a session's master playlist.
///
/// Waits for the first segment, because the playlist's codecs come from what was really written. Its
/// URIs are relative, so a player stays under this session's path.
#[utoipa::path(
    get,
    path = "/media/sessions/{session_id}/master.m3u8",
    operation_id = "get_media_master_playlist",
    tag = "media",
    security(("access_token" = [])),
    params(("session_id" = String, Path, description = "The session")),
    responses(
        (status = 200, description = "The playlist", body = String, content_type = "application/vnd.apple.mpegurl"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "This profile has no such session. No body"),
        (status = 500, description = "The session failed. No body"),
        (status = 504, description = "The first segment took too long. No body"),
    )
)]
pub(crate) async fn get_media_master_playlist(
    Signed(caller): Signed,
    State(state): State<AppState>,
    Path(session_id): Path<String>,
) -> Response {
    match state.playback.reachable_by(&session_id, &caller) {
        Some(manager) => http::master(&manager, &session_id).await,
        None => no_such_session(),
    }
}

/// Get a session's media playlist.
///
/// The whole film is listed from its length, before it's made. URIs are relative.
#[utoipa::path(
    get,
    path = "/media/sessions/{session_id}/media.m3u8",
    operation_id = "get_media_playlist",
    tag = "media",
    security(("access_token" = [])),
    params(("session_id" = String, Path, description = "The session")),
    responses(
        (status = 200, description = "The playlist", body = String, content_type = "application/vnd.apple.mpegurl"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "This profile has no such session. No body"),
    )
)]
pub(crate) async fn get_media_playlist(
    Signed(caller): Signed,
    State(state): State<AppState>,
    Path(session_id): Path<String>,
) -> Response {
    match state.playback.reachable_by(&session_id, &caller) {
        Some(manager) => http::media(&manager, &session_id),
        None => no_such_session(),
    }
}

/// Get a session's init segment.
///
/// Waits for it to be made, like the first segment.
#[utoipa::path(
    get,
    path = "/media/sessions/{session_id}/init.mp4",
    operation_id = "get_media_init_segment",
    tag = "media",
    security(("access_token" = [])),
    params(("session_id" = String, Path, description = "The session")),
    responses(
        (status = 200, description = "The init segment", body = String, content_type = "video/mp4"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "This profile has no such session. No body"),
        (status = 500, description = "The session failed. No body"),
        (status = 504, description = "It took too long. No body"),
    )
)]
pub(crate) async fn get_media_init_segment(
    Signed(caller): Signed,
    State(state): State<AppState>,
    Path(session_id): Path<String>,
) -> Response {
    match state.playback.reachable_by(&session_id, &caller) {
        Some(manager) => http::init(&manager, &session_id).await,
        None => no_such_session(),
    }
}

/// Get one segment.
///
/// Waits for it to be made. Asking far from where the session is making them is a seek.
#[utoipa::path(
    get,
    path = "/media/sessions/{session_id}/seg/{file}",
    operation_id = "get_media_segment",
    tag = "media",
    security(("access_token" = [])),
    params(
        ("session_id" = String, Path, description = "The session"),
        ("file" = String, Path, description = "The name in the playlist, such as `00012.m4s`"),
    ),
    responses(
        (status = 200, description = "The segment", body = String, content_type = "video/mp4"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "This profile has no such session, or the film has no such segment. No body"),
        (status = 500, description = "The session failed. No body"),
        (status = 504, description = "It took too long. No body"),
    )
)]
pub(crate) async fn get_media_segment(
    Signed(caller): Signed,
    State(state): State<AppState>,
    Path((session_id, file)): Path<(String, String)>,
) -> Response {
    match state.playback.reachable_by(&session_id, &caller) {
        Some(manager) => http::segment(&manager, &session_id, &file).await,
        None => no_such_session(),
    }
}

/// Where a stream starts.
#[derive(Debug, Deserialize)]
pub(crate) struct StreamQuery {
    start_ms: Option<u64>,
}

/// Get a session's film as one Matroska stream.
///
/// Its length isn't known, so it's chunked, and only ends with the final chunk if the film was sent
/// whole. Anything else, signing out included, cuts the connection, which a player sees as an incomplete
/// response. `Range: bytes=0-` is the same as no `Range`. `HEAD` gives the same headers and starts
/// nothing.
#[utoipa::path(
    get,
    path = "/media/sessions/{session_id}/stream.mkv",
    operation_id = "get_media_stream",
    tag = "media",
    security(("access_token" = [])),
    params(
        ("session_id" = String, Path, description = "The session"),
        ("start_ms" = Option<u64>, Query, description = "Start at the keyframe at or before this time. With none, the session's own start"),
    ),
    responses(
        (status = 200, description = "The stream", body = String, content_type = "video/x-matroska",
            headers(("x-stream-start-ms" = i64, description = "When the first picture shows, on the film's own clock"))),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "This profile has no such stream. No body"),
        (status = 409, description = "A newer request on this session took over. No body"),
        (status = 416, description = "A `Range` other than the whole stream. It has no stable byte offsets. No body"),
        (status = 500, description = "It failed before the first frame", body = MediaStreamStatus),
        (status = 504, description = "The first frame took too long. No body"),
        (status = 505, description = "HTTP/1.0 has no chunks, so a stream that failed would look like one that ended. No body"),
    )
)]
pub(crate) async fn get_media_stream(
    Signed(caller): Signed,
    State(state): State<AppState>,
    Path(session_id): Path<String>,
    Query(query): Query<StreamQuery>,
    method: Method,
    version: Version,
    headers: HeaderMap,
) -> Response {
    let Some(manager) = state.playback.reachable_by(&session_id, &caller) else {
        return no_such_session();
    };
    let request = http::StreamRequest {
        start_ms: query.start_ms,
        method,
        version,
        headers,
    };
    let (response, stopper) = http::stream(&manager, &session_id, &request).await;
    if let Some(stopper) = stopper {
        tokio::spawn(watch_stream(
            state.auth.clone(),
            caller.device_id,
            state.playback.stream_recheck(),
            stopper,
        ));
    }
    response
}

/// Cuts a running stream when its device is signed out or its account disabled. It ends with the stream.
///
/// A check that fails says nothing either way, so one is let go, and the next in a row cuts the stream.
async fn watch_stream(auth: Auth, device_id: String, every: Duration, stream: StreamStopper) {
    let mut failed_checks = 0;
    loop {
        tokio::select! {
            () = stream.stopped() => return,
            () = tokio::time::sleep(every) => {}
        }
        match auth.device_is_signed_in(&device_id).await {
            Ok(true) => failed_checks = 0,
            Ok(false) => {
                tracing::info!("a stream was cut, because its device was signed out");
                stream.stop();
                return;
            }
            Err(error) => {
                failed_checks += 1;
                tracing::warn!(%error, "couldn't check that a stream's device is still signed in");
                if failed_checks > FAILED_CHECKS_ALLOWED {
                    stream.stop();
                    return;
                }
            }
        }
    }
}

/// How a session's latest stream stands. This only describes it: `mp_transcode::http::ClientStatus`
/// writes it, and a test in `tests/media.rs` holds the two together.
#[allow(dead_code)]
#[derive(Debug, ToSchema)]
#[schema(example = json!({
    "running": true,
    "ended_whole": false,
    "frames": 1200,
    "sound_blocks": 60000,
    "rasl_left_out": 0,
    "latest_frame_ms": 50050,
    "bytes": 83886080,
    "failure": null
}))]
pub(crate) struct MediaStreamStatus {
    /// A stream is going.
    pub running: bool,
    /// The latest stream reached the film's end and was all handed over.
    pub ended_whole: bool,
    /// Frames converted in the latest stream.
    pub frames: u64,
    /// Sound blocks copied in the latest stream.
    pub sound_blocks: u64,
    /// Frames left out at its start, because they can't be decoded from there.
    pub rasl_left_out: u64,
    /// The latest show time of any frame it has handed over.
    pub latest_frame_ms: Option<i64>,
    /// Bytes it has sent on.
    pub bytes: u64,
    /// Which way of playing failed, if it failed.
    pub failure: Option<MediaStreamFailure>,
}

/// Which way of playing a stream failed on. The reason stays in the server's log.
#[allow(dead_code)]
#[derive(Debug, ToSchema)]
#[schema(example = json!({"route": "DvRewrite"}))]
pub(crate) struct MediaStreamFailure {
    /// The route to leave out next time, in the form the shared decision engine reads.
    pub route: serde_json::Value,
}

/// Get how a session's latest stream stands.
///
/// If it failed, this says which way of playing failed, and not why. The reason stays in the log.
#[utoipa::path(
    get,
    path = "/media/sessions/{session_id}/stream/status",
    operation_id = "get_media_stream_status",
    tag = "media",
    security(("access_token" = [])),
    params(("session_id" = String, Path, description = "The session")),
    responses(
        (status = 200, description = "How it stands", body = MediaStreamStatus),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "This profile has no such stream. No body"),
    )
)]
pub(crate) async fn get_media_stream_status(
    Signed(caller): Signed,
    State(state): State<AppState>,
    Path(session_id): Path<String>,
) -> Response {
    match state.playback.reachable_by(&session_id, &caller) {
        Some(manager) => http::stream_status(&manager, &session_id),
        None => no_such_session(),
    }
}

fn session_not_found() -> ApiError {
    ApiError::new(
        StatusCode::NOT_FOUND,
        "PLAYBACK.SESSION_NOT_FOUND",
        "That playback session doesn't exist.",
    )
}

/// Stop a playback session.
///
/// Stops its FFmpeg, deletes what it made, and cuts any stream it's sending. Only the account and
/// profile it belongs to can do this. No role has a permission that covers other people's playback yet.
#[utoipa::path(
    delete,
    path = "/api/v1/playback/sessions/{session_id}",
    operation_id = "stop_playback_session",
    tag = "playback",
    security(("access_token" = [])),
    params(("session_id" = String, Path, description = "The session")),
    responses(
        (status = 204, description = "Stopped"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "This profile has no such session", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn stop_playback_session(
    Signed(caller): Signed,
    State(state): State<AppState>,
    Path(session_id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let manager = state
        .playback
        .reachable_by(&session_id, &caller)
        .ok_or_else(session_not_found)?;
    let stopped = http::stop(&manager, &session_id).await;
    state.playback.forget_gone();
    match stopped {
        Ok(true) => Ok(StatusCode::NO_CONTENT),
        Ok(false) => Err(session_not_found()),
        Err(error) => {
            tracing::error!(%error, "a session didn't stop cleanly");
            Err(ApiError::internal())
        }
    }
}
