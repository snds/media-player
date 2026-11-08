//! Passkeys: adding them to an account, listing and removing them, and signing in with one (SRV-031).
//!
//! Each ceremony is two requests. A begin answers with a `ceremony_id` and `public_key`, the options
//! in the WebAuthn JSON form. A browser passes `public_key` to
//! `PublicKeyCredential.parseCreationOptionsFromJSON()` (or `parseRequestOptionsFromJSON()` to sign
//! in), hands the result to `navigator.credentials.create()` (or `get()`), and sends the credential's
//! `toJSON()` back as `credential`, with the same `ceremony_id`, to the finish. The ceremony works once
//! and only for whoever began it, within two minutes.
//!
//! Passkeys need `server.public_url` to be HTTPS on a name, or `http://localhost`, because browsers
//! offer WebAuthn only in a secure context and tie a passkey to a domain name. Otherwise every route
//! here but the list answers `409` with `AUTH.PASSKEYS_UNAVAILABLE`, and `detail` says what to set.
//! The rest is in `mp_auth::passkeys`.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use mp_auth::policy::Principal;
use mp_auth::{AuthError, DeviceInfo, PasskeyInfo, RelyingParty, StartedCeremony};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::AppState;
use crate::authn::{ClientAddress, ManageOwnPasskeys, Need};
use crate::extract::ApiJson;
use crate::problem::{ApiError, Problem};
use crate::rate_limit::{Limit, enforce};
use crate::refresh_cookie;
use crate::routes::auth::TokenSet;
use crate::routes::rfc3339;

/// The relying party from `server.public_url`, or why there isn't one.
fn relying_party(state: &AppState) -> Result<RelyingParty, ApiError> {
    let config = state.config.get();
    RelyingParty::for_public_url(config.public_url.as_deref())
        .map_err(|why| AuthError::PasskeysUnavailable(why).into())
}

/// A begun passkey ceremony.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({
    "ceremony_id": "mpk_0123456789abcdefghijklmnopqrstuvwxyzABCDEFG",
    "public_key": {
        "challenge": "9wjN2TPUrFKNcygaG8uw7w",
        "timeout": 120000,
        "rpId": "media.example.com",
        "allowCredentials": [],
        "userVerification": "required",
        "hints": [],
        "extensions": {}
    },
    "expires_in_secs": 120
}))]
pub(crate) struct PasskeyCeremony {
    /// Send this back with the finish. It works once.
    pub ceremony_id: String,
    /// The `publicKey` options in the WebAuthn JSON form. Pass them to
    /// `PublicKeyCredential.parseCreationOptionsFromJSON()` when adding a passkey, or
    /// `parseRequestOptionsFromJSON()` when signing in.
    #[schema(value_type = Object)]
    pub public_key: serde_json::Value,
    /// Seconds until the ceremony runs out.
    pub expires_in_secs: u64,
}

impl From<StartedCeremony> for PasskeyCeremony {
    fn from(started: StartedCeremony) -> Self {
        PasskeyCeremony {
            ceremony_id: started.ceremony_id,
            public_key: started.options,
            expires_in_secs: mp_auth::passkeys::CEREMONY_LIFE.as_secs(),
        }
    }
}

/// One of the caller's passkeys.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({
    "id": "pky_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "name": "Sam's iPhone",
    "created_at": "2026-11-04T12:00:00Z",
    "last_used_at": "2026-11-08T09:30:00Z",
    "is_synced": true
}))]
pub(crate) struct Passkey {
    /// The passkey's ID on this server.
    pub id: String,
    /// The name its owner gave it.
    pub name: String,
    /// When it was added.
    pub created_at: String,
    /// When it last signed in. Left out if it never has.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_used_at: Option<String>,
    /// Whether the authenticator says it's backed up, so it syncs to its owner's other devices.
    pub is_synced: bool,
}

fn view(info: PasskeyInfo) -> Passkey {
    Passkey {
        id: info.id,
        name: info.name,
        created_at: rfc3339(info.created_at_ms),
        last_used_at: info.last_used_at_ms.map(rfc3339),
        is_synced: info.is_synced,
    }
}

