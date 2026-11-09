//! Scoped tokens for scripts, tools and plugins (SRV-221): make one, list them, read one, revoke one.
//!
//! The rules are in `mp_auth`'s `scoped_tokens`, and which routes a token's scopes open is in
//! [`crate::scoped_tokens`]. None of these routes is open to a scoped token itself.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{StatusCode, header};
use axum::response::{AppendHeaders, IntoResponse, Response};
use mp_auth::policy::Permission;
use mp_auth::{ScopedTokenRequest, TokenScope, TokenScopes};
use mp_db::ScopedTokenRow;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::AppState;
use crate::authn::{ManageScopedTokens, Need, Signed};
use crate::extract::{ApiJson, ApiQuery};
use crate::paging::{PageQuery, next_cursor};
use crate::problem::{ApiError, Problem};
use crate::routes::rfc3339;

/// One thing a scoped token may do. `library_read`: list libraries and their items, read an item, and
/// search, within the token's profile's libraries and rating ceiling. `library_scan`: start a library
/// scan and read its job. `playback_read`: see playback sessions, as the admin overview does. More may
/// come; accept values you don't know.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ScopedTokenScope {
    LibraryRead,
    LibraryScan,
    PlaybackRead,
}

impl From<ScopedTokenScope> for TokenScope {
    fn from(scope: ScopedTokenScope) -> Self {
        match scope {
            ScopedTokenScope::LibraryRead => TokenScope::LibraryRead,
            ScopedTokenScope::LibraryScan => TokenScope::LibraryScan,
            ScopedTokenScope::PlaybackRead => TokenScope::PlaybackRead,
        }
    }
}

impl From<TokenScope> for ScopedTokenScope {
    fn from(scope: TokenScope) -> Self {
        match scope {
            TokenScope::LibraryRead => ScopedTokenScope::LibraryRead,
            TokenScope::LibraryScan => ScopedTokenScope::LibraryScan,
            TokenScope::PlaybackRead => ScopedTokenScope::PlaybackRead,
        }
    }
}

/// A scoped token, without its secret.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({
    "id": "stk_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "name": "Download tool",
    "scopes": ["library_read", "library_scan"],
    "user_id": "usr_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "profile_id": "prf_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
    "created_at": "2026-11-08T12:00:00Z",
    "expires_at": "2027-02-06T12:00:00Z",
    "last_used_at": "2026-11-08T12:05:00Z",
    "is_revoked": false
}))]
pub(crate) struct ScopedToken {
    /// The token's ID. Not the secret.
    pub id: String,
    /// What it's for, as its maker named it. Treat as untrusted text.
    pub name: String,
    /// What it may do.
    pub scopes: Vec<ScopedTokenScope>,
    /// The account it acts for: the one that made it.
    pub user_id: String,
    /// The profile it acts as. That profile's libraries, rating ceiling and time windows apply.
    pub profile_id: String,
    /// When it was made.
    pub created_at: String,
    /// When it stops working.
    pub expires_at: String,
    /// When it was last used, to within about a minute. Left out if never.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_used_at: Option<String>,
    /// Whether it has been revoked for good.
    pub is_revoked: bool,
}

fn view(row: ScopedTokenRow) -> Result<ScopedToken, ApiError> {
    let scopes = TokenScopes::parse(&row.scopes).ok_or_else(ApiError::internal)?;
    Ok(ScopedToken {
        scopes: scopes.iter().map(Into::into).collect(),
        created_at: rfc3339(row.created_at_ms),
        expires_at: rfc3339(row.expires_at_ms),
        last_used_at: row.last_used_at_ms.map(rfc3339),
        is_revoked: row.revoked_at_ms.is_some(),
        id: row.id,
        name: row.name,
        user_id: row.user_id,
        profile_id: row.profile_id,
    })
}

/// What a new scoped token should be.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({
    "name": "Download tool",
    "scopes": ["library_read", "library_scan"],
    "expires_in_days": 90
}))]
pub(crate) struct CreateScopedTokenRequest {
    /// What it's for, 1 to 100 characters, so you can tell tokens apart later.
    pub name: String,
    /// What it may do. At least one.
    pub scopes: Vec<ScopedTokenScope>,
    /// A profile of your own account for it to act as. Your current profile if left out. A child's
    /// profile works, and its limits apply to the token.
    pub profile_id: Option<String>,
    /// Days until it stops working, from 1 to 365. 90 if left out.
    pub expires_in_days: Option<i64>,
}

/// A new scoped token, with its secret. The secret is shown this once and can't be read again.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({
    "secret": "mps_3q2-7wEXAMPLEEXAMPLEEXAMPLEEXAMPLEEXAMPLEEX",
    "token": {
        "id": "stk_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
        "name": "Download tool",
        "scopes": ["library_read", "library_scan"],
        "user_id": "usr_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
        "profile_id": "prf_01J9ZZZZZZZZZZZZZZZZZZZZZZ",
        "created_at": "2026-11-08T12:00:00Z",
        "expires_at": "2027-02-06T12:00:00Z",
        "is_revoked": false
    }
}))]
pub(crate) struct CreatedScopedToken {
    /// The secret, starting `mps_`. Send it as `Authorization: Bearer <secret>`. Keep it out of code
    /// and logs. The server keeps only its hash, so a lost one means making a new token.
    pub secret: String,
    /// The token.
    pub token: ScopedToken,
}

