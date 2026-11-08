//! First-run owner creation (SRV-030, threat model SET-1).

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{AppendHeaders, IntoResponse, Response};
use mp_auth::{AuthError, DeviceInfo, SetupRequest};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::AppState;
use crate::authn::ClientAddress;
use crate::extract::ApiJson;
use crate::problem::{ApiError, Problem};
use crate::refresh_cookie;
use crate::routes::auth::TokenSet;

/// Whether this server still needs an owner.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"is_setup_required": false}))]
pub(crate) struct SetupStatus {
    /// True until an owner exists. Until then, only setup and discovery answer.
    pub is_setup_required: bool,
}

/// Ask whether setup is still needed.
///
/// Open to anyone, with no token, so a client can tell an unclaimed server from one with an owner.
#[utoipa::path(
    get,
    path = "/api/v1/setup/status",
    operation_id = "get_setup_status",
    tag = "setup",
    security(()),
    responses((status = 200, description = "Whether setup is still needed", body = SetupStatus))
)]
pub(crate) async fn get_setup_status(State(state): State<AppState>) -> Json<SetupStatus> {
    Json(SetupStatus {
        is_setup_required: !state.setup.has_owner(),
    })
}

/// A request to create the owner.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(example = json!({
    "setup_code": "BCDFGHJKLMNPQRSTVWXZ",
    "username": "sam",
    "password": "a long passphrase here",
    "display_name": "Sam",
    "device_name": "Sam's laptop",
    "platform": "macos"
}))]
pub(crate) struct CreateOwnerRequest {
    /// The one-time code from the `setup-code` file in the server's data folder.
    pub setup_code: String,
    /// Sign-in name. Case doesn't matter.
    pub username: String,
    /// At least 12 characters.
    pub password: String,
    /// The name people see. Defaults to the username.
    pub display_name: Option<String>,
    /// A name for this device.
    pub device_name: String,
    /// What kind of device it is, such as `macos`.
    pub platform: String,
}

/// Create the server's owner.
///
/// Needs the one-time setup code, so that someone who merely reaches an unclaimed server can't
/// claim it. Works once. Signs the owner in on this device. A browser can send `X-Token-Transport`,
/// as for a password sign-in, to get the refresh token as the `refresh_cookie`.
#[utoipa::path(
    post,
    path = "/api/v1/setup/owner",
    operation_id = "create_owner",
    tag = "setup",
    security(()),
    request_body = CreateOwnerRequest,
    responses(
        (status = 201, description = "Owner created and signed in", body = TokenSet, headers(("Location" = String, description = "Where to read this session"))),
        (status = 400, description = "A field is invalid", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Wrong setup code, or a cookie was asked for from another site", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "This server already has an owner", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many wrong codes", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn create_owner(
    State(state): State<AppState>,
    ClientAddress(address): ClientAddress,
    headers: HeaderMap,
    ApiJson(request): ApiJson<CreateOwnerRequest>,
) -> Result<Response, ApiError> {
    if state.setup.has_owner() {
        return Err(AuthError::SetupDone.into());
    }
    let cookie = refresh_cookie::requested(&headers)?;
    state.auth.check_setup_throttle(&address).await?;
    if !state.setup.accepts(&request.setup_code) {
        state.auth.record_setup_failure(&address).await?;
        return Err(AuthError::SetupCodeWrong.into());
    }
    let tokens = state
        .auth
        .create_owner(SetupRequest {
            username: request.username,
            password: request.password,
            display_name: request.display_name,
            device: DeviceInfo {
                name: request.device_name,
                platform: request.platform,
            },
        })
        .await?;
    state.setup.finish();
    let (set, cookies) = TokenSet::delivered(tokens, cookie);
    let created = (
        StatusCode::CREATED,
        AppendHeaders([(header::LOCATION, "/api/v1/auth/session")]),
        Json(set),
    );
    Ok(if cookies.is_empty() {
        created.into_response()
    } else {
        refresh_cookie::with(created, cookies)
    })
}
