//! A profile's personal settings (SRV-294). The rules are in [`crate::profile_settings`].

use axum::Json;
use axum::extract::{Path, State};
use mp_auth::SettingsTarget;
use mp_db::NewAudit;
use mp_events::Event;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::ToSchema;

use crate::AppState;
use crate::authn::Signed;
use crate::extract::ApiJson;
use crate::problem::{ApiError, Problem};
use crate::profile_settings::{answered, apply};
use crate::routes::users::profile_view;

/// Subtitle text size.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SubtitleSize {
    /// 75%.
    Small,
    /// 100%, the default.
    Medium,
    /// 150%.
    Large,
    /// 200%.
    Largest,
}

/// Subtitle text colour. The person's choice over the film, so plain colour names.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SubtitleColour {
    /// The default.
    White,
    /// Yellow.
    Yellow,
    /// Cyan.
    Cyan,
    /// Black.
    Black,
}

/// What's behind subtitle text. The browser's `see-through` is `see_through` here.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SubtitleBackground {
    /// Nothing.
    None,
    /// Dark and see-through, the default.
    SeeThrough,
    /// Solid black.
    Solid,
    /// Solid white.
    Light,
}

/// The edge drawn around subtitle text.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SubtitleEdge {
    /// None, the default.
    None,
    /// An outline.
    Outline,
    /// A drop shadow.
    Shadow,
    /// Raised.
    Raised,
    /// Sunken.
    Depressed,
}

/// How subtitles look. Fields this server doesn't know are kept as they came.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[schema(example = json!({"size": "large", "colour": "yellow", "background": "see_through", "edge": "outline"}))]
pub(crate) struct SubtitleStyle {
    /// Text size.
    pub size: SubtitleSize,
    /// Text colour.
    pub colour: SubtitleColour,
    /// What's behind the text.
    pub background: SubtitleBackground,
    /// The edge around the text.
    pub edge: SubtitleEdge,
}

/// A profile's personal settings: how subtitles look, a quality ceiling, and the languages to prefer.
///
/// Saving replaces the fields listed here, and one left out takes its default. Any other field, such as
/// one a newer app added, is kept as it came, and one a save leaves out stays as it was, so an older app
/// never loses what a newer one wrote. The whole document is at most 8 KiB of JSON.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[schema(example = json!({
    "version": 1,
    "subtitles": {"size": "large", "colour": "yellow", "background": "see_through", "edge": "outline"},
    "quality_cap_kbps": 8000,
    "audio_language": "pt-BR",
    "subtitle_language": "en"
}))]
pub(crate) struct ProfileSettings {
    /// The document's version, 1 for this one. A newer app may send a higher one, and it's kept.
    #[schema(minimum = 1)]
    pub version: u32,
    /// How subtitles look.
    pub subtitles: SubtitleStyle,
    /// The highest quality to start a film at, in kbps, from 100 to 1000000. `null` is automatic: the
    /// best the connection allows. Never above the profile's `max_bitrate_kbps`: a save above it is
    /// refused with `PROFILE.QUALITY_ABOVE_LIMIT`, and if the limit is lowered later this reads as the
    /// limit. A play start with no `choice.quality_cap_kbps` uses it.
    #[schema(minimum = 100)]
    pub quality_cap_kbps: Option<u32>,
    /// The audio language to prefer, as a BCP 47 code such as `en` or `pt-BR`, tidied by the server.
    /// `null` is the file's own default track. A play start with no `choice.audio_track` asks for the
    /// first track in this language when the file's default isn't in it.
    pub audio_language: Option<String>,
    /// The subtitle language to prefer, as a BCP 47 code. `null` is only the subtitles a film needs.
    pub subtitle_language: Option<String>,
}

/// The profile's own limit, which the quality ceiling never exceeds.
fn limit_of(target: &SettingsTarget) -> Option<i64> {
    profile_view(&target.profile, target.account_role).max_bitrate_kbps
}