/// The caller's passkeys.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"items": [], "is_available": true}))]
pub(crate) struct PasskeyList {
    /// Oldest first. There are at most 20.
    pub items: Vec<Passkey>,
    /// Whether passkeys can be added and used on this server now. False when `server.public_url`
    /// isn't HTTPS on a name, or `http://localhost`.
    pub is_available: bool,
}

/// List the caller's passkeys.
///
/// Oldest first, with when each last signed in. `is_available` says whether passkeys can be added
/// and used on this server now, so a settings screen can hide the button when they can't.
#[utoipa::path(
    get,
    path = "/api/v1/auth/passkeys",
    operation_id = "list_passkeys",
    tag = "auth",
    security(("access_token" = [])),
    responses(
        (status = 200, description = "The caller's passkeys", body = PasskeyList),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This device can't do that", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn list_passkeys(
    Need(principal, _): Need<ManageOwnPasskeys>,
    State(state): State<AppState>,
) -> Result<Json<PasskeyList>, ApiError> {
    let items = state.auth.list_passkeys(&principal).await?;
    Ok(Json(PasskeyList {
        items: items.into_iter().map(view).collect(),
        is_available: relying_party(&state).is_ok(),
    }))
}

fn registration_limits(
    state: &AppState,
    principal: &Principal,
    address: &str,
) -> Result<(), ApiError> {
    enforce(
        state,
        &[
            (Limit::PasskeysPerAddress, address),
            (
                Limit::PasskeysPerAccount,
                &format!("user:{}", principal.user_id),
            ),
        ],
    )
}

/// Start adding a passkey to the caller's account.
///
/// Needs a password or passkey check on this device in the last 10 minutes, as changing the password
/// does: otherwise `403` with `AUTH.FRESH_CHECK_REQUIRED`. The options leave out the account's other
/// passkeys, so a browser doesn't make a second one on the same device.
#[utoipa::path(
    post,
    path = "/api/v1/auth/passkeys/begin-registration",
    operation_id = "begin_passkey_registration",
    tag = "auth",
    security(("access_token" = [])),
    responses(
        (status = 200, description = "Options for `navigator.credentials.create()`", body = PasskeyCeremony),
        (status = 400, description = "The account has 20 passkeys already", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This device can't do that, or it needs a fresh password or passkey check", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "Passkeys aren't available on this server: `AUTH.PASSKEYS_UNAVAILABLE`, and `detail` says why", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many attempts", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn begin_passkey_registration(
    Need(principal, _): Need<ManageOwnPasskeys>,
    State(state): State<AppState>,
    ClientAddress(address): ClientAddress,
) -> Result<Json<PasskeyCeremony>, ApiError> {
    let rp = relying_party(&state)?;
    registration_limits(&state, &principal, &address)?;
    let started = state
        .auth
        .begin_passkey_registration(&rp, &principal)
        .await?;
    Ok(Json(started.into()))
}

/// A new passkey, as the browser made it.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(example = json!({
    "ceremony_id": "mpk_0123456789abcdefghijklmnopqrstuvwxyzABCDEFG",
    "name": "Sam's iPhone",
    "credential": {
        "id": "wRtFA2yEcZJfx9JlhL4aqw",
        "rawId": "wRtFA2yEcZJfx9JlhL4aqw",
        "type": "public-key",
        "response": {
            "clientDataJSON": "eyJ0eXBlIjoid2ViYXV0aG4uY3JlYXRlIn0",
            "attestationObject": "o2NmbXRkbm9uZQ",
            "transports": ["internal", "hybrid"]
        },
        "authenticatorAttachment": "platform",
        "clientExtensionResults": {}
    }
}))]
pub(crate) struct FinishPasskeyRegistration {
    /// From the begin.
    pub ceremony_id: String,
    /// A name for it, such as the device it's on, of 1 to 100 characters.
    pub name: String,
    /// The `PublicKeyCredential` from `navigator.credentials.create()`, as its `toJSON()` gives it.
    #[schema(value_type = Object)]
    pub credential: serde_json::Value,
}

