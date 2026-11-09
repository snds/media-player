//! The event channel's two routes and the messages it sends (SRV-022). How it runs is in
//! [`crate::events`].

use axum::Json;
use axum::extract::State;
use axum::extract::ws::WebSocketUpgrade;
use axum::extract::ws::rejection::WebSocketUpgradeRejection;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use mp_auth::Permission;
use serde::Serialize;
use utoipa::ToSchema;

use crate::AppState;
use crate::authn::{ClientAddress, EventCaller, Signed};
use crate::problem::{ApiError, Problem};
use crate::rate_limit::{Limit, enforce};
use crate::routes::items::ItemKindView;
use crate::routes::playback::PlayStateView;

/// A one-time ticket that opens the event channel.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({
    "ticket": "mpe_3q2-7wYc0b8VQd1oXbK6mWcZpR4sT9uYvA2nE5fGhJk",
    "expires_at_ms": 1800000030000u64,
    "url": "/api/v1/events?ticket=mpe_3q2-7wYc0b8VQd1oXbK6mWcZpR4sT9uYvA2nE5fGhJk"
}))]
pub(crate) struct EventTicket {
    /// Opens the channel once, for this device, until `expires_at_ms`.
    pub ticket: String,
    /// When it stops working, in milliseconds since 1970.
    pub expires_at_ms: i64,
    /// The channel's path with the ticket in it, to open as a WebSocket on this server.
    pub url: String,
}

/// One message on the event channel. Events are hints: after connecting again, fetch what you show,
/// since the REST API is the truth. Ignore a `type` you don't know.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({
    "type": "library.items_changed",
    "version": 1,
    "id": "evt_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "occurred_at_ms": 1800000000000u64,
    "data": {"items": {"library_id": "lib_01J9", "items": [
        {"id": "itm_01J9", "kind": "movie", "parent_id": null, "change": "added"}
    ]}}
}))]
pub(crate) struct ServerEvent {
    /// What happened: `connection.ready`, `connection.closing`, `library.scan_progressed`,
    /// `library.items_changed`, `library.changed`, `watch_state.changed`, `pairing.queue_changed`,
    /// `playback.session_changed`, `server.health_changed` or `profile.settings_changed`; or a
    /// remote-control command for this device: `remote.play`, `remote.pause`, `remote.seek`,
    /// `remote.stop` or `remote.handoff`. Each fills one member of `data`.
    #[serde(rename = "type")]
    pub event_type: &'static str,
    /// The version of this type's `data`. It changes only when a change would break a reader.
    pub version: u32,
    /// This event's ID.
    pub id: String,
    /// When the server sent it, in milliseconds since 1970.
    pub occurred_at_ms: i64,
    /// What it's about. Exactly one member is set, the one its `type` names.
    pub data: EventData,
}

/// What an event is about. Exactly one member is set.
#[derive(Debug, Default, Serialize, ToSchema)]
#[schema(example = json!({"watch_state": {"profile_id": "prf_01J9", "by_device_id": "dev_01J9"}}))]
pub(crate) struct EventData {
    /// For `connection.ready`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ready: Option<ConnectionReady>,
    /// For `connection.closing`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closing: Option<ConnectionClosing>,
    /// For `library.scan_progressed`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scan: Option<LibraryScanProgress>,
    /// For `library.items_changed`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub items: Option<LibraryItemsChanged>,
    /// For `watch_state.changed`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub watch_state: Option<WatchStateChanged>,
    /// For `pairing.queue_changed`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pairing: Option<PairingQueueChanged>,
    /// For `playback.session_changed`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub playback_session: Option<PlaybackSessionChanged>,
    /// For `library.changed`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub library: Option<LibraryChanged>,
    /// For `server.health_changed`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub health: Option<ServerHealthChanged>,
    /// For `profile.settings_changed`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile_settings: Option<ProfileSettingsChanged>,
    /// For the remote-control commands `remote.play`, `remote.pause`, `remote.seek`, `remote.stop`
    /// and `remote.handoff`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remote: Option<RemoteCommandMessage>,
}

