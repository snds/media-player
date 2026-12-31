//! The HTTP API: an axum server that describes itself with OpenAPI 3.1 (SRV-020, SRV-024).
//!
//! The rules are in `engineering/api-style-guide.md`. Events go out over a WebSocket ([`events`],
//! SRV-022). Rate limits are in [`rate_limit`] (SRV-026).
//!
//! Sign-in is real (`mp-auth`), and each route declares what it needs. The config still only allows
//! binding to this computer, and requests with a foreign `Host` are refused (threat model RA-6).
//! Nothing grants access by source address (RA-7).

use std::sync::Arc;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use mp_auth::Auth;
use mp_config::ConfigHandle;
use mp_db::Db;
use mp_diagnostics::LogHandle;
use mp_jobs::Queue;
use mp_sync::SyncLog;
use tokio::sync::Mutex;
use utoipa::OpenApi;
use utoipa::openapi::security::{ApiKey, ApiKeyValue, Http, HttpAuthScheme, SecurityScheme};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

mod authn;
pub mod connection;
pub mod events;
mod extract;
mod media_files;
mod middleware;
mod paging;
mod plan_search;
mod playback;
pub mod problem;
mod profile_settings;
pub mod rate_limit;
mod refresh_cookie;
mod remote;
mod resources;
mod routes;
mod scoped_tokens;
mod subtitles;
mod web_app;

pub use authn::SetupGate;
pub use events::{EventSettings, Events};
pub use playback::{
    KnownAbilities, MAX_FFMPEG_SESSIONS, MediaFacts, MediaProbe, Playback, ProbeFailure,
    RegisterError,
};
pub use rate_limit::RateLimiter;
pub use resources::Resources;
pub use routes::discovery::lan_advert;
pub use web_app::WebApp;

/// The exact API spec version. Discovery reports it, and it is `info.version` in the document.
pub const SPEC_VERSION: &str = "1.0.0-alpha.3";
/// The name of the security scheme for access tokens.
const TOKEN_SCHEME: &str = "access_token";
/// The name of the security scheme for signed media links, which only `GET` under `/media/` takes.
const MEDIA_LINK_SCHEME: &str = "media_link";
/// The name of the security scheme for event channel tickets, which only the channel itself takes.
const EVENT_TICKET_SCHEME: &str = "event_ticket";
/// The name of the security scheme for the browser's refresh cookie, which only refresh and sign-out read.
const REFRESH_COOKIE_SCHEME: &str = "refresh_cookie";
/// Largest accepted JSON body. SRV-026 will make limits per route.
const MAX_BODY_BYTES: usize = 1024 * 1024;

/// Everything a request handler can reach.
#[derive(Clone)]
pub struct AppState {
    /// The database.
    pub db: Db,
    /// Current settings.
    pub config: ConfigHandle,
    /// The job queue.
    pub queue: Queue,
    /// This server's stable ID.
    pub server_id: String,
    /// Sign-in, tokens and pairing.
    pub auth: Auth,
    /// The sync event log.
    pub sync: SyncLog,
    /// Whether the server has an owner yet.
    pub setup: Arc<SetupGate>,
    /// Lets an admin change take effect on logs. Absent in tests that don't need it.
    pub log_handle: Option<LogHandle>,
    /// Admin config writes run one at a time.
    pub config_write: Arc<Mutex<()>>,
    /// The OpenAPI document, rendered once.
    pub openapi_json: Arc<String>,
    /// Playback sessions, and who each one belongs to.
    pub playback: Arc<Playback>,
    /// The event channel: its bus, tickets and timings.
    pub events: Arc<Events>,
    /// Request counts for the rate limits (SRV-026). Size it with `limits.tracked_keys`.
    pub limiter: Arc<RateLimiter>,
    /// The browser app's build, served on every path that isn't the server's own (SRV-228).
    pub web: Arc<WebApp>,
    /// Processor and graphics use, for the admin overview (SRV-293).
    pub resources: Resources,
    /// Whether the system lets the watcher watch every library folder (SRV-048). The watcher
    /// writes it; the health route reads it.
    pub watch_health: mp_scanner::watch_limit::WatchHealth,
}

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Media server API",
        version = "1.0.0-alpha.3",
        description = "HTTP API of the self-hosted media server. Routes outside the public list need an access token."
    ),
    tags(
        (name = "discovery", description = "What anyone may ask before signing in"),
        (name = "setup", description = "First-run owner creation"),
        (name = "auth", description = "Signing in, tokens and sessions"),
        (name = "devices", description = "Pairing and managing devices"),
        (name = "users", description = "Accounts, profiles and what they can reach"),
        (name = "sync", description = "Watch-state events between devices"),
        (name = "admin", description = "Server settings, health checks and the audit log"),
        (name = "libraries", description = "Libraries, folders, scans, scanned files and the items matched from them"),
        (name = "jobs", description = "Background work"),
        (name = "playback", description = "Playback sessions"),
        (name = "events", description = "The WebSocket event channel and its tickets"),
        (name = "remote", description = "Remote control between a household's own devices: play, pause, seek, stop and handoff"),
        (name = "media", description = "What a player fetches: its session's output, or the original file. Errors other than sign-in are plain status codes"),
    ),
    modifiers(&SecuritySchemes)
)]
struct ApiDoc;

