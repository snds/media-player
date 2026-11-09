//! Pushing and pulling watch-state events (SRV-090, SRV-091, SRV-252).
//!
//! Events go on the wire as flat objects with a `kind`, per the style guide's rules for generated
//! clients. This file converts them to and from `core_sync::Event`. The rules themselves are in
//! `core-sync`, and `mp-sync` stores the results.
//!
//! The profile is always the one the caller's token is bound to. No parameter can name another.

use axum::Json;
use axum::extract::State;
use axum::http::{StatusCode, header};
use axum::response::{AppendHeaders, IntoResponse, Response};
use core_sync::{
    Ack, Change, Cursor, DeviceId, Event, EventId, Hlc, ItemId, Payload, PlaylistId, PlaylistOp,
    ProfileId,
};
use mp_jobs::Priority;
use mp_sync::{COMPACT_JOB_KIND, SyncError};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::AppState;
use crate::authn::{ManageServer, Need, Signed};
use crate::extract::{ApiJson, ApiQuery};
use crate::problem::{ApiError, Problem};
use crate::routes::jobs::Job;

/// Most events in one push: the size of a device's whole offline queue (core-sync's soft cap).
const MAX_PUSH_EVENTS: usize = core_sync::EngineConfig::DEFAULT_QUEUE_CAP;
const MAX_ID_CHARS: usize = 128;
/// Largest device or sequence number accepted, because JavaScript can't hold more (style guide).
const MAX_SAFE_NUMBER: u64 = (1 << 53) - 1;
const MAX_SEEN_ENTRIES: usize = 1024;
const DEFAULT_PULL_LIMIT: i64 = 50;
const MAX_PULL_LIMIT: i64 = 200;

impl From<SyncError> for ApiError {
    fn from(error: SyncError) -> Self {
        match error {
            SyncError::WrongProfile => ApiError::new(
                StatusCode::FORBIDDEN,
                "SYNC.WRONG_PROFILE",
                "These events belong to a profile this device isn't bound to.",
            ),
            SyncError::WrongDevice => ApiError::new(
                StatusCode::FORBIDDEN,
                "SYNC.WRONG_DEVICE",
                "These events carry a device number this device wasn't given.",
            ),
            SyncError::Db(error) => error.into(),
            SyncError::Corrupt(reason) => {
                tracing::error!(%reason, "a stored sync event can't be read");
                ApiError::internal()
            }
        }
    }
}

/// A hybrid logical clock time. Compare `wall_ms`, then `counter`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[schema(example = json!({"wall_ms": 1800000000000u64, "counter": 0}))]
pub(crate) struct SyncTime {
    /// Milliseconds since the Unix epoch, as the device's clock saw it.
    pub wall_ms: u64,
    /// Separates events in one millisecond.
    pub counter: u32,
}

impl From<SyncTime> for Hlc {
    fn from(t: SyncTime) -> Self {
        Hlc {
            wall_ms: t.wall_ms,
            counter: t.counter,
        }
    }
}

impl From<Hlc> for SyncTime {
    fn from(t: Hlc) -> Self {
        SyncTime {
            wall_ms: t.wall_ms,
            counter: t.counter,
        }
    }
}

/// How far a reset reaches for one device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[schema(example = json!({"device_id": 3, "seq": 41}))]
pub(crate) struct SeenMark {
    /// The device.
    pub device_id: u64,
    /// That device's newest event the writer had seen, for this item.
    pub seq: u64,
}

/// What an event does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SyncEventKind {
    /// Playback position. Uses `item_id` and `position_secs`.
    Progress,
    /// Start over. Uses `item_id` and `seen`.
    Reset,
    /// Uses `item_id` and `is_watched`.
    Watched,
    /// Uses `item_id` and `rating`.
    Rating,
    /// Uses `item_id` and `track`.
    Track,
    /// Removed from Continue Watching. Uses `item_id`.
    ContinueWatchingRemoved,
    /// One play. Uses `item_id`.
    PlayCounted,
    /// Uses `playlist_id`, `item_id` and `after_item_id`.
    PlaylistAdd,
    /// Uses `playlist_id` and `item_id`.
    PlaylistRemove,
    /// Uses `playlist_id`, `item_id` and `after_item_id`.
    PlaylistMove,
}

