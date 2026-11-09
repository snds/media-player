//! Reading and changing settings (SRV-013). The style guide asks for `If-Match` on admin writes
//! that replace fields. These change single settings, so this route doesn't use it yet.

use std::collections::BTreeMap;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use mp_config::{AdminChange, ConfigError, Source};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::AppState;
use crate::authn::{ManageServer, Need};
use crate::extract::ApiJson;
use crate::problem::{ApiError, Problem};
use crate::routes::audit::record;

/// All settings.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"items": [{"key": "scan.probe_workers", "value": 4, "source": "file", "is_editable": true, "is_secret": false}]}))]
pub(crate) struct SettingList {
    /// Every setting the server knows.
    pub items: Vec<SettingItem>,
}

/// Where a setting's value came from.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SettingSource {
    /// Built-in.
    BuiltIn,
    /// The config file.
    File,
    /// This API.
    Admin,
    /// An environment variable, which wins over everything.
    Environment,
}

/// One setting.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"key": "scan.probe_workers", "value": 4, "source": "file", "is_editable": true, "is_secret": false}))]
pub(crate) struct SettingItem {
    /// The dotted name, as used in the config file.
    pub key: String,
    /// The value in force. `null` when it is secret.
    pub value: serde_json::Value,
    /// Where the value came from.
    pub source: SettingSource,
    /// Whether this API can change it right now.
    pub is_editable: bool,
    /// Whether the value is hidden.
    pub is_secret: bool,
}

/// A change to some settings.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(example = json!({"settings": {"server.name": "Living room", "scan.probe_workers": null}}))]
pub(crate) struct UpdateConfigRequest {
    /// New values by setting name. `null` goes back to the value from the file or default.
    pub settings: BTreeMap<String, Option<serde_json::Value>>,
}

fn setting_list(state: &AppState) -> SettingList {
    SettingList {
        items: state
            .config
            .view()
            .into_iter()
            .map(|view| SettingItem {
                key: view.key.to_string(),
                value: view.value,
                source: match view.source {
                    Source::Default => SettingSource::BuiltIn,
                    Source::File => SettingSource::File,
                    Source::Admin => SettingSource::Admin,
                    Source::Environment => SettingSource::Environment,
                },
                is_editable: view.is_editable,
                is_secret: view.is_secret,
            })
            .collect(),
    }
}

/// Read all settings.
///
/// Shows each value, where it came from and whether this API can change it. Secret values are `null`.
#[utoipa::path(
    get,
    path = "/api/v1/admin/config",
    operation_id = "get_config",
    tag = "admin",
    security(("access_token" = [])),
    responses(
        (status = 200, description = "Every setting, with its source", body = SettingList),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This account can't do that", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn get_config(
    _: Need<ManageServer>,
    State(state): State<AppState>,
) -> Json<SettingList> {
    Json(setting_list(&state))
}

/// What a change did, for the audit log: each setting's new value, `null` for back to the file or
/// default. A secret setting's value is never written, only that it changed.
fn change_detail(changes: &[AdminChange]) -> serde_json::Value {
    let settings: Vec<serde_json::Value> = changes
        .iter()
        .map(|(key, value)| {
            let is_secret = mp_config::SETTINGS
                .iter()
                .find(|s| s.key == key)
                .is_none_or(|s| s.is_secret);
            if is_secret {
                serde_json::json!({"key": key, "value_hidden": true})
            } else {
                serde_json::json!({"key": key, "value": value})
            }
        })
        .collect();
    serde_json::json!({ "settings": settings })
}

fn config_problem(error: ConfigError) -> ApiError {
    let title = error.issues.first().map_or_else(
        || "The settings aren't valid.".to_string(),
        |i| i.message.clone(),
    );
    let mut problem = ApiError::new(StatusCode::BAD_REQUEST, "CONFIG.INVALID", title)
        .with_detail(error.to_string());
    for issue in error.issues {
        problem = problem.with_field(issue.setting, issue.code);
    }
    problem
}

/// Change some settings. All apply, or none do.
///
/// A change takes effect at once and survives a restart. An environment variable beats it, and some settings can only be set in the config file.
#[utoipa::path(
    patch,
    path = "/api/v1/admin/config",
    operation_id = "update_config",
    tag = "admin",
    security(("access_token" = [])),
    request_body = UpdateConfigRequest,
    responses(
        (status = 200, description = "The settings after the change", body = SettingList),
        (status = 400, description = "A setting is unknown, fixed or invalid; the problem names it", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This account can't do that", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn update_config(
    Need(principal, _): Need<ManageServer>,
    State(state): State<AppState>,
    ApiJson(request): ApiJson<UpdateConfigRequest>,
) -> Result<Json<SettingList>, ApiError> {
    let _one_at_a_time = state.config_write.lock().await;
    let changes: Vec<AdminChange> = request.settings.into_iter().collect();
    let layers = state
        .config
        .check_admin_changes(&changes)
        .map_err(config_problem)?;
    let stored: Vec<(String, Option<String>)> = changes
        .iter()
        .map(|(key, value)| (key.clone(), value.as_ref().map(ToString::to_string)))
        .collect();
    state.db.apply_config_overrides(&stored).await?;
    let config = state.config.apply(layers).map_err(config_problem)?;
    if let Some(handle) = &state.log_handle {
        handle.set_level(&config.log_level);
    }
    crate::use_configured_time_zone(&state);
    record(
        &state,
        &principal,
        "config.changed",
        None,
        change_detail(&changes),
    )
    .await?;
    tracing::info!(
        changed = changes.len(),
        "settings changed through the admin API"
    );
    Ok(Json(setting_list(&state)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_or_unknown_setting_never_has_its_value_logged() {
        let detail = change_detail(&[
            ("server.name".into(), Some(serde_json::json!("Den"))),
            (
                "database.url".into(),
                Some(serde_json::json!("postgres://u:hunter2@db/mp")),
            ),
            ("no.such".into(), Some(serde_json::json!("mystery"))),
            ("scan.probe_workers".into(), None),
        ]);
        let text = detail.to_string();
        assert!(!text.contains("hunter2"), "{text}");
        assert!(!text.contains("mystery"), "{text}");
        assert_eq!(
            detail["settings"][0],
            serde_json::json!({"key": "server.name", "value": "Den"})
        );
        assert_eq!(detail["settings"][1]["value_hidden"], true);
        assert_eq!(detail["settings"][2]["value_hidden"], true);
        assert_eq!(
            detail["settings"][3],
            serde_json::json!({"key": "scan.probe_workers", "value": null})
        );
    }
}
