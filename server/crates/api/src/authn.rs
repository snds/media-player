//! Who is asking: bearer tokens to principals, and permission checks a handler declares in its
//! arguments. Sign-in itself is in `mp-auth`.
//!
//! A handler that takes [`Need`] can't run for a caller without that permission. The permission
//! matrix is `mp_auth::policy`. Tokens are only ever read from the `Authorization` header, never
//! from a URL (`engineering/core/04` section 3.2). The one thing read from a URL is a signed media link,
//! and only by [`MediaCaller`], which only the `GET` routes under `/media/` take (SRV-223). A browser's
//! refresh token can come in a cookie, which only refresh and sign-out read, behind their CSRF checks
//! (`crate::refresh_cookie`, WEB-105). The event channel takes a one-time ticket in its URL, and only
//! there ([`EventCaller`], SRV-022). An access token is never read from a cookie. The address used for throttling is the socket's
//! peer, and a forwarded header is read only from a proxy in `server.trusted_proxies` (threat model
//! RA-7, SRV-026). Once a token checks out, [`Signed`] counts the request against its device's rate
//! limit, and an unknown token counts against its address ([`crate::rate_limit`]).

use std::collections::HashMap;
use std::marker::PhantomData;
use std::net::SocketAddr;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use axum::extract::{ConnectInfo, FromRef, FromRequestParts, MatchedPath, Path};
use axum::http::request::Parts;
use axum::http::{StatusCode, header};
use mp_auth::policy::{Permission, Principal};
use mp_auth::{AuthError, DeviceCodeProblem, MEDIA_LINK_PARAMETER, MediaTarget};
use sha2::{Digest, Sha256};

use crate::AppState;
use crate::problem::ApiError;
use crate::rate_limit::{ClientAddr, Limit, enforce};
use crate::scoped_tokens;

