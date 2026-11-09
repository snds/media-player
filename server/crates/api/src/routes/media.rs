//! What a player fetches: its own session's output (SRV-273), the original file (SRV-076), and stopping a
//! session.
//!
//! The media routes live at `/media/...`, outside the API's prefix, because signed links are allowed there
//! and nowhere else (style guide sections 2, 8 and 10). Each `GET` takes the same bearer token as everything
//! else, or a signed media link in `?sig=` (SRV-223, `mp_auth::media_links`), for a player that can't send
//! a header, such as an AirPlay or Cast receiver. A bearer token in a URL never works, here or anywhere.
//!
//! **A link names a device, not a permission.** That device is looked up afresh on each request, so a
//! request with a link gets just what that device's token would: the same owner check, the same library
//! check, and refused at once once the device is signed out or its account disabled. A running stream is
//! cut by the same watch as below. A link stops working when it runs out (`MEDIA_LINK_LIFE_MS`, 4 hours),
//! but that's checked as a request starts, as with a token, so a stream already running isn't cut then.
//! A playlist fetched with a link lists everything with the same link, never a longer one.
//!
//! **What a session plays is checked on every request** (SRV-291). Each request on a session, and each
//! download, looks again at whether the caller may reach the file: its library, and its rating under the
//! profile's `rating_ceiling_age`. A file above the ceiling, one whose rating isn't known, and one that
//! belongs to no item are out of reach for a profile with a ceiling, and each answers 404, just like a
//! session or file that doesn't exist. So lowering a ceiling, or taking a library away, ends what a
//! player can fetch from its next request, and a long read or `stream.mkv` within 30 seconds, by the
//! watch below. The session's FFmpeg isn't stopped at once: nobody can fetch from it, and it goes when
//! it's idle.
//!
//! Each handler checks first and only then calls `mp_transcode::http`:
//!
//! - **Signing in.** A missing, bad, expired or revoked token or link gets the normal problem document,
//!   because the app's own network layer has to read `fix: refresh`.
//! - **Whose it is.** See [`crate::playback`]. Someone else's session answers just as a missing one does.
//! - **After that, plain status codes.** Players can't read problem documents (style guide section 10).
//!
//! Every `GET` here answers `HEAD` too, with the same checks. axum does that, and `tests/security.rs`
//! walks it. OpenAPI lists only the `GET`, because the two would need one operation ID each for the
//! same thing.
//!
//! **A stream can't outlive its sign-out.** `stream.mkv` is one request that can run for hours, so a
//! check at its start isn't enough. While it runs, [`watch_stream`] asks every 30 seconds whether the
//! device is still signed in, the account still enabled, and the file still in the profile's reach, and
//! cuts the stream as an incomplete response if not. A profile outside its time windows reaches no file
//! (SRV-037), so a window that ends, or is changed, cuts it the same way, and every other route of the
//! session answers 404 from the next request. The access token running out doesn't cut it, because a running request has no way
//! to refresh. A cut also closes the connection (SRV-287, [`crate::connection`]), so a client that has
//! stopped reading loses its reader and its socket at once, and finds only what the socket already held
//! when it reads again. A stream that was sent whole leaves its connection open.
//!
//! **The original file** comes two ways, and both answer ranges themselves (SRV-290):
//!
//! - **Direct play**, `/media/sessions/{session_id}/file`, is a route of a direct-play session like any
//!   other: only the session's own account and profile reach it, and its signed link is the session's.
//!   So every read is one the profile's stream count already holds, because a session is only started
//!   inside that count. Seeking is only more range requests on the same session. Each read hangs off the
//!   session, so when it ends, because the device started another, it was stopped, or it went idle, a
//!   read still going is cut. Library access is checked again on every request.
//! - **Download**, `/media/files/{file_id}`, is for a profile whose limits allow downloads
//!   (`can_download`). Anyone else who can reach the file gets 403. It takes only the bearer token, since a
//!   download is the app's, never a receiver's. It isn't counted against the profile's streams, on
//!   purpose: a person who may save the whole film can play the saved copy uncounted anyway, so counting
//!   the transfer would hold nothing back. Download jobs and their own limits are SRV-160.
//!
//! **What `can_download` can't do.** Direct play hands a player the original bytes, and the server can't
//! tell a player keeping them from one playing them. So a profile without the right can still direct-play,
//! and a client written to keep what it reads could keep the film. What the right does hold: no route
//! sends such a profile the file outside a counted session on one device, and that session's reads end
//! with it. Taking direct play away from these profiles would mean converting every film for them, which
//! costs the server far more than it protects. Content protection is out of scope (threat model section 1).
//!
//! What both do with HTTP, and why:
//!
//! - One range: 206, with `Content-Range`. `bytes=-N` is the last N bytes. A range past the end is cut to
//!   the end. One that starts past the end is 416.
//! - Several ranges, or a `bytes=` value it can't read: 416. Nothing a player does needs several, and the
//!   other correct answer, the whole file, could be 60 GB nobody wanted. Any other unit isn't ours to read,
//!   so it's ignored, as HTTP says, and the answer is the whole file.
//! - `If-Range` with this file's `ETag` lets the range through. Anything else, a date too, gives the whole
//!   file, because it can't be sure the two are the same bytes.
//! - `Cache-Control: no-store`, so no shared cache keeps it. The bytes are read as they go, never all
//!   at once.
//! - A file whose size or time isn't what the last scan stored is 409, because it may not be the film
//!   that was planned for. If it shrinks or changes partway, the connection is cut, so a player sees an
//!   incomplete response and never a mix of two files. A file replaced by a rename goes on being
//!   sent as the old one, which is still whole.
//! - Being signed out cuts it, like `stream.mkv`, and closes its connection the same way. So does the
//!   server stopping, for a download too.

use std::collections::HashMap;
use std::io::SeekFrom;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use axum::Json;
use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, Version, header};
use axum::response::{IntoResponse, Response};
use mp_auth::policy::{Permission, Principal, Role};
use mp_auth::{Auth, MEDIA_LINK_PARAMETER};
use mp_db::PlayableFile;
use mp_transcode::{SessionManager, StreamStopper, http};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio_util::sync::{CancellationToken, DropGuard};
use utoipa::ToSchema;

use crate::AppState;
use crate::authn::{MediaCaller, Signed};
use crate::connection::Closer;
use crate::extract::ApiQuery;
use crate::media_files::{DiskProblem, on_disk, reachable_file, scan_stamp};
use crate::paging::{PageQuery, next_cursor};
use crate::playback::{
    AudioConversion, AudioWork, Conversion, Reading, SessionSummary, VideoConversion, VideoWork,
};
use crate::problem::{ApiError, Problem};
use crate::resources::{GpuReading, Reading as ResourceReading};
use crate::routes::playback::{PlayStateView, limits_of, play_state_view};
use crate::routes::rfc3339;
use core_mediainfo::{AudioCodec, Container, VideoCodec};
use mp_transcode::{Backend, EncodeProgress};

/// Checks that went wrong this many times in a row count as a sign-out, which keeps SRV-035's 60 seconds
/// true when the database can't answer.
const FAILED_CHECKS_ALLOWED: u32 = 1;
/// What each read of a file holds at most, on its way to the socket. Also how often it looks to see that
/// the file hasn't changed.
const FILE_READ_BYTES: usize = 256 * 1024;

fn no_such_session() -> Response {
    StatusCode::NOT_FOUND.into_response()
}

/// The largest playlist that's passed on with a link. A three-hour film in four-second segments is
/// about 100 KB.
const MOST_PLAYLIST_BYTES: usize = 8 * 1024 * 1024;

/// A URI from a playlist, with the link added to its query.
fn with_link(uri: &str, link: &str) -> String {
    let joiner = if uri.contains('?') { '&' } else { '?' };
    format!("{uri}{joiner}{MEDIA_LINK_PARAMETER}={link}")
}

