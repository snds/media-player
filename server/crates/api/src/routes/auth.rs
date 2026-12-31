//! Password sign-in, tokens and the caller's own session (SRV-032, SRV-035).

use axum::Json;
use axum::extract::{FromRequest, FromRequestParts, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use mp_auth::policy::{Permission, Principal, Role};
use mp_auth::{ACCESS_TOKEN_LIFE_SECS, DeviceInfo, IssuedTokens, REFRESH_TOKEN_LIFE_SECS};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::AppState;
use crate::authn::{ChangeOwnPassword, ClientAddress, Need, UseOwnSession};
use crate::extract::ApiJson;
use crate::problem::{ApiError, Problem};
use crate::rate_limit::{Limit, enforce};
use crate::refresh_cookie::{self, Keep};
use crate::routes::users::{Profile, UserRole, profile_view};

/// A new pair of tokens. These are the only copies: the server stores just their hashes.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({
    "access_token": "mpa_0123456789abcdefghijklmnopqrstuvwxyzABCDEFG",
    "refresh_token": "mpr_0123456789abcdefghijklmnopqrstuvwxyzABCDEFG",
    "token_type": "bearer",
    "access_expires_in_secs": 900,
    "refresh_expires_in_secs": 7776000,
    "device_id": "dev_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "sync_device_id": 3,
    "profile_id": "prf_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "profile_sync_id": 1
}))]
pub(crate) struct TokenSet {
    /// Send as `Authorization: Bearer`. Never put it in a URL.
    pub access_token: String,
    /// Swap this for a new pair before or after the access token runs out. It works once. Left out
    /// when the request asked for it as a cookie (`X-Token-Transport`), because then only the
    /// browser's `refresh_cookie` holds it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    /// Always `bearer`.
    pub token_type: String,
    /// Seconds until the access token runs out.
    pub access_expires_in_secs: i64,
    /// Seconds until the refresh token runs out.
    pub refresh_expires_in_secs: i64,
    /// This device.
    pub device_id: String,
    /// The number this device writes sync events under.
    pub sync_device_id: i64,
    /// The profile this device is bound to.
    pub profile_id: String,
    /// That profile's number in sync events.
    pub profile_sync_id: i64,
    /// Whether this sign-in is a shared-computer one (WEB-105): `true` when its refresh cookie ends
    /// when the browser closes, `false` when it lasts the refresh token's life. Present only when the
    /// refresh token is in the `refresh_cookie`, and left out for a token in the body. It's fixed at
    /// sign-in by `X-Token-Transport`, and every refresh reads it from the cookie itself, never from
    /// the refresh request, so it says the same thing for the whole sign-in. A browser uses it to
    /// leave out anything it would otherwise keep on disk, such as an offline cache.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shared_computer: Option<bool>,
}

impl From<IssuedTokens> for TokenSet {
    fn from(t: IssuedTokens) -> Self {
        TokenSet {
            access_token: t.access_token,
            refresh_token: Some(t.refresh_token),
            token_type: "bearer".to_string(),
            access_expires_in_secs: ACCESS_TOKEN_LIFE_SECS,
            refresh_expires_in_secs: REFRESH_TOKEN_LIFE_SECS,
            device_id: t.device_id,
            sync_device_id: t.sync_device_id,
            profile_id: t.profile_id,
            profile_sync_id: t.profile_sync_id,
            shared_computer: None,
        }
    }
}

impl TokenSet {
    /// The answer for these tokens, and the cookies that go with it. When the browser asked for the
    /// cookie, the refresh token goes only there.
    pub(crate) fn delivered(
        tokens: IssuedTokens,
        cookie: Option<Keep>,
    ) -> (Self, Vec<header::HeaderValue>) {
        let mut set = TokenSet::from(tokens);
        let Some(keep) = cookie else {
            return (set, Vec::new());
        };
        let token = set.refresh_token.take().unwrap_or_default();
        set.shared_computer = Some(keep == Keep::UntilTheBrowserCloses);
        (set, refresh_cookie::set(&token, keep))
    }