impl From<AuthError> for ApiError {
    fn from(error: AuthError) -> Self {
        match error {
            AuthError::BadCredentials => ApiError::new(
                StatusCode::UNAUTHORIZED,
                "AUTH.BAD_CREDENTIALS",
                "That username and password don't match.",
            ),
            AuthError::Locked { retry_after_secs } => ApiError::new(
                StatusCode::TOO_MANY_REQUESTS,
                "AUTH.LOCKED",
                "Too many attempts. Wait a while and try again.",
            )
            .with_retry_after(retry_after_secs),
            AuthError::TokenInvalid => ApiError::new(
                StatusCode::UNAUTHORIZED,
                "AUTH.TOKEN_INVALID",
                "You need to sign in.",
            )
            .with_fix("sign_in"),
            AuthError::TokenExpired => ApiError::new(
                StatusCode::UNAUTHORIZED,
                "AUTH.TOKEN_EXPIRED",
                "This sign-in has run out. Refresh it.",
            )
            .with_fix("refresh"),
            AuthError::TokenRevoked | AuthError::RefreshReused => ApiError::new(
                StatusCode::UNAUTHORIZED,
                "AUTH.TOKEN_REVOKED",
                "This device was signed out.",
            )
            .with_fix("sign_in"),
            AuthError::ScopedTokenRevoked => ApiError::new(
                StatusCode::UNAUTHORIZED,
                "AUTH.TOKEN_REVOKED",
                "This token was revoked.",
            ),
            AuthError::ScopedTokenExpired => ApiError::new(
                StatusCode::UNAUTHORIZED,
                "AUTH.TOKEN_EXPIRED",
                "This token has run out. Ask for a new one.",
            ),
            AuthError::OutsideTokenScopes => ApiError::new(
                StatusCode::FORBIDDEN,
                "AUTH.FORBIDDEN",
                "This token's scopes don't allow that.",
            ),
            AuthError::Forbidden => ApiError::new(
                StatusCode::FORBIDDEN,
                "AUTH.FORBIDDEN",
                "This account can't do that.",
            ),
            // A signed-in device that typed a PIN wrong, so not 401: its sign-in is fine.
            AuthError::WrongPin => ApiError::new(
                StatusCode::FORBIDDEN,
                "AUTH.BAD_CREDENTIALS",
                "That PIN doesn't match.",
            ),
            AuthError::OutsideTimeWindow => ApiError::new(
                StatusCode::FORBIDDEN,
                "POLICY.OUTSIDE_TIME_WINDOW",
                "This profile can't be used at this time of day. A grown-up can change its hours.",
            ),
            AuthError::FreshCheckRequired => ApiError::new(
                StatusCode::FORBIDDEN,
                "AUTH.FRESH_CHECK_REQUIRED",
                "Enter your password again to do this.",
            )
            .with_fix("confirm_password"),
            AuthError::NotFound => ApiError::new(
                StatusCode::NOT_FOUND,
                "REQUEST.NOT_FOUND",
                "That doesn't exist.",
            ),
            AuthError::SetupCodeWrong => ApiError::new(
                StatusCode::FORBIDDEN,
                "SETUP.CODE_WRONG",
                "That setup code isn't right. It's in the server's data folder.",
            ),
            AuthError::SetupDone => ApiError::new(
                StatusCode::CONFLICT,
                "SETUP.ALREADY_DONE",
                "This server already has an owner.",
            ),
            AuthError::UsernameTaken => ApiError::new(
                StatusCode::CONFLICT,
                "USER.USERNAME_TAKEN",
                "That username is taken.",
            ),
            AuthError::Invalid {
                field,
                code,
                message,
            } => ApiError::invalid_field(field, code, message),
            AuthError::PasskeysUnavailable(why) => ApiError::new(
                StatusCode::CONFLICT,
                "AUTH.PASSKEYS_UNAVAILABLE",
                "Passkeys aren't available on this server.",
            )
            .with_detail(why.explain()),
            AuthError::PasskeyCeremonyUnknown => ApiError::new(
                StatusCode::BAD_REQUEST,
                "AUTH.PASSKEY_CEREMONY_UNKNOWN",
                "That passkey request has run out or was used already. Start again.",
            )
            .retryable(),
            AuthError::PasskeyRejected { reason } => ApiError::new(
                StatusCode::BAD_REQUEST,
                "AUTH.PASSKEY_REJECTED",
                "That passkey didn't work here.",
            )
            .with_detail(format!("Refused: {reason}.")),
            AuthError::LastSignInMethod => ApiError::new(
                StatusCode::CONFLICT,
                "AUTH.LAST_SIGN_IN_METHOD",
                "This is the account's only way to sign in. Add a password or another passkey first.",
            ),
            AuthError::DeviceCode(problem) => device_code_error(problem),
            AuthError::Db(error) => error.into(),
            AuthError::Internal(message) => {
                tracing::error!(%message, "internal error while signing in");
                ApiError::internal()
            }
        }
    }
}

fn device_code_error(problem: DeviceCodeProblem) -> ApiError {
    match problem {
        DeviceCodeProblem::AuthorizationPending => ApiError::new(
            StatusCode::BAD_REQUEST,
            "DEVICE.AUTHORIZATION_PENDING",
            "Waiting for someone to approve this device.",
        )
        .retryable(),
        DeviceCodeProblem::SlowDown => ApiError::new(
            StatusCode::BAD_REQUEST,
            "DEVICE.SLOW_DOWN",
            "Asking too often. Wait 5 seconds longer between tries.",
        )
        .retryable(),
        DeviceCodeProblem::Expired => ApiError::new(
            StatusCode::BAD_REQUEST,
            "DEVICE.CODE_EXPIRED",
            "This code has run out. Get a new one.",
        ),
        DeviceCodeProblem::Denied => ApiError::new(
            StatusCode::BAD_REQUEST,
            "DEVICE.ACCESS_DENIED",
            "Someone said no to this device.",
        ),
        DeviceCodeProblem::TooManyPending => ApiError::new(
            StatusCode::TOO_MANY_REQUESTS,
            "DEVICE.TOO_MANY_PENDING",
            "Too many devices are waiting for approval. Try again in a few minutes.",
        )
        .with_retry_after(60),
    }
}

/// A signed-in caller.
pub(crate) struct Signed(pub Principal);

impl<S> FromRequestParts<S> for Signed
where
    AppState: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, ApiError> {
        let state = AppState::from_ref(state);
        let principal = match bearer_principal(parts, &state).await {
            Ok(principal) => principal,
            Err(AuthError::TokenInvalid) => {
                // A token the server doesn't know counts against its address, so making up tokens
                // can't dodge the limit on requests with none (SRV-026).
                let ClientAddress(address) = client_address(parts);
                enforce(&state, &[(Limit::AnonymousPerAddress, &address)])?;
                return Err(AuthError::TokenInvalid.into());
            }
            Err(other) => return Err(other.into()),
        };
        enforce(&state, &[(Limit::ApiPerDevice, &principal.device_id)])?;
        Ok(Self(principal))
    }
}

