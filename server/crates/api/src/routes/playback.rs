//! Starting a playback session (SRV-060), on the capability report a client sends (SRV-218).
//!
//! **Who decides what.** The client's report says only what the client can play, and the server keeps no
//! device profiles: nothing here reads the report's `model`. Everything else is the server's. The route is
//! `Lan`, the role's limits come from the caller's profile, and the abilities come from the real self-test.
//!
//! An unplayable film is a normal answer, 200 with its reasons and alternatives, and starts nothing. A film
//! that can play is 201, with the session's ID and relative URLs, and it's reachable by the caller at once
//! and by nobody else. Each URL comes twice: once for the bearer token, and once with a signed link for a
//! player that can't send a header (SRV-223). Both are given, because the app's own player is better off
//! with its token, which it can refresh, and a receiver can only take a URL.
//!
//! **A new start on a device stops that device's old session** (core/02 section 8.1: only one session per
//! device). That's also how a player resumes after a long pause, since an idle session goes after
//! ten minutes: POST again with its position. It also means a retry of this POST does no harm, so this route
//! doesn't take `Idempotency-Key`. A start that ends up with nothing to play leaves the old session running
//! if no attempt was made. Once an attempt was made, it has gone.
//!
//! **What the start can't tell you.** FFmpeg runs under a supervisor, so `201` means the session was set up,
//! not that the first segment will come. If it fails later, the client gets that from the media routes, and
//! POSTs again with the route in `excluded_routes`.

use std::collections::BTreeMap;
use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use core_capabilities::{CAPS_SCHEMA_VERSION, DeviceCaps};
use core_decision::{
    Alternative, AlternativeKind, AudioAction, Delivery, ExpectedOutput, Network, Picture,
    PlanStatus, PlaybackPlan, Policy, Reason, ReasonCode, Request, Route, Severity, SubAction,
    SubtitleChoice, SubtitleSettings, UserChoice, Version, VideoAction,
};
use core_mediainfo::{MediaInfo, SubFormat};
use mp_auth::policy::{Limits, Principal};
use mp_auth::{MEDIA_LINK_LIFE_MS, MEDIA_LINK_PARAMETER, MediaTarget};
use mp_db::PlayableFile;
use mp_events::PlayState;
use mp_transcode::{ActiveSession, SessionError};
use serde::{Deserialize, Serialize};
use tracing::Instrument;
use utoipa::ToSchema;

use crate::AppState;
use crate::authn::Signed;
use crate::extract::ApiJson;
use crate::media_files::{DiskProblem, OnDisk, on_disk, reachable_file};
use crate::plan_search::{PlanSearch, ServerNote, Step, SubtitleServing, runnable_alternatives};
use crate::playback::{
    AudioConversion, AudioWork, Conversion, KnownAbilities, LimitHit, MediaFacts, Playback,
    ProbeFailure, Slot, StartFacts, VideoConversion, VideoWork,
};
use crate::problem::{ApiError, Problem};
use crate::profile_settings::{audio_track_for, play_defaults};
use crate::subtitles::{self, SubtitleOffer};

/// How long to tell a client to wait while the self-test runs.
const RETRY_WHILE_TESTING_SECS: u64 = 5;
/// How long to tell a client to wait when a limit is in the way. A place frees up when someone stops,
/// or when an idle session goes (working number).
const RETRY_AT_LIMIT_SECS: u64 = 30;
/// More engines than this isn't a real device, and each one costs planning time for every plan.
const MOST_ENGINES: usize = 8;
/// The same for a client's own list of what has failed.
const MOST_EXCLUDED: usize = 32;

/// A request to play one file.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(example = json!({
    "file_id": "file_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "capabilities": {"schema_version": 3, "surface": "web"},
    "start_ms": 0
}))]
pub(crate) struct StartPlaybackRequest {
    /// The file to play. There's no item model yet, so a file and its one version.
    pub file_id: String,
    /// What this device can play, as the client just measured it. It's the Rust type
    /// `core_capabilities::DeviceCaps` in its serde form, which the shared core writes. This is free-form
    /// here because a typed copy would be several hundred lines kept in step by hand. The server keeps no
    /// device profiles, and never reads `model`.
    #[schema(value_type = Object)]
    pub capabilities: DeviceCaps,
    /// What the person chose, in the serde form of `core_decision::UserChoice`, all its fields. Left out,
    /// the defaults. An alternative in the answer carries the choice that gives it. With no
    /// `quality_cap_kbps`, the profile's saved quality ceiling applies, and with no `audio_track`, the
    /// first track in its saved audio language when the file's default isn't in it
    /// (`GET /api/v1/profiles/{profile_id}/settings`).
    #[serde(default)]
    #[schema(value_type = Option<Object>)]
    pub choice: UserChoice,
    /// Where to start, on the film's own clock. A player resuming after a long pause sends its position.
    #[serde(default)]
    pub start_ms: u64,
    /// The network speed the client measured, if it has. Without one, nothing is assumed.
    pub measured_kbps: Option<u32>,
}

/// Whether anything can play.
#[derive(Clone, Copy, Debug, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PlaybackStatus {
    /// A session is ready.
    Ready,
    /// Nothing can play, the reasons say why, and nothing was started.
    Unplayable,
}

/// How the film gets to the device.
#[derive(Clone, Copy, Debug, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PlaybackMode {
    /// The original file, as it is.
    DirectPlay,
    /// The picture is copied and the server repackages it.
    DirectStream,
    /// The server re-encodes the picture.
    Transcode,
}

/// What kind of thing `play` is.
#[derive(Clone, Copy, Debug, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PlaybackUrlKind {
    /// The original file, read with `Range`, through the session (`/media/sessions/{id}/file`).
    File,
    /// An HLS master playlist.
    Hls,
    /// One live Matroska stream.
    Matroska,
}

/// Where to go next. All relative to the server's own address. `play`, `stop` and `stream_status` take the
/// bearer token. `signed_play` and `signed_stream_status` are the same addresses with a signed link in them,
/// for a player that can't send a header, such as an AirPlay or Cast receiver (SRV-223).
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({
    "kind": "hls",
    "play": "/media/sessions/01J9ZZZZZZZZZZZZZZZZZZZZZZ/master.m3u8",
    "signed_play": "/media/sessions/01J9ZZZZZZZZZZZZZZZZZZZZZZ/master.m3u8?sig=mps_AAAAAAAA.c2Vzc2lvbg.AAAA",
    "signed_until_ms": 1800014400000_i64,
    "stop": "/api/v1/playback/sessions/01J9ZZZZZZZZZZZZZZZZZZZZZZ"
}))]
pub(crate) struct PlaybackUrls {
    /// What `play` is.
    pub kind: PlaybackUrlKind,
    /// What the player opens, with the bearer token.
    pub play: String,
    /// `play` with a signed link in its query, which needs no header. It works only for this caller's
    /// device, only until `signed_until_ms`, and only while that device stays signed in. A playlist fetched
    /// with it lists every URI with the same link. Treat it like a token: anyone holding it can play.
    pub signed_play: String,
    /// When the signed links stop working, in milliseconds since 1970. After that, start again.
    pub signed_until_ms: i64,
    /// `DELETE` this to stop. Only with the bearer token, so a receiver can't stop anything.
    pub stop: String,
    /// How a Matroska stream is going, which also says which route to report if it failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stream_status: Option<String>,
    /// `stream_status` with the same signed link.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub signed_stream_status: Option<String>,
}