/// Another device of this account tells this one what to do (SRV-023). Only the device it's for
/// gets it, and only once the server has checked the sender may control it. Do it, then answer at
/// once with `POST /api/v1/remote/commands/{command_id}/answer`, before `answer_by_ms`: the sender
/// is waiting. `remote.play`, `remote.pause` and `remote.stop` name the session to act on,
/// `remote.seek` also `position_ms`. `remote.handoff` asks this device to start `file_id` at
/// `position_ms` with `POST /api/v1/playback/sessions`, as its own profile: the sender stops its
/// own session once this device has answered.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({
    "command_id": "cmd_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "from_device_id": "dev_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "answer_by_ms": 1800000003000u64,
    "session_id": "01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "position_ms": 754000
}))]
pub(crate) struct RemoteCommandMessage {
    /// The command, to answer by.
    pub command_id: String,
    /// The device that sent it.
    pub from_device_id: String,
    /// When the sender stops waiting for an answer, in milliseconds since 1970.
    pub answer_by_ms: i64,
    /// The session to act on: this device's own. Left out for `remote.handoff`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    /// For `remote.seek`, where to jump to; for `remote.handoff`, where to start. On the film's own
    /// clock, in milliseconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position_ms: Option<u64>,
    /// For `remote.handoff`: the file to start.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_id: Option<String>,
    /// For `remote.handoff`: the file's item, if it was matched to one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_id: Option<String>,
    /// For `remote.handoff`: the sender's session, which stops once this device has answered.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from_session_id: Option<String>,
}

/// A profile's personal settings were saved on another device (SRV-294). Only devices of the account
/// the profile belongs to get it, and only those that may read that profile's settings: the profile's
/// own devices, and the account's devices that manage its profiles. Fetch
/// `GET /api/v1/profiles/{profile_id}/settings` again: this names the profile, nothing more.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"profile_id": "prf_01J9ZZZZZZZZZZZZZZZZZZZZZZ", "by_device_id": "dev_01J9ZZZZZZZZZZZZZZZZZZZZZZ"}))]
pub(crate) struct ProfileSettingsChanged {
    /// The profile.
    pub profile_id: String,
    /// The device that saved them.
    pub by_device_id: String,
}

/// A server health check changed status (SRV-048). Only accounts that manage the server get it,
/// the same ones that may read `GET /api/v1/admin/health`. Read that again for the details and
/// any fix.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"check": "file_watching", "status": "refused"}))]
pub(crate) struct ServerHealthChanged {
    /// Which check: its member's name in `GET /api/v1/admin/health`.
    pub check: HealthCheckView,
    /// Its new status, in that check's own words: for `file_watching`, one of `not_checked`, `ok`,
    /// `low`, `refused`, `not_applicable` or `off`.
    pub status: String,
}

/// A server health check.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum HealthCheckView {
    /// Whether the system lets the server watch every library folder.
    FileWatching,
}

/// A library was made, renamed, given another type, given or relieved of a folder, or deleted. Sent
/// to every account that may reach it: for a deleted one, those that could just before. Fetch
/// `GET /api/v1/libraries/{library_id}` again for the rest; a deleted one answers 404.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"library_id": "lib_01J9ZZZZZZZZZZZZZZZZZZZZZZ", "change": "folders_changed"}))]
pub(crate) struct LibraryChanged {
    /// The library.
    pub library_id: String,
    /// What happened to it.
    pub change: LibraryChangeView,
}

/// What happened to a library.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum LibraryChangeView {
    /// It was made.
    Created,
    /// Its name or type changed.
    Updated,
    /// A folder was added to it or taken out.
    FoldersChanged,
    /// It was deleted, with its items. Drop it, and anything shown from it.
    Deleted,
}

/// A playback session started, its player said it changed state or where it is, or it ended
/// (SRV-292). Only accounts that may see that session in `GET /api/v1/admin/playback-sessions` get
/// it: the owner every session, an admin their own account's and those of accounts below admin. A
/// start, a change of state and an end come at once. A position on its own comes at most every 5
/// seconds for each session, so between events a screen counts on from `position_ms` while
/// `play_state` is `playing`. Fetch the list for the rest, such as names and how it converts.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({
    "session_id": "01J9ZZZZZZZZZZZZZZZZZZZZZZ", "user_id": "usr_01J9", "profile_id": "prf_01J9",
    "device_id": "dev_01J9", "change": "state_changed", "play_state": "paused", "position_ms": 754000
}))]
pub(crate) struct PlaybackSessionChanged {
    /// The session.
    pub session_id: String,
    /// The account it belongs to.
    pub user_id: String,
    /// The profile it plays for.
    pub profile_id: String,
    /// The device that started it.
    pub device_id: String,
    /// What happened.
    pub change: SessionChangeView,
    /// What its player last said it's doing.
    pub play_state: PlayStateView,
    /// Where it is in the film, in milliseconds: the player's last word, or where it started.
    pub position_ms: u64,
}