    /// A `200` with these tokens, as JSON and, when asked for, a cookie.
    pub(crate) fn respond(tokens: IssuedTokens, cookie: Option<Keep>) -> Response {
        let (set, cookies) = Self::delivered(tokens, cookie);
        if cookies.is_empty() {
            Json(set).into_response()
        } else {
            refresh_cookie::with(Json(set), cookies)
        }
    }
}

/// A request to sign in with a password.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(example = json!({
    "username": "sam",
    "password": "a long passphrase here",
    "device_name": "Sam's phone",
    "platform": "ios"
}))]
pub(crate) struct PasswordSignIn {
    /// Sign-in name. Case doesn't matter.
    pub username: String,
    /// The password.
    pub password: String,
    /// A name for this device.
    pub device_name: String,
    /// What kind of device it is.
    pub platform: String,
    /// Which of this account's profiles to bind. Defaults to its main profile.
    pub profile_id: Option<String>,
}

/// Sign in with a password.
///
/// The fallback for when a passkey isn't available. Ten failures from one address lock that account
/// for that address for 15 minutes, and even the right password is refused during the lock.
///
/// A browser sends `X-Token-Transport: cookie` to get its refresh token as the `refresh_cookie`
/// instead of in the body, or `X-Token-Transport: session-cookie` on a shared computer, where the
/// cookie ends when the browser closes. Such a request must come from this origin.
#[utoipa::path(
    post,
    path = "/api/v1/auth/password",
    operation_id = "sign_in_with_password",
    tag = "auth",
    security(()),
    request_body = PasswordSignIn,
    responses(
        (status = 200, description = "Signed in", body = TokenSet),
        (status = 400, description = "A field is invalid", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Wrong username or password", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This server has no owner yet, or a cookie was asked for from another site", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many attempts", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn sign_in_with_password(
    State(state): State<AppState>,
    ClientAddress(address): ClientAddress,
    headers: HeaderMap,
    ApiJson(request): ApiJson<PasswordSignIn>,
) -> Result<Response, ApiError> {
    // Checked before the password, so a refused request costs no hash and counts no failure.
    let cookie = refresh_cookie::requested(&headers)?;
    // Tries, right or wrong, are limited too: each costs a slow hash, and each success makes a device
    // (SRV-026). The name is cut to the longest a username can be, so a long one can't take memory.
    let account: String = request
        .username
        .trim()
        .to_lowercase()
        .chars()
        .take(64)
        .collect();
    enforce(
        &state,
        &[
            (Limit::SignInPerAddress, &address),
            (Limit::SignInPerAccount, &account),
        ],
    )?;
    let tokens = state
        .auth
        .sign_in_password(
            &request.username,
            &request.password,
            &address,
            DeviceInfo {
                name: request.device_name,
                platform: request.platform,
            },
            request.profile_id.as_deref(),
        )
        .await?;
    Ok(TokenSet::respond(tokens, cookie))
}

/// A request to swap a refresh token.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(example = json!({"refresh_token": "mpr_0123456789abcdefghijklmnopqrstuvwxyzABCDEFG"}))]
pub(crate) struct RefreshRequest {
    /// The current refresh token.
    pub refresh_token: String,
}

/// Swap a refresh token for a new pair.
///
/// Each refresh token works once. If a used one comes back, someone else may hold it, so the
/// device is signed out.
///
/// A browser holding the `refresh_cookie` sends `X-Token-Transport` and no body. It gets a new
/// cookie, kept the way the first one was, and no `refresh_token` in the answer. The answer's
/// `shared_computer` says which way that is, read from the cookie, whatever this request's header
/// says. Without that header the cookie isn't read, and the body is needed.
#[utoipa::path(
    post,
    path = "/api/v1/auth/refresh",
    operation_id = "refresh_tokens",
    tag = "auth",
    security((), ("refresh_cookie" = [])),
    request_body(content = RefreshRequest, description = "Needed unless the token is in the `refresh_cookie`."),
    responses(
        (status = 200, description = "A new pair", body = TokenSet),
        (status = 400, description = "No body, and no cookie asked for", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "That token no longer works", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The cookie was sent from another site", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn refresh_tokens(
    State(state): State<AppState>,
    request: Request,
) -> Result<Response, ApiError> {
    if refresh_cookie::requested(request.headers())?.is_none() {
        let ApiJson(body) = ApiJson::<RefreshRequest>::from_request(request, &state).await?;
        let tokens = state.auth.refresh(&body.refresh_token).await?;
        return Ok(TokenSet::respond(tokens, None));
    }
    // How the cookie is kept was fixed at sign-in, whatever this request's header says.
    let refreshed = match refresh_cookie::read(request.headers()) {
        Ok((token, keep)) => state
            .auth
            .refresh(&token)
            .await
            .map(|tokens| (tokens, keep))
            .map_err(ApiError::from),
        Err(error) => Err(error),
    };
    Ok(match refreshed {
        Ok((tokens, keep)) => TokenSet::respond(tokens, Some(keep)),
        // A cookie that no longer works is no use to keep.
        Err(error) => refresh_cookie::with(error, refresh_cookie::clear()),
    })
}

/// How this device is allowed to act.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum DeviceAccess {
    /// A person signed in here.
    Full,
    /// Paired by code. It can watch, and nothing more.
    Viewing,
    /// Plays with nobody signed in.
    Unattended,
}

impl From<mp_auth::DeviceScope> for DeviceAccess {
    fn from(scope: mp_auth::DeviceScope) -> Self {
        match scope {
            mp_auth::DeviceScope::Full => DeviceAccess::Full,
            mp_auth::DeviceScope::Viewing => DeviceAccess::Viewing,
            mp_auth::DeviceScope::Unattended => DeviceAccess::Unattended,
        }
    }
}

/// Who the caller is and what they may do.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({
    "user_id": "usr_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "account_role": "member",
    "effective_role": "member",
    "profile": {
        "id": "prf_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
        "sync_id": 2,
        "user_id": "usr_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
        "name": "Sam",
        "is_primary": true,
        "is_child": false,
        "all_libraries": true,
        "can_download": true,
        "is_remote_allowed": true,
        "has_pin": false,
        "max_streams": 2,
        "created_at": "2026-11-04T12:00:00Z"
    },
    "device_id": "dev_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "device_access": "full",
    "sync_device_ids": [3],
    "permissions": ["browse_libraries", "sync_own_profile", "use_own_session"],
    "outside_time_window": false
}))]
pub(crate) struct Session {
    /// The account.
    pub user_id: String,
    /// The role on the account.
    pub account_role: UserRole,
    /// The role that counts on this device. A child profile or an unattended device has less.
    pub effective_role: UserRole,
    /// The profile this device is bound to.
    pub profile: Profile,
    /// This device.
    pub device_id: String,
    /// How this device may act.
    pub device_access: DeviceAccess,
    /// Numbers this device may write sync events under.
    pub sync_device_ids: Vec<i64>,
    /// What the caller may do here. Clients may hide what isn't listed, and the server refuses it
    /// anyway.
    pub permissions: Vec<String>,
    /// Whether the profile is outside its time windows now (SRV-037), so its content routes answer
    /// `POLICY.OUTSIDE_TIME_WINDOW`. The windows are in `profile.time_windows`.
    pub outside_time_window: bool,
}