/// What a subtitle track is made of.
#[derive(Clone, Copy, Debug, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PlaybackSubtitleKind {
    /// Words, which the server gives as WebVTT.
    Text,
    /// Pictures (PGS, VobSub, DVB), which only a player that draws them can show, from the original
    /// file. They can't become WebVTT.
    Image,
}

/// One subtitle track the film offers (SRV-100): its own, then any files beside it.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({
    "id": 3,
    "language": "en",
    "title": "SDH",
    "is_forced": false,
    "is_default": false,
    "is_hearing_impaired": true,
    "kind": "text",
    "format": "srt",
    "beside": false,
    "chosen": true,
    "in_play": false,
    "url": "/media/sessions/01J9ZZZZZZZZZZZZZZZZZZZZZZ/subtitles/3.vtt",
    "signed_url": "/media/sessions/01J9ZZZZZZZZZZZZZZZZZZZZZZ/subtitles/3.vtt?sig=mps_AAAAAAAA.c2Vzc2lvbg.AAAA"
}))]
pub(crate) struct PlaybackSubtitle {
    /// Send `{"Track": id}` as `choice.subtitles` to pick it. A track inside the film keeps its stream
    /// index. A file beside it is numbered from 10000, and the number holds only for this start.
    pub id: u32,
    /// Its language tag, such as `en` or `pt-BR`, if it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// Its title, as the film names it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Shown only for the parts of the dialogue in another language.
    pub is_forced: bool,
    /// The film says to show it when nothing else is chosen. Never set for a file beside the film.
    pub is_default: bool,
    /// It describes sounds too, for people who are deaf or hard of hearing (SDH).
    pub is_hearing_impaired: bool,
    /// Text or pictures.
    pub kind: PlaybackSubtitleKind,
    /// Its own format: `srt`, `ass`, `webvtt`, `mov_text`, `ttml`, `cea608`, `pgs`, `vobsub`, `dvb` or
    /// `other`.
    pub format: String,
    /// A file beside the film rather than a track inside it.
    pub beside: bool,
    /// The plan shows this one.
    pub chosen: bool,
    /// It's inside what `play` sends, the original file, so a player can show it from there. Anything
    /// else reaches a player only from `url`.
    pub in_play: bool,
    /// Where to get it as WebVTT (`text/vtt`, UTF-8), with the bearer token. Only when a session started
    /// and the server can give this track: never for pictures, and for a track inside the film only when
    /// the server has FFmpeg.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// `url` with the session's signed link, like `signed_play`, for a player that can't send a header.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub signed_url: Option<String>,
}

/// One thing the decision did or the server had to do.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({
    "code": "DV.PROFILE7_CONVERTED",
    "severity": "diagnostic",
    "message": "This Dolby Vision file was converted to a form this device can play.",
    "params": {}
}))]
pub(crate) struct PlaybackReason {
    /// The stable code. Clients branch on this, never on the words.
    pub code: String,
    /// Who it's for. `blocking` is the only one presented as a stop, and `subtitle_error` is shown with
    /// the film still playing.
    pub severity: PlaybackSeverity,
    /// Plain words. Fallback text until CORE-047 gives each client its own.
    pub message: String,
    /// Details, such as a limit in kbps. Never a path or a title.
    pub params: BTreeMap<String, String>,
}

/// Who a reason is for.
#[derive(Clone, Copy, Debug, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PlaybackSeverity {
    /// For the support bundle and admins.
    Admin,
    /// For the session timeline and stats.
    Diagnostic,
    /// A subtitle track that was wanted can't be shown, and the film keeps playing.
    SubtitleError,
    /// Playback stopped.
    Blocking,
}

/// What the screen will show.
#[derive(Clone, Copy, Debug, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PlaybackPicture {
    /// Nothing.
    None,
    /// SDR.
    Sdr,
    /// HLG on a screen that doesn't know it: less saturated and a little dark.
    HlgAsSdr,
    /// HLG.
    Hlg,
    /// HDR10.
    Hdr10,
    /// HDR10+.
    Hdr10Plus,
    /// Dolby Vision.
    DolbyVision,
}

/// What the person should expect.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"picture": "hdr10", "has_atmos": false, "channels": 6}))]
pub(crate) struct PlaybackExpected {
    /// The picture.
    pub picture: PlaybackPicture,
    /// Atmos reaches the room.
    pub has_atmos: bool,
    /// Channels of sound.
    pub channels: u8,
}

/// The plan's facts. Each free-form one here is that field of `core_decision::PlaybackPlan` in its serde
/// form, because the apps read it with the same crate.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({
    "engine": "avplayer",
    "version_id": "file_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "delivery": "DirectPlay",
    "video": "Copy",
    "audio": {"Copy": {"track": 1}},
    "subtitles": "Off",
    "expected": {"picture": "hdr10", "has_atmos": false, "channels": 6},
    "ladder_step": 1
}))]
pub(crate) struct PlaybackPlanFacts {
    /// Which engine on the device this plan is for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub engine: Option<String>,
    /// Which version of the item. Today that's the file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version_id: Option<String>,
    /// `Delivery`.
    pub delivery: serde_json::Value,
    /// `VideoAction`.
    pub video: serde_json::Value,
    /// `AudioAction`.
    pub audio: serde_json::Value,
    /// `SubAction`.
    pub subtitles: serde_json::Value,
    /// `SubtitleError`, when a wanted track can't be shown and the film plays on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitle_error: Option<serde_json::Value>,
    /// `DisplayRequest`, when the screen should change mode.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_request: Option<serde_json::Value>,
    /// What the person should expect.
    pub expected: PlaybackExpected,
    /// Which rung of the ladder this reached, 1 to 8. 0 if nothing can play.
    pub ladder_step: u8,
}

/// Something the person can pick instead.
#[derive(Clone, Copy, Debug, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PlaybackAlternativeKind {
    /// Another file of this item.
    OtherVersion,
    /// Another sound track.
    OtherAudioTrack,
    /// Convert only the sound.
    ConvertAudioOnly,
    /// Turn subtitles off.
    TurnSubtitlesOff,
    /// Another engine on this device.
    OtherEngine,
    /// Play the Dolby Vision base layer.
    PlayBaseLayer,
    /// Convert the picture on the server.
    ConvertOnServer,
    /// Lower the quality.
    LowerQuality,
}

/// One other way of playing this, already checked against what this server can really run.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({
    "kind": "convert_on_server",
    "choice": {"convert_video": true},
    "mode": "transcode",
    "expected": {"picture": "sdr", "has_atmos": false, "channels": 2}
}))]
pub(crate) struct PlaybackAlternative {
    /// What it is.
    pub kind: PlaybackAlternativeKind,
    /// Send this back as `choice` to get it. The serde form of `core_decision::UserChoice`.
    pub choice: serde_json::Value,
    /// How the film would get to the device.
    pub mode: PlaybackMode,
    /// What the person should expect.
    pub expected: PlaybackExpected,
}