/// What happened to a playback session.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SessionChangeView {
    /// It started.
    Started,
    /// Its player said it's now playing, paused or buffering.
    StateChanged,
    /// Its player said where it is, with no change of state.
    Position,
    /// It ended: stopped, replaced by a new start on its device, idle too long, or the server
    /// stopping.
    Ended,
}

/// The first message on a connection: it's open, and how it's kept alive.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"device_id": "dev_01J9", "heartbeat_secs": 30, "idle_timeout_secs": 75}))]
pub(crate) struct ConnectionReady {
    /// The device this connection is for. A device has one: opening another closes this one.
    pub device_id: String,
    /// How often the server sends a WebSocket ping.
    pub heartbeat_secs: u64,
    /// A connection that sends nothing for this long, not even a pong, is closed.
    pub idle_timeout_secs: u64,
}

/// The last message before the server closes the connection.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"reason": "signed_out"}))]
pub(crate) struct ConnectionClosing {
    /// Why.
    pub reason: CloseReasonView,
}

/// Why the server closed a connection. The close frame carries the same as its code: 4001 to 4004 in
/// this order, and 1001 for `server_stopping`.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CloseReasonView {
    /// The device was signed out, or its account disabled. Don't reconnect without signing in.
    SignedOut,
    /// The same device opened another connection.
    Replaced,
    /// Events came faster than this client read them. Reconnect and refetch.
    TooSlow,
    /// Nothing was heard from this client for too long.
    Idle,
    /// The server is stopping. Reconnect later.
    ServerStopping,
}

/// How a library scan is going. Only for accounts that may see background work, on libraries they
/// can reach.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({
    "library_id": "lib_01J9", "job_id": "job_01J9", "state": "running",
    "files_seen": 1200, "files_done": 300, "files_expected": 4000
}))]
pub(crate) struct LibraryScanProgress {
    /// The library.
    pub library_id: String,
    /// The scan's job, from `GET /api/v1/jobs/{job_id}`.
    pub job_id: Option<String>,
    /// Where it stands.
    pub state: ScanStateView,
    /// Media files found so far.
    pub files_seen: u64,
    /// Files finished with so far, whatever the result.
    pub files_done: u64,
    /// About how many media files the scan covers in all. The server counts them by name alone, ahead
    /// of the scan, which waits on reading each file, so an app can say "300 of about 4,000" early on.
    /// Null until the count is done. Files added or removed while the scan runs can make it a little
    /// off, so treat it as an estimate.
    pub files_expected: Option<u64>,
}

/// Where a scan stands.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ScanStateView {
    /// Still going.
    Running,
    /// Done.
    Finished,
    /// Ended early: stopped, giving way to other work, or failed. The job says which.
    Ended,
}

/// Items a scan added or brought up to date, in one library. Only items this profile may reach are
/// listed, by library and rating ceiling, so an event with none isn't sent.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"library_id": "lib_01J9", "items": [
    {"id": "itm_01J9", "kind": "episode", "parent_id": "itm_01J8", "change": "added"}
]}))]
pub(crate) struct LibraryItemsChanged {
    /// The library.
    pub library_id: String,
    /// The items. Fetch each with `GET /api/v1/items/{item_id}`.
    pub items: Vec<ChangedItem>,
}

/// One item that changed.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"id": "itm_01J9", "kind": "movie", "parent_id": null, "change": "updated"}))]
pub(crate) struct ChangedItem {
    /// The item.
    pub id: String,
    /// What it is.
    pub kind: ItemKindView,
    /// Its show or season, if it has one.
    pub parent_id: Option<String>,
    /// New, or brought up to date.
    pub change: ItemChangeView,
}

/// How an item changed.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ItemChangeView {
    /// It's new.
    Added,
    /// It was there, and some of its details changed.
    Updated,
}