/// Read this session.
///
/// Gives the account, the profile and device this token is bound to, and what the caller may do here.
#[utoipa::path(
    get,
    path = "/api/v1/auth/session",
    operation_id = "get_session",
    tag = "auth",
    security(("access_token" = [])),
    responses(
        (status = 200, description = "This session", body = Session),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn get_session(
    Need(principal, _): Need<UseOwnSession>,
    State(state): State<AppState>,
) -> Result<Json<Session>, ApiError> {
    let db = state.auth.db();
    let profile = db
        .profile(&principal.profile_id)
        .await?
        .ok_or_else(ApiError::internal)?;
    let sync_device_ids = db.device_sync_ids(&principal.device_id).await?;
    Ok(Json(session_view(
        &principal,
        profile_view(&profile, principal.account_role),
        sync_device_ids,
    )))
}

fn session_view(p: &Principal, profile: Profile, sync_device_ids: Vec<i64>) -> Session {
    let role: Role = p.effective_role();
    Session {
        user_id: p.user_id.clone(),
        account_role: p.account_role.into(),
        effective_role: role.into(),
        profile,
        device_id: p.device_id.clone(),
        device_access: p.device_scope.into(),
        sync_device_ids,
        permissions: Permission::ALL
            .into_iter()
            .filter(|perm| p.allows(*perm))
            .map(|perm| perm.as_str().to_string())
            .collect(),
        outside_time_window: p.outside_time_window,
    }
}

/// Which profile to move this device to.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(example = json!({"profile_id": "prf_01J9ZZZZZZZZZZZZZZZZZZZZZZ", "pin": "4071"}))]
pub(crate) struct SwitchProfileRequest {
    /// A profile of this device's account.
    pub profile_id: String,
    /// Needed to leave a child's profile (that profile's PIN), or to enter a profile with a PIN.
    pub pin: Option<String>,
}

/// Move this device to another profile of its account.
///
/// Leaving a child's profile needs that profile's PIN, and a child's profile with no PIN can't be left
/// this way: sign in again instead. Entering a profile with a PIN needs that PIN; entering a child's
/// profile needs none. Leaving a child's profile for one with its own PIN takes the child's PIN. This
/// works outside the profile's time windows, so a grown-up can always take the device back. Wrong PINs
/// count like wrong passwords: 5 per profile and address, or 10 per profile from anywhere, within 15
/// minutes lock that profile's PIN for 15 minutes, even the right one, and the first lock is written to
/// the audit log. The device keeps its tokens, which name the new profile from the next request, and its
/// last password check is forgotten.
#[utoipa::path(
    put,
    path = "/api/v1/auth/session/profile",
    operation_id = "switch_profile",
    tag = "auth",
    security(("access_token" = [])),
    request_body = SwitchProfileRequest,
    responses(
        (status = 200, description = "This session, on the new profile", body = Session),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "A wrong or missing PIN (`AUTH.BAD_CREDENTIALS`), or a child's profile with no PIN (`AUTH.FORBIDDEN`)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such profile on this account", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many wrong PINs (`AUTH.LOCKED`)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn switch_profile(
    Need(principal, _): Need<UseOwnSession>,
    State(state): State<AppState>,
    ClientAddress(address): ClientAddress,
    ApiJson(request): ApiJson<SwitchProfileRequest>,
) -> Result<Json<Session>, ApiError> {
    // A PIN is a secret, so trying one counts under the same limits as a password (SRV-026).
    password_limits(&state, &principal, &address)?;
    state
        .auth
        .switch_profile(
            &principal,
            &request.profile_id,
            request.pin.as_deref(),
            &address,
        )
        .await?;
    let now = state
        .auth
        .principal_for_device(&principal.device_id)
        .await?;
    let db = state.auth.db();
    let profile = db
        .profile(&now.profile_id)
        .await?
        .ok_or_else(ApiError::internal)?;
    let sync_device_ids = db.device_sync_ids(&now.device_id).await?;
    Ok(Json(session_view(
        &now,
        profile_view(&profile, now.account_role),
        sync_device_ids,
    )))
}

/// Sign this device out.
///
/// Its tokens stop working at once. A browser holding the `refresh_cookie` and no access token
/// sends `X-Token-Transport` instead of a bearer token, and the cookie is cleared. A used refresh
/// token in the cookie signs the device out as reuse, and answers `401`.
#[utoipa::path(
    post,
    path = "/api/v1/auth/sign-out",
    operation_id = "sign_out",
    tag = "auth",
    security(("access_token" = []), ("refresh_cookie" = [])),
    responses(
        (status = 204, description = "Signed out"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The cookie was sent from another site", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn sign_out(
    State(state): State<AppState>,
    request: Request,
) -> Result<Response, ApiError> {
    let (mut parts, _) = request.into_parts();
    // A bearer token wins, and then the cookie plays no part.
    let cookie = if parts.headers.contains_key(header::AUTHORIZATION) {
        None
    } else {
        refresh_cookie::requested(&parts.headers)?
    };
    if cookie.is_none() {
        let Need(principal, _) =
            Need::<UseOwnSession>::from_request_parts(&mut parts, &state).await?;
        state
            .auth
            .revoke_device(&principal, &principal.device_id)
            .await?;
        state
            .events
            .bus
            .close_device(&principal.device_id, mp_events::CloseReason::SignedOut);
        return Ok(StatusCode::NO_CONTENT.into_response());
    }
    let outcome = match refresh_cookie::read(&parts.headers) {
        Ok((token, _)) => state
            .auth
            .sign_out_with_refresh(&token)
            .await
            .map_err(ApiError::from),
        Err(error) => Err(error),
    };
    Ok(match outcome {
        Ok(()) => refresh_cookie::with(StatusCode::NO_CONTENT, refresh_cookie::clear()),
        Err(error) => refresh_cookie::with(error, refresh_cookie::clear()),
    })
}

/// A request holding the caller's password.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(example = json!({"password": "a long passphrase here"}))]
pub(crate) struct ConfirmPasswordRequest {
    /// The caller's current password.
    pub password: String,
}

/// Prove the password again, for risky actions.
///
/// Managing users needs a check from the last 10 minutes on this device.
#[utoipa::path(
    post,
    path = "/api/v1/auth/confirm",
    operation_id = "confirm_password",
    tag = "auth",
    security(("access_token" = [])),
    request_body = ConfirmPasswordRequest,
    responses(
        (status = 204, description = "Confirmed"),
        (status = 401, description = "Not signed in, or the wrong password", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This device can't do that", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many attempts", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn confirm_password(
    Need(principal, _): Need<ChangeOwnPassword>,
    State(state): State<AppState>,
    ClientAddress(address): ClientAddress,
    ApiJson(request): ApiJson<ConfirmPasswordRequest>,
) -> Result<StatusCode, ApiError> {
    password_limits(&state, &principal, &address)?;
    state
        .auth
        .confirm_password(&principal, &request.password, &address)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Confirming and changing a password share limits per address and per account, checked before the
/// slow hash (SRV-026). The lockout after wrong passwords still applies on top.
fn password_limits(state: &AppState, principal: &Principal, address: &str) -> Result<(), ApiError> {
    enforce(
        state,
        &[
            (Limit::PasswordPerAddress, address),
            (Limit::PasswordPerAccount, &principal.user_id),
        ],
    )
}

/// A request to change a password.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(example = json!({"current_password": "the old passphrase", "new_password": "a new long passphrase"}))]
pub(crate) struct ChangePasswordRequest {
    /// The password now.
    pub current_password: String,
    /// The new password, of at least 12 characters.
    pub new_password: String,
}

/// Change the caller's own password.
///
/// Signs out every other device on the account.
#[utoipa::path(
    post,
    path = "/api/v1/auth/change-password",
    operation_id = "change_password",
    tag = "auth",
    security(("access_token" = [])),
    request_body = ChangePasswordRequest,
    responses(
        (status = 204, description = "Changed"),
        (status = 400, description = "The new password isn't allowed", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in, or the wrong password", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This device can't do that", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many attempts", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn change_password(
    Need(principal, _): Need<ChangeOwnPassword>,
    State(state): State<AppState>,
    ClientAddress(address): ClientAddress,
    ApiJson(request): ApiJson<ChangePasswordRequest>,
) -> Result<StatusCode, ApiError> {
    password_limits(&state, &principal, &address)?;
    state
        .auth
        .change_password(
            &principal,
            &request.current_password,
            &request.new_password,
            &address,
        )
        .await?;
    // Every other device of theirs is signed out, so its event channel closes now.
    state.events.bus.close_user(
        &principal.user_id,
        Some(&principal.device_id),
        mp_events::CloseReason::SignedOut,
    );
    Ok(StatusCode::NO_CONTENT)
}
