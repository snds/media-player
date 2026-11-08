//! Listing and revoking devices (SRV-035).

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use mp_auth::policy::Permission;
use mp_db::DeviceRow;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::AppState;
use crate::authn::Signed;
use crate::extract::ApiQuery;
use crate::paging::{PageQuery, next_cursor};
use crate::problem::{ApiError, Problem};
use crate::routes::auth::DeviceAccess;
use crate::routes::rfc3339;

/// A device signed in to this server.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({
    "id": "dev_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "user_id": "usr_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "profile_id": "prf_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "name": "Living Room TV",
    "platform": "tvos",
    "device_access": "viewing",
    "last_seen_at": "2026-11-04T12:00:00Z",
    "is_revoked": false,
    "created_at": "2026-11-04T12:00:00Z"
}))]
pub(crate) struct Device {
    /// The device's ID.
    pub id: String,
    /// The account it belongs to.
    pub user_id: String,
    /// The profile it is bound to.
    pub profile_id: String,
    /// What it calls itself. Treat as untrusted text.
    pub name: String,
    /// What kind of device it claims to be.
    pub platform: String,
    /// How it may act.
    pub device_access: DeviceAccess,
    /// When it last made a request, to within about a minute.
    pub last_seen_at: String,
    /// Whether it has been signed out for good.
    pub is_revoked: bool,
    /// When it joined.
    pub created_at: String,
}

fn view(row: DeviceRow) -> Device {
    Device {
        device_access: match row.scope.as_str() {
            "full" => DeviceAccess::Full,
            "unattended" => DeviceAccess::Unattended,
            _ => DeviceAccess::Viewing,
        },
        last_seen_at: rfc3339(row.last_seen_at_ms),
        is_revoked: row.revoked_at_ms.is_some(),
        created_at: rfc3339(row.created_at_ms),
        id: row.id,
        user_id: row.user_id,
        profile_id: row.profile_id,
        name: row.name,
        platform: row.platform,
    }
}

/// One page of devices.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"items": [], "next_cursor": "ZGV2aWNlc3xkZXZfMDFK"}))]
pub(crate) struct DeviceList {
    /// The devices.
    pub items: Vec<Device>,
    /// Pass this as `cursor` for the next page. Left out on the last page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

/// Whose devices to list.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct DeviceListQuery {
    /// True for every account's devices, which admins may ask for.
    pub everyone: Option<bool>,
}

/// List devices, one page at a time.
///
/// The caller's own, or everyone's for an admin.
#[utoipa::path(
    get,
    path = "/api/v1/devices",
    operation_id = "list_devices",
    tag = "devices",
    security(("access_token" = [])),
    params(PageQuery, DeviceListQuery),
    responses(
        (status = 200, description = "One page of devices", body = DeviceList),
        (status = 400, description = "Bad `limit` or `cursor`", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This account can't do that", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn list_devices(
    Signed(principal): Signed,
    State(state): State<AppState>,
    ApiQuery(page): ApiQuery<PageQuery>,
    ApiQuery(query): ApiQuery<DeviceListQuery>,
) -> Result<Json<DeviceList>, ApiError> {
    let everyone = query.everyone.unwrap_or(false);
    let user_filter = if everyone {
        principal.require(Permission::ManageDevices)?;
        None
    } else {
        principal.require(Permission::ManageOwnDevices)?;
        Some(principal.user_id.as_str())
    };
    let scope = if everyone {
        "devices:all"
    } else {
        "devices:own"
    };
    let (limit, after) = page.resolve(scope)?;
    let rows = state
        .auth
        .db()
        .devices_page(user_filter, after.as_deref(), limit)
        .await?;
    let next_cursor = next_cursor(scope, rows.last().map(|r| r.id.as_str()), rows.len(), limit);
    Ok(Json(DeviceList {
        items: rows.into_iter().map(view).collect(),
        next_cursor,
    }))
}

/// Revoke a device.
///
/// Its tokens stop working at its next request. A device the caller has no say over gives 404.
#[utoipa::path(
    post,
    path = "/api/v1/devices/{device_id}/revoke",
    operation_id = "revoke_device",
    tag = "devices",
    security(("access_token" = [])),
    params(("device_id" = String, Path, description = "The device's ID")),
    responses(
        (status = 204, description = "Revoked"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such device for this caller", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn revoke_device(
    Signed(principal): Signed,
    State(state): State<AppState>,
    Path(device_id): Path<String>,
) -> Result<StatusCode, ApiError> {
    state.auth.revoke_device(&principal, &device_id).await?;
    state
        .events
        .bus
        .close_device(&device_id, mp_events::CloseReason::SignedOut);
    Ok(StatusCode::NO_CONTENT)
}