/// The answer to a start: a session to play, or why there isn't one.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({
    "status": "ready",
    "session_id": "01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "mode": "direct_play",
    "urls": {
        "kind": "file",
        "play": "/media/sessions/01J9ZZZZZZZZZZZZZZZZZZZZZZ/file",
        "signed_play": "/media/sessions/01J9ZZZZZZZZZZZZZZZZZZZZZZ/file?sig=mps_AAAAAAAA.c2Vzc2lvbg.AAAA",
        "signed_until_ms": 1800014400000_i64,
        "stop": "/api/v1/playback/sessions/01J9ZZZZZZZZZZZZZZZZZZZZZZ"
    },
    "plan": {
        "engine": "avplayer",
        "version_id": "file_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
        "delivery": "DirectPlay",
        "video": "Copy",
        "audio": {"Copy": {"track": 1}},
        "subtitles": "Off",
        "expected": {"picture": "hdr10", "has_atmos": false, "channels": 6},
        "ladder_step": 1
    },
    "subtitles": [],
    "reasons": [],
    "alternatives": [],
    "decision_rules_version": 5
}))]
pub(crate) struct PlaybackAnswer {
    /// Whether anything can play.
    pub status: PlaybackStatus,
    /// The session. Left out if nothing was started.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    /// How it reaches the device. Left out if nothing was started.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<PlaybackMode>,
    /// Where to go next. Left out if nothing was started.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub urls: Option<PlaybackUrls>,
    /// What's going to happen.
    pub plan: PlaybackPlanFacts,
    /// Every subtitle track the film offers, with a WebVTT URL for each the server can give once a session
    /// started. Which one shows is `plan.subtitles`, and `chosen` here. With nothing picked in `choice`,
    /// the profile's saved `subtitle_language` picks one, or else a forced track in the sound's language.
    /// Always sent. Not required, so a client keeps reading a server from before SRV-100.
    #[schema(required = false)]
    pub subtitles: Vec<PlaybackSubtitle>,
    /// Why, in codes and plain words.
    pub reasons: Vec<PlaybackReason>,
    /// What else could be picked.
    pub alternatives: Vec<PlaybackAlternative>,
    /// Which rules made this, so that a client's own answer can be told apart from the server's.
    pub decision_rules_version: u32,
}

/// What a player says it's doing (SRV-292).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PlayStateView {
    /// Its player hasn't said yet.
    NotReported,
    /// Playing.
    Playing,
    /// Paused.
    Paused,
    /// Waiting for data.
    Buffering,
}

pub(crate) fn play_state_view(state: PlayState) -> PlayStateView {
    match state {
        PlayState::NotReported => PlayStateView::NotReported,
        PlayState::Playing => PlayStateView::Playing,
        PlayState::Paused => PlayStateView::Paused,
        PlayState::Buffering => PlayStateView::Buffering,
    }
}

/// What a player can say it's doing. It can't say it hasn't said.
#[derive(Clone, Copy, Debug, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ReportedPlayState {
    /// Playing.
    Playing,
    /// Paused.
    Paused,
    /// Waiting for data.
    Buffering,
}

/// Where a session's player is and what it's doing.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(example = json!({"position_ms": 754000, "state": "playing"}))]
pub(crate) struct PlaybackProgress {
    /// Where it is, on the film's own clock, in milliseconds. Past the film's end counts as the end.
    pub position_ms: u64,
    /// What it's doing.
    pub state: ReportedPlayState,
}