/// Read a profile's personal settings.
///
/// A profile that never saved any reads as the defaults. Any device on the profile may read them; so may
/// whoever may manage the profile: its account's other devices with a full sign-in, a child's account's
/// parent, and an owner or admin over that account.
#[utoipa::path(
    get,
    path = "/api/v1/profiles/{profile_id}/settings",
    operation_id = "get_profile_settings",
    tag = "users",
    security(("access_token" = [])),
    params(("profile_id" = String, Path, description = "The profile's ID")),
    responses(
        (status = 200, description = "The settings", body = ProfileSettings),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such profile for this caller", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn get_profile_settings(
    Signed(principal): Signed,
    State(state): State<AppState>,
    Path(profile_id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let target = state
        .auth
        .settings_target(&principal, &profile_id, false)
        .await?;
    let stored = state.db.profile_settings(&target.profile.id).await?;
    Ok(Json(Value::Object(answered(
        stored.as_deref(),
        limit_of(&target),
    ))))
}

/// Save a profile's personal settings.
///
/// The profile's own devices may, except one signed in with a tool's token; so may whoever may manage
/// the profile. On a child's own device only how subtitles look can change: a save that changes anything
/// else answers `403` with `PROFILE.SETTING_LOCKED`, and sending back what's there is fine. The
/// account's other open event channels get `profile.settings_changed`.
#[utoipa::path(
    put,
    path = "/api/v1/profiles/{profile_id}/settings",
    operation_id = "set_profile_settings",
    tag = "users",
    security(("access_token" = [])),
    params(("profile_id" = String, Path, description = "The profile's ID")),
    request_body = ProfileSettings,
    responses(
        (status = 200, description = "The settings now", body = ProfileSettings),
        (status = 400, description = "A field isn't one this server takes, each named in `errors`, or the quality ceiling is above the profile's limit (`PROFILE.QUALITY_ABOVE_LIMIT`)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "A child tried to change more than how subtitles look (`PROFILE.SETTING_LOCKED`)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such profile for this caller", body = Problem, content_type = "application/problem+json"),
        (status = 413, description = "The settings are larger than 8 KiB", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn set_profile_settings(
    Signed(principal): Signed,
    State(state): State<AppState>,
    Path(profile_id): Path<String>,
    ApiJson(body): ApiJson<Value>,
) -> Result<Json<Value>, ApiError> {
    let target = state
        .auth
        .settings_target(&principal, &profile_id, true)
        .await?;
    let profile = &target.profile;
    let limit = limit_of(&target);
    let stored = state.db.profile_settings(&profile.id).await?;
    let text = apply(stored.as_deref(), &body, limit, target.access)?;
    state.db.set_profile_settings(&profile.id, &text).await?;
    // Someone else's account is an admin change, so it goes in the audit log (SRV-038). One's own
    // profiles are one's own business.
    if profile.user_id != principal.user_id {
        state
            .db
            .audit(NewAudit {
                actor_user_id: Some(&principal.user_id),
                actor_device_id: Some(&principal.device_id),
                action: "profile.settings_changed",
                target_id: Some(&profile.id),
                detail_json: Some(settings_detail(&body).to_string()),
            })
            .await?;
    }
    state.events.bus.publish(Event::ProfileSettingsChanged {
        user_id: profile.user_id.clone(),
        profile_id: profile.id.clone(),
        by_device_id: principal.device_id.clone(),
    });
    Ok(Json(Value::Object(answered(Some(&text), limit))))
}

/// Which settings a change named, for the audit log: the names only, at most 32, never the values.
fn settings_detail(body: &Value) -> Value {
    let mut keys: Vec<&str> = body
        .as_object()
        .map(|o| o.keys().map(String::as_str).collect())
        .unwrap_or_default();
    keys.sort_unstable();
    keys.truncate(32);
    serde_json::json!({ "settings": keys })
}