struct SecuritySchemes;

impl utoipa::Modify for SecuritySchemes {
    fn modify(&self, doc: &mut utoipa::openapi::OpenApi) {
        doc.components.get_or_insert_default().add_security_scheme(
            TOKEN_SCHEME,
            SecurityScheme::Http(Http::new(HttpAuthScheme::Bearer)),
        );
        doc.components.get_or_insert_default().add_security_scheme(
            MEDIA_LINK_SCHEME,
            SecurityScheme::ApiKey(ApiKey::Query(ApiKeyValue::with_description(
                mp_auth::MEDIA_LINK_PARAMETER,
                "A signed media link (SRV-223), from `signed_play` or `signed_stream_status` in a started session. \
                 It opens one session's media routes, or one original file, for the device it was made for, \
                 until it runs out or that device is signed out. Only `GET` and `HEAD` under `/media/` read it.",
            ))),
        );
        doc.components.get_or_insert_default().add_security_scheme(
            EVENT_TICKET_SCHEME,
            SecurityScheme::ApiKey(ApiKey::Query(ApiKeyValue::with_description(
                authn::EVENT_TICKET_PARAMETER,
                "A one-time ticket from `POST /api/v1/events/tickets` (SRV-022), because a browser can't set \
                 headers on a WebSocket. It opens the event channel once, for the device that asked, within 30 \
                 seconds. Only `GET /api/v1/events` reads it, and a token never goes in a URL.",
            ))),
        );
        doc.components.get_or_insert_default().add_security_scheme(
            REFRESH_COOKIE_SCHEME,
            SecurityScheme::ApiKey(ApiKey::Cookie(ApiKeyValue::with_description(
                refresh_cookie::COOKIE_NAME,
                "The refresh token as an `HttpOnly; Secure; SameSite=Strict` cookie, for browsers (WEB-105). \
                 A sign-in or setup sends it instead of `refresh_token` in the body when the request has \
                 `X-Token-Transport: cookie`, or `X-Token-Transport: session-cookie` for a shared computer, \
                 whose cookie ends when the browser closes. It's sent only to `/api/v1/auth/refresh` and \
                 `/api/v1/auth/sign-out`, and read only when the request carries `X-Token-Transport` again \
                 and comes from this origin: `Sec-Fetch-Site: same-origin` or an `Origin` matching `Host`. \
                 Each refresh replaces it, and a used one coming back signs the device out.",
            ))),
        );
        doc.components.get_or_insert_default().add_security_scheme(
            scoped_tokens::SCOPED_TOKEN_SCHEME,
            SecurityScheme::Http(
                utoipa::openapi::security::HttpBuilder::new()
                    .scheme(HttpAuthScheme::Bearer)
                    .description(Some(
                        "A scoped token for a script, tool or plugin (SRV-221), from `POST /api/v1/scoped-tokens`. \
                         It starts `mps_` and goes in `Authorization: Bearer`, like an access token. It opens only \
                         the routes that list this scheme, each naming in `x-token-scope` the scope a token needs \
                         for it, and on those it acts as the account \
                         and profile it was made for, with their limits. Every other route refuses it with 403 \
                         `AUTH.FORBIDDEN`. A revoked one answers 401 `AUTH.TOKEN_REVOKED`, an expired one 401 \
                         `AUTH.TOKEN_EXPIRED`; neither can be refreshed.",
                    ))
                    .build(),
            ),
        );
        // The macro fills these from Cargo metadata. The licence is undecided (DR-01).
        doc.info.license = None;
        doc.info.contact = None;
    }
}