/// Say where a session's player is.
///
/// A player sends this every few seconds while it plays, and at once when it pauses, resumes or
/// starts waiting for data. Only the session's own account and profile may, from any of its devices.
/// To anyone else the session answers just as one that doesn't exist. Admins see the latest in
/// `GET /api/v1/admin/playback-sessions`, and a change of state reaches their event channel at once,
/// a position on its own at most every 5 seconds (`playback.session_changed`). It doesn't keep a
/// session from going idle: only fetching its media does.
#[utoipa::path(
    put,
    path = "/api/v1/playback/sessions/{session_id}/progress",
    operation_id = "report_playback_progress",
    tag = "playback",
    security(("access_token" = [])),
    params(("session_id" = String, Path, description = "The session")),
    request_body = PlaybackProgress,
    responses(
        (status = 204, description = "Taken"),
        (status = 400, description = "The body is wrong", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "This caller has no such session", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn report_playback_progress(
    Signed(caller): Signed,
    State(state): State<AppState>,
    Path(session_id): Path<String>,
    ApiJson(body): ApiJson<PlaybackProgress>,
) -> Result<StatusCode, ApiError> {
    let reported = match body.state {
        ReportedPlayState::Playing => PlayState::Playing,
        ReportedPlayState::Paused => PlayState::Paused,
        ReportedPlayState::Buffering => PlayState::Buffering,
    };
    state
        .playback
        .report_progress(&session_id, &caller, body.position_ms, reported)
        .map(|()| StatusCode::NO_CONTENT)
        .ok_or_else(|| {
            ApiError::new(
                StatusCode::NOT_FOUND,
                "PLAYBACK.SESSION_NOT_FOUND",
                "That playback session doesn't exist.",
            )
        })
}

fn file_not_found() -> ApiError {
    ApiError::new(
        StatusCode::NOT_FOUND,
        "PLAYBACK.FILE_NOT_FOUND",
        "That file doesn't exist.",
    )
}

fn file_missing() -> ApiError {
    ApiError::new(
        StatusCode::CONFLICT,
        "PLAYBACK.FILE_MISSING",
        "This file isn't where it was. Check the library's folder is there, then scan it again.",
    )
}

fn file_unreadable() -> ApiError {
    ApiError::new(
        StatusCode::CONFLICT,
        "PLAYBACK.FILE_UNREADABLE",
        "The scan couldn't read this file, so it can't play.",
    )
}

fn file_changed() -> ApiError {
    ApiError::new(
        StatusCode::CONFLICT,
        "PLAYBACK.FILE_CHANGED",
        "This file has changed since the last scan. Scan the library again.",
    )
}

fn start_failed() -> ApiError {
    ApiError::new(
        StatusCode::INTERNAL_SERVER_ERROR,
        "PLAYBACK.START_FAILED",
        "This film couldn't be started.",
    )
}

fn limit_error(hit: LimitHit) -> ApiError {
    match hit {
        LimitHit::ProfileStreams => ApiError::new(
            StatusCode::TOO_MANY_REQUESTS,
            "PLAYBACK.TOO_MANY_STREAMS",
            "This profile is already playing as many films as it's allowed. Stop one first.",
        ),
        LimitHit::ServerFfmpeg => ApiError::new(
            StatusCode::TOO_MANY_REQUESTS,
            "PLAYBACK.SERVER_BUSY",
            "This server is converting as many films as it can. Try again soon.",
        ),
    }
    .with_retry_after(RETRY_AT_LIMIT_SECS)
}

fn check_report(body: &StartPlaybackRequest) -> Result<(), ApiError> {
    let invalid = |field: &str, code: &str, title: &str| {
        Err(ApiError::invalid_field(field, code, title.to_owned()))
    };
    let caps = &body.capabilities;
    if caps.schema_version == 0 || caps.schema_version > CAPS_SCHEMA_VERSION {
        return invalid(
            "capabilities.schema_version",
            "PLAYBACK.CAPS_VERSION_UNKNOWN",
            "This server doesn't know that version of the capability report.",
        );
    }
    if caps.engines.is_empty() || caps.engines.len() > MOST_ENGINES {
        return invalid(
            "capabilities.engines",
            "REQUEST.OUT_OF_RANGE",
            "A capability report has between 1 and 8 engines.",
        );
    }
    let choice = &body.choice;
    if choice.excluded_routes.len() > MOST_EXCLUDED || choice.excluded_engines.len() > MOST_EXCLUDED
    {
        return invalid(
            "choice",
            "REQUEST.OUT_OF_RANGE",
            "That's more failed routes or engines than a real film can have.",
        );
    }
    if choice
        .version
        .as_ref()
        .is_some_and(|version| version != &body.file_id)
    {
        return invalid(
            "choice.version",
            "REQUEST.INVALID",
            "A file has one version today, and its ID is the file's.",
        );
    }
    Ok(())
}

/// The caller's limits. A stored value replaces the role's default, as `routes/users.rs` shows them. The
/// role is the one that counts on this device, so a kiosk is held to a kiosk's limits.
pub(crate) async fn limits_of(state: &AppState, caller: &Principal) -> Result<Limits, ApiError> {
    let defaults = caller.effective_role().default_limits();
    let Some(row) = state.db.profile(&caller.profile_id).await? else {
        return Ok(defaults);
    };
    Ok(Limits {
        max_streams: row.max_streams.or(defaults.max_streams),
        max_bitrate_kbps: row.max_bitrate_kbps.or(defaults.max_bitrate_kbps),
        can_download: row.can_download.map_or(defaults.can_download, |v| v != 0),
        ..defaults
    })
}

fn policy_from(limits: &Limits) -> Policy {
    Policy {
        role_cap_kbps: limits
            .max_bitrate_kbps
            .map(|kbps| u32::try_from(kbps.max(0)).unwrap_or(u32::MAX)),
        // `Limits` has no height, so no role has a height limit yet. SRV-063 is where it would come from.
        role_max_height: None,
        ..Policy::default()
    }
}

/// Start playing a file.
///
/// The server decides how, from what the device reports, the caller's limits and what this server has
/// really tested. `201` has a session, and `200` means nothing can play, with the reasons and what else could
/// be picked. A file the caller can't reach answers just as one that doesn't exist. Starting again on the
/// same device stops its old session, which is how a player resumes after a long pause.
#[utoipa::path(
    post,
    path = "/api/v1/playback/sessions",
    operation_id = "start_playback_session",
    tag = "playback",
    security(("access_token" = [])),
    request_body = StartPlaybackRequest,
    responses(
        (status = 200, description = "Nothing can play this on this device, and nothing was started", body = PlaybackAnswer),
        (status = 201, description = "A session is ready", body = PlaybackAnswer,
            headers(("location" = String, description = "The session, for stopping it"))),
        (status = 400, description = "The body or the capability report is wrong", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The profile is outside its time windows (`POLICY.OUTSIDE_TIME_WINDOW`)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "This caller has no such file", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The file is missing, unreadable, or changed since the last scan", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "A limit is in the way, and `code` says which: `PLAYBACK.TOO_MANY_STREAMS` for this profile, `PLAYBACK.SERVER_BUSY` for the server. Sends `Retry-After`", body = Problem, content_type = "application/problem+json"),
        (status = 500, description = "It couldn't be started", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "The server is still testing what it can do, or can't read this file's facts now. Sends `Retry-After` when that's known", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn start_playback_session(
    Signed(caller): Signed,
    State(state): State<AppState>,
    ApiJson(body): ApiJson<StartPlaybackRequest>,
) -> Result<Response, ApiError> {
    // Outside its time windows a profile is told so, rather than that the file isn't there (SRV-037).
    caller.require_within_time_window()?;
    check_report(&body)?;
    // In a task of its own, so a client hanging up partway can't leave a started session with no owner.
    // Dropping this handler's future drops only the wait.
    let started = tokio::spawn(start(state, caller, body).in_current_span())
        .await
        .map_err(|_| ApiError::internal())??;
    Ok(started.into_response())
}

/// What the route answers with.
struct Started(StatusCode, PlaybackAnswer);

impl IntoResponse for Started {
    fn into_response(self) -> Response {
        let Started(status, answer) = self;
        let location = answer.urls.as_ref().map(|urls| urls.stop.clone());
        let mut response = (status, Json(answer)).into_response();
        if let Some(value) = location.and_then(|l| l.parse().ok()) {
            response.headers_mut().insert(header::LOCATION, value);
        }
        response
    }
}

async fn start(
    state: AppState,
    caller: Principal,
    body: StartPlaybackRequest,
) -> Result<Started, ApiError> {
    // Library scans give way from here to the end of the start (SRV-041). A session that starts holds
    // the gate on its own after that.
    let _scans_wait = state.playback.scan_hold();
    let file = reachable_file(&state.db, &caller, &body.file_id)
        .await?
        .ok_or_else(file_not_found)?;
    if file.missing_since_ms.is_some() {
        return Err(file_missing());
    }
    if file.probe_status != "ok" {
        return Err(file_unreadable());
    }
    let found = on_disk(&file).await.map_err(|problem| match problem {
        DiskProblem::Gone | DiskProblem::OutsideFolder => file_missing(),
        DiskProblem::Changed => file_changed(),
    })?;
    let Some(known) = state.playback.abilities() else {
        return Err(ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "PLAYBACK.STILL_TESTING",
            "This server is still testing what it can do. Try again in a moment.",
        )
        .with_retry_after(RETRY_WHILE_TESTING_SECS));
    };
    let facts = state
        .playback
        .facts_for(
            &file.id,
            found.size_bytes,
            found.modified_at_ms,
            &found.path,
        )
        .await
        .map_err(|failure| match failure {
            ProbeFailure::Unreadable => file_unreadable(),
            ProbeFailure::TimedOut => ApiError::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "PLAYBACK.FILE_SLOW",
                "This file took too long to read. Try again in a moment.",
            )
            .with_retry_after(RETRY_WHILE_TESTING_SECS),
            // Nothing stored can stand in. The rows don't hold what the decision needs, and it isn't guessed.
            ProbeFailure::NoTool => ApiError::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "PLAYBACK.FACTS_UNAVAILABLE",
                "This server has no ffprobe to read the file with.",
            )
            .retryable(),
        })?;
    let limits = limits_of(&state, &caller).await?;
    let client_asked_to_convert = body.choice.convert_video;
    // The film's subtitles: its own tracks, and the files beside it the last scan found (SRV-100).
    let titles = state.db.subtitle_track_titles(&file.id).await?;
    let beside = state.db.subtitle_sidecars(&file.id).await?;
    let offers = subtitles::offers(&facts.media, &titles, &beside);
    let serving = subtitles::serving(&offers, state.playback.manager().is_some());
    // The profile's saved settings fill in what the client didn't choose (SRV-294, SRV-100).
    let mut choice = body.choice;
    let subtitles_left_open = choice.subtitles == SubtitleChoice::Automatic;
    if choice.quality_cap_kbps.is_none() || choice.audio_track.is_none() || subtitles_left_open {
        let stored = state.db.profile_settings(&caller.profile_id).await?;
        let defaults = play_defaults(stored.as_deref(), limits.max_bitrate_kbps);
        if choice.quality_cap_kbps.is_none() {
            choice.quality_cap_kbps = defaults.quality_cap_kbps;
        }
        if choice.audio_track.is_none() {
            choice.audio_track = defaults
                .audio_language
                .as_deref()
                .and_then(|language| audio_track_for(language, &facts.media));
        }
        if subtitles_left_open {
            let media = &facts.media;
            let sound = choice
                .audio_track
                .and_then(|index| media.audio.iter().find(|a| a.index == index))
                .or_else(|| media.default_audio())
                .and_then(|a| a.language.as_deref());
            let language = defaults.subtitle_language.as_deref();
            if let Some(id) = subtitles::default_pick(&offers, language, sound) {
                choice.subtitles = SubtitleChoice::Track(id);
            }
        }
    }
    let request = Request {
        versions: vec![Version {
            id: file.id.clone(),
            media: subtitles::with_beside(&facts.media, &offers),
        }],
        caps: body.capabilities,
        policy: policy_from(&limits),
        // The server only binds to this computer today, so every caller is on it. Nothing grants anything
        // by source address (RA-7). SRV-063 decides this properly, when remote access exists.
        network: Network {
            route: Route::Lan,
            measured_kbps: body.measured_kbps,
        },
        server: known.abilities.clone(),
        choice,
        // What a subtitle error may offer from connected subtitle services. No service can be connected
        // yet (SRV-269, SRV-270, CORE-167), and a profile's settings hold none, so there's nothing to
        // offer. The plan search passes this on to every plan it asks for.
        subtitle_settings: SubtitleSettings::default(),
    };
    let run = Run {
        playback: state.playback.clone(),
        caller: &caller,
        file: &file,
        found: &found,
        facts: &facts,
        known: &known,
        start_ms: body.start_ms,
        max_streams: limits.max_streams,
        offers: &offers,
        serving: &serving,
    };
    let (status, session, mut plan, search) = run.search_and_start(request).await?;
    search.tidy(&mut plan, client_asked_to_convert);
    runnable_alternatives(&mut plan, search.request(), search.serving());
    let notes = search.notes();
    let mut answer = answer(plan, session, &notes, &offers, &serving);
    if answer.urls.is_some() {
        sign_urls(&state, &caller, &mut answer)?;
    }
    Ok(Started(status, answer))
}

/// Fills in the signed links. Every URL is a route of the session, direct play's file and the subtitles
/// included (SRV-290, SRV-100), so they share one link, which names this caller's device.
fn sign_urls(
    state: &AppState,
    caller: &Principal,
    answer: &mut PlaybackAnswer,
) -> Result<(), ApiError> {
    let now = mp_db::now_ms();
    let until = now.saturating_add(MEDIA_LINK_LIFE_MS);
    let (Some(session_id), Some(urls)) = (answer.session_id.as_deref(), answer.urls.as_mut())
    else {
        return Err(ApiError::internal());
    };
    let link = state.auth.media_links().sign(
        MediaTarget::Session,
        session_id,
        &caller.device_id,
        until,
        now,
    )?;
    let signed = |uri: &str| format!("{uri}?{MEDIA_LINK_PARAMETER}={link}");
    urls.signed_stream_status = urls.stream_status.as_deref().map(signed);
    urls.signed_play = signed(&urls.play);
    urls.signed_until_ms = until;
    for subtitle in &mut answer.subtitles {
        subtitle.signed_url = subtitle.url.as_deref().map(signed);
    }
    Ok(())
}

/// A session that was started: its ID, and where to go.
struct Running {
    id: String,
    kind: PlaybackUrlKind,
}

struct Run<'a> {
    playback: Arc<Playback>,
    caller: &'a Principal,
    file: &'a PlayableFile,
    found: &'a OnDisk,
    facts: &'a MediaFacts,
    known: &'a KnownAbilities,
    start_ms: u64,
    max_streams: Option<i64>,
    /// The film's subtitles, which the session keeps for its subtitle route.
    offers: &'a [SubtitleOffer],
    serving: &'a SubtitleServing,
}

impl Run<'_> {
    /// Walks plans until one runs or none is left. A limit is only checked once there's something to
    /// start, because an unplayable film uses nothing.
    async fn search_and_start(
        &self,
        request: Request,
    ) -> Result<(StatusCode, Option<Running>, PlaybackPlan, PlanSearch), ApiError> {
        let mut search = PlanSearch::new(request).with_subtitles(self.serving.clone());
        let mut slot: Option<Slot> = None;
        loop {
            let plan = match search.next() {
                Step::Serve(plan) => plan,
                Step::Unplayable(plan) => return Ok((StatusCode::OK, None, plan, search)),
                Step::GaveUp => {
                    tracing::error!("no plan settled within the bound");
                    return Err(start_failed());
                }
            };
            let needs_ffmpeg = plan.delivery != Delivery::DirectPlay;
            match &mut slot {
                Some(held) => held
                    .needs_ffmpeg(needs_ffmpeg, &self.caller.device_id)
                    .map_err(limit_error)?,
                None => {
                    let (held, to_stop) = self
                        .playback
                        .admit(self.caller, self.max_streams, needs_ffmpeg)
                        .map_err(limit_error)?;
                    slot = Some(held);
                    self.playback.stop_all_of(to_stop).await;
                }
            }
            if !needs_ffmpeg {
                let Some(held) = slot.take() else {
                    return Err(ApiError::internal());
                };
                let (id, to_stop) =
                    held.commit_direct(&self.file.id, self.caller, self.start_facts(None));
                self.playback.stop_all_of(to_stop).await;
                let running = Running {
                    id,
                    kind: PlaybackUrlKind::File,
                };
                return Ok((StatusCode::CREATED, Some(running), plan, search));
            }
            match self.start_on_manager(&plan).await {
                Ok(session) => {
                    let Some(held) = slot.take() else {
                        return Err(ApiError::internal());
                    };
                    let conversion = conversion_of(&plan, &self.facts.media, &session);
                    let facts = self.start_facts(conversion);
                    let running = self.own_or_stop(held, &session, facts).await?;
                    return Ok((StatusCode::CREATED, Some(running), plan, search));
                }
                Err(error) => {
                    let kind = error_kind(&error);
                    match error.failed_route() {
                        Some(route) if search.failed(route) => {
                            tracing::warn!(kind, "a route failed at start, so looking for another");
                        }
                        // The same route twice, or a failure that names none. No other plan would help.
                        _ => {
                            tracing::error!(kind, "a session couldn't be started");
                            return Err(start_failed());
                        }
                    }
                }
            }
        }
    }

    async fn start_on_manager(&self, plan: &PlaybackPlan) -> Result<ActiveSession, SessionError> {
        let (Some(manager), Some(report), Some(cube_dir)) = (
            self.playback.manager(),
            self.known.report.as_ref(),
            self.playback.cube_dir(),
        ) else {
            // Abilities that say it can, with nothing to do it with. A real server can't get here.
            return Err(SessionError::Stopped);
        };
        manager
            .start_from_plan(
                plan,
                &self.facts.media,
                report,
                &self.found.path,
                self.facts.claimed_peak_nits,
                &cube_dir,
                self.start_ms,
            )
            .await
    }

    /// What an admin's list shows of this start (SRV-292).
    fn start_facts(&self, conversion: Option<Conversion>) -> StartFacts {
        StartFacts {
            item_id: self.file.item_id.clone(),
            duration_ms: self.facts.media.duration_ms,
            start_ms: self.start_ms,
            conversion,
            subtitles: self.offers.to_vec(),
        }
    }

    /// Gives a session its owner, or stops it, so nothing runs that nobody can reach.
    async fn own_or_stop(
        &self,
        slot: Slot,
        session: &ActiveSession,
        facts: StartFacts,
    ) -> Result<Running, ApiError> {
        let id = session.id().to_owned();
        match slot.commit_ffmpeg(&id, self.caller, &self.file.id, facts) {
            Ok(to_stop) => {
                self.playback.stop_all_of(to_stop).await;
                let kind = match session {
                    ActiveSession::DolbyVisionMatroska(_) | ActiveSession::PlainMatroska(_) => {
                        PlaybackUrlKind::Matroska
                    }
                    ActiveSession::Transcode(_)
                    | ActiveSession::DolbyVision(_)
                    | ActiveSession::Remux(_) => PlaybackUrlKind::Hls,
                };
                Ok(Running { id, kind })
            }
            Err(_) => {
                self.playback.stop_all_of(vec![id]).await;
                tracing::error!("a session couldn't be given its owner, so it was stopped");
                Err(start_failed())
            }
        }
    }
}