/// A playlist with the link added to every URI in it: each line that isn't a tag or blank, and each
/// `URI="..."` in a tag. Players resolve them against the playlist's own address, so they stay under the
/// same session. Its other text is left as it was.
fn playlist_passing_on(text: &str, link: &str) -> String {
    let mut out = String::with_capacity(text.len() + 64);
    for line in text.split_inclusive('\n') {
        let (content, ending) = match line.strip_suffix('\n') {
            Some(content) => (content, "\n"),
            None => (line, ""),
        };
        let trimmed = content.trim();
        if trimmed.is_empty() {
            out.push_str(content);
        } else if trimmed.starts_with('#') {
            let mut rest = content;
            while let Some(at) = rest.find("URI=\"") {
                let (before, after) = rest.split_at(at + "URI=\"".len());
                out.push_str(before);
                let Some(end) = after.find('"') else {
                    rest = after;
                    break;
                };
                out.push_str(&with_link(&after[..end], link));
                rest = &after[end..];
            }
            out.push_str(rest);
        } else {
            out.push_str(&with_link(trimmed, link));
        }
        out.push_str(ending);
    }
    out
}

/// A playlist answered through a link carries the link in every URI it lists, so a receiver given only
/// the master playlist's address can play the whole film without a header (SRV-223). The link is passed
/// on as it is, so nothing it lists lasts longer than the link that was used. Only a playlist that was
/// found is changed.
async fn passing_on(link: Option<String>, response: Response) -> Response {
    let Some(link) = link else {
        return response;
    };
    if response.status() != StatusCode::OK {
        return response;
    }
    let (mut parts, body) = response.into_parts();
    let Ok(bytes) = axum::body::to_bytes(body, MOST_PLAYLIST_BYTES).await else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let Ok(text) = std::str::from_utf8(&bytes) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    parts.headers.remove(header::CONTENT_LENGTH);
    Response::from_parts(parts, Body::from(playlist_passing_on(text, &link)))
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
    security(("access_token" = []), ("media_link" = [])),
    params(("session_id" = String, Path, description = "The session")),
    responses(
        (status = 200, description = "The playlist", body = String, content_type = "application/vnd.apple.mpegurl"),
        (status = 401, description = "Not signed in, or the link is wrong, has run out, or is for a device that was signed out", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "This profile has no such session. No body"),
        (status = 500, description = "The session failed. No body"),
        (status = 504, description = "The first segment took too long. No body"),
    )
)]
pub(crate) async fn get_media_master_playlist(
    caller: MediaCaller,
    State(state): State<AppState>,
    Path(session_id): Path<String>,
) -> Response {
    match session_for(&state, &session_id, &caller.principal).await {
        Ok((manager, _)) => {
            passing_on(caller.link, http::master(&manager, &session_id).await).await
        }
        Err(refused) => refused.into_response(),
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
    security(("access_token" = []), ("media_link" = [])),
    params(("session_id" = String, Path, description = "The session")),
    responses(
        (status = 200, description = "The playlist", body = String, content_type = "application/vnd.apple.mpegurl"),
        (status = 401, description = "Not signed in, or the link is wrong, has run out, or is for a device that was signed out", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "This profile has no such session. No body"),
    )
)]
pub(crate) async fn get_media_playlist(
    caller: MediaCaller,
    State(state): State<AppState>,
    Path(session_id): Path<String>,
) -> Response {
    match session_for(&state, &session_id, &caller.principal).await {
        Ok((manager, _)) => passing_on(caller.link, http::media(&manager, &session_id)).await,
        Err(refused) => refused.into_response(),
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
    security(("access_token" = []), ("media_link" = [])),
    params(("session_id" = String, Path, description = "The session")),
    responses(
        (status = 200, description = "The init segment", body = String, content_type = "video/mp4"),
        (status = 401, description = "Not signed in, or the link is wrong, has run out, or is for a device that was signed out", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "This profile has no such session. No body"),
        (status = 500, description = "The session failed. No body"),
        (status = 504, description = "It took too long. No body"),
    )
)]
pub(crate) async fn get_media_init_segment(
    MediaCaller {
        principal: caller, ..
    }: MediaCaller,
    State(state): State<AppState>,
    Path(session_id): Path<String>,
) -> Response {
    match session_for(&state, &session_id, &caller).await {
        Ok((manager, _)) => http::init(&manager, &session_id).await,
        Err(refused) => refused.into_response(),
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
    security(("access_token" = []), ("media_link" = [])),
    params(
        ("session_id" = String, Path, description = "The session"),
        ("file" = String, Path, description = "The name in the playlist, such as `00012.m4s`"),
    ),
    responses(
        (status = 200, description = "The segment", body = String, content_type = "video/mp4"),
        (status = 401, description = "Not signed in, or the link is wrong, has run out, or is for a device that was signed out", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "This profile has no such session, or the film has no such segment. No body"),
        (status = 500, description = "The session failed. No body"),
        (status = 504, description = "It took too long. No body"),
    )
)]
pub(crate) async fn get_media_segment(
    MediaCaller {
        principal: caller, ..
    }: MediaCaller,
    State(state): State<AppState>,
    Path((session_id, file)): Path<(String, String)>,
) -> Response {
    match session_for(&state, &session_id, &caller).await {
        Ok((manager, _)) => http::segment(&manager, &session_id, &file).await,
        Err(refused) => refused.into_response(),
    }
}