/// One change to one item or playlist. Device and sequence number together are its unique ID, and
/// pushing the same ID twice does nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[schema(example = json!({
    "device_id": 3,
    "seq": 42,
    "time": {"wall_ms": 1800000000000u64, "counter": 0},
    "profile_sync_id": 1,
    "kind": "progress",
    "item_id": "item_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "position_secs": 1200
}))]
pub(crate) struct SyncEvent {
    /// The number this device writes under.
    pub device_id: u64,
    /// This device's own rising number.
    pub seq: u64,
    /// When it happened. A reply can carry a different time, which the device then adopts.
    pub time: SyncTime,
    /// The caller's own profile. Anything else is refused.
    pub profile_sync_id: u64,
    /// What it does.
    pub kind: SyncEventKind,
    /// The item. The server doesn't yet check that it exists.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_id: Option<String>,
    /// The playlist.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub playlist_id: Option<String>,
    /// For `progress`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position_secs: Option<u32>,
    /// For `reset`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen: Option<Vec<SeenMark>>,
    /// For `watched`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_watched: Option<bool>,
    /// For `rating`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rating: Option<u8>,
    /// For `track`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track: Option<u32>,
    /// For `playlist_add` and `playlist_move`. Left out means the top.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after_item_id: Option<String>,
}

fn bad_event(index: usize, message: &str) -> ApiError {
    ApiError::invalid_field(
        &format!("events[{index}]"),
        "SYNC.EVENT_INVALID",
        message.to_string(),
    )
}

fn checked_id(index: usize, value: Option<&str>, what: &str) -> Result<String, ApiError> {
    let id = value.ok_or_else(|| bad_event(index, &format!("This event needs `{what}`.")))?;
    if id.is_empty() || id.chars().count() > MAX_ID_CHARS {
        return Err(bad_event(
            index,
            &format!("`{what}` must have between 1 and {MAX_ID_CHARS} characters."),
        ));
    }
    Ok(id.to_string())
}