/// How the server converts a session it started, from its plan, the file's facts and the session itself
/// (SRV-292). The plan says what happens to each track, the file what each track was, and the session
/// which encoder it really chose. Nothing here is guessed: a track the probe didn't describe has no
/// codec.
fn conversion_of(
    plan: &PlaybackPlan,
    media: &MediaInfo,
    session: &ActiveSession,
) -> Option<Conversion> {
    let container = match plan.delivery {
        Delivery::DirectStream { container } | Delivery::Transcode { container } => container,
        Delivery::DirectPlay | Delivery::None => return None,
    };
    let source_video = media.main_video().map(|v| v.codec);
    let encoded = |work, encode: core_decision::Encode| VideoConversion {
        work,
        from: source_video,
        to: Some(encode.codec),
        size: Some((encode.width & !1, encode.height & !1)),
    };
    let copied = |work| VideoConversion {
        work,
        from: source_video,
        to: source_video,
        size: None,
    };
    let video = match plan.video {
        VideoAction::None => None,
        // The player maps the picture itself, so the server only copies it.
        VideoAction::Copy
        | VideoAction::ClientToneMap { .. }
        | VideoAction::ClientConvertPrimaries => Some(copied(VideoWork::Copy)),
        VideoAction::DvRewrite { .. } => Some(copied(VideoWork::DolbyVisionRewrite)),
        VideoAction::ToneMap { encode, .. } => Some(encoded(VideoWork::ToneMap, encode)),
        VideoAction::Transcode { encode } => Some(encoded(VideoWork::Encode, encode)),
    };
    let source_audio = |track: u32| {
        media
            .audio
            .iter()
            .find(|a| a.index == track)
            .map(|a| a.codec)
    };
    let audio = match plan.audio {
        AudioAction::None => None,
        AudioAction::Copy { track }
        | AudioAction::Passthrough { track, .. }
        | AudioAction::ClientDecodeToPcm { track, .. } => Some(AudioConversion {
            work: AudioWork::Copy,
            from: source_audio(track),
            to: source_audio(track),
            channels: None,
        }),
        AudioAction::Transcode {
            track,
            codec,
            channels,
        } => Some(AudioConversion {
            work: AudioWork::Encode,
            from: source_audio(track),
            to: Some(codec),
            channels: Some(channels),
        }),
    };
    let encoder = match session {
        ActiveSession::Transcode(encoding) => Some(encoding.encoder()),
        _ => None,
    };
    Some(Conversion {
        container,
        video,
        audio,
        encoder,
    })
}