/// Get one of a session's subtitle tracks as WebVTT (SRV-100).
///
/// `subtitle` is a subtitle's `id` from the start's answer, with `.vtt` after it, as its `url` has it. Any
/// text track comes as WebVTT: a file beside the film is read, and a track inside it is pulled out by
/// FFmpeg, then each is converted. SubStation Alpha's styling is dropped. Who may fetch it is who may
/// fetch the session's other routes, checked the same way on every request, so a profile that can no
/// longer reach the film gets a plain 404, as for a session that doesn't exist. A track the server can't
/// give gets a problem document saying why, since the app reads these, not only a player.
#[utoipa::path(
    get,
    path = "/media/sessions/{session_id}/subtitles/{subtitle}",
    operation_id = "get_media_subtitle",
    tag = "media",
    security(("access_token" = []), ("media_link" = [])),
    params(
        ("session_id" = String, Path, description = "The session"),
        ("subtitle" = String, Path, description = "The subtitle's `id`, then `.vtt`, such as `3.vtt`"),
    ),
    responses(
        (status = 200, description = "The subtitles as WebVTT", body = String, content_type = "text/vtt"),
        (status = 401, description = "Not signed in, or the link is wrong, has run out, or is for a device that was signed out", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "This profile has no such session, or the session no such subtitle. No body"),
        (status = 409, description = "This track can't be given as WebVTT, and `code` says why: `SUBTITLE.IMAGE_ONLY` for picture subtitles (PGS, VobSub, DVB), `SUBTITLE.UNREADABLE` for one that couldn't be read, pulled out or converted", body = Problem, content_type = "application/problem+json"),
        (status = 500, description = "Something failed on the server. No body"),
    )
)]
pub(crate) async fn get_media_subtitle(
    MediaCaller {
        principal: caller, ..
    }: MediaCaller,
    State(state): State<AppState>,
    Path((session_id, subtitle)): Path<(String, String)>,
) -> Response {
    let Some(id) = subtitle
        .strip_suffix(".vtt")
        .filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|n| n.parse::<u32>().ok())
    else {
        return no_such_session();
    };
    let Some((Some(file_id), offer)) = state.playback.subtitle_of(&session_id, &caller, id) else {
        return no_such_session();
    };
    let file = match reachable_file(&state.db, &caller, &file_id).await {
        Ok(Some(file)) => file,
        Ok(None) => return no_such_session(),
        Err(error) => {
            tracing::error!(%error, "couldn't check a session's file is still reachable");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    match crate::subtitles::webvtt_of(&state.playback, &file, &offer).await {
        Ok(text) => (
            [
                (header::CONTENT_TYPE, "text/vtt; charset=utf-8"),
                (header::CACHE_CONTROL, "no-store"),
            ],
            text,
        )
            .into_response(),
        Err(crate::subtitles::Refusal::ImageOnly) => ApiError::new(
            StatusCode::CONFLICT,
            "SUBTITLE.IMAGE_ONLY",
            "These subtitles are pictures, which can't be turned into text. Pick another track, or a device that shows them.",
        )
        .into_response(),
        Err(crate::subtitles::Refusal::Unreadable) => ApiError::new(
            StatusCode::CONFLICT,
            "SUBTITLE.UNREADABLE",
            "These subtitles couldn't be read. Pick another track.",
        )
        .into_response(),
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
    security(("access_token" = []), ("media_link" = [])),
    params(
        ("session_id" = String, Path, description = "The session"),
        ("start_ms" = Option<u64>, Query, description = "Start at the keyframe at or before this time. With none, the session's own start"),
    ),
    responses(
        (status = 200, description = "The stream", body = String, content_type = "video/x-matroska",
            headers(("x-stream-start-ms" = i64, description = "When the first picture shows, on the film's own clock"))),
        (status = 401, description = "Not signed in, or the link is wrong, has run out, or is for a device that was signed out", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "This profile has no such stream. No body"),
        (status = 409, description = "A newer request on this session took over. No body"),
        (status = 416, description = "A `Range` other than the whole stream. It has no stable byte offsets. No body"),
        (status = 500, description = "It failed before the first frame", body = MediaStreamStatus),
        (status = 504, description = "The first frame took too long. No body"),
        (status = 505, description = "HTTP/1.0 has no chunks, so a stream that failed would look like one that ended. No body"),
    )
)]
// Each argument is an extractor axum fills in. Bundling them would only hide what the route reads.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn get_media_stream(
    MediaCaller {
        principal: caller, ..
    }: MediaCaller,
    State(state): State<AppState>,
    Path(session_id): Path<String>,
    Query(query): Query<StreamQuery>,
    method: Method,
    version: Version,
    headers: HeaderMap,
    closer: Closer,
) -> Response {
    let (manager, file_id) = match session_for(&state, &session_id, &caller).await {
        Ok(found) => found,
        Err(refused) => return refused.into_response(),
    };
    let request = http::StreamRequest {
        start_ms: query.start_ms,
        method,
        version,
        headers,
    };
    let (response, stopper) = http::stream(&manager, &session_id, &request).await;
    if let Some(stopper) = stopper {
        closer.close_when_cut(stopper.clone());
        tokio::spawn(watch_stream(
            state.auth.clone(),
            state.db.clone(),
            Watched {
                device_id: caller.device_id,
                file_id,
            },
            state.playback.stream_recheck(),
            stopper,
        ));
    }
    response
}

/// Whether this caller may still reach what a session or a read plays (SRV-291): the file's library, and
/// its rating under the profile's ceiling. A session that names no file, which only tests make, passes
/// only for a profile with no ceiling.
async fn may_still_reach(
    db: &mp_db::Db,
    caller: &Principal,
    file_id: Option<&str>,
) -> Result<bool, mp_db::DbError> {
    match file_id {
        Some(file_id) => Ok(reachable_file(db, caller, file_id).await?.is_some()),
        None => Ok(caller.rating_ceiling().is_none()),
    }
}

/// The session's manager and the file it plays, if this caller owns the session and may still reach that
/// file. Each request checks again, so a ceiling lowered or a library taken away mid-film answers the next
/// request with the same 404 as a session that doesn't exist.
async fn session_for(
    state: &AppState,
    session_id: &str,
    caller: &Principal,
) -> Result<(Arc<SessionManager>, Option<String>), StatusCode> {
    let Some((manager, file_id)) = state.playback.owned_by(session_id, caller) else {
        return Err(StatusCode::NOT_FOUND);
    };
    match may_still_reach(&state.db, caller, file_id.as_deref()).await {
        Ok(true) => Ok((manager, file_id)),
        Ok(false) => Err(StatusCode::NOT_FOUND),
        Err(error) => {
            tracing::error!(%error, "couldn't check a session's file is still reachable");
            Err(StatusCode::INTERNAL_SERVER_ERROR)
        }
    }
}

/// What a running stream or file read is of, for [`watch_stream`] to check again.
struct Watched {
    device_id: String,
    file_id: Option<String>,
}

/// Cuts a running stream when its device is signed out, its account disabled, or its profile can no longer
/// reach the file: a library taken away, or a ceiling lowered below its rating (SRV-291). It ends with the
/// stream.
///
/// A check that fails says nothing either way, so one is let go, and the next in a row cuts the stream.
async fn watch_stream(
    auth: Auth,
    db: mp_db::Db,
    watched: Watched,
    every: Duration,
    stream: StreamStopper,
) {
    let mut failed_checks = 0;
    loop {
        tokio::select! {
            () = stream.stopped() => return,
            () = tokio::time::sleep(every) => {}
        }
        let checked = match auth.principal_for_device(&watched.device_id).await {
            Ok(now) => may_still_reach(&db, &now, watched.file_id.as_deref())
                .await
                .map_err(|e| e.to_string()),
            Err(mp_auth::AuthError::TokenRevoked) => {
                tracing::info!("a stream was cut, because its device was signed out");
                stream.stop();
                return;
            }
            Err(error) => Err(error.to_string()),
        };
        match checked {
            Ok(true) => failed_checks = 0,
            Ok(false) => {
                tracing::info!("a stream was cut, because its profile can't reach the film now");
                stream.stop();
                return;
            }
            Err(error) => {
                failed_checks += 1;
                tracing::warn!(%error, "couldn't check that a stream may go on");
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
    security(("access_token" = []), ("media_link" = [])),
    params(("session_id" = String, Path, description = "The session")),
    responses(
        (status = 200, description = "How it stands", body = MediaStreamStatus),
        (status = 401, description = "Not signed in, or the link is wrong, has run out, or is for a device that was signed out", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "This profile has no such stream. No body"),
    )
)]
pub(crate) async fn get_media_stream_status(
    MediaCaller {
        principal: caller, ..
    }: MediaCaller,
    State(state): State<AppState>,
    Path(session_id): Path<String>,
) -> Response {
    match session_for(&state, &session_id, &caller).await {
        Ok((manager, _)) => http::stream_status(&manager, &session_id),
        Err(refused) => refused.into_response(),
    }
}

fn session_not_found() -> ApiError {
    ApiError::new(
        StatusCode::NOT_FOUND,
        "PLAYBACK.SESSION_NOT_FOUND",
        "That playback session doesn't exist.",
    )
}

/// One byte range of a file of a known length, both ends included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ByteRange {
    first: u64,
    last: u64,
}

/// What a `Range` header asks of a file of this length.
#[derive(Debug, PartialEq, Eq)]
enum RangeAsked {
    /// The whole file: no header, or a unit that isn't ours.
    Whole,
    /// This one range.
    One(ByteRange),
    /// Several ranges, none that fits, or nothing that can be read.
    Refused,
}

fn read_range(header: Option<&HeaderValue>, length: u64) -> RangeAsked {
    let Some(header) = header else {
        return RangeAsked::Whole;
    };
    let Ok(text) = header.to_str() else {
        return RangeAsked::Refused;
    };
    let Some((unit, spec)) = text.trim().split_once('=') else {
        return RangeAsked::Refused;
    };
    if !unit.trim().eq_ignore_ascii_case("bytes") {
        return RangeAsked::Whole;
    }
    if spec.contains(',') {
        return RangeAsked::Refused;
    }
    let Some((first, last)) = spec.trim().split_once('-') else {
        return RangeAsked::Refused;
    };
    let number = |text: &str| -> Option<u64> {
        // `u64::parse` takes a leading `+`, and a range can't have one.
        (!text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()))
            .then(|| text.parse().ok())
            .flatten()
    };
    let range = match (first, last) {
        ("", suffix) => match number(suffix) {
            Some(n) if n > 0 && length > 0 => Some(ByteRange {
                first: length.saturating_sub(n),
                last: length - 1,
            }),
            _ => None,
        },
        (first, "") => number(first)
            .filter(|f| *f < length)
            .map(|first| ByteRange {
                first,
                last: length - 1,
            }),
        (first, last) => match (number(first), number(last)) {
            (Some(first), Some(last)) if first <= last && first < length => Some(ByteRange {
                first,
                last: last.min(length - 1),
            }),
            _ => None,
        },
    };
    range.map_or(RangeAsked::Refused, RangeAsked::One)
}

