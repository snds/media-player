//! Pairing from the local network through an admin queue (SRV-039, threat model INV-9).
//!
//! A TV that found the server with mDNS asks to pair with `POST /api/v1/device-codes/local-requests`.
//! It gets an ordinary device code back, shows its short code, and polls
//! `POST /api/v1/device-codes/token` as in the code flow. Its request waits in the admin queue,
//! `GET /api/v1/pairing-requests`, where an admin approves or denies it. Approving runs the same steps
//! as approving a typed code ([`mp_auth::Auth::approve_lan_request`]), so the tokens come the same way.
//!
//! What keeps the queue honest:
//! - **Only from the local network.** A request from an address that isn't loopback, private or
//!   link-local is refused, and so is every request while the server doesn't announce itself
//!   (`discovery.advertise` off). This refuses by address and never grants by it (RA-7).
//! - **Limited.** Each address has `limits.pairing_requests_per_address` tries a window, on top of the
//!   limits for any device code. The queue holds a few requests per address and a score in all.
//! - **Admins only.** Reading and answering the queue needs [`Permission::ManageDevices`].
//! - **Nothing for the unapproved.** The queue shows facts the device claimed and its short code, never
//!   its secret, and polling gives tokens only after approval.
//! - **Live.** Each change publishes `pairing.queue_changed` on the event channel, for admins only.

use std::net::IpAddr;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use mp_auth::{DeviceInfo, Permission};
use mp_events::{Event, PairingChange};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::AppState;
use crate::authn::{ClientAddress, Signed};
use crate::extract::{ApiJson, ApiQuery};
use crate::paging::{PageQuery, next_cursor};
use crate::problem::{ApiError, Problem};
use crate::rate_limit::{Limit, enforce};
use crate::routes::rfc3339;

/// The problem code for a request the queue won't take: the server isn't announcing itself, or the
/// device isn't on its local network. Either way the device can still pair with a typed code.
pub(crate) const LAN_PAIRING_UNAVAILABLE: &str = "DEVICE.LAN_PAIRING_UNAVAILABLE";

/// A device on the local network asking to pair.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(example = json!({"device_name": "Living Room TV", "platform": "tvos", "model": "Apple TV 4K"}))]
pub(crate) struct LocalPairingRequest {
    /// The name to show admins. Treated as untrusted text.
    pub device_name: String,
    /// What kind of device it is.
    pub platform: String,
    /// The model, if the device knows it. Treated as untrusted text.
    #[serde(default)]
    pub model: Option<String>,
}

/// What the device shows and keeps while it waits.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({
    "request_id": "pair_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "device_code": "mpd_0123456789abcdefghijklmnopqrstuvwxyzABCDEFG",
    "user_code": "BCDF-GHJK",
    "expires_in_secs": 600,
    "interval_secs": 5
}))]
pub(crate) struct StartedLocalPairing {
    /// The request's ID in the admin queue. It isn't a secret.
    pub request_id: String,
    /// The device's secret for polling `POST /api/v1/device-codes/token`. Don't show it.
    pub device_code: String,
    /// The short code to show on screen. The admin sees the same code in the queue and checks they
    /// match. It also works as a typed code.
    pub user_code: String,
    /// Seconds until the request runs out.
    pub expires_in_secs: i64,
    /// Seconds to wait between polls.
    pub interval_secs: i64,
}