/// The caller behind the request's bearer token, counted against no limit. Only media reads use this
/// directly, because they're never counted. Everything else goes through [`Signed`].
///
/// Every way in with a bearer token comes through here, so this is where a scoped token (SRV-221) is
/// held to its routes: one its scopes don't open is refused before the handler runs, whatever the
/// handler would check.
async fn bearer_principal(parts: &Parts, state: &AppState) -> Result<Principal, AuthError> {
    let principal = bearer_caller(parts, state).await?;
    if let Some(scopes) = &principal.token_scopes {
        let route = parts
            .extensions
            .get::<MatchedPath>()
            .map(MatchedPath::as_str);
        if !route.is_some_and(|route| scoped_tokens::opens(scopes, &parts.method, route)) {
            return Err(AuthError::OutsideTokenScopes);
        }
    }
    Ok(principal)
}

async fn bearer_caller(parts: &Parts, state: &AppState) -> Result<Principal, AuthError> {
    let token = parts
        .headers
        .get(header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.split_once(' '))
        .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
        .map(|(_, token)| token)
        .ok_or(AuthError::TokenInvalid)?;
    state.auth.authenticate(token).await
}

/// Who is fetching media: a bearer token, or a signed media link in the `sig` query parameter (SRV-223).
///
/// A link is checked against the route it's on: a session's link only opens that session's routes,
/// direct play's file among them. It names a device, and the device is looked up afresh, so the caller is just
/// who that device's token would be, and a signed-out device or a disabled account is refused at once.
/// When a request has a link, the link is all that counts, and a bearer token beside it is ignored. A
/// bearer token anywhere in a URL never counts, `sig` included, since it isn't a link.
pub(crate) struct MediaCaller {
    pub principal: Principal,
    /// The link it came with, which a playlist passes on to what it lists.
    pub link: Option<String>,
}

/// The link in a query, if there is one. Two of them, or an empty one, is a bad link.
fn media_link_in(query: Option<&str>) -> Result<Option<&str>, AuthError> {
    let mut found = None;
    for pair in query.unwrap_or("").split('&') {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        if name == MEDIA_LINK_PARAMETER {
            if found.is_some() || value.is_empty() {
                return Err(AuthError::TokenInvalid);
            }
            found = Some(value);
        }
    }
    Ok(found)
}

impl<S> FromRequestParts<S> for MediaCaller
where
    AppState: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, ApiError> {
        let Some(link) = media_link_in(parts.uri.query())?.map(str::to_owned) else {
            // Reading media is never rate limited (SRV-026), so this skips `Signed`'s counting.
            let principal = bearer_principal(parts, &AppState::from_ref(state)).await?;
            return Ok(Self {
                principal,
                link: None,
            });
        };
        let app = AppState::from_ref(state);
        // What the link must name comes from the route's own parameters, as the handler reads them.
        let Path(params) = Path::<HashMap<String, String>>::from_request_parts(parts, state)
            .await
            .map_err(|_| AuthError::TokenInvalid)?;
        // Only a session's routes take a link. Direct play's file is one of them (SRV-290).
        let Some(id) = params.get("session_id") else {
            return Err(AuthError::TokenInvalid.into());
        };
        let device_id =
            app.auth
                .media_links()
                .verify(&link, MediaTarget::Session, id, mp_db::now_ms())?;
        let principal = app.auth.principal_for_device(&device_id).await?;
        Ok(Self {
            principal,
            link: Some(link),
        })
    }
}

/// The query parameter that carries an event channel ticket (SRV-022).
pub(crate) const EVENT_TICKET_PARAMETER: &str = "ticket";

/// Who is opening the event channel: a one-time ticket in `?ticket=`, or a bearer token (SRV-022).
///
/// A ticket names a device, which is looked up afresh, as for a media link. When a request has a ticket,
/// the ticket is all that counts. It's only read on `GET /api/v1/events`. See [`crate::events`].
pub(crate) struct EventCaller(pub Principal);