fn collected_routes() -> (Router<AppState>, utoipa::openapi::OpenApi) {
    let (router, doc) = OpenApiRouter::with_openapi(ApiDoc::openapi())
        .routes(routes!(routes::discovery::get_server_discovery))
        .routes(routes!(routes::discovery::get_openapi_document))
        .routes(routes!(routes::setup::get_setup_status))
        .routes(routes!(routes::setup::create_owner))
        .routes(routes!(routes::auth::sign_in_with_password))
        .routes(routes!(routes::auth::refresh_tokens))
        .routes(routes!(routes::auth::get_session))
        .routes(routes!(routes::auth::sign_out))
        .routes(routes!(routes::auth::confirm_password))
        .routes(routes!(routes::auth::change_password))
        .routes(routes!(routes::passkeys::begin_passkey_sign_in))
        .routes(routes!(routes::passkeys::finish_passkey_sign_in))
        .routes(routes!(routes::passkeys::list_passkeys))
        .routes(routes!(routes::passkeys::begin_passkey_registration))
        .routes(routes!(routes::passkeys::finish_passkey_registration))
        .routes(routes!(routes::passkeys::remove_passkey))
        .routes(routes!(routes::device_codes::start_device_code))
        .routes(routes!(routes::device_codes::poll_device_code))
        .routes(routes!(routes::device_codes::look_up_device_code))
        .routes(routes!(routes::device_codes::approve_device_code))
        .routes(routes!(routes::device_codes::deny_device_code))
        .routes(routes!(
            routes::pairing_requests::start_local_pairing_request
        ))
        .routes(routes!(routes::pairing_requests::list_pairing_requests))
        .routes(routes!(routes::pairing_requests::approve_pairing_request))
        .routes(routes!(routes::pairing_requests::deny_pairing_request))
        .routes(routes!(routes::devices::list_devices))
        .routes(routes!(routes::devices::revoke_device))
        .routes(routes!(
            routes::users::list_users,
            routes::users::create_user
        ))
        .routes(routes!(routes::users::get_user, routes::users::update_user))
        .routes(routes!(
            routes::users::list_user_profiles,
            routes::users::create_user_profile
        ))
        .routes(routes!(routes::users::set_profile_library_access))
        .routes(routes!(routes::users::set_profile_pin))
        .routes(routes!(routes::users::set_profile_time_windows))
        .routes(routes!(
            routes::profile_settings::get_profile_settings,
            routes::profile_settings::set_profile_settings
        ))
        .routes(routes!(routes::auth::switch_profile))
        .routes(routes!(
            routes::scoped_tokens::list_scoped_tokens,
            routes::scoped_tokens::create_scoped_token
        ))
        .routes(routes!(routes::scoped_tokens::get_scoped_token))
        .routes(routes!(routes::scoped_tokens::revoke_scoped_token))
        .routes(routes!(
            routes::sync::push_sync_events,
            routes::sync::pull_sync_events
        ))
        .routes(routes!(routes::sync::create_sync_device_id))
        .routes(routes!(routes::sync::start_sync_compaction))
        .routes(routes!(routes::audit::list_audit_events))
        .routes(routes!(routes::health::get_server_health))
        .routes(routes!(
            routes::config::get_config,
            routes::config::update_config
        ))
        .routes(routes!(
            routes::libraries::list_libraries,
            routes::libraries::create_library
        ))
        .routes(routes!(
            routes::libraries::get_library,
            routes::libraries::update_library,
            routes::libraries::delete_library
        ))
        .routes(routes!(routes::libraries::add_library_folder))
        .routes(routes!(routes::libraries::remove_library_folder))
        .routes(routes!(routes::libraries::browse_server_folders))
        .routes(routes!(routes::libraries::start_library_scan))
        .routes(routes!(routes::libraries::list_library_files))
        .routes(routes!(routes::items::list_library_items))
        .routes(routes!(routes::items::get_item))
        .routes(routes!(routes::fix_match::list_match_candidates))
        .routes(routes!(routes::fix_match::preview_fix_match))
        .routes(routes!(routes::fix_match::apply_fix_match))
        .routes(routes!(routes::bulk_edit::preview_bulk_edit))
        .routes(routes!(routes::bulk_edit::apply_bulk_edit))
        .routes(routes!(routes::search::search_items))
        .routes(routes!(routes::home::get_home))
        .routes(routes!(routes::jobs::get_job))
        .routes(routes!(routes::events::create_event_ticket))
        .routes(routes!(routes::events::open_event_channel))
        .routes(routes!(routes::media::get_media_master_playlist))
        .routes(routes!(routes::media::get_media_playlist))
        .routes(routes!(routes::media::get_media_init_segment))
        .routes(routes!(routes::media::get_media_segment))
        .routes(routes!(routes::media::get_media_stream))
        .routes(routes!(routes::media::get_media_stream_status))
        .routes(routes!(routes::media::get_media_subtitle))
        .routes(routes!(routes::media::get_media_session_file))
        .routes(routes!(routes::media::get_media_file))
        .routes(routes!(routes::media::stop_playback_session))
        .routes(routes!(routes::media::list_playback_sessions))
        .routes(routes!(routes::playback::start_playback_session))
        .routes(routes!(routes::playback::report_playback_progress))
        .routes(routes!(routes::remote::list_remote_targets))
        .routes(routes!(routes::remote::send_playback_command))
        .routes(routes!(routes::remote::hand_off_playback_session))
        .routes(routes!(routes::remote::answer_remote_command))
        .split_for_parts();
    (
        router,
        scoped_tokens::document_scopes(rate_limits_are_listed(refresh_body_is_optional(doc))),
    )
}