/// The kind of file, from what the scan's probe called its container. Never one a browser would run.
fn media_type(container: Option<&str>) -> &'static str {
    let family = container.unwrap_or("");
    let has = |name: &str| family.split(',').any(|part| part == name);
    if has("matroska") || has("webm") {
        "video/x-matroska"
    } else if has("mp4") || has("mov") {
        "video/mp4"
    } else if has("mpegts") {
        "video/mp2t"
    } else {
        "application/octet-stream"
    }
}

/// The bytes of one answer. Ends with an error, which cuts the connection, if anything goes wrong.
struct FileBody {
    file: tokio::fs::File,
    left: u64,
    stamp: (i64, i64),
    /// Set once the last byte is handed over, so the transfer ending after that isn't a cut.
    whole: Arc<AtomicBool>,
    cut: CancellationToken,
    /// Ends the watch on this device when the body goes, whichever way that happens.
    _ended: DropGuard,
    /// For direct play, keeps its session from going idle while this lasts.
    _reading: Option<Reading>,
}

impl FileBody {
    async fn next_chunk(&mut self) -> std::io::Result<Vec<u8>> {
        let metadata = self.file.metadata().await?;
        if scan_stamp(&metadata) != self.stamp {
            return Err(std::io::Error::other("the file changed while it was sent"));
        }
        let most = usize::try_from(self.left).map_or(FILE_READ_BYTES, |l| l.min(FILE_READ_BYTES));
        let mut chunk = vec![0; most];
        let read = tokio::select! {
            () = self.cut.cancelled() => {
                return Err(std::io::Error::other("the transfer was stopped"));
            }
            read = self.file.read(&mut chunk) => read?,
        };
        if read == 0 {
            return Err(std::io::Error::other("the file ended early"));
        }
        chunk.truncate(read);
        self.left -= read as u64;
        if self.left == 0 {
            self.whole.store(true, Ordering::SeqCst);
        }
        Ok(chunk)
    }
}

fn file_body(body: FileBody) -> Body {
    Body::from_stream(futures_util::stream::try_unfold(
        body,
        |mut body| async move {
            if body.left == 0 {
                return Ok::<_, std::io::Error>(None);
            }
            let chunk = body.next_chunk().await?;
            Ok(Some((chunk, body)))
        },
    ))
}

/// Play the original file of a direct-play session.
///
/// For direct play: the start's `play` URL when its `kind` is `file`. It takes one `Range` at a time, and a
/// player seeks with it. Only the session's own account and profile reach it, as with the session's other
/// routes, and the file's library is checked again each time. Its length and `ETag` come from the file
/// itself. A read is cut when the session ends: stopped, gone idle, or replaced by a new start on the same
/// device. A device signed out mid-file is cut off too.
#[utoipa::path(
    get,
    path = "/media/sessions/{session_id}/file",
    operation_id = "get_media_session_file",
    tag = "media",
    security(("access_token" = []), ("media_link" = [])),
    params(("session_id" = String, Path, description = "The direct-play session")),
    responses(
        (status = 200, description = "The whole file", body = String, content_type = "application/octet-stream"),
        (status = 206, description = "One range of it", body = String, content_type = "application/octet-stream"),
        (status = 401, description = "Not signed in, or the link is wrong, has run out, or is for a device that was signed out", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "This profile has no such direct-play session, can't reach its file now, or the file isn't on disk. No body"),
        (status = 409, description = "It isn't what the last scan found, or that scan couldn't read it. No body"),
        (status = 416, description = "Several ranges, or one this file can't answer. No body"),
        (status = 500, description = "It couldn't be read. No body"),
    )
)]
pub(crate) async fn get_media_session_file(
    MediaCaller {
        principal: caller, ..
    }: MediaCaller,
    State(state): State<AppState>,
    Path(session_id): Path<String>,
    method: Method,
    headers: HeaderMap,
    closer: Closer,
) -> Response {
    let Some(read) = Arc::clone(&state.playback).direct_read(&session_id, &caller) else {
        return no_such_session();
    };
    let file = match file_for(&state, &caller, &read.file_id).await {
        Ok(file) => file,
        Err(refused) => return refused.into_response(),
    };
    let reading = (method != Method::HEAD).then_some(read.reading);
    let cut = Cut {
        token: read.cut,
        closer,
    };
    send_file(&state, &caller, file, &method, &headers, cut, reading).await
}

/// Download the original file.
///
/// For a profile allowed to download (`can_download` in its limits). Anyone else who can reach the file
/// gets 403, and someone who can't reach it gets what a file that doesn't exist gets. It isn't counted
/// against the profile's streams. Players use their session's `play` URL instead. It takes one `Range` at
/// a time, so a download can pick up where it stopped. A device signed out mid-file is cut off.
#[utoipa::path(
    get,
    path = "/media/files/{file_id}",
    operation_id = "get_media_file",
    tag = "media",
    security(("access_token" = [])),
    params(("file_id" = String, Path, description = "The file")),
    responses(
        (status = 200, description = "The whole file", body = String, content_type = "application/octet-stream"),
        (status = 206, description = "One range of it", body = String, content_type = "application/octet-stream"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This profile isn't allowed to download", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "This caller has no such file, or it isn't on disk. No body"),
        (status = 409, description = "It isn't what the last scan found, or that scan couldn't read it. No body"),
        (status = 416, description = "Several ranges, or one this file can't answer. No body"),
        (status = 500, description = "It couldn't be read. No body"),
    )
)]
pub(crate) async fn get_media_file(
    Signed(caller): Signed,
    State(state): State<AppState>,
    Path(file_id): Path<String>,
    method: Method,
    headers: HeaderMap,
    closer: Closer,
) -> Response {
    let file = match file_for(&state, &caller, &file_id).await {
        Ok(file) => file,
        Err(refused) => return refused.into_response(),
    };
    // After the library check, so a file someone can't reach still looks like no file at all.
    match limits_of(&state, &caller).await {
        Ok(limits) if limits.can_download => {}
        Ok(_) => return ApiError::from(mp_auth::AuthError::Forbidden).into_response(),
        Err(error) => return error.into_response(),
    }
    // Not a session's, so only the server stopping ends it early, besides the checks below.
    let cut = Cut {
        token: state.playback.download_cut(),
        closer,
    };
    send_file(&state, &caller, file, &method, &headers, cut, None).await
}

/// The file, if this caller can reach it now.
async fn file_for(
    state: &AppState,
    caller: &Principal,
    file_id: &str,
) -> Result<PlayableFile, StatusCode> {
    match reachable_file(&state.db, caller, file_id).await {
        Ok(Some(file)) => Ok(file),
        Ok(None) => Err(StatusCode::NOT_FOUND),
        Err(error) => {
            tracing::error!(%error, "couldn't look up a file to send");
            Err(StatusCode::INTERNAL_SERVER_ERROR)
        }
    }
}

/// What ends a file's transfer early, and closes its connection when it does.
struct Cut {
    token: CancellationToken,
    closer: Closer,
}