/// Which failure this was, for the log. Not the error's own text, which can hold FFmpeg's words, and so a
/// path or a title. Where the filter can't see those, this can't leak them.
fn error_kind(error: &SessionError) -> &'static str {
    match error {
        SessionError::NoSuchSegment(_) => "no_such_segment",
        SessionError::Failed(_) => "ffmpeg_failed",
        SessionError::DvFailed(_) => "dv_failed",
        SessionError::RemuxFailed(_) => "remux_failed",
        SessionError::TimedOut => "timed_out",
        SessionError::Stopped => "stopped",
        SessionError::Index(_) => "index_failed",
        SessionError::Stream(_) => "stream_failed",
        SessionError::Superseded => "superseded",
        SessionError::OtherRoute => "other_route",
        SessionError::Plan(_) => "plan_refused",
        SessionError::Io(_) => "file_error",
    }
}

fn value_of<T: Serialize>(value: &T) -> serde_json::Value {
    serde_json::to_value(value).unwrap_or(serde_json::Value::Null)
}

fn picture_of(picture: Picture) -> PlaybackPicture {
    match picture {
        Picture::None => PlaybackPicture::None,
        Picture::Sdr => PlaybackPicture::Sdr,
        Picture::HlgAsSdr => PlaybackPicture::HlgAsSdr,
        Picture::Hlg => PlaybackPicture::Hlg,
        Picture::Hdr10 => PlaybackPicture::Hdr10,
        Picture::Hdr10Plus => PlaybackPicture::Hdr10Plus,
        Picture::DolbyVision => PlaybackPicture::DolbyVision,
    }
}

fn expected_of(expected: ExpectedOutput) -> PlaybackExpected {
    PlaybackExpected {
        picture: picture_of(expected.picture),
        has_atmos: expected.atmos,
        channels: expected.channels,
    }
}

fn mode_of(delivery: Delivery) -> Option<PlaybackMode> {
    match delivery {
        Delivery::DirectPlay => Some(PlaybackMode::DirectPlay),
        Delivery::DirectStream { .. } => Some(PlaybackMode::DirectStream),
        Delivery::Transcode { .. } => Some(PlaybackMode::Transcode),
        Delivery::None => None,
    }
}

fn alternative_kind(kind: AlternativeKind) -> PlaybackAlternativeKind {
    match kind {
        AlternativeKind::OtherVersion => PlaybackAlternativeKind::OtherVersion,
        AlternativeKind::OtherAudioTrack => PlaybackAlternativeKind::OtherAudioTrack,
        AlternativeKind::ConvertAudioOnly => PlaybackAlternativeKind::ConvertAudioOnly,
        AlternativeKind::TurnSubtitlesOff => PlaybackAlternativeKind::TurnSubtitlesOff,
        AlternativeKind::OtherEngine => PlaybackAlternativeKind::OtherEngine,
        AlternativeKind::PlayBaseLayer => PlaybackAlternativeKind::PlayBaseLayer,
        AlternativeKind::ConvertOnServer => PlaybackAlternativeKind::ConvertOnServer,
        AlternativeKind::LowerQuality => PlaybackAlternativeKind::LowerQuality,
    }
}