/// Every route can answer `429` for a rate limit (SRV-026), except media reads, which no limit
/// counts. Routes that already list a `429` of their own keep its words, with the rate limit added.
/// Each `429` says it sends `Retry-After`.
fn rate_limits_are_listed(mut doc: utoipa::openapi::OpenApi) -> utoipa::openapi::OpenApi {
    use utoipa::openapi::header::Header;
    use utoipa::openapi::{Content, Object, Ref, RefOr, Response, Type};
    const LIMITED: &str = "A rate limit: `code` is `REQUEST.RATE_LIMITED`. Wait for `Retry-After`";
    let mut retry_after = Header::new(Object::with_type(Type::Integer));
    retry_after.description =
        Some("Seconds to wait before trying again (RFC 9110 section 10.2.3).".into());
    for (path, item) in doc.paths.paths.iter_mut() {
        let media = path.starts_with("/media/");
        let operations = [
            (false, &mut item.put),
            (false, &mut item.post),
            (false, &mut item.delete),
            (false, &mut item.patch),
            (true, &mut item.get),
            (true, &mut item.head),
        ];
        for (is_read, operation) in operations {
            let Some(operation) = operation.as_mut() else {
                continue;
            };
            if media && is_read {
                continue;
            }
            let responses = &mut operation.responses.responses;
            match responses.get_mut("429") {
                Some(RefOr::T(response)) => {
                    if !response.description.contains(rate_limit::RATE_LIMITED) {
                        response.description = format!("{}. Or {LIMITED}", response.description);
                    }
                    response
                        .headers
                        .insert("Retry-After".into(), retry_after.clone().into());
                }
                Some(RefOr::Ref(_)) => {}
                None => {
                    let mut response = Response::new(LIMITED);
                    response.content.insert(
                        "application/problem+json".into(),
                        Content::new(Some(Ref::from_schema_name("Problem"))).into(),
                    );
                    response
                        .headers
                        .insert("Retry-After".into(), retry_after.clone().into());
                    responses.insert("429".into(), response.into());
                }
            }
        }
    }
    doc
}

/// A browser refreshing with its cookie sends no body (WEB-105), so the refresh body isn't required.
/// The path macro has no way to say that without making the schema nullable.
fn refresh_body_is_optional(mut doc: utoipa::openapi::OpenApi) -> utoipa::openapi::OpenApi {
    let body = doc
        .paths
        .paths
        .get_mut("/api/v1/auth/refresh")
        .and_then(|item| item.post.as_mut())
        .and_then(|op| op.request_body.as_mut());
    if let Some(utoipa::openapi::RefOr::T(body)) = body {
        body.required = Some(utoipa::openapi::Required::False);
    }
    doc
}

/// The OpenAPI document this build serves.
pub fn openapi_document() -> utoipa::openapi::OpenApi {
    collected_routes().1
}

/// The document as pretty JSON, ending in a newline, as saved in `server/openapi/`.
pub fn openapi_json() -> String {
    let mut text = openapi_document()
        .to_pretty_json()
        .expect("the document serializes");
    text.push('\n');
    text
}

/// Reads profile time windows in `server.time_zone` from now on (SRV-037). The config checked the name
/// already, so one this computer can't read is only logged, and the zone stays as it was.
pub(crate) fn use_configured_time_zone(state: &AppState) {
    match mp_auth::time_windows::zone_named(&state.config.get().time_zone) {
        Ok(zone) => state.auth.time_zone().set(zone),
        Err(error) => tracing::error!(%error, "the configured time zone couldn't be read"),
    }
}

/// The whole application router.
pub fn router(state: AppState) -> Router {
    // Session starts, changes and ends go out on the event channel (SRV-292).
    state.playback.connect_events(state.events.bus.clone());
    use_configured_time_zone(&state);
    let (routes, _) = collected_routes();
    routes
        // Paths no route matched: the web app, or the API's 404 (SRV-228).
        .fallback(web_app::fallback)
        .method_not_allowed_fallback(problem::method_not_allowed)
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            middleware::require_setup_done,
        ))
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            rate_limit::guard,
        ))
        .layer(axum::middleware::from_fn(middleware::require_known_host))
        .layer(axum::middleware::from_fn(middleware::request_context))
        .with_state(state)
}
