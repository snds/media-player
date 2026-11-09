//! Remote control between a household's own devices (SRV-023): what a device may control, the
//! commands it sends, and the target's answer. Who may control whom, and what still applies on the
//! target, is in [`crate::remote`].

use std::collections::BTreeSet;
use std::time::Instant;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use mp_auth::policy::Principal;
use mp_auth::{AuthError, Permission};
use mp_events::{RemoteAction, RemoteCommand};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::AppState;
use crate::authn::Signed;
use crate::extract::ApiJson;
use crate::media_files::reachable_file;
use crate::problem::{ApiError, Problem};
use crate::remote::{
    Answer, Expected, busy, cant_play, command_not_found, failed, may_control, no_answer,
    not_listening, outside_time_window, refused, target_gone,
};
use crate::routes::playback::{PlayStateView, play_state_view};

/// The devices this one may control.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"items": [{
    "device_id": "dev_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "device_name": "Living Room TV",
    "device_platform": "tvos",
    "profile_id": "prf_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "profile_name": "Sam",
    "is_listening": true
}]}))]
pub(crate) struct RemoteTargetList {
    /// This account's other devices that this one may control and that are connected now or
    /// playing something, in device ID order. A household has few, so there's one page.
    pub items: Vec<RemoteTarget>,
}

/// A device this one may control.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({
    "device_id": "dev_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "device_name": "Living Room TV",
    "device_platform": "tvos",
    "profile_id": "prf_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "profile_name": "Sam",
    "is_listening": true,
    "session": {
        "session_id": "01J9ZZZZZZZZZZZZZZZZZZZZZZ",
        "item_id": "itm_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
        "item_title": "The Long Film",
        "play_state": "playing",
        "position_ms": 754000,
        "duration_ms": 6000000
    }
}))]
pub(crate) struct RemoteTarget {
    /// The device.
    pub device_id: String,
    /// Its name, as it was paired or signed in.
    pub device_name: String,
    /// Its platform, as it said.
    pub device_platform: String,
    /// The profile it's on now.
    pub profile_id: String,
    /// That profile's name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile_name: Option<String>,
    /// Whether its event channel is open, so a command can reach it now.
    pub is_listening: bool,
    /// What it's playing, if anything.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session: Option<RemoteTargetSession>,
}

/// What a device this one may control is playing.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({
    "session_id": "01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "item_id": "itm_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "item_title": "The Long Film",
    "play_state": "paused",
    "position_ms": 754000,
    "duration_ms": 6000000
}))]
pub(crate) struct RemoteTargetSession {
    /// The session, to send commands to.
    pub session_id: String,
    /// What it plays, if the file was matched to an item.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_id: Option<String>,
    /// That item's title, when this caller may see the item itself.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_title: Option<String>,
    /// What its player last said it was doing.
    pub play_state: PlayStateView,
    /// Where its player last said it was, or where it started, in milliseconds.
    pub position_ms: u64,
    /// The film's length, if it's known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
}

/// What a command asks the target to do with its session.
#[derive(Clone, Copy, Debug, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RemoteActionView {
    /// Carry on playing.
    Play,
    /// Pause.
    Pause,
    /// Jump to `position_ms`.
    Seek,
    /// Stop.
    Stop,
}

/// A command for a session on another device.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(example = json!({"action": "seek", "position_ms": 754000}))]
pub(crate) struct SessionCommandRequest {
    /// What to do.
    pub action: RemoteActionView,
    /// For `seek`, where to, on the film's own clock, in milliseconds. Past the film's end counts as
    /// the end. Only `seek` takes it.
    pub position_ms: Option<u64>,
}

/// A request to carry on a session on another device.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(example = json!({"target_device_id": "dev_01J9ZZZZZZZZZZZZZZZZZZZZZZ", "position_ms": 754000}))]
pub(crate) struct HandoffRequest {
    /// The device to carry on on.
    pub target_device_id: String,
    /// Where this device's player is now, on the film's own clock, in milliseconds. Left out, the
    /// session's last reported position.
    pub position_ms: Option<u64>,
}

/// The target did it.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({
    "command_id": "cmd_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "target_device_id": "dev_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "position_ms": 754000,
    "answered_in_ms": 12
}))]
pub(crate) struct RemoteCommandDone {
    /// The command.
    pub command_id: String,
    /// The device that did it.
    pub target_device_id: String,
    /// For a seek or a handoff, the position the target was sent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position_ms: Option<u64>,
    /// How long the target took to answer, as the server measured it, from sending the command to
    /// taking its answer.
    pub answered_in_ms: u64,
}