/// Sends a file, or one range of it, after checking it's still the one the scan found. Cancelling the
/// cut's token ends the transfer, and so does the device being signed out. Either way the connection is
/// closed too, even if the client has stopped reading (SRV-287).
async fn send_file(
    state: &AppState,
    caller: &Principal,
    file: PlayableFile,
    method: &Method,
    headers: &HeaderMap,
    cut: Cut,
    reading: Option<Reading>,
) -> Response {
    let Cut { token: cut, closer } = cut;
    if file.missing_since_ms.is_some() {
        return StatusCode::NOT_FOUND.into_response();
    }
    if file.probe_status != "ok" {
        return StatusCode::CONFLICT.into_response();
    }
    let found = match on_disk(&file).await {
        Ok(found) => found,
        Err(DiskProblem::Gone | DiskProblem::OutsideFolder) => {
            return StatusCode::NOT_FOUND.into_response();
        }
        Err(DiskProblem::Changed) => return StatusCode::CONFLICT.into_response(),
    };
    let length = found.size_bytes as u64;
    let etag = format!("\"{:x}-{:x}\"", found.size_bytes, found.modified_at_ms);
    let etag_value = HeaderValue::from_str(&etag).unwrap_or(HeaderValue::from_static("\"0\""));
    let range_allowed = headers
        .get(header::IF_RANGE)
        .is_none_or(|sent| sent.as_bytes() == etag.as_bytes());
    let asked = if range_allowed {
        read_range(headers.get(header::RANGE), length)
    } else {
        RangeAsked::Whole
    };
    let (status, first, sent, content_range) = match asked {
        RangeAsked::Whole => (StatusCode::OK, 0, length, None),
        RangeAsked::One(range) => (
            StatusCode::PARTIAL_CONTENT,
            range.first,
            range.last - range.first + 1,
            Some(format!("bytes {}-{}/{length}", range.first, range.last)),
        ),
        RangeAsked::Refused => {
            return (
                StatusCode::RANGE_NOT_SATISFIABLE,
                [
                    (header::ACCEPT_RANGES, "bytes".to_owned()),
                    (header::CONTENT_RANGE, format!("bytes */{length}")),
                ],
            )
                .into_response();
        }
    };
    let mut response = Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, media_type(file.container.as_deref()))
        .header(header::CONTENT_LENGTH, sent)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CACHE_CONTROL, "no-store")
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::ETAG, etag_value);
    if let Some(content_range) = content_range {
        response = response.header(header::CONTENT_RANGE, content_range);
    }
    let body = if method == Method::HEAD {
        Body::empty()
    } else {
        let opened = open_at(&found.path, first).await;
        let Ok(file_handle) = opened else {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };
        // What's open now could already be a newer file than was looked at.
        let opened_stamp = file_handle.metadata().await.map(|m| scan_stamp(&m));
        let stamp = (found.size_bytes, found.modified_at_ms);
        if opened_stamp.ok() != Some(stamp) {
            return StatusCode::CONFLICT.into_response();
        }
        let whole = Arc::new(AtomicBool::new(sent == 0));
        let stopper = StreamStopper::from_token(cut.clone(), whole.clone());
        closer.close_when_cut(stopper.clone());
        tokio::spawn(watch_stream(
            state.auth.clone(),
            state.db.clone(),
            Watched {
                device_id: caller.device_id.clone(),
                file_id: Some(file.id.clone()),
            },
            state.playback.stream_recheck(),
            stopper,
        ));
        file_body(FileBody {
            file: file_handle,
            left: sent,
            stamp,
            whole,
            _ended: cut.clone().drop_guard(),
            cut,
            _reading: reading,
        })
    };
    response
        .body(body)
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

async fn open_at(path: &std::path::Path, first: u64) -> std::io::Result<tokio::fs::File> {
    let mut file = tokio::fs::File::open(path).await?;
    if first > 0 {
        file.seek(SeekFrom::Start(first)).await?;
    }
    Ok(file)
}

/// Stop a playback session.
///
/// Stops its FFmpeg, deletes what it made, and cuts any stream it's sending. A direct-play session has
/// nothing running, so stopping it frees its place in the profile's streams and cuts any read of its
/// file. A cut stream's connection is closed too, even if its player has stopped reading.
///
/// The session's own account and profile can always stop it. Someone with the right to manage playback
/// can stop other people's (SRV-286): the owner anyone's, an admin their own account's and those of
/// accounts below admin. That stop is written to the audit log. To anyone else, a session that isn't
/// theirs answers just as one that doesn't exist.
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
        (status = 404, description = "This caller has no such session, or no say over it", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn stop_playback_session(
    Signed(caller): Signed,
    State(state): State<AppState>,
    Path(session_id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let summary = state
        .playback
        .summary(&session_id)
        .ok_or_else(session_not_found)?;
    let own = summary.is_of(&caller);
    if !own {
        let mut roles = Roles::default();
        if !roles.may_stop(&state, &caller, &summary.user_id).await? {
            return Err(session_not_found());
        }
        // Written before the stop, so an admin's stop is never left out of the log.
        let detail = serde_json::json!({
            "user_id": summary.user_id,
            "profile_id": summary.profile_id,
            "device_id": summary.device_id,
        });
        state
            .db
            .audit(mp_db::NewAudit {
                actor_user_id: Some(&caller.user_id),
                actor_device_id: Some(&caller.device_id),
                action: "playback.session_stopped",
                target_id: Some(&session_id),
                detail_json: Some(detail.to_string()),
            })
            .await?;
    }
    match state.playback.stop_session(&session_id).await {
        Ok(true) => Ok(StatusCode::NO_CONTENT),
        Ok(false) => Err(session_not_found()),
        Err(error) => {
            tracing::error!(%error, "a session didn't stop cleanly");
            Err(ApiError::internal())
        }
    }
}

/// The roles of the accounts a request looks at, each read once.
#[derive(Default)]
struct Roles(HashMap<String, Option<Role>>);

impl Roles {
    /// Whether this caller may see and stop sessions of this account, which isn't the caller's own
    /// profile. An account that's gone, or has a role this server doesn't know, is a no.
    async fn may_stop(
        &mut self,
        state: &AppState,
        caller: &Principal,
        user_id: &str,
    ) -> Result<bool, ApiError> {
        if !caller.allows(Permission::ManagePlayback) {
            return Ok(false);
        }
        let role = self.role_of(state, user_id).await?;
        Ok(role.is_some_and(|role| caller.may_stop_playback_of(user_id, role)))
    }

    /// Whether this caller may see, without stopping, sessions of this account (SRV-221). The same
    /// accounts as [`Roles::may_stop`].
    async fn may_see(
        &mut self,
        state: &AppState,
        caller: &Principal,
        user_id: &str,
    ) -> Result<bool, ApiError> {
        if !caller.allows(Permission::ViewPlayback) {
            return Ok(false);
        }
        let role = self.role_of(state, user_id).await?;
        Ok(role.is_some_and(|role| caller.may_see_playback_of(user_id, role)))
    }

    async fn role_of(&mut self, state: &AppState, user_id: &str) -> Result<Option<Role>, ApiError> {
        Ok(match self.0.get(user_id) {
            Some(role) => *role,
            None => {
                let role = state
                    .db
                    .user(user_id)
                    .await?
                    .and_then(|user| Role::parse(&user.role));
                self.0.insert(user_id.to_owned(), role);
                role
            }
        })
    }
}

/// One playback session, as an admin sees it.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({
    "id": "01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "user_id": "usr_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "profile_id": "prf_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "device_id": "dev_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "started_at": "2026-11-07T20:00:00Z",
    "runs_ffmpeg": true,
    "file_id": "fil_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "item_id": "itm_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "item_title": "The Film",
    "profile_name": "Sam",
    "device_name": "Living room TV",
    "device_platform": "android_tv",
    "duration_ms": 7200000,
    "position_ms": 754000,
    "position_reported_at": "2026-11-07T20:12:34Z",
    "play_state": "playing",
    "conversion": {
        "container": "hls",
        "video": {"work": "encode", "source_codec": "hevc", "target_codec": "h264", "width": 1920, "height": 1080},
        "audio": {"work": "encode", "source_codec": "truehd", "target_codec": "aac", "channels": 2},
        "encoder": {"name": "h264_videotoolbox", "hardware": true, "backend": "video_toolbox"},
        "speed": 3.2,
        "frames_per_second": 76.8
    }
}))]
pub(crate) struct PlaybackSessionSummary {
    /// The session. Stop it with `DELETE /api/v1/playback/sessions/{session_id}`.
    pub id: String,
    /// The account it belongs to.
    pub user_id: String,
    /// The profile it plays for.
    pub profile_id: String,
    /// The device that started it.
    pub device_id: String,
    /// When it started.
    pub started_at: String,
    /// Whether the server runs FFmpeg for it. If not, it's direct play of the original file.
    pub runs_ffmpeg: bool,
    /// The library file it plays.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_id: Option<String>,
    /// The item that file belongs to, when it was matched to one by the time the session started.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_id: Option<String>,
    /// The item's title as stored now. An episode's own title, not its show's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_title: Option<String>,
    /// The profile's name. Left out if the profile has gone.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile_name: Option<String>,
    /// The device's name, as it was paired. Left out if the device has gone.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device_name: Option<String>,
    /// The device's platform, as it said when it was paired, such as `web`, `ios` or `android_tv`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device_platform: Option<String>,
    /// The film's length in milliseconds, as the server's probe found it. Left out when unknown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    /// Where it is in the film, in milliseconds: where the player last said it was
    /// (`PUT /api/v1/playback/sessions/{session_id}/progress`), or where it started if it hasn't said.
    /// A screen counts on from here while `play_state` is `playing`.
    pub position_ms: u64,
    /// When the player last said where it was. Left out if it never has.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position_reported_at: Option<String>,
    /// What the player last said it was doing.
    pub play_state: PlayStateView,
    /// How the server converts it. Left out for direct play, where the player reads the original file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conversion: Option<SessionConversion>,
}