/// Ask to pair from the local network.
///
/// Open to anyone on the local network while the server announces itself (`discovery.advertise`).
/// The request waits in the admin queue. Poll `POST /api/v1/device-codes/token` with `device_code`
/// until an admin answers, as in the code flow.
#[utoipa::path(
    post,
    path = "/api/v1/device-codes/local-requests",
    operation_id = "start_local_pairing_request",
    tag = "devices",
    security(()),
    request_body = LocalPairingRequest,
    responses(
        (status = 201, description = "Waiting in the admin queue", body = StartedLocalPairing),
        (status = 400, description = "A field is invalid", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The queue isn't open to this device: `DEVICE.LAN_PAIRING_UNAVAILABLE`. Pair with a typed code instead", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many requests, or too many waiting already", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn start_local_pairing_request(
    State(state): State<AppState>,
    ClientAddress(address): ClientAddress,
    ApiJson(request): ApiJson<LocalPairingRequest>,
) -> Result<(StatusCode, Json<StartedLocalPairing>), ApiError> {
    if !state.config.get().discovery_advertise {
        return Err(unavailable(
            "The server isn't announcing itself on the local network, so it isn't taking requests from it.",
        ));
    }
    if !is_local(&address) {
        return Err(unavailable(
            "Only devices on the server's local network can ask this way.",
        ));
    }
    enforce(
        &state,
        &[
            (Limit::PairingRequestsPerAddress, &address),
            (Limit::DeviceCodesPerAddress, &address),
        ],
    )?;
    let queued = state
        .auth
        .start_lan_request(
            DeviceInfo {
                name: request.device_name,
                platform: request.platform,
            },
            request.model.as_deref(),
            &address,
        )
        .await?;
    publish(&state, &queued.request_id, PairingChange::Requested);
    Ok((
        StatusCode::CREATED,
        Json(StartedLocalPairing {
            request_id: queued.request_id,
            device_code: queued.started.device_code,
            user_code: queued.started.user_code,
            expires_in_secs: queued.started.expires_in_secs,
            interval_secs: queued.started.interval_secs,
        }),
    ))
}

fn unavailable(detail: &str) -> ApiError {
    ApiError::new(
        StatusCode::FORBIDDEN,
        LAN_PAIRING_UNAVAILABLE,
        "This device can't ask to pair this way. Pair with a code instead.",
    )
    .with_detail(detail.to_string())
}

/// Whether an address is on this computer or a local network: loopback, private (RFC 1918 and IPv6
/// unique local) or link-local. Shared carrier space and everything public are not.
pub(crate) fn is_local(address: &str) -> bool {
    let Ok(ip) = address.parse::<IpAddr>() else {
        return false;
    };
    match ip {
        IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
            None => v6.is_loopback() || v6.is_unique_local() || v6.is_unicast_link_local(),
        },
    }
}

/// Tells admins' screens the queue changed.
pub(crate) fn publish(state: &AppState, request_id: &str, change: PairingChange) {
    state.events.bus.publish(Event::PairingQueueChanged {
        request_id: request_id.to_string(),
        change,
    });
}

/// One device waiting to pair.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({
    "id": "pair_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "device_name": "Living Room TV",
    "platform": "tvos",
    "model": "Apple TV 4K",
    "address": "192.168.1.40",
    "user_code": "BCDF-GHJK",
    "requested_at": "2026-11-08T12:00:00Z",
    "expires_at": "2026-11-08T12:10:00Z",
    "same_name_count": 0,
    "advice_code": "DEVICE.ONLY_APPROVE_WHAT_YOU_CAN_SEE"
}))]
pub(crate) struct PairingRequest {
    /// The request's ID.
    pub id: String,
    /// What the device calls itself. It could say anything, so treat it as untrusted text.
    pub device_name: String,
    /// What kind of device it claims to be.
    pub platform: String,
    /// The model it claims to be, if it said.
    pub model: Option<String>,
    /// The address it asked from.
    pub address: String,
    /// The short code on the device's screen. Show it, and approve only if it matches.
    pub user_code: String,
    /// When it asked.
    pub requested_at: String,
    /// When it runs out. Drop it from the screen then: running out sends no event.
    pub expires_at: String,
    /// How many signed-in devices and other waiting requests use the same name. More than 0 is worth
    /// a warning: another device may be pretending (threat model INV-9).
    pub same_name_count: i64,
    /// What the screen should tell the person, from the shared message catalogue.
    pub advice_code: String,
}

