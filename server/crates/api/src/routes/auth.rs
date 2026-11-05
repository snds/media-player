//! Password sign-in, tokens and the caller's own session (SRV-032, SRV-035).

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use mp_auth::policy::{Permission, Principal, Role};
use mp_auth::{ACCESS_TOKEN_LIFE_SECS, DeviceInfo, IssuedTokens, REFRESH_TOKEN_LIFE_SECS};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::AppState;
use crate::authn::{ChangeOwnPassword, ClientAddress, Need, UseOwnSession};
use crate::extract::ApiJson;
use crate::problem::{ApiError, Problem};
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
    /// Swap this for a new pair before or after the access token runs out. It works once.
    pub refresh_token: String,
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
}

impl From<IssuedTokens> for TokenSet {
    fn from(t: IssuedTokens) -> Self {
        TokenSet {
            access_token: t.access_token,
            refresh_token: t.refresh_token,
            token_type: "bearer".to_string(),
            access_expires_in_secs: ACCESS_TOKEN_LIFE_SECS,
            refresh_expires_in_secs: REFRESH_TOKEN_LIFE_SECS,
            device_id: t.device_id,
            sync_device_id: t.sync_device_id,
            profile_id: t.profile_id,
            profile_sync_id: t.profile_sync_id,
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
        (status = 403, description = "This server has no owner yet", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many attempts", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn sign_in_with_password(
    State(state): State<AppState>,
    ClientAddress(address): ClientAddress,
    ApiJson(request): ApiJson<PasswordSignIn>,
) -> Result<Json<TokenSet>, ApiError> {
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
    Ok(Json(tokens.into()))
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
#[utoipa::path(
    post,
    path = "/api/v1/auth/refresh",
    operation_id = "refresh_tokens",
    tag = "auth",
    security(()),
    request_body = RefreshRequest,
    responses(
        (status = 200, description = "A new pair", body = TokenSet),
        (status = 401, description = "That token no longer works", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn refresh_tokens(
    State(state): State<AppState>,
    ApiJson(request): ApiJson<RefreshRequest>,
) -> Result<Json<TokenSet>, ApiError> {
    Ok(Json(
        state.auth.refresh(&request.refresh_token).await?.into(),
    ))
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
        "max_streams": 2,
        "created_at": "2026-11-04T12:00:00Z"
    },
    "device_id": "dev_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "device_access": "full",
    "sync_device_ids": [3],
    "permissions": ["browse_libraries", "sync_own_profile", "use_own_session"]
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
    }
}

/// Sign this device out.
///
/// Its tokens stop working at once.
#[utoipa::path(
    post,
    path = "/api/v1/auth/sign-out",
    operation_id = "sign_out",
    tag = "auth",
    security(("access_token" = [])),
    responses(
        (status = 204, description = "Signed out"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn sign_out(
    Need(principal, _): Need<UseOwnSession>,
    State(state): State<AppState>,
) -> Result<StatusCode, ApiError> {
    state
        .auth
        .revoke_device(&principal, &principal.device_id)
        .await?;
    Ok(StatusCode::NO_CONTENT)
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
    state
        .auth
        .confirm_password(&principal, &request.password, &address)
        .await?;
    Ok(StatusCode::NO_CONTENT)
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
    state
        .auth
        .change_password(
            &principal,
            &request.current_password,
            &request.new_password,
            &address,
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