/// This profile's watch state changed on another of its devices. Pull sync events, and refresh home.
/// It names no items, so it shows nothing a profile couldn't see.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"profile_id": "prf_01J9", "by_device_id": "dev_01J9"}))]
pub(crate) struct WatchStateChanged {
    /// The profile, which is this connection's.
    pub profile_id: String,
    /// The device that pushed the change.
    pub by_device_id: String,
}

/// The queue of devices asking to pair from the local network changed. Only accounts that manage
/// every device get it. Fetch `GET /api/v1/pairing-requests` again: this names the request, nothing more.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"request_id": "pair_01J9ZZZZZZZZZZZZZZZZZZZZZZ", "change": "requested"}))]
pub(crate) struct PairingQueueChanged {
    /// The request.
    pub request_id: String,
    /// What happened to it. A request that runs out sends nothing: drop it at its `expires_at`.
    pub change: PairingChangeView,
}

/// What happened to a request in the pairing queue.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PairingChangeView {
    /// A device asked.
    Requested,
    /// Someone approved it.
    Approved,
    /// Someone said no.
    Denied,
}

/// Get a ticket to open the event channel.
///
/// A browser can't set headers on a WebSocket, so it opens the channel with this ticket in the URL
/// instead of its access token. The ticket works once, for this device, for 30 seconds, and a token
/// never goes in a URL. Native apps may do the same, or send their bearer token on the upgrade.
#[utoipa::path(
    post,
    path = "/api/v1/events/tickets",
    operation_id = "create_event_ticket",
    tag = "events",
    security(("access_token" = [])),
    responses(
        (status = 201, description = "A ticket for one connection", body = EventTicket),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This device can't do that", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn create_event_ticket(
    Signed(principal): Signed,
    State(state): State<AppState>,
    ClientAddress(address): ClientAddress,
) -> Result<(StatusCode, Json<EventTicket>), ApiError> {
    principal.require(Permission::UseOwnSession)?;
    // Each ticket is held in memory until it's used or runs out, so asking for them is limited (SRV-026).
    enforce(
        &state,
        &[
            (Limit::EventTicketsPerAddress, &address),
            (Limit::EventTicketsPerAccount, &principal.user_id),
        ],
    )?;
    let (ticket, expires_at_ms) = state.events.tickets.issue(&principal.device_id)?;
    let url = format!("/api/v1/events?ticket={ticket}");
    Ok((
        StatusCode::CREATED,
        Json(EventTicket {
            ticket,
            expires_at_ms,
            url,
        }),
    ))
}

/// Open the event channel, a WebSocket.
///
/// Sign in with a ticket from `POST /api/v1/events/tickets` in `?ticket=`, or the bearer token in the
/// upgrade's `Authorization` header. A ticket wins when both are there. Each text message is then one
/// `ServerEvent`, starting with `connection.ready`. The server pings every `heartbeat_secs` and closes
/// a connection that sends nothing back for `idle_timeout_secs`. It sends `connection.closing` before
/// closing one itself. A device has one connection: opening another closes the first. Signing the
/// device out closes it. Messages from the client other than pings, pongs and close are ignored, and
/// one over 4 KiB closes the connection.
#[utoipa::path(
    get,
    path = "/api/v1/events",
    operation_id = "open_event_channel",
    tag = "events",
    security(("access_token" = []), ("event_ticket" = [])),
    responses(
        (status = 101, description = "Now a WebSocket. Each text message from the server is one `ServerEvent`", body = ServerEvent),
        (status = 400, description = "Not a WebSocket upgrade", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "No ticket or token, or one that's used, unknown or out of date", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This device can't do that", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn open_event_channel(
    EventCaller(principal): EventCaller,
    State(state): State<AppState>,
    upgrade: Result<WebSocketUpgrade, WebSocketUpgradeRejection>,
) -> Response {
    if let Err(error) = principal.require(Permission::UseOwnSession) {
        return ApiError::from(error).into_response();
    }
    let Ok(upgrade) = upgrade else {
        return ApiError::new(
            StatusCode::BAD_REQUEST,
            "REQUEST.INVALID",
            "This address only opens a WebSocket.",
        )
        .into_response();
    };
    crate::events::accept(upgrade, state, principal)
}
