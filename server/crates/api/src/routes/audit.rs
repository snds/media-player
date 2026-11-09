//! Reading the audit log. It is also where sign-in lockout notices land until push exists.

use axum::Json;
use axum::extract::State;
use mp_auth::policy::Principal;
use mp_db::{AuditRow, NewAudit};
use serde::Serialize;
use utoipa::ToSchema;

use crate::AppState;
use crate::authn::{Need, ViewAudit};
use crate::extract::ApiQuery;
use crate::paging::{PageQuery, next_cursor};
use crate::problem::{ApiError, Problem};
use crate::routes::rfc3339;

/// One recorded action.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({
    "id": "aud_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "occurred_at": "2026-11-04T12:00:00Z",
    "action": "auth.locked_out",
    "target_id": "usr_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "detail": {"account_wide": false}
}))]
pub(crate) struct AuditEvent {
    /// The event's ID.
    pub id: String,
    /// When it happened.
    pub occurred_at: String,
    /// What happened, as `area.past_tense_fact`.
    pub action: String,
    /// The account that did it, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actor_user_id: Option<String>,
    /// The device it was done from, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actor_device_id: Option<String>,
    /// What it was done to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_id: Option<String>,
    /// Further facts, specific to the action. Never holds a secret.
    pub detail: serde_json::Value,
}

/// One page of the audit log.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"items": [], "next_cursor": "YXVkaXR8YXVkXzAxSg"}))]
pub(crate) struct AuditEventList {
    /// The events, newest first.
    pub items: Vec<AuditEvent>,
    /// Pass this as `cursor` for the next page. Left out on the last page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

/// Writes one admin action to the audit log (SRV-038): who (`by`), when (now), what (`action` and
/// `detail`) and to what (`target_id`).
///
/// Called after the change is stored, so a refused or failed change isn't logged as done. `detail`
/// must never hold a secret: no PIN, password, token or key, and no secret setting's value.
pub(crate) async fn record(
    state: &AppState,
    by: &Principal,
    action: &str,
    target_id: Option<&str>,
    detail: serde_json::Value,
) -> Result<(), ApiError> {
    state
        .db
        .audit(NewAudit {
            actor_user_id: Some(&by.user_id),
            actor_device_id: Some(&by.device_id),
            action,
            target_id,
            detail_json: Some(detail.to_string()),
        })
        .await?;
    Ok(())
}

fn view(row: AuditRow) -> AuditEvent {
    AuditEvent {
        occurred_at: rfc3339(row.at_ms),
        detail: serde_json::from_str(&row.detail_json).unwrap_or_default(),
        id: row.id,
        action: row.action,
        actor_user_id: row.actor_user_id,
        actor_device_id: row.actor_device_id,
        target_id: row.target_id,
    }
}

/// Read the audit log, newest first.
///
/// Needs the right to view the audit log. Each event says who acted, from which device, and on what.
#[utoipa::path(
    get,
    path = "/api/v1/admin/audit-events",
    operation_id = "list_audit_events",
    tag = "admin",
    security(("access_token" = [])),
    params(PageQuery),
    responses(
        (status = 200, description = "One page of events", body = AuditEventList),
        (status = 400, description = "Bad `limit` or `cursor`", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This account can't do that", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn list_audit_events(
    _: Need<ViewAudit>,
    State(state): State<AppState>,
    ApiQuery(page): ApiQuery<PageQuery>,
) -> Result<Json<AuditEventList>, ApiError> {
    const SCOPE: &str = "audit";
    let (limit, before) = page.resolve(SCOPE)?;
    let rows = state.auth.db().audit_page(before.as_deref(), limit).await?;
    let next_cursor = next_cursor(SCOPE, rows.last().map(|r| r.id.as_str()), rows.len(), limit);
    Ok(Json(AuditEventList {
        items: rows.into_iter().map(view).collect(),
        next_cursor,
    }))
}