fn alternative_of(alternative: &Alternative) -> Option<PlaybackAlternative> {
    Some(PlaybackAlternative {
        kind: alternative_kind(alternative.kind),
        choice: value_of(&alternative.choice),
        mode: mode_of(alternative.delivery)?,
        expected: expected_of(alternative.expected),
    })
}

fn severity_of(severity: Severity) -> PlaybackSeverity {
    match severity {
        Severity::Admin => PlaybackSeverity::Admin,
        Severity::Diagnostic => PlaybackSeverity::Diagnostic,
        Severity::SubtitleError => PlaybackSeverity::SubtitleError,
        Severity::Blocking => PlaybackSeverity::Blocking,
    }
}

/// Plain words for each reason. A fallback until CORE-047 gives each client its own. There's no wildcard
/// here, so a new code in core can't reach a person with no words.
fn plain_words(code: ReasonCode) -> &'static str {
    match code {
        ReasonCode::DirectPlay => "This device plays the original file as it is.",
        ReasonCode::ContainerUnsupported => "This device can't read the file's container.",
        ReasonCode::AudioCodecUnsupported => "This device can't play the file's sound as it is.",
        ReasonCode::AudioLosslessBitstreamUnavailable => {
            "The lossless sound can't reach your receiver whole, so the player decodes it."
        }
        ReasonCode::AudioPassthroughUnknown => {
            "Nobody has confirmed your receiver takes this sound untouched."
        }
        ReasonCode::AudioAtmosViaMat => "Atmos reaches your receiver through Dolby MAT.",
        ReasonCode::AudioAtmosLost => "Atmos won't reach the room on this route.",
        ReasonCode::VideoCodecUnsupported => "This device can't decode the file's picture.",
        ReasonCode::DisplayHdrNotAccepted => "This screen doesn't take this kind of HDR.",
        ReasonCode::DvProfile7Converted => {
            "This Dolby Vision file was converted to a form this device can play."
        }
        ReasonCode::DvFelDropped => "The Dolby Vision enhancement layer is left out on this route.",
        ReasonCode::DvNotSupportedBaseLayer => {
            "This device can't show this Dolby Vision, so it plays the picture underneath."
        }
        ReasonCode::DvP5Tonemapped => "This Dolby Vision file is converted to fit this screen.",
        ReasonCode::Hdr10PlusStaticFallback => "HDR10+ plays as plain HDR10 here.",
        ReasonCode::SubsConvertedWebVtt => {
            "The subtitles are converted so this device can show them."
        }
        ReasonCode::SubsBurnInRequired => "The subtitles have to be drawn into the picture.",
        ReasonCode::NetworkRemoteCap => {
            "The server owner's limit for streams away from home applies."
        }
        ReasonCode::NetworkThroughputLow => "The network is too slow for the file's full quality.",
        ReasonCode::PolicyGuestLimit => "This account's quality limit applies.",
        ReasonCode::EngineFallback => "Another player on this device is being used instead.",
        ReasonCode::CapsAssumed => "Something about this device had to be assumed.",
        ReasonCode::RateMismatchDisplayFixed => {
            "The screen can't change to the film's frame rate, so motion may not be smooth."
        }
        ReasonCode::AudioAlternateTrack => "Another sound track in the file is being used.",
        ReasonCode::AudioObjectsLost => "Sound objects won't reach the room on this route.",
        ReasonCode::VideoLimitsExceeded => "The picture is beyond what this device can decode.",
        ReasonCode::DvEnhancementLayerUnknown => {
            "This Dolby Vision file has a second layer whose kind isn't known, and it's left out."
        }
        ReasonCode::PolicyQualityLimit => "The quality limit you chose applies.",
        ReasonCode::SubsNotShown => "The subtitles you wanted can't be shown. The film plays on.",
        ReasonCode::UserRequested => "You asked for this.",
        ReasonCode::RouteFallback => {
            "One way of playing this wasn't possible, so another was found."
        }
        ReasonCode::DisplayHdrUnknownTonemapped => {
            "Nobody knows what this screen takes, so the picture was converted to SDR to be safe."
        }
        ReasonCode::HlgConvertedPq => {
            "This screen takes HDR10 and not HLG, so the picture was converted."
        }
        ReasonCode::MediaPqInferred => "The file doesn't say its HDR type, so it was worked out.",
        ReasonCode::PolicyTranscodeOff => {
            "Converting is turned off, and nothing else can play this."
        }
        ReasonCode::TranscodeFailed => "No way of playing this file is left on this server.",
        ReasonCode::ServerUnavailable => "This needs the server, and it can't be reached.",
        ReasonCode::NoPlayablePath => "Nothing on this device can play this file.",
        ReasonCode::DvP5NoConverter => {
            "This Dolby Vision file has no usable picture without a conversion this server can't do yet."
        }
    }
}

fn reason_of(reason: &Reason) -> PlaybackReason {
    PlaybackReason {
        code: reason.code.as_str().to_owned(),
        severity: severity_of(reason.severity),
        message: plain_words(reason.code).to_owned(),
        params: reason.params.clone(),
    }
}

fn reason_of_note(note: ServerNote) -> PlaybackReason {
    let (code, message, params): (&str, &str, Vec<(&str, String)>) = match note {
        ServerNote::PlainRemuxNotBuilt => (
            "ROUTE.NOT_BUILT",
            "This server can't yet repackage a file like this one without converting it.",
            vec![("route", "plain_remux".to_owned())],
        ),
        ServerNote::PlainMatroskaNotBuilt => (
            "ROUTE.NOT_BUILT",
            "This server can't stream Matroska for this file yet, so the sound can't stay untouched.",
            vec![("route", "plain_matroska".to_owned())],
        ),
        ServerNote::ConvertedForLackOfRemux => (
            "ROUTE.CONVERTED_INSTEAD",
            "The picture is being converted only because this server couldn't repackage this file without converting it, so quality may be lower than the file's.",
            vec![],
        ),
        ServerNote::SubtitlesNotCarried { track } => (
            "ROUTE.NOT_BUILT",
            "This server can't give this device these subtitles: they're pictures it can't turn into text, or text it can't read.",
            vec![
                ("route", "subtitles".to_owned()),
                ("track", track.to_string()),
            ],
        ),
        ServerNote::SubtitleBurnInNotBuilt { track } => (
            "ROUTE.NOT_BUILT",
            "This server can't draw subtitles into the picture yet.",
            vec![
                ("route", "subtitle_burn_in".to_owned()),
                ("track", track.to_string()),
            ],
        ),
    };
    PlaybackReason {
        code: code.to_owned(),
        severity: PlaybackSeverity::Diagnostic,
        message: message.to_owned(),
        params: params
            .into_iter()
            .map(|(key, value)| (key.to_owned(), value))
            .collect(),
    }
}

fn urls_of(running: &Running) -> PlaybackUrls {
    let id = &running.id;
    let session = format!("/media/sessions/{id}");
    let (play, stream_status) = match running.kind {
        PlaybackUrlKind::File => (format!("{session}/file"), None),
        PlaybackUrlKind::Hls => (format!("{session}/master.m3u8"), None),
        PlaybackUrlKind::Matroska => (
            format!("{session}/stream.mkv"),
            Some(format!("{session}/stream/status")),
        ),
    };
    PlaybackUrls {
        kind: running.kind,
        play,
        // Filled in by `sign_urls`, which can fail.
        signed_play: String::new(),
        signed_until_ms: 0,
        stop: format!("/api/v1/playback/sessions/{id}"),
        stream_status,
        signed_stream_status: None,
    }
}