/// Finish adding a passkey.
///
/// The ceremony is used up whatever the outcome. A refused passkey answers `400` with
/// `AUTH.PASSKEY_REJECTED`, and `detail` names the check that failed, such as `origin_mismatch`.
#[utoipa::path(
    post,
    path = "/api/v1/auth/passkeys/finish-registration",
    operation_id = "finish_passkey_registration",
    tag = "auth",
    security(("access_token" = [])),
    request_body = FinishPasskeyRegistration,
    responses(
        (status = 201, description = "Added", body = Passkey),
        (status = 400, description = "The passkey was refused, the ceremony is unknown or used, or a field is invalid", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This device can't do that, or it needs a fresh password or passkey check", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "Passkeys aren't available on this server", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many attempts", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn finish_passkey_registration(
    Need(principal, _): Need<ManageOwnPasskeys>,
    State(state): State<AppState>,
    ClientAddress(address): ClientAddress,
    ApiJson(request): ApiJson<FinishPasskeyRegistration>,
) -> Result<(StatusCode, Json<Passkey>), ApiError> {
    let rp = relying_party(&state)?;
    registration_limits(&state, &principal, &address)?;
    let added = state
        .auth
        .finish_passkey_registration(
            &rp,
            &principal,
            &request.ceremony_id,
            &request.name,
            &request.credential,
        )
        .await?;
    Ok((StatusCode::CREATED, Json(view(added))))
}

/// Remove one of the caller's passkeys.
///
/// Needs a fresh check, as adding one does. Refused with `409` and `AUTH.LAST_SIGN_IN_METHOD` when the
/// account has no password and this is its last passkey.
#[utoipa::path(
    delete,
    path = "/api/v1/auth/passkeys/{passkey_id}",
    operation_id = "remove_passkey",
    tag = "auth",
    security(("access_token" = [])),
    params(("passkey_id" = String, Path, description = "The passkey's ID")),
    responses(
        (status = 204, description = "Removed"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This device can't do that, or it needs a fresh password or passkey check", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "The caller has no such passkey", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "It's the account's last way to sign in", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn remove_passkey(
    Need(principal, _): Need<ManageOwnPasskeys>,
    State(state): State<AppState>,
    Path(passkey_id): Path<String>,
) -> Result<StatusCode, ApiError> {
    state.auth.remove_passkey(&principal, &passkey_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// A request to start signing in with a passkey.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(example = json!({}))]
pub(crate) struct BeginPasskeySignIn {
    /// Leave out to let any of this server's passkeys answer: the browser lists them, and the one
    /// chosen names its account. With a username, only that account's passkeys are offered. The
    /// answer looks the same whether or not the account exists.
    pub username: Option<String>,
}

/// The account limit's key for a sign-in by username, apart from the user IDs registration counts.
fn named_account(username: &str) -> String {
    let name: String = username.trim().to_lowercase().chars().take(64).collect();
    format!("name:{name}")
}

/// Start signing in with a passkey.
///
/// Anyone may call it. The options suit both a button and the browser's passkey autofill
/// (`mediation: "conditional"`). Passkey sign-in stays open while a password lockout is on.
#[utoipa::path(
    post,
    path = "/api/v1/auth/passkey/begin",
    operation_id = "begin_passkey_sign_in",
    tag = "auth",
    security(()),
    request_body = BeginPasskeySignIn,
    responses(
        (status = 200, description = "Options for `navigator.credentials.get()`", body = PasskeyCeremony),
        (status = 400, description = "A field is invalid", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This server has no owner yet", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "Passkeys aren't available on this server: `AUTH.PASSKEYS_UNAVAILABLE`, and `detail` says why", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many attempts", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn begin_passkey_sign_in(
    State(state): State<AppState>,
    ClientAddress(address): ClientAddress,
    ApiJson(request): ApiJson<BeginPasskeySignIn>,
) -> Result<Json<PasskeyCeremony>, ApiError> {
    let rp = relying_party(&state)?;
    let username = request.username.filter(|name| !name.trim().is_empty());
    match &username {
        Some(name) => enforce(
            &state,
            &[
                (Limit::PasskeysPerAddress, &address),
                (Limit::PasskeysPerAccount, &named_account(name)),
            ],
        )?,
        None => enforce(&state, &[(Limit::PasskeysPerAddress, &address)])?,
    }
    let started = state
        .auth
        .begin_passkey_sign_in(&rp, username.as_deref(), &address)
        .await?;
    Ok(Json(started.into()))
}

/// A passkey's answer, to sign in.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(example = json!({
    "ceremony_id": "mpk_0123456789abcdefghijklmnopqrstuvwxyzABCDEFG",
    "credential": {
        "id": "ubDFW_WToGHvtngE86jEsw",
        "rawId": "ubDFW_WToGHvtngE86jEsw",
        "type": "public-key",
        "response": {
            "clientDataJSON": "eyJ0eXBlIjoid2ViYXV0aG4uZ2V0In0",
            "authenticatorData": "SZYN5YgOjGh0NBcPZHZgW4_krrmihjLHmVzzuoMdl2MdAAAAAQ",
            "signature": "q1HdE2KejWwgMXITCI2rBzAt7XW0e9dcE",
            "userHandle": "3q2-7wABAgMEBQYHCAkKCw"
        },
        "authenticatorAttachment": "platform",
        "clientExtensionResults": {}
    },
    "device_name": "Sam's laptop",
    "platform": "web"
}))]
pub(crate) struct FinishPasskeySignIn {
    /// From the begin.
    pub ceremony_id: String,
    /// The `PublicKeyCredential` from `navigator.credentials.get()`, as its `toJSON()` gives it.
    #[schema(value_type = Object)]
    pub credential: serde_json::Value,
    /// A name for this device.
    pub device_name: String,
    /// What kind of device it is.
    pub platform: String,
    /// Which of the account's profiles to bind. Defaults to its main profile.
    pub profile_id: Option<String>,
}

/// Finish signing in with a passkey.
///
/// Gives the same tokens as a password sign-in, and takes `X-Token-Transport` the same way: `cookie`
/// puts the refresh token in the `refresh_cookie`, and `session-cookie` on a shared computer makes
/// that cookie end when the browser closes. The ceremony must be finished from the address group that
/// began it, and is used up whatever the outcome. A refused passkey answers `400` with
/// `AUTH.PASSKEY_REJECTED`; a passkey whose signature counter went backwards is refused, as it may
/// have been copied, and the audit log records it.
#[utoipa::path(
    post,
    path = "/api/v1/auth/passkey/finish",
    operation_id = "finish_passkey_sign_in",
    tag = "auth",
    security(()),
    request_body = FinishPasskeySignIn,
    responses(
        (status = 200, description = "Signed in", body = TokenSet),
        (status = 400, description = "The passkey was refused, the ceremony is unknown or used, or a field is invalid", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This server has no owner yet, or a cookie was asked for from another site", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such profile on that account", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "Passkeys aren't available on this server", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many attempts", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn finish_passkey_sign_in(
    State(state): State<AppState>,
    ClientAddress(address): ClientAddress,
    headers: HeaderMap,
    ApiJson(request): ApiJson<FinishPasskeySignIn>,
) -> Result<Response, ApiError> {
    let cookie = refresh_cookie::requested(&headers)?;
    let rp = relying_party(&state)?;
    enforce(&state, &[(Limit::PasskeysPerAddress, &address)])?;
    let signed_in = state
        .auth
        .finish_passkey_sign_in(
            &rp,
            &request.ceremony_id,
            &request.credential,
            &address,
            DeviceInfo {
                name: request.device_name,
                platform: request.platform,
            },
            request.profile_id.as_deref(),
        )
        .await?;
    Ok(TokenSet::respond(signed_in.tokens, cookie))
}