/// One page of scoped tokens.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"items": [], "next_cursor": "c2NvcGVkfHN0a18wMUo"}))]
pub(crate) struct ScopedTokenList {
    /// The tokens, oldest first, revoked and expired ones too.
    pub items: Vec<ScopedToken>,
    /// Pass this as `cursor` for the next page. Left out on the last page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

/// Make a scoped token for a script, tool or plugin.
///
/// Only an owner or admin, on a device they signed in on with a password check from the last 10
/// minutes. The token acts for your account, as one of its profiles, and can do only what its scopes
/// allow, and never more than your account could on that profile. It can't make tokens or reach
/// sign-in, devices, accounts or settings. The secret is in this answer only. Written to the audit log,
/// without the secret.
#[utoipa::path(
    post,
    path = "/api/v1/scoped-tokens",
    operation_id = "create_scoped_token",
    tag = "auth",
    security(("access_token" = [])),
    request_body = CreateScopedTokenRequest,
    responses(
        (status = 201, description = "Made. The secret is shown this once", body = CreatedScopedToken, headers(("Location" = String, description = "Where to read the token"))),
        (status = 400, description = "A field is invalid", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This account can't make tokens, or not with these scopes on that profile, or needs a fresh password check", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn create_scoped_token(
    // Checked before the body is read, so a caller who may not make tokens learns nothing from it.
    // `Auth::create_scoped_token` checks it again, as every operation there checks its own policy.
    Need(principal, _): Need<ManageScopedTokens>,
    State(state): State<AppState>,
    ApiJson(request): ApiJson<CreateScopedTokenRequest>,
) -> Result<Response, ApiError> {
    let issued = state
        .auth
        .create_scoped_token(
            &principal,
            ScopedTokenRequest {
                name: request.name,
                scopes: request
                    .scopes
                    .into_iter()
                    .map(|s| TokenScope::from(s).as_str().to_owned())
                    .collect(),
                profile_id: request.profile_id,
                expires_in_days: request.expires_in_days,
            },
        )
        .await?;
    let location = format!("/api/v1/scoped-tokens/{}", issued.token.id);
    Ok((
        StatusCode::CREATED,
        AppendHeaders([
            (header::LOCATION, location),
            (header::CACHE_CONTROL, "no-store".to_owned()),
        ]),
        Json(CreatedScopedToken {
            secret: issued.secret,
            token: view(issued.token)?,
        }),
    )
        .into_response())
}

/// List your account's scoped tokens, one page at a time.
///
/// Revoked and expired ones too. Never their secrets.
#[utoipa::path(
    get,
    path = "/api/v1/scoped-tokens",
    operation_id = "list_scoped_tokens",
    tag = "auth",
    security(("access_token" = [])),
    params(PageQuery),
    responses(
        (status = 200, description = "One page of tokens", body = ScopedTokenList),
        (status = 400, description = "Bad `limit` or `cursor`", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This account can't do that", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn list_scoped_tokens(
    Signed(principal): Signed,
    State(state): State<AppState>,
    ApiQuery(page): ApiQuery<PageQuery>,
) -> Result<Json<ScopedTokenList>, ApiError> {
    const SCOPE: &str = "scoped_tokens";
    principal.require(Permission::ManageOwnDevices)?;
    let (limit, after) = page.resolve(SCOPE)?;
    let rows = state
        .auth
        .scoped_tokens_page(&principal, after.as_deref(), limit)
        .await?;
    let next_cursor = next_cursor(SCOPE, rows.last().map(|r| r.id.as_str()), rows.len(), limit);
    Ok(Json(ScopedTokenList {
        items: rows.into_iter().map(view).collect::<Result<_, _>>()?,
        next_cursor,
    }))
}

/// Read one scoped token.
///
/// One of your own account's, or, for an owner or admin, one of an account they manage. Any other
/// gives 404. Never its secret.
#[utoipa::path(
    get,
    path = "/api/v1/scoped-tokens/{token_id}",
    operation_id = "get_scoped_token",
    tag = "auth",
    security(("access_token" = [])),
    params(("token_id" = String, Path, description = "The token's ID")),
    responses(
        (status = 200, description = "The token", body = ScopedToken),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This caller can't do that", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such token for this caller", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn get_scoped_token(
    Signed(principal): Signed,
    State(state): State<AppState>,
    Path(token_id): Path<String>,
) -> Result<Json<ScopedToken>, ApiError> {
    let row = state.auth.scoped_token(&principal, &token_id).await?;
    Ok(Json(view(row)?))
}

/// Revoke a scoped token.
///
/// It fails at its next request. The same tokens as reading one. Revoking a revoked token is fine.
/// Written to the audit log.
#[utoipa::path(
    post,
    path = "/api/v1/scoped-tokens/{token_id}/revoke",
    operation_id = "revoke_scoped_token",
    tag = "auth",
    security(("access_token" = [])),
    params(("token_id" = String, Path, description = "The token's ID")),
    responses(
        (status = 204, description = "Revoked"),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This caller can't do that", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such token for this caller", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn revoke_scoped_token(
    Signed(principal): Signed,
    State(state): State<AppState>,
    Path(token_id): Path<String>,
) -> Result<StatusCode, ApiError> {
    state
        .auth
        .revoke_scoped_token(&principal, &token_id)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