/// How the server converts a session (SRV-292), as planned at its start, with how fast it's going now.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({
    "container": "matroska",
    "video": {"work": "copy", "source_codec": "hevc", "target_codec": "hevc"},
    "audio": {"work": "copy", "source_codec": "truehd", "target_codec": "truehd"}
}))]
pub(crate) struct SessionConversion {
    /// What the player gets.
    pub container: OutputContainer,
    /// What happens to the picture. Left out when the output has none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub video: Option<VideoConversionView>,
    /// What happens to the sound. Left out when the output has none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio: Option<AudioConversionView>,
    /// The encoder, when the picture is encoded.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub encoder: Option<EncoderView>,
    /// How many seconds of film FFmpeg makes in a second, from its latest progress report. Under 1
    /// can't keep up with a player. Only an encode reports it, and only while FFmpeg is running: it
    /// rests once it's far enough ahead of the player, and then this is left out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speed: Option<f64>,
    /// Frames FFmpeg makes in a second, from the same report.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frames_per_second: Option<f64>,
}

/// What the player gets from a session the server converts.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum OutputContainer {
    /// HLS with fragmented MP4.
    Hls,
    /// One Matroska stream.
    Matroska,
}

/// What happens to the picture.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum VideoWorkView {
    /// Copied as it is.
    Copy,
    /// Encoded again.
    Encode,
    /// Encoded again, with HDR mapped down.
    ToneMap,
    /// Copied, with its Dolby Vision metadata rewritten.
    DolbyVisionRewrite,
}

/// What happens to the sound.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum AudioWorkView {
    /// Copied as it is.
    Copy,
    /// Encoded again.
    Encode,
}

/// The picture's part of a conversion. Codecs are named as ffprobe names them, such as `h264` or
/// `hevc`, and left out when the probe didn't say.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"work": "tone_map", "source_codec": "hevc", "target_codec": "h264", "width": 1920, "height": 1080}))]
pub(crate) struct VideoConversionView {
    /// What happens to it.
    pub work: VideoWorkView,
    /// What the file holds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_codec: Option<String>,
    /// What the player gets.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_codec: Option<String>,
    /// The width it's encoded at, when it's encoded.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    /// The height it's encoded at, when it's encoded.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
}

/// The sound's part of a conversion, named as for the picture.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"work": "encode", "source_codec": "ac3", "target_codec": "aac", "channels": 2}))]
pub(crate) struct AudioConversionView {
    /// What happens to it.
    pub work: AudioWorkView,
    /// What the file holds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_codec: Option<String>,
    /// What the player gets.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_codec: Option<String>,
    /// The channels it's encoded to, when it's encoded.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channels: Option<u8>,
}

/// The encoder a session's picture goes through.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"name": "libopenh264", "hardware": false, "backend": "software"}))]
pub(crate) struct EncoderView {
    /// FFmpeg's name for it, such as `h264_videotoolbox` or `libopenh264`.
    pub name: String,
    /// Graphics hardware does the work, not the processor.
    pub hardware: bool,
    /// Whose hardware, or `software`.
    pub backend: EncoderBackend,
}

/// Who does the encoding.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum EncoderBackend {
    /// Apple's VideoToolbox.
    VideoToolbox,
    /// Linux VA-API.
    Vaapi,
    /// Intel Quick Sync.
    QuickSync,
    /// NVIDIA NVENC.
    Nvenc,
    /// AMD AMF.
    Amf,
    /// Rockchip MPP.
    Rkmpp,
    /// The processor.
    Software,
}

/// What the server's computer is doing (SRV-293), read at most once a second.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({
    "cpu_cores": 4, "machine_cpu_percent": 61.5, "server_cpu_percent": 2.1,
    "ffmpeg_cpu_percent": 48.0, "ffmpeg_processes": 2,
    "gpus": [{"vendor": "Intel"}], "read_at": "2026-11-07T20:12:35Z"
}))]
pub(crate) struct ServerResources {
    /// Logical processors.
    pub cpu_cores: u32,
    /// The whole machine's processor use, 0 to 100. Left out when it couldn't be read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub machine_cpu_percent: Option<f32>,
    /// This server's own processor use, as a share of the whole machine, 0 to 100.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server_cpu_percent: Option<f32>,
    /// Every program the server started, which is FFmpeg and ffprobe, together, as a share of the
    /// whole machine.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ffmpeg_cpu_percent: Option<f32>,
    /// How many of those programs are running.
    pub ffmpeg_processes: u32,
    /// Graphics devices the server found. Each has `busy_percent` only where the platform gives it:
    /// macOS and Windows always, Linux only for AMD cards. Intel graphics on
    /// Linux (an N100's) and NVIDIA on Linux are listed without it, and other systems list none.
    pub gpus: Vec<GpuUse>,
    /// When this was read.
    pub read_at: String,
}

/// One graphics device.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"vendor": "Apple", "model": "Apple M2", "busy_percent": 12.0}))]
pub(crate) struct GpuUse {
    /// Who made it, when known: `Intel`, `AMD`, `NVIDIA`, `Apple`, or as the platform names it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vendor: Option<String>,
    /// Its model, when the platform names it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// How busy it is, 0 to 100. Left out when this platform can't say, never guessed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub busy_percent: Option<f32>,
}

fn resources_view(reading: ResourceReading) -> ServerResources {
    ServerResources {
        cpu_cores: u32::try_from(reading.cpu_cores).unwrap_or(u32::MAX),
        machine_cpu_percent: reading.machine_cpu_percent,
        server_cpu_percent: reading.server_cpu_percent,
        ffmpeg_cpu_percent: reading.ffmpeg_cpu_percent,
        ffmpeg_processes: reading.ffmpeg_processes,
        gpus: reading
            .gpus
            .into_iter()
            .map(
                |GpuReading {
                     vendor,
                     model,
                     busy_percent,
                 }| GpuUse {
                    vendor,
                    model,
                    busy_percent,
                },
            )
            .collect(),
        read_at: rfc3339(reading.read_at_ms),
    }
}