/// What a target says about a command.
#[derive(Clone, Copy, Debug, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RemoteResult {
    /// Done.
    Done,
    /// It couldn't.
    Failed,
}

/// A target's answer to a command.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(example = json!({"result": "done"}))]
pub(crate) struct RemoteCommandAnswer {
    /// Whether it did it.
    pub result: RemoteResult,
}

/// Who a device is now, or `None` if it was signed out or never was.
async fn device_principal(
    state: &AppState,
    device_id: &str,
) -> Result<Option<Principal>, ApiError> {
    match state.auth.principal_for_device(device_id).await {
        Ok(found) => Ok(Some(found)),
        Err(AuthError::TokenRevoked) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// List the devices this one may control.
///
/// This account's other devices that are connected or playing, and that this device may control:
/// a grown-up's profile any of them, a child's profile or a TV with nobody signed in only its own
/// profile's. Each says whether its event channel is open, so a command can reach it, and what it's
/// playing. Send a command to a session with `POST /api/v1/playback/sessions/{session_id}/commands`,
/// and carry this device's own session on on one of them with
/// `POST /api/v1/playback/sessions/{session_id}/handoff`. Outside its viewing hours a profile is
/// told so (`POLICY.OUTSIDE_TIME_WINDOW`).
#[utoipa::path(
    get,
    path = "/api/v1/remote/targets",
    operation_id = "list_remote_targets",
    tag = "remote",
    security(("access_token" = [])),
    responses(
        (status = 200, description = "The devices", body = RemoteTargetList),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This device can't control anything, or its profile is outside its time windows (`POLICY.OUTSIDE_TIME_WINDOW`)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn list_remote_targets(
    Signed(caller): Signed,
    State(state): State<AppState>,
) -> Result<Json<RemoteTargetList>, ApiError> {
    // Refuses a tool's token, and a profile outside its time windows.
    let scope = caller.content_scope()?;
    let sessions: Vec<_> = state
        .playback
        .summaries()
        .into_iter()
        .filter(|s| s.user_id == caller.user_id)
        .collect();
    let listening: BTreeSet<String> = state
        .events
        .bus
        .listening_devices(&caller.user_id)
        .into_iter()
        .collect();
    let mut devices: BTreeSet<String> = listening.clone();
    devices.extend(sessions.iter().map(|s| s.device_id.clone()));
    devices.remove(&caller.device_id);
    let mut items = Vec::new();
    for device_id in devices {
        let Some(target) = device_principal(&state, &device_id).await? else {
            continue;
        };
        if may_control(&caller, &target.user_id, &target.profile_id).is_err() {
            continue;
        }
        let Some(device) = state.db.device(&device_id).await? else {
            continue;
        };
        let profile_name = state.db.profile(&target.profile_id).await?.map(|p| p.name);
        let mut session = None;
        if let Some(found) = sessions.iter().find(|s| {
            s.device_id == device_id && may_control(&caller, &s.user_id, &s.profile_id).is_ok()
        }) {
            // The title only if this caller could see the item itself.
            let item_title = match &found.item_id {
                Some(item_id) => state
                    .db
                    .item_filtered(item_id, scope.filter())
                    .await?
                    .map(|i| i.title),
                None => None,
            };
            session = Some(RemoteTargetSession {
                session_id: found.id.clone(),
                item_id: item_title.as_ref().and(found.item_id.clone()),
                item_title,
                play_state: play_state_view(found.play_state),
                position_ms: found.position_ms,
                duration_ms: found.duration_ms,
            });
        }
        items.push(RemoteTarget {
            is_listening: listening.contains(&device_id),
            device_id,
            device_name: device.name,
            device_platform: device.platform,
            profile_id: target.profile_id,
            profile_name,
            session,
        });
    }
    Ok(Json(RemoteTargetList { items }))
}

/// Sends a command to its target and waits for the answer.
async fn dispatch(
    state: &AppState,
    caller: &Principal,
    target_device_id: &str,
    action: RemoteAction,
) -> Result<Json<RemoteCommandDone>, ApiError> {
    let events = &state.events;
    let wait = events.commands.wait();
    let mut expected =
        Expected::new(events, &caller.device_id, target_device_id).ok_or_else(busy)?;
    let position_ms = match &action {
        RemoteAction::Seek { position_ms, .. } | RemoteAction::Handoff { position_ms, .. } => {
            Some(*position_ms)
        }
        _ => None,
    };
    let sent_at = Instant::now();
    let sent = events.bus.send_command(RemoteCommand {
        command_id: expected.command_id.clone(),
        target_device_id: target_device_id.to_owned(),
        from_device_id: caller.device_id.clone(),
        answer_by_ms: mp_db::now_ms().saturating_add(wait.as_millis() as i64),
        action,
    });
    if !sent {
        return Err(not_listening());
    }
    match expected.answer(wait).await {
        Some(Answer::Done) => Ok(Json(RemoteCommandDone {
            command_id: expected.command_id.clone(),
            target_device_id: target_device_id.to_owned(),
            position_ms,
            answered_in_ms: sent_at.elapsed().as_millis() as u64,
        })),
        Some(Answer::Failed) => Err(failed()),
        None => Err(no_answer()),
    }
}

/// Tell the device playing a session to play, pause, seek or stop.
///
/// For a session on another device of this account that this device may control: see
/// `GET /api/v1/remote/targets`. The target gets `remote.play`, `remote.pause`, `remote.seek` or
/// `remote.stop` on its event channel, and this request waits, about 3 seconds at most, for its
/// answer. `200` means the target did it. `play` and `seek` are refused when the target's profile
/// is outside its viewing hours or can't reach the film any more; `pause` and `stop` always go
/// through. A session that has ended, or that isn't this account's, is `REMOTE.TARGET_GONE`.
#[utoipa::path(
    post,
    path = "/api/v1/playback/sessions/{session_id}/commands",
    operation_id = "send_playback_command",
    tag = "remote",
    security(("access_token" = [])),
    params(("session_id" = String, Path, description = "The session to act on")),
    request_body = SessionCommandRequest,
    responses(
        (status = 200, description = "The target did it", body = RemoteCommandDone),
        (status = 400, description = "The body is wrong: a `seek` needs `position_ms`, and only a `seek` takes it", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`code` says why: `REMOTE.NOT_ALLOWED`, this device may not control that one; `REMOTE.TARGET_OUTSIDE_TIME_WINDOW`, the target's profile is outside its viewing hours; `REMOTE.TARGET_CANT_PLAY`, the target's profile can't reach the film", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "The session ended, or this account has none by that ID (`REMOTE.TARGET_GONE`)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "`REMOTE.TARGET_NOT_LISTENING`, the target's event channel isn't open; `REMOTE.COMMAND_FAILED`, the target said it couldn't", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "This device has too many commands waiting for an answer. Sends `Retry-After`", body = Problem, content_type = "application/problem+json"),
        (status = 504, description = "The target didn't answer in time (`REMOTE.NO_ANSWER`)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn send_playback_command(
    Signed(caller): Signed,
    State(state): State<AppState>,
    Path(session_id): Path<String>,
    ApiJson(body): ApiJson<SessionCommandRequest>,
) -> Result<Json<RemoteCommandDone>, ApiError> {
    caller.require(Permission::BrowseLibraries)?;
    match (body.action, body.position_ms) {
        (RemoteActionView::Seek, None) => {
            return Err(ApiError::invalid_field(
                "position_ms",
                "REQUEST.MISSING",
                "A `seek` needs `position_ms`.",
            ));
        }
        (RemoteActionView::Play | RemoteActionView::Pause | RemoteActionView::Stop, Some(_)) => {
            return Err(ApiError::invalid_field(
                "position_ms",
                "REQUEST.NOT_ALLOWED",
                "Only a `seek` takes `position_ms`.",
            ));
        }
        _ => {}
    }
    let session = state
        .playback
        .summary(&session_id)
        .ok_or_else(target_gone)?;
    may_control(&caller, &session.user_id, &session.profile_id).map_err(refused)?;
    let target = device_principal(&state, &session.device_id)
        .await?
        .ok_or_else(target_gone)?;
    if matches!(body.action, RemoteActionView::Play | RemoteActionView::Seek) {
        // The target's own limits, as they are now (SRV-036, SRV-037).
        if target.outside_time_window {
            return Err(outside_time_window());
        }
        let reachable = match &session.file_id {
            Some(file_id) => reachable_file(&state.db, &target, file_id).await?.is_some(),
            // Only a session registered by hand names no file. Nobody with a ceiling reaches it.
            None => target.rating_ceiling().is_none(),
        };
        if !reachable {
            return Err(cant_play());
        }
    }
    let action = match body.action {
        RemoteActionView::Play => RemoteAction::Play { session_id },
        RemoteActionView::Pause => RemoteAction::Pause { session_id },
        RemoteActionView::Stop => RemoteAction::Stop { session_id },
        RemoteActionView::Seek => {
            let asked = body.position_ms.unwrap_or_default();
            RemoteAction::Seek {
                session_id,
                position_ms: session.duration_ms.map_or(asked, |end| asked.min(end)),
            }
        }
    };
    dispatch(&state, &caller, &session.device_id, action).await
}

/// Carry this device's session on on another device.
///
/// "Continue on the living room TV": the target gets `remote.handoff` with the file and this
/// session's position, starts it as its own profile with `POST /api/v1/playback/sessions`, and
/// answers. This request waits, about 3 seconds at most, for that. On `200`, stop this device's own
/// session: the target has it now. Only this device's account and profile may hand a session on, to
/// a device it may control (`GET /api/v1/remote/targets`), and only when the target's profile is
/// inside its viewing hours and may play the film: its own ceiling and libraries count, not this
/// device's.
#[utoipa::path(
    post,
    path = "/api/v1/playback/sessions/{session_id}/handoff",
    operation_id = "hand_off_playback_session",
    tag = "remote",
    security(("access_token" = [])),
    params(("session_id" = String, Path, description = "This device's session")),
    request_body = HandoffRequest,
    responses(
        (status = 200, description = "The target started it", body = RemoteCommandDone),
        (status = 400, description = "The body is wrong", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`code` says why: `POLICY.OUTSIDE_TIME_WINDOW`, this profile is outside its own viewing hours; `REMOTE.NOT_ALLOWED`, this device may not control the target; `REMOTE.TARGET_OUTSIDE_TIME_WINDOW` or `REMOTE.TARGET_CANT_PLAY`, the target's profile may not play it now", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "`PLAYBACK.SESSION_NOT_FOUND`, this caller has no such session; `REMOTE.TARGET_GONE`, no such device on this account", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "`REMOTE.TARGET_NOT_LISTENING`, the target's event channel isn't open; `REMOTE.COMMAND_FAILED`, the target said it couldn't", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "This device has too many commands waiting for an answer. Sends `Retry-After`", body = Problem, content_type = "application/problem+json"),
        (status = 504, description = "The target didn't answer in time (`REMOTE.NO_ANSWER`)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn hand_off_playback_session(
    Signed(caller): Signed,
    State(state): State<AppState>,
    Path(session_id): Path<String>,
    ApiJson(body): ApiJson<HandoffRequest>,
) -> Result<Json<RemoteCommandDone>, ApiError> {
    // Outside its time windows a profile is told so, as when it starts playing (SRV-037).
    caller.content_scope()?;
    let session_not_found = || {
        ApiError::new(
            StatusCode::NOT_FOUND,
            "PLAYBACK.SESSION_NOT_FOUND",
            "That playback session doesn't exist.",
        )
    };
    let session = state
        .playback
        .summary(&session_id)
        .filter(|s| s.is_of(&caller))
        .ok_or_else(session_not_found)?;
    let file_id = session.file_id.clone().ok_or_else(session_not_found)?;
    let target = device_principal(&state, &body.target_device_id)
        .await?
        .ok_or_else(target_gone)?;
    may_control(&caller, &target.user_id, &target.profile_id).map_err(refused)?;
    if target.outside_time_window {
        return Err(outside_time_window());
    }
    if reachable_file(&state.db, &target, &file_id)
        .await?
        .is_none()
    {
        return Err(cant_play());
    }
    let asked = body.position_ms.unwrap_or(session.position_ms);
    let position_ms = session.duration_ms.map_or(asked, |end| asked.min(end));
    dispatch(
        &state,
        &caller,
        &target.device_id,
        RemoteAction::Handoff {
            from_session_id: session.id.clone(),
            file_id,
            item_id: session.item_id.clone(),
            position_ms,
        },
    )
    .await
}

/// Answer a remote-control command this device was sent.
///
/// Send it as soon as the command is done, or has failed: the sender is waiting, until the
/// message's `answer_by_ms`. Only the device the command was for may answer it, once.
#[utoipa::path(
    post,
    path = "/api/v1/remote/commands/{command_id}/answer",
    operation_id = "answer_remote_command",
    tag = "remote",
    security(("access_token" = [])),
    params(("command_id" = String, Path, description = "The command, from its event")),
    request_body = RemoteCommandAnswer,
    responses(
        (status = 204, description = "Taken, and passed to the sender"),
        (status = 400, description = "The body is wrong", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No command waits for this device's answer by that ID: answered already, given up on, or another device's (`REMOTE.COMMAND_NOT_FOUND`)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn answer_remote_command(
    Signed(caller): Signed,
    State(state): State<AppState>,
    Path(command_id): Path<String>,
    ApiJson(body): ApiJson<RemoteCommandAnswer>,
) -> Result<StatusCode, ApiError> {
    let answer = match body.result {
        RemoteResult::Done => Answer::Done,
        RemoteResult::Failed => Answer::Failed,
    };
    if state
        .events
        .commands
        .answer(&command_id, &caller.device_id, answer)
    {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(command_not_found())
    }
}