/// Reads a wire event, naming what's wrong. Its time isn't range-checked here, because a clock
/// too far ahead is for the server to fix by re-timing, not a reason to refuse.
fn to_core(index: usize, e: &SyncEvent) -> Result<Event, ApiError> {
    if e.device_id > MAX_SAFE_NUMBER || e.seq > MAX_SAFE_NUMBER {
        return Err(bad_event(
            index,
            "`device_id` and `seq` must be under 2^53.",
        ));
    }
    let need = |value: bool, name: &str| {
        if value {
            Ok(())
        } else {
            Err(bad_event(index, &format!("This event needs `{name}`.")))
        }
    };
    let item = |e: &SyncEvent| checked_id(index, e.item_id.as_deref(), "item_id");
    let after = |e: &SyncEvent| {
        e.after_item_id
            .as_deref()
            .map(|a| checked_id(index, Some(a), "after_item_id").map(ItemId))
            .transpose()
    };
    let item_change = |change: Change| -> Result<Payload, ApiError> {
        Ok(Payload::Item {
            item: ItemId(item(e)?),
            change,
        })
    };
    let playlist_op = |op: PlaylistOp| -> Result<Payload, ApiError> {
        Ok(Payload::Playlist {
            playlist: PlaylistId(checked_id(index, e.playlist_id.as_deref(), "playlist_id")?),
            op,
        })
    };
    let payload = match e.kind {
        SyncEventKind::Progress => {
            need(e.position_secs.is_some(), "position_secs")?;
            item_change(Change::Progress {
                position_secs: e.position_secs.unwrap_or_default(),
            })?
        }
        SyncEventKind::Reset => {
            let seen = e
                .seen
                .as_ref()
                .ok_or_else(|| bad_event(index, "This event needs `seen`."))?;
            if seen.len() > MAX_SEEN_ENTRIES
                || seen
                    .iter()
                    .any(|m| m.device_id > MAX_SAFE_NUMBER || m.seq > MAX_SAFE_NUMBER)
            {
                return Err(bad_event(index, "`seen` is out of range."));
            }
            item_change(Change::Reset {
                seen: seen
                    .iter()
                    .map(|m| (DeviceId(m.device_id), m.seq))
                    .collect(),
            })?
        }
        SyncEventKind::Watched => {
            need(e.is_watched.is_some(), "is_watched")?;
            item_change(Change::Watched(e.is_watched.unwrap_or_default()))?
        }
        SyncEventKind::Rating => {
            need(e.rating.is_some(), "rating")?;
            item_change(Change::Rating(e.rating.unwrap_or_default()))?
        }
        SyncEventKind::Track => {
            need(e.track.is_some(), "track")?;
            item_change(Change::Track(e.track.unwrap_or_default()))?
        }
        SyncEventKind::ContinueWatchingRemoved => item_change(Change::ContinueWatchingRemoved)?,
        SyncEventKind::PlayCounted => item_change(Change::PlayCounted)?,
        SyncEventKind::PlaylistAdd => playlist_op(PlaylistOp::Add {
            item: ItemId(item(e)?),
            after: after(e)?,
        })?,
        SyncEventKind::PlaylistRemove => playlist_op(PlaylistOp::Remove {
            item: ItemId(item(e)?),
        })?,
        SyncEventKind::PlaylistMove => playlist_op(PlaylistOp::Move {
            item: ItemId(item(e)?),
            after: after(e)?,
        })?,
    };
    Ok(Event {
        id: EventId {
            device: DeviceId(e.device_id),
            seq: e.seq,
        },
        hlc: e.time.into(),
        profile: ProfileId(e.profile_sync_id),
        payload,
    })
}

fn from_core(e: Event) -> SyncEvent {
    let mut out = SyncEvent {
        device_id: e.id.device.0,
        seq: e.id.seq,
        time: e.hlc.into(),
        profile_sync_id: e.profile.0,
        kind: SyncEventKind::Progress,
        item_id: None,
        playlist_id: None,
        position_secs: None,
        seen: None,
        is_watched: None,
        rating: None,
        track: None,
        after_item_id: None,
    };
    match e.payload {
        Payload::Item { item, change } => {
            out.item_id = Some(item.0);
            match change {
                Change::Progress { position_secs } => out.position_secs = Some(position_secs),
                Change::Reset { seen } => {
                    out.kind = SyncEventKind::Reset;
                    out.seen = Some(
                        seen.into_iter()
                            .map(|(device, seq)| SeenMark {
                                device_id: device.0,
                                seq,
                            })
                            .collect(),
                    );
                }
                Change::Watched(value) => {
                    out.kind = SyncEventKind::Watched;
                    out.is_watched = Some(value);
                }
                Change::Rating(value) => {
                    out.kind = SyncEventKind::Rating;
                    out.rating = Some(value);
                }
                Change::Track(value) => {
                    out.kind = SyncEventKind::Track;
                    out.track = Some(value);
                }
                Change::ContinueWatchingRemoved => {
                    out.kind = SyncEventKind::ContinueWatchingRemoved;
                }
                Change::PlayCounted => out.kind = SyncEventKind::PlayCounted,
            }
        }
        Payload::Playlist { playlist, op } => {
            out.playlist_id = Some(playlist.0);
            match op {
                PlaylistOp::Add { item, after } => {
                    out.kind = SyncEventKind::PlaylistAdd;
                    out.item_id = Some(item.0);
                    out.after_item_id = after.map(|a| a.0);
                }
                PlaylistOp::Remove { item } => {
                    out.kind = SyncEventKind::PlaylistRemove;
                    out.item_id = Some(item.0);
                }
                PlaylistOp::Move { item, after } => {
                    out.kind = SyncEventKind::PlaylistMove;
                    out.item_id = Some(item.0);
                    out.after_item_id = after.map(|a| a.0);
                }
            }
        }
    }
    out
}