/// A video codec as ffprobe names it.
fn video_codec_name(codec: VideoCodec) -> Option<String> {
    Some(
        match codec {
            VideoCodec::H264 => "h264",
            VideoCodec::Hevc => "hevc",
            VideoCodec::Av1 => "av1",
            VideoCodec::Vp9 => "vp9",
            VideoCodec::Vp8 => "vp8",
            VideoCodec::Mpeg2 => "mpeg2video",
            VideoCodec::Mpeg4 => "mpeg4",
            VideoCodec::Vc1 => "vc1",
            VideoCodec::Other => return None,
        }
        .to_owned(),
    )
}

/// An audio codec as ffprobe names it, with DTS's lossless and high-resolution kinds told apart.
fn audio_codec_name(codec: AudioCodec) -> Option<String> {
    Some(
        match codec {
            AudioCodec::Aac => "aac",
            AudioCodec::Ac3 => "ac3",
            AudioCodec::Eac3 => "eac3",
            AudioCodec::TrueHd => "truehd",
            AudioCodec::Dts => "dts",
            AudioCodec::DtsHdHra => "dts_hd_hra",
            AudioCodec::DtsHdMa => "dts_hd_ma",
            AudioCodec::Flac => "flac",
            AudioCodec::Opus => "opus",
            AudioCodec::Vorbis => "vorbis",
            AudioCodec::Mp3 => "mp3",
            AudioCodec::Pcm => "pcm",
            AudioCodec::Alac => "alac",
            AudioCodec::Other => return None,
        }
        .to_owned(),
    )
}

fn conversion_view(conversion: Conversion, now: Option<EncodeProgress>) -> SessionConversion {
    SessionConversion {
        container: match conversion.container {
            Container::Matroska => OutputContainer::Matroska,
            _ => OutputContainer::Hls,
        },
        video: conversion.video.map(
            |VideoConversion {
                 work,
                 from,
                 to,
                 size,
             }| VideoConversionView {
                work: match work {
                    VideoWork::Copy => VideoWorkView::Copy,
                    VideoWork::Encode => VideoWorkView::Encode,
                    VideoWork::ToneMap => VideoWorkView::ToneMap,
                    VideoWork::DolbyVisionRewrite => VideoWorkView::DolbyVisionRewrite,
                },
                source_codec: from.and_then(video_codec_name),
                target_codec: to.and_then(video_codec_name),
                width: size.map(|(w, _)| w),
                height: size.map(|(_, h)| h),
            },
        ),
        audio: conversion.audio.map(
            |AudioConversion {
                 work,
                 from,
                 to,
                 channels,
             }| AudioConversionView {
                work: match work {
                    AudioWork::Copy => AudioWorkView::Copy,
                    AudioWork::Encode => AudioWorkView::Encode,
                },
                source_codec: from.and_then(audio_codec_name),
                target_codec: to.and_then(audio_codec_name),
                channels,
            },
        ),
        encoder: conversion.encoder.map(|encoder| EncoderView {
            name: encoder.name.to_owned(),
            hardware: encoder.backend != Backend::Software,
            backend: match encoder.backend {
                Backend::VideoToolbox => EncoderBackend::VideoToolbox,
                Backend::Vaapi => EncoderBackend::Vaapi,
                Backend::QuickSync => EncoderBackend::QuickSync,
                Backend::Nvenc => EncoderBackend::Nvenc,
                Backend::Amf => EncoderBackend::Amf,
                Backend::Rkmpp => EncoderBackend::Rkmpp,
                Backend::Software => EncoderBackend::Software,
            },
        }),
        speed: now.and_then(|p| p.speed),
        frames_per_second: now.and_then(|p| p.frames_per_second),
    }
}

/// Names for the sessions on one page, each looked up once. What can't be found is left out.
#[derive(Default)]
struct Names {
    profiles: HashMap<String, Option<String>>,
    devices: HashMap<String, Option<(String, String)>>,
    items: HashMap<String, Option<String>>,
    files: HashMap<String, bool>,
}

impl Names {
    async fn profile(&mut self, state: &AppState, id: &str) -> Result<Option<String>, ApiError> {
        if let Some(found) = self.profiles.get(id) {
            return Ok(found.clone());
        }
        let found = state.db.profile(id).await?.map(|p| p.name);
        self.profiles.insert(id.to_owned(), found.clone());
        Ok(found)
    }

    async fn device(
        &mut self,
        state: &AppState,
        id: &str,
    ) -> Result<Option<(String, String)>, ApiError> {
        if let Some(found) = self.devices.get(id) {
            return Ok(found.clone());
        }
        let found = state.db.device(id).await?.map(|d| (d.name, d.platform));
        self.devices.insert(id.to_owned(), found.clone());
        Ok(found)
    }

    /// The item's title, if the caller may see the item: the caller's own libraries and rating
    /// ceiling apply here too (SRV-036), so an admin with a ceiling isn't told what's above it.
    async fn item(
        &mut self,
        state: &AppState,
        caller: &Principal,
        id: &str,
    ) -> Result<Option<String>, ApiError> {
        if let Some(found) = self.items.get(id) {
            return Ok(found.clone());
        }
        let found = match caller.content_scope() {
            Ok(scope) if scope.max_age.is_some() => state
                .db
                .item_filtered(id, scope.filter())
                .await?
                .map(|i| i.title),
            Ok(_) => state.db.item(id).await?.map(|i| i.title),
            Err(_) => None,
        };
        self.items.insert(id.to_owned(), found.clone());
        Ok(found)
    }

    /// Whether the caller may reach the file, by the same rule as playing it.
    async fn file(
        &mut self,
        state: &AppState,
        caller: &Principal,
        id: &str,
    ) -> Result<bool, ApiError> {
        if let Some(found) = self.files.get(id) {
            return Ok(*found);
        }
        let found = reachable_file(&state.db, caller, id).await?.is_some();
        self.files.insert(id.to_owned(), found);
        Ok(found)
    }

    /// One session as the list shows it. For a caller with a rating ceiling, what it plays is left
    /// out when the caller couldn't reach it themselves: its file, its item and the item's title.
    async fn view(
        &mut self,
        state: &AppState,
        caller: &Principal,
        mut summary: SessionSummary,
    ) -> Result<PlaybackSessionSummary, ApiError> {
        let profile_name = self.profile(state, &summary.profile_id).await?;
        let device = self.device(state, &summary.device_id).await?;
        let item_title = match &summary.item_id {
            Some(id) => self.item(state, caller, id).await?,
            None => None,
        };
        // Only a ceiling can hide anything from someone allowed this list, who reaches every library.
        if caller.rating_ceiling().is_some() {
            let file_reachable = match &summary.file_id {
                Some(id) => self.file(state, caller, id).await?,
                None => false,
            };
            if item_title.is_none() || !file_reachable {
                summary.item_id = None;
                summary.file_id = None;
            }
        }
        let item_title = item_title.filter(|_| summary.item_id.is_some());
        let conversion = match summary.conversion {
            Some(conversion) => {
                let now = state.playback.encode_progress(&summary.id).await;
                Some(conversion_view(conversion, now))
            }
            None => None,
        };
        let (device_name, device_platform) = device.unzip();
        Ok(PlaybackSessionSummary {
            started_at: rfc3339(summary.started_at_ms),
            id: summary.id,
            user_id: summary.user_id,
            profile_id: summary.profile_id,
            device_id: summary.device_id,
            runs_ffmpeg: summary.runs_ffmpeg,
            file_id: summary.file_id,
            item_id: summary.item_id,
            item_title,
            profile_name,
            device_name,
            device_platform,
            duration_ms: summary.duration_ms,
            position_ms: summary.position_ms,
            position_reported_at: summary.position_reported_at_ms.map(rfc3339),
            play_state: play_state_view(summary.play_state),
            conversion,
        })
    }
}

