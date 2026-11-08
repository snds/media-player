//! Pairing a device by short code (SRV-033, RFC 8628). A QR code is the `verification_uri_complete`
//! URL, and opening it changes nothing.

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::AppState;
use crate::authn::{ClientAddress, Signed};
use crate::extract::ApiJson;
use crate::problem::{ApiError, Problem};
use crate::rate_limit::{Limit, enforce};
use crate::routes::auth::TokenSet;
use crate::routes::pairing_requests::publish;
use crate::routes::rfc3339;
use mp_auth::DeviceInfo;
use mp_events::PairingChange;

/// A device asking to pair.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(example = json!({"device_name": "Living Room TV", "platform": "tvos"}))]
pub(crate) struct StartDeviceCodeRequest {
    /// The name to show the person approving. Treated as untrusted text.
    pub device_name: String,
    /// What kind of device it is.
    pub platform: String,
}

/// What the device shows and keeps.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({
    "device_code": "mpd_0123456789abcdefghijklmnopqrstuvwxyzABCDEFG",
    "user_code": "BCDF-GHJK",
    "verification_uri": "http://localhost:8096/link",
    "verification_uri_complete": "http://localhost:8096/link?code=BCDF-GHJK",
    "expires_in_secs": 600,
    "interval_secs": 5
}))]
pub(crate) struct StartedDeviceCode {
    /// The device's secret for polling. Don't show it.
    pub device_code: String,
    /// The short code to show on screen.
    pub user_code: String,
    /// Where someone signed in can enter the code. The page itself comes with the web app.
    pub verification_uri: String,
    /// The same with the code filled in. Show this as the QR code.
    pub verification_uri_complete: String,
    /// Seconds until the code runs out.
    pub expires_in_secs: i64,
    /// Seconds to wait between polls.
    pub interval_secs: i64,
}

/// Start pairing.
///
/// Open to anyone, with limits per address and on how many codes wait at once.
#[utoipa::path(
    post,
    path = "/api/v1/device-codes",
    operation_id = "start_device_code",
    tag = "devices",
    security(()),
    request_body = StartDeviceCodeRequest,
    responses(
        (status = 201, description = "Show the code", body = StartedDeviceCode),
        (status = 400, description = "A field is invalid", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This server has no owner yet", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many requests", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn start_device_code(
    State(state): State<AppState>,
    ClientAddress(address): ClientAddress,
    headers: HeaderMap,
    ApiJson(request): ApiJson<StartDeviceCodeRequest>,
) -> Result<(StatusCode, Json<StartedDeviceCode>), ApiError> {
    enforce(&state, &[(Limit::DeviceCodesPerAddress, &address)])?;
    let started = state
        .auth
        .start_device_code(
            DeviceInfo {
                name: request.device_name,
                platform: request.platform,
            },
            &address,
        )
        .await?;
    // The Host header has already passed the allow-list. Plain HTTP while the server is
    // loopback-only: TLS comes with SRV-180.
    let host = headers
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or("localhost");
    let verification_uri = format!("http://{host}/link");
    Ok((
        StatusCode::CREATED,
        Json(StartedDeviceCode {
            device_code: started.device_code,
            verification_uri_complete: format!("{verification_uri}?code={}", started.user_code),
            verification_uri,
            user_code: started.user_code,
            expires_in_secs: started.expires_in_secs,
            interval_secs: started.interval_secs,
        }),
    ))
}

/// A device asking whether it has been approved.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(example = json!({"device_code": "mpd_0123456789abcdefghijklmnopqrstuvwxyzABCDEFG"}))]
pub(crate) struct PollDeviceCodeRequest {
    /// The secret from when pairing started.
    pub device_code: String,
}

/// Ask whether this device has been approved.
///
/// Poll at the interval given. `DEVICE.AUTHORIZATION_PENDING` means keep waiting, and
/// `DEVICE.SLOW_DOWN` means wait 5 seconds longer from now on. Approval gives tokens exactly once.
#[utoipa::path(
    post,
    path = "/api/v1/device-codes/token",
    operation_id = "poll_device_code",
    tag = "devices",
    security(()),
    request_body = PollDeviceCodeRequest,
    responses(
        (status = 200, description = "Approved", body = TokenSet),
        (status = 400, description = "Still waiting, too fast, denied or expired. See `code`", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn poll_device_code(
    State(state): State<AppState>,
    ClientAddress(address): ClientAddress,
    ApiJson(request): ApiJson<PollDeviceCodeRequest>,
) -> Result<Json<TokenSet>, ApiError> {
    // Starting and polling share one count per address, so guessing device codes is slow too (INV-1).
    enforce(&state, &[(Limit::DeviceCodesPerAddress, &address)])?;
    Ok(Json(
        state
            .auth
            .poll_device_code(&request.device_code)
            .await?
            .into(),
    ))
}

/// A short code as someone typed it.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(example = json!({"user_code": "BCDF-GHJK"}))]
pub(crate) struct UserCodeRequest {
    /// The code on the device's screen. Case and hyphens don't matter.
    pub user_code: String,
}

/// What is asking to pair.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({
    "device_name": "Living Room TV",
    "platform": "tvos",
    "requested_at": "2026-11-04T12:00:00Z",
    "expires_at": "2026-11-04T12:10:00Z",
    "advice_code": "DEVICE.ONLY_APPROVE_WHAT_YOU_CAN_SEE"
}))]
pub(crate) struct DeviceCodeDetails {
    /// What the device calls itself. It could say anything, so treat it as untrusted text.
    pub device_name: String,
    /// What kind of device it claims to be.
    pub platform: String,
    /// When it asked.
    pub requested_at: String,
    /// When the code runs out.
    pub expires_at: String,
    /// What the screen should tell the person, from the shared message catalogue: only approve a
    /// device you can see in front of you (threat model TOK-5).
    pub advice_code: String,
}