/// A batch of events from one device.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(example = json!({"events": []}))]
pub(crate) struct PushRequest {
    /// The events. Each must carry the caller's profile and one of this device's numbers.
    pub events: Vec<SyncEvent>,
}

/// The server has this event, and this is the time it stored.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"device_id": 3, "seq": 42, "time": {"wall_ms": 1800000000000u64, "counter": 0}}))]
pub(crate) struct SyncAck {
    /// The event's device.
    pub device_id: u64,
    /// The event's sequence number.
    pub seq: u64,
    /// The stored time. It differs from what was sent when the event's time was over an hour ahead
    /// of the server's clock.
    pub time: SyncTime,
}

impl From<Ack> for SyncAck {
    fn from(ack: Ack) -> Self {
        SyncAck {
            device_id: ack.id.device.0,
            seq: ack.id.seq,
            time: ack.hlc.into(),
        }
    }
}

/// What came of a push.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"acknowledged": [], "server_now_ms": 1800000000000u64}))]
pub(crate) struct PushReply {
    /// Every event in the batch, retries included.
    pub acknowledged: Vec<SyncAck>,
    /// The server's clock. Clients use it to spot and fix a wrong clock of their own.
    pub server_now_ms: u64,
}

/// Send events to the server.
///
/// Safe to retry: a repeated event ID does nothing, and the reply reports the time stored for it.
/// All events in a batch are stored together, or none are.
#[utoipa::path(
    post,
    path = "/api/v1/sync/events",
    operation_id = "push_sync_events",
    tag = "sync",
    security(("access_token" = [])),
    request_body = PushRequest,
    responses(
        (status = 200, description = "What the server now has", body = PushReply),
        (status = 400, description = "An event is invalid, or the batch is too big", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "An event names another profile or device", body = Problem, content_type = "application/problem+json"),
        (status = 413, description = "The body is too large", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn push_sync_events(
    Signed(principal): Signed,
    State(state): State<AppState>,
    ApiJson(request): ApiJson<PushRequest>,
) -> Result<Json<PushReply>, ApiError> {
    let scope = principal.profile_scope()?;
    if request.events.len() > MAX_PUSH_EVENTS {
        return Err(ApiError::invalid_field(
            "events",
            "REQUEST.OUT_OF_RANGE",
            format!("A push can carry at most {MAX_PUSH_EVENTS} events."),
        ));
    }
    let events = request
        .events
        .iter()
        .enumerate()
        .map(|(i, e)| to_core(i, e))
        .collect::<Result<Vec<_>, _>>()?;
    let reply = state
        .sync
        .push(&scope, events, mp_db::now_ms() as u64)
        .await?;
    // The profile's other devices hear of it, so their home rails can refresh (SRV-022).
    if !request.events.is_empty() {
        state
            .events
            .bus
            .publish(mp_events::Event::WatchStateChanged {
                profile_id: principal.profile_id.clone(),
                by_device_id: principal.device_id.clone(),
            });
    }
    Ok(Json(PushReply {
        acknowledged: reply.acknowledged.into_iter().map(Into::into).collect(),
        server_now_ms: reply.server_now_ms,
    }))
}

/// Paging for a pull. Sync has its own durable cursor, which never expires.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct PullQuery {
    /// `next_cursor` from the last page. Leave out to start from the beginning.
    pub cursor: Option<String>,
    /// Events per page. Default 50, maximum 200.
    #[param(minimum = 1, maximum = 200, example = 50)]
    pub limit: Option<i64>,
}

/// One page of events.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"events": [], "next_cursor": "42", "server_now_ms": 1800000000000u64}))]
pub(crate) struct PullReply {
    /// Events in the order they reached the server, which isn't their time order.
    pub events: Vec<SyncEvent>,
    /// Save this, and pass it next time. An empty page means caught up, for now.
    pub next_cursor: String,
    /// The server's clock.
    pub server_now_ms: u64,
}

fn invalid_cursor() -> ApiError {
    ApiError::new(
        StatusCode::BAD_REQUEST,
        "PAGE.CURSOR_INVALID",
        "This sync position isn't valid. Start again from the beginning.",
    )
}

/// Fetch events for this device's profile.
///
/// The position is an arrival number, not a time, so an event that arrives late with an old time
/// is still delivered. Always this device's own profile, in SQL.
#[utoipa::path(
    get,
    path = "/api/v1/sync/events",
    operation_id = "pull_sync_events",
    tag = "sync",
    security(("access_token" = [])),
    params(PullQuery),
    responses(
        (status = 200, description = "One page", body = PullReply),
        (status = 400, description = "Bad `limit` or `cursor`", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This account has no watch state", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn pull_sync_events(
    Signed(principal): Signed,
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<PullQuery>,
) -> Result<Json<PullReply>, ApiError> {
    let scope = principal.profile_scope()?;
    let limit = query.limit.unwrap_or(DEFAULT_PULL_LIMIT);
    if !(1..=MAX_PULL_LIMIT).contains(&limit) {
        return Err(ApiError::invalid_field(
            "limit",
            "REQUEST.OUT_OF_RANGE",
            format!("`limit` must be from 1 to {MAX_PULL_LIMIT}."),
        ));
    }
    let cursor = match query.cursor.as_deref() {
        Some(text) => Cursor(text.parse().map_err(|_| invalid_cursor())?),
        None => Cursor(0),
    };
    let page = state
        .sync
        .pull(&scope, cursor, limit, mp_db::now_ms() as u64)
        .await?;
    Ok(Json(PullReply {
        events: page.events.into_iter().map(from_core).collect(),
        next_cursor: page.next_cursor.0.to_string(),
        server_now_ms: page.server_now_ms,
    }))
}

/// A new number to write events under.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"sync_device_id": 9}))]
pub(crate) struct NewSyncDeviceId {
    /// The number.
    pub sync_device_id: i64,
}

/// Get a new number to write events under.
///
/// For a device that lost its saved clock state. Reusing its old number would repeat event IDs,
/// and real events would be dropped as retries.
#[utoipa::path(
    post,
    path = "/api/v1/sync/device-ids",
    operation_id = "create_sync_device_id",
    tag = "sync",
    security(("access_token" = [])),
    responses(
        (status = 201, description = "A new number", body = NewSyncDeviceId),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This account has no watch state", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn create_sync_device_id(
    Signed(principal): Signed,
    State(state): State<AppState>,
) -> Result<(StatusCode, Json<NewSyncDeviceId>), ApiError> {
    let sync_device_id = state.auth.new_sync_device_id(&principal).await?;
    Ok((
        StatusCode::CREATED,
        Json(NewSyncDeviceId { sync_device_id }),
    ))
}

/// Start compacting the sync log now.
///
/// It also runs by itself once a day. If a run is already queued or running, returns that job.
#[utoipa::path(
    post,
    path = "/api/v1/admin/sync/compaction",
    operation_id = "start_sync_compaction",
    tag = "admin",
    security(("access_token" = [])),
    responses(
        (status = 202, description = "Queued. Read the job for progress", body = Job, headers(("Location" = String, description = "Where to read the job"))),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This account can't do that", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn start_sync_compaction(
    Need(principal, _): Need<ManageServer>,
    State(state): State<AppState>,
) -> Result<Response, ApiError> {
    let row = state
        .queue
        .enqueue(
            COMPACT_JOB_KIND,
            Priority::Low,
            serde_json::json!({}),
            Some(COMPACT_JOB_KIND.to_string()),
        )
        .await?;
    crate::routes::audit::record(
        &state,
        &principal,
        "sync.compaction_requested",
        None,
        serde_json::json!({"job_id": row.id}),
    )
    .await?;
    let location = format!("/api/v1/jobs/{}", row.id);
    let body: Job = row.into();
    Ok((
        StatusCode::ACCEPTED,
        AppendHeaders([(header::LOCATION, location)]),
        Json(body),
    )
        .into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wire(kind: SyncEventKind) -> SyncEvent {
        SyncEvent {
            device_id: 3,
            seq: 4,
            time: SyncTime {
                wall_ms: 1_800_000_000_000,
                counter: 2,
            },
            profile_sync_id: 1,
            kind,
            item_id: Some("film".into()),
            playlist_id: None,
            position_secs: None,
            seen: None,
            is_watched: None,
            rating: None,
            track: None,
            after_item_id: None,
        }
    }

    #[test]
    fn every_kind_round_trips_through_core() {
        let cases = [
            SyncEvent {
                position_secs: Some(12),
                ..wire(SyncEventKind::Progress)
            },
            SyncEvent {
                seen: Some(vec![SeenMark {
                    device_id: 9,
                    seq: 8,
                }]),
                ..wire(SyncEventKind::Reset)
            },
            SyncEvent {
                is_watched: Some(true),
                ..wire(SyncEventKind::Watched)
            },
            SyncEvent {
                rating: Some(4),
                ..wire(SyncEventKind::Rating)
            },
            SyncEvent {
                track: Some(2),
                ..wire(SyncEventKind::Track)
            },
            wire(SyncEventKind::ContinueWatchingRemoved),
            wire(SyncEventKind::PlayCounted),
            SyncEvent {
                playlist_id: Some("mix".into()),
                after_item_id: Some("other".into()),
                ..wire(SyncEventKind::PlaylistAdd)
            },
            SyncEvent {
                playlist_id: Some("mix".into()),
                ..wire(SyncEventKind::PlaylistRemove)
            },
            SyncEvent {
                playlist_id: Some("mix".into()),
                ..wire(SyncEventKind::PlaylistMove)
            },
        ];
        for case in cases {
            assert_eq!(from_core(to_core(0, &case).unwrap()), case);
        }
    }

    /// The shared wire examples (CORE-158). The core's client checks the same file, so the two
    /// sides can't read an event differently without one of them failing.
    #[test]
    fn the_shared_wire_examples_read_both_ways() {
        let text = include_str!("../../../../../core/crates/sync/wire-examples.json");
        let doc: serde_json::Value = serde_json::from_str(text).unwrap();
        let examples = doc["examples"].as_array().unwrap();
        assert_eq!(examples.len(), 10);
        for x in examples {
            let wire: SyncEvent = serde_json::from_value(x["wire"].clone()).unwrap();
            let core: Event = serde_json::from_value(x["core"].clone()).unwrap();
            assert_eq!(to_core(0, &wire).unwrap(), core, "{}", x["what"]);
            assert_eq!(from_core(core), wire, "{}", x["what"]);
            assert_eq!(serde_json::to_value(&wire).unwrap(), x["wire"]);
        }
    }

    #[test]
    fn missing_or_oversized_fields_are_refused_by_name() {
        for (case, field) in [
            (wire(SyncEventKind::Progress), "position_secs"),
            (wire(SyncEventKind::Reset), "seen"),
            (wire(SyncEventKind::Watched), "is_watched"),
            (
                SyncEvent {
                    item_id: None,
                    ..wire(SyncEventKind::PlayCounted)
                },
                "item_id",
            ),
            (wire(SyncEventKind::PlaylistAdd), "playlist_id"),
            (
                SyncEvent {
                    item_id: Some("x".repeat(MAX_ID_CHARS + 1)),
                    ..wire(SyncEventKind::PlayCounted)
                },
                "item_id",
            ),
        ] {
            let error = to_core(7, &case).unwrap_err();
            let text = format!("{error:?}");
            assert!(text.contains(field), "{field}: {text}");
            assert!(text.contains("events[7]"), "{text}");
        }
        let big = SyncEvent {
            seq: MAX_SAFE_NUMBER + 1,
            ..wire(SyncEventKind::PlayCounted)
        };
        assert!(to_core(0, &big).is_err());
    }
}