/// How full the disk space for playback segments is (SRV-078). Every session that runs FFmpeg for HLS
/// shares it. Past the limit, the segments used longest ago go first, idle sessions' before the rest, and
/// any that's asked for again is made again.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"used_bytes": 734003200, "max_bytes": 17179869184_u64, "evicted_segments": 12}))]
pub(crate) struct SegmentCacheUsage {
    /// Bytes every session's segments and working files take now, as of the server's latest look.
    pub used_bytes: u64,
    /// The limit, from the `playback.segment_cache_max_mb` setting.
    pub max_bytes: u64,
    /// Segments deleted to keep to the limit since the server started.
    pub evicted_segments: u64,
}

/// One page of playback sessions.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"items": [], "next_cursor": "c2Vzc2lvbnN8MDFK"}))]
pub(crate) struct PlaybackSessionList {
    /// The sessions, in ID order.
    pub items: Vec<PlaybackSessionSummary>,
    /// Pass this as `cursor` for the next page. Left out on the last page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
    /// The disk space segments take, on every page. Left out when the server has no FFmpeg.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub segment_cache: Option<SegmentCacheUsage>,
    /// What the server's computer is doing, on every page (SRV-293). Left out if it couldn't be read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resources: Option<ServerResources>,
}

/// List the playback sessions running now.
///
/// Needs the right to see playback (SRV-286, SRV-221), which owners and admins have. It lists the
/// caller's own sessions and those it may see, the same ones it may stop: everyone's for the owner, and for an admin their own account's and those of accounts below
/// admin. Sessions live in memory, so a restart empties this list. Every page also says how full the
/// disk space for segments is (SRV-078), and how busy the server's processors and graphics are
/// (SRV-293).
///
/// Each session says what it plays, for whom and on what, where its player last said it was, and how
/// the server converts it (SRV-292). The event channel's `playback.session_changed` says when to read
/// this again: a start, a change of state and an end come at once, and a position at most every 5 s.
#[utoipa::path(
    get,
    path = "/api/v1/admin/playback-sessions",
    operation_id = "list_playback_sessions",
    tag = "admin",
    security(("access_token" = [])),
    params(PageQuery),
    responses(
        (status = 200, description = "One page of sessions", body = PlaybackSessionList),
        (status = 400, description = "Bad `limit` or `cursor`", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This account can't do that", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn list_playback_sessions(
    Signed(caller): Signed,
    State(state): State<AppState>,
    ApiQuery(page): ApiQuery<PageQuery>,
) -> Result<Json<PlaybackSessionList>, ApiError> {
    caller.require(Permission::ViewPlayback)?;
    const SCOPE: &str = "playback_sessions";
    let (limit, after) = page.resolve(SCOPE)?;
    let limit_count = usize::try_from(limit).unwrap_or(usize::MAX);
    let mut roles = Roles::default();
    let mut names = Names::default();
    let mut items = Vec::new();
    for summary in state.playback.summaries() {
        if after
            .as_deref()
            .is_some_and(|after| summary.id.as_str() <= after)
        {
            continue;
        }
        if !summary.is_of(&caller) && !roles.may_see(&state, &caller, &summary.user_id).await? {
            continue;
        }
        items.push(names.view(&state, &caller, summary).await?);
        if items.len() == limit_count {
            break;
        }
    }
    let next_cursor = next_cursor(
        SCOPE,
        items.last().map(|s| s.id.as_str()),
        items.len(),
        limit,
    );
    let segment_cache = state.playback.manager().map(|m| {
        let usage = m.cache_usage();
        SegmentCacheUsage {
            used_bytes: usage.used_bytes,
            max_bytes: usage.max_bytes,
            evicted_segments: usage.evicted_segments,
        }
    });
    let resources = state.resources.read().await.map(resources_view);
    Ok(Json(PlaybackSessionList {
        items,
        next_cursor,
        segment_cache,
        resources,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn range(text: &str, length: u64) -> RangeAsked {
        read_range(Some(&HeaderValue::from_str(text).unwrap()), length)
    }

    fn one(first: u64, last: u64) -> RangeAsked {
        RangeAsked::One(ByteRange { first, last })
    }

    #[test]
    fn ranges_read_as_http_says() {
        assert_eq!(read_range(None, 100), RangeAsked::Whole);
        assert_eq!(range("bytes=0-", 100), one(0, 99));
        assert_eq!(range("bytes=0-0", 100), one(0, 0));
        assert_eq!(range("bytes=99-", 100), one(99, 99));
        assert_eq!(range("bytes=10-19", 100), one(10, 19));
        assert_eq!(range("BYTES=10-19", 100), one(10, 19));
        assert_eq!(range("bytes=10-1000", 100), one(10, 99));
        assert_eq!(range("bytes=-1", 100), one(99, 99));
        assert_eq!(range("bytes=-1000", 100), one(0, 99));
        // Another unit isn't ours to read, so it's ignored.
        assert_eq!(range("seconds=1-2", 100), RangeAsked::Whole);
    }

    #[test]
    fn what_cant_be_answered_is_refused() {
        for bad in [
            "bytes=100-",
            "bytes=100-200",
            "bytes=-0",
            "bytes=5-2",
            "bytes=0-1,5-6",
            "bytes=abc",
            "bytes=a-b",
            "bytes=+1-2",
            "bytes=-",
            "bytes=",
            "bytes",
            "bytes=18446744073709551616-",
        ] {
            assert_eq!(range(bad, 100), RangeAsked::Refused, "{bad}");
        }
    }

    #[test]
    fn an_empty_file_has_no_ranges() {
        assert_eq!(read_range(None, 0), RangeAsked::Whole);
        for bad in ["bytes=0-", "bytes=0-0", "bytes=-1"] {
            assert_eq!(range(bad, 0), RangeAsked::Refused, "{bad}");
        }
    }

    #[test]
    fn a_playlist_passes_its_link_to_everything_it_lists_and_nothing_else() {
        let master = "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-STREAM-INF:BANDWIDTH=1,CODECS=\"avc1.640028\"\nmedia.m3u8\n";
        assert_eq!(
            playlist_passing_on(master, "mps_K.B.M"),
            "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-STREAM-INF:BANDWIDTH=1,CODECS=\"avc1.640028\"\nmedia.m3u8?sig=mps_K.B.M\n"
        );
        let media = "#EXTM3U\n#EXT-X-MAP:URI=\"init.mp4\"\n#EXTINF:4.000,\nseg/00000.m4s\n\n#EXTINF:2.000,\nseg/00001.m4s?x=1\n#EXT-X-ENDLIST";
        assert_eq!(
            playlist_passing_on(media, "L"),
            "#EXTM3U\n#EXT-X-MAP:URI=\"init.mp4?sig=L\"\n#EXTINF:4.000,\nseg/00000.m4s?sig=L\n\n#EXTINF:2.000,\nseg/00001.m4s?x=1&sig=L\n#EXT-X-ENDLIST"
        );
        // Two URIs in one tag, and one with no end, which is left alone.
        assert_eq!(
            playlist_passing_on("#EXT-X-MEDIA:URI=\"a\",X=1,URI=\"b\"\n#X:URI=\"c\n", "L"),
            "#EXT-X-MEDIA:URI=\"a?sig=L\",X=1,URI=\"b?sig=L\"\n#X:URI=\"c\n"
        );
    }

    #[test]
    fn a_file_is_never_sent_as_something_a_browser_runs() {
        assert_eq!(media_type(Some("matroska,webm")), "video/x-matroska");
        assert_eq!(media_type(Some("mov,mp4,m4a,3gp,3g2,mj2")), "video/mp4");
        assert_eq!(media_type(Some("mpegts")), "video/mp2t");
        assert_eq!(media_type(Some("html")), "application/octet-stream");
        assert_eq!(media_type(None), "application/octet-stream");
    }
}