/// Look up a code before approving it.
///
/// Wrong codes count against both the caller and their address.
#[utoipa::path(
    post,
    path = "/api/v1/device-codes/lookup",
    operation_id = "look_up_device_code",
    tag = "devices",
    security(("access_token" = [])),
    request_body = UserCodeRequest,
    responses(
        (status = 200, description = "What is asking", body = DeviceCodeDetails),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This account can't approve devices", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such code waiting", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many wrong codes", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn look_up_device_code(
    Signed(principal): Signed,
    State(state): State<AppState>,
    ClientAddress(address): ClientAddress,
    ApiJson(request): ApiJson<UserCodeRequest>,
) -> Result<Json<DeviceCodeDetails>, ApiError> {
    pairing_limits(&state, &principal.user_id, &address)?;
    let found = state
        .auth
        .lookup_device_code(&principal, &request.user_code, &address)
        .await?;
    Ok(Json(DeviceCodeDetails {
        device_name: found.device_name,
        platform: found.platform,
        requested_at: rfc3339(found.requested_at_ms),
        expires_at: rfc3339(found.expires_at_ms),
        advice_code: "DEVICE.ONLY_APPROVE_WHAT_YOU_CAN_SEE".to_string(),
    }))
}

/// A decision to approve a pairing.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(example = json!({
    "user_code": "BCDF-GHJK",
    "profile_id": "prf_01J9ZZZZZZZZZZZZZZZZZZZZZZ"
}))]
pub(crate) struct ApproveDeviceCodeRequest {
    /// The code on the device's screen.
    pub user_code: String,
    /// The profile the device lands on. The device can reach that profile and nothing else.
    pub profile_id: String,
    /// True for a kiosk or kids' room TV that plays with nobody signed in.
    #[serde(default)]
    pub is_unattended: bool,
}

/// Approve a pairing.
///
/// The device can watch, on one profile, and gets none of the approver's rights.
#[utoipa::path(
    post,
    path = "/api/v1/device-codes/approve",
    operation_id = "approve_device_code",
    tag = "devices",
    security(("access_token" = [])),
    request_body = ApproveDeviceCodeRequest,
    responses(
        (status = 204, description = "Approved. The device gets tokens at its next poll"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This account can't approve devices", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such code waiting, or no such profile for this caller", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many wrong codes", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn approve_device_code(
    Signed(principal): Signed,
    State(state): State<AppState>,
    ClientAddress(address): ClientAddress,
    ApiJson(request): ApiJson<ApproveDeviceCodeRequest>,
) -> Result<StatusCode, ApiError> {
    pairing_limits(&state, &principal.user_id, &address)?;
    let queued = state
        .auth
        .approve_device_code(
            &principal,
            &request.user_code,
            &request.profile_id,
            request.is_unattended,
            &address,
        )
        .await?;
    // A request from the admin queue can be answered by its code too, and leaves the queue then.
    if let Some(request_id) = queued {
        publish(&state, &request_id, PairingChange::Approved);
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Say no to a pairing.
///
/// The device that asked gets no tokens. Wrong codes count against both the caller and their address.
#[utoipa::path(
    post,
    path = "/api/v1/device-codes/deny",
    operation_id = "deny_device_code",
    tag = "devices",
    security(("access_token" = [])),
    request_body = UserCodeRequest,
    responses(
        (status = 204, description = "Denied"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This account can't approve devices", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such code waiting", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many wrong codes", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn deny_device_code(
    Signed(principal): Signed,
    State(state): State<AppState>,
    ClientAddress(address): ClientAddress,
    ApiJson(request): ApiJson<UserCodeRequest>,
) -> Result<StatusCode, ApiError> {
    pairing_limits(&state, &principal.user_id, &address)?;
    let queued = state
        .auth
        .deny_device_code(&principal, &request.user_code, &address)
        .await?;
    if let Some(request_id) = queued {
        publish(&state, &request_id, PairingChange::Denied);
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Looking up, approving and denying codes share limits per account and per address (SRV-026), on top
/// of the lockout after wrong codes.
fn pairing_limits(state: &AppState, account: &str, address: &str) -> Result<(), ApiError> {
    enforce(
        state,
        &[
            (Limit::DeviceCodesPerAddress, address),
            (Limit::DeviceCodesPerAccount, account),
        ],
    )
}