/// One page of the queue.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"items": []}))]
pub(crate) struct PairingRequestList {
    /// The requests, oldest first.
    pub items: Vec<PairingRequest>,
    /// Pass this as `cursor` for the next page. Left out on the last page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

/// List devices waiting to pair.
///
/// Requests from the local network that nobody has answered, oldest first. For admins.
#[utoipa::path(
    get,
    path = "/api/v1/pairing-requests",
    operation_id = "list_pairing_requests",
    tag = "devices",
    security(("access_token" = [])),
    params(PageQuery),
    responses(
        (status = 200, description = "One page of the queue", body = PairingRequestList),
        (status = 400, description = "Bad `limit` or `cursor`", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This account can't do that", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn list_pairing_requests(
    Signed(principal): Signed,
    State(state): State<AppState>,
    ApiQuery(page): ApiQuery<PageQuery>,
) -> Result<Json<PairingRequestList>, ApiError> {
    principal.require(Permission::ManageDevices)?;
    const SCOPE: &str = "pairing-requests";
    let (limit, after) = page.resolve(SCOPE)?;
    let rows = state
        .auth
        .lan_queue(&principal, after.as_deref(), limit)
        .await?;
    let next_cursor = next_cursor(
        SCOPE,
        rows.last().map(|r| r.request_id.as_str()),
        rows.len(),
        limit,
    );
    Ok(Json(PairingRequestList {
        items: rows
            .into_iter()
            .map(|row| PairingRequest {
                id: row.request_id,
                device_name: row.device_name,
                platform: row.platform,
                model: row.model,
                address: row.address,
                user_code: row.user_code,
                requested_at: rfc3339(row.requested_at_ms),
                expires_at: rfc3339(row.expires_at_ms),
                same_name_count: row.same_name_count,
                advice_code: "DEVICE.ONLY_APPROVE_WHAT_YOU_CAN_SEE".to_string(),
            })
            .collect(),
        next_cursor,
    }))
}

/// A decision to let a waiting device in.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(example = json!({"profile_id": "prf_01J9ZZZZZZZZZZZZZZZZZZZZZZ"}))]
pub(crate) struct ApprovePairingRequest {
    /// The profile the device lands on. The device can reach that profile and nothing else.
    pub profile_id: String,
    /// True for a kiosk or kids' room TV that plays with nobody signed in.
    #[serde(default)]
    pub is_unattended: bool,
}

/// Approve a waiting device.
///
/// The same as approving its typed code: the device can watch, on one profile, and gets none of the
/// approver's rights. It gets its tokens at its next poll.
#[utoipa::path(
    post,
    path = "/api/v1/pairing-requests/{request_id}/approve",
    operation_id = "approve_pairing_request",
    tag = "devices",
    security(("access_token" = [])),
    params(("request_id" = String, Path, description = "The request's ID")),
    request_body = ApprovePairingRequest,
    responses(
        (status = 204, description = "Approved"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This account can't do that", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such request waiting, or no such profile for this caller", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn approve_pairing_request(
    Signed(principal): Signed,
    State(state): State<AppState>,
    Path(request_id): Path<String>,
    ApiJson(request): ApiJson<ApprovePairingRequest>,
) -> Result<StatusCode, ApiError> {
    enforce(
        &state,
        &[(Limit::DeviceCodesPerAccount, &principal.user_id)],
    )?;
    state
        .auth
        .approve_lan_request(
            &principal,
            &request_id,
            &request.profile_id,
            request.is_unattended,
        )
        .await?;
    publish(&state, &request_id, PairingChange::Approved);
    Ok(StatusCode::NO_CONTENT)
}

/// Turn a waiting device away.
///
/// The device gets no tokens, and its polls say it was denied.
#[utoipa::path(
    post,
    path = "/api/v1/pairing-requests/{request_id}/deny",
    operation_id = "deny_pairing_request",
    tag = "devices",
    security(("access_token" = [])),
    params(("request_id" = String, Path, description = "The request's ID")),
    responses(
        (status = 204, description = "Denied"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This account can't do that", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such request waiting", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn deny_pairing_request(
    Signed(principal): Signed,
    State(state): State<AppState>,
    Path(request_id): Path<String>,
) -> Result<StatusCode, ApiError> {
    enforce(
        &state,
        &[(Limit::DeviceCodesPerAccount, &principal.user_id)],
    )?;
    state.auth.deny_lan_request(&principal, &request_id).await?;
    publish(&state, &request_id, PairingChange::Denied);
    Ok(StatusCode::NO_CONTENT)
}