/// The name a subtitle format goes by in the answer.
fn format_name(format: SubFormat) -> &'static str {
    match format {
        SubFormat::Srt => "srt",
        SubFormat::WebVtt => "webvtt",
        SubFormat::Ass => "ass",
        SubFormat::MovText => "mov_text",
        SubFormat::Ttml => "ttml",
        SubFormat::Cea608 => "cea608",
        SubFormat::Pgs => "pgs",
        SubFormat::VobSub => "vobsub",
        SubFormat::Dvb => "dvb",
        SubFormat::Other => "other",
    }
}

/// The film's subtitles as the answer lists them. URLs only for a session that started, signed after.
fn subtitles_of(
    offers: &[SubtitleOffer],
    serving: &SubtitleServing,
    plan: &PlaybackPlan,
    running: Option<&Running>,
) -> Vec<PlaybackSubtitle> {
    let chosen = match plan.subtitles {
        SubAction::Off => None,
        SubAction::ClientRender { track, .. }
        | SubAction::ConvertToWebVtt { track }
        | SubAction::BurnIn { track } => Some(track),
    };
    let direct_play = plan.delivery == Delivery::DirectPlay;
    offers
        .iter()
        .map(|offer| PlaybackSubtitle {
            id: offer.id,
            language: offer.language.clone(),
            title: offer.title.clone(),
            is_forced: offer.forced,
            is_default: offer.default,
            is_hearing_impaired: offer.hearing_impaired,
            kind: if offer.format.is_text() {
                PlaybackSubtitleKind::Text
            } else {
                PlaybackSubtitleKind::Image
            },
            format: format_name(offer.format).to_owned(),
            beside: offer.is_beside(),
            chosen: chosen == Some(offer.id),
            in_play: running.is_some() && direct_play && !offer.is_beside(),
            url: running
                .filter(|_| serving.as_webvtt.contains(&offer.id))
                .map(|running| {
                    format!("/media/sessions/{}/subtitles/{}.vtt", running.id, offer.id)
                }),
            signed_url: None,
        })
        .collect()
}

fn answer(
    plan: PlaybackPlan,
    running: Option<Running>,
    notes: &[ServerNote],
    offers: &[SubtitleOffer],
    serving: &SubtitleServing,
) -> PlaybackAnswer {
    let urls = running.as_ref().map(urls_of);
    let subtitles = subtitles_of(offers, serving, &plan, running.as_ref());
    let mut reasons: Vec<PlaybackReason> = plan.reasons.iter().map(reason_of).collect();
    reasons.extend(notes.iter().copied().map(reason_of_note));
    PlaybackAnswer {
        status: match plan.status {
            PlanStatus::Ready if running.is_some() => PlaybackStatus::Ready,
            _ => PlaybackStatus::Unplayable,
        },
        mode: running.as_ref().and_then(|_| mode_of(plan.delivery)),
        session_id: running.map(|running| running.id),
        urls,
        plan: PlaybackPlanFacts {
            engine: plan.engine,
            version_id: plan.version,
            delivery: value_of(&plan.delivery),
            video: value_of(&plan.video),
            audio: value_of(&plan.audio),
            subtitles: value_of(&plan.subtitles),
            subtitle_error: plan.subtitle_error.as_ref().map(value_of),
            display_request: plan.display_request.as_ref().map(value_of),
            expected: expected_of(plan.expected),
            ladder_step: plan.ladder_step,
        },
        subtitles,
        reasons,
        alternatives: plan
            .alternatives
            .iter()
            .filter_map(alternative_of)
            .collect(),
        decision_rules_version: plan.decision_rules_version,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A session that's already owned can't be given another owner, and that's the one way this path can
    /// fail with a real session. It has to stop, because nobody else could.
    #[tokio::test]
    async fn a_session_that_cant_get_its_owner_is_stopped() {
        use mp_auth::policy::{DeviceScope, Role};
        use mp_transcode::pipeline::AudioStep;
        use mp_transcode::{DvJob, FfmpegTools, SessionConfig, SessionManager};
        let folder = tempfile::tempdir().unwrap();
        let source = folder.path().join("film.mkv");
        let clip = mp_dovi::synth::p7_clip(mp_dovi::synth::Layer::Mel, &[]).unwrap();
        std::fs::write(&source, clip).unwrap();
        let manager = Arc::new(SessionManager::new(
            FfmpegTools::beside(folder.path().join("no-ffmpeg")),
            folder.path().join("sessions"),
            SessionConfig::default(),
        ));
        let job = DvJob {
            source: source.clone(),
            video_stream: 0,
            audio: AudioStep::None,
            options: Default::default(),
        };
        let session = manager.start_dv_matroska(job, 0).await.unwrap();
        let id = session.id().to_owned();
        let playback = Arc::new(Playback::new(manager.clone()));
        let who = |user: &str| Principal {
            user_id: user.into(),
            account_role: Role::Member,
            profile_id: format!("prf_{user}"),
            profile_sync_id: 1,
            is_child_profile: false,
            rating_ceiling_age: None,
            all_libraries: true,
            device_id: format!("dev_{user}"),
            device_scope: DeviceScope::Full,
            fresh_auth_at_ms: None,
            outside_time_window: false,
            token_scopes: None,
        };
        let (first, second) = (who("a"), who("b"));
        playback.register_session(&id, &first).unwrap();
        let (slot, _) = playback.admit(&second, None, true).unwrap();
        let facts = MediaFacts {
            media: core_mediainfo::MediaInfo {
                container: core_mediainfo::Container::Matroska,
                duration_ms: None,
                bit_rate_kbps: None,
                video: vec![],
                audio: vec![],
                subtitles: vec![],
            },
            claimed_peak_nits: None,
        };
        let file = PlayableFile {
            id: "file".into(),
            library_id: "lib".into(),
            folder_path: String::new(),
            relative_path: String::new(),
            size_bytes: 0,
            modified_at_ms: 0,
            probe_status: "ok".into(),
            container: None,
            missing_since_ms: None,
            item_id: None,
        };
        let found = OnDisk {
            path: source,
            size_bytes: 0,
            modified_at_ms: 0,
        };
        let known = KnownAbilities::nothing();
        let run = Run {
            playback: playback.clone(),
            caller: &second,
            file: &file,
            found: &found,
            facts: &facts,
            known: &known,
            start_ms: 0,
            max_streams: None,
            offers: &[],
            serving: &SubtitleServing::default(),
        };
        let refused = run
            .own_or_stop(slot, &manager.get(&id).unwrap(), StartFacts::default())
            .await
            .err()
            .unwrap();
        assert_eq!(
            refused.into_response().status(),
            StatusCode::INTERNAL_SERVER_ERROR
        );
        assert!(manager.get(&id).is_none(), "it was left running");
    }

    #[test]
    fn every_reason_has_words_and_none_is_empty() {
        for code in ReasonCode::ALL {
            assert!(!plain_words(*code).is_empty(), "{code:?}");
        }
    }
}