impl<S> FromRequestParts<S> for EventCaller
where
    AppState: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, ApiError> {
        let mut found = None;
        for pair in parts.uri.query().unwrap_or("").split('&') {
            let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
            if name == EVENT_TICKET_PARAMETER {
                if found.is_some() || value.is_empty() {
                    return Err(AuthError::TokenInvalid.into());
                }
                found = Some(value.to_owned());
            }
        }
        let Some(ticket) = found else {
            let Signed(principal) = Signed::from_request_parts(parts, state).await?;
            return Ok(Self(principal));
        };
        let app = AppState::from_ref(state);
        let device_id = app.events.tickets.redeem(&ticket, mp_db::now_ms())?;
        Ok(Self(app.auth.principal_for_device(&device_id).await?))
    }
}

/// A permission a handler can demand in its arguments.
pub(crate) trait Needed {
    const PERMISSION: Permission;
}

macro_rules! needs {
    ($($name:ident),+ $(,)?) => {
        $(
            pub(crate) struct $name;
            impl Needed for $name {
                const PERMISSION: Permission = Permission::$name;
            }
        )+
    };
}

needs!(
    ManageUsers,
    ManageServer,
    ManageLibraries,
    ViewJobs,
    ViewAudit,
    ScanLibraries,
    ManageScopedTokens,
    ChangeOwnPassword,
    ManageOwnPasskeys,
    UseOwnSession,
);

/// A signed-in caller who has passed this permission check.
pub(crate) struct Need<P>(pub Principal, pub PhantomData<P>);

impl<S, P> FromRequestParts<S> for Need<P>
where
    AppState: FromRef<S>,
    S: Send + Sync,
    P: Needed,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, ApiError> {
        let Signed(principal) = Signed::from_request_parts(parts, state).await?;
        principal.require(P::PERMISSION)?;
        Ok(Self(principal, PhantomData))
    }
}

/// The address the request came from: the socket's peer, or the client a trusted proxy names
/// ([`crate::rate_limit::client_ip`], SRV-026). `unknown` when there's no socket, as in tests.
pub(crate) struct ClientAddress(pub String);

impl<S: Send + Sync> FromRequestParts<S> for ClientAddress {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        Ok(client_address(parts))
    }
}

fn client_address(parts: &Parts) -> ClientAddress {
    if let Some(ClientAddr(address)) = parts.extensions.get::<ClientAddr>() {
        return ClientAddress(address.clone());
    }
    ClientAddress(
        parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map_or_else(|| "unknown".to_string(), |info| info.0.ip().to_string()),
    )
}

/// First-run state (threat model SET-1). Until an owner exists, only setup is open, and setup needs
/// a one-time code that only someone with access to the server's data folder can read.
pub struct SetupGate {
    has_owner: AtomicBool,
    code_hash: Mutex<Option<[u8; 32]>>,
    code_file: Option<std::path::PathBuf>,
}

impl SetupGate {
    /// For a server that already has an owner.
    pub fn done() -> Self {
        Self {
            has_owner: AtomicBool::new(true),
            code_hash: Mutex::new(None),
            code_file: None,
        }
    }

    /// For a server with no owner, waiting for this code. The file goes when setup finishes.
    pub fn waiting_for(code: &str, code_file: Option<std::path::PathBuf>) -> Self {
        Self {
            has_owner: AtomicBool::new(false),
            code_hash: Mutex::new(Some(Sha256::digest(code.as_bytes()).into())),
            code_file,
        }
    }

    /// Whether an owner exists yet.
    pub fn has_owner(&self) -> bool {
        self.has_owner.load(Ordering::SeqCst)
    }

    /// Checks a setup code. Comparing hashes stops a timing difference revealing it letter by letter.
    pub(crate) fn accepts(&self, presented: &str) -> bool {
        let hash: [u8; 32] = Sha256::digest(presented.as_bytes()).into();
        self.code_hash
            .lock()
            .map(|code| code.as_ref() == Some(&hash))
            .unwrap_or(false)
    }

    /// Closes setup for good.
    pub(crate) fn finish(&self) {
        self.has_owner.store(true, Ordering::SeqCst);
        if let Ok(mut code) = self.code_hash.lock() {
            *code = None;
        }
        if let Some(path) = &self.code_file {
            let _ = std::fs::remove_file(path);
        }
    }
}
