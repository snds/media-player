//! Who is asking: bearer tokens to principals, and permission checks a handler declares in its
//! arguments. Sign-in itself is in `mp-auth`.
//!
//! A handler that takes [`Need`] can't run for a caller without that permission. The permission
//! matrix is `mp_auth::policy`. Tokens are only ever read from the `Authorization` header, never
//! from a URL (`engineering/core/04` section 3.2). The address used for throttling is the socket's
//! peer: forwarded headers are never read (threat model RA-7).

use std::marker::PhantomData;
use std::net::SocketAddr;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use axum::extract::{ConnectInfo, FromRef, FromRequestParts};
use axum::http::request::Parts;
use axum::http::{StatusCode, header};
use mp_auth::policy::{Permission, Principal};
use mp_auth::{AuthError, DeviceCodeProblem};
use sha2::{Digest, Sha256};

use crate::AppState;
use crate::problem::ApiError;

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
            AuthError::Forbidden => ApiError::new(
                StatusCode::FORBIDDEN,
                "AUTH.FORBIDDEN",
                "This account can't do that.",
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
        let token = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|h| h.to_str().ok())
            .and_then(|h| h.split_once(' '))
            .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
            .map(|(_, token)| token)
            .ok_or(AuthError::TokenInvalid)?;
        Ok(Self(state.auth.authenticate(token).await?))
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
    ChangeOwnPassword,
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

/// The address the request's socket came from. `unknown` when there's no socket, as in tests.
pub(crate) struct ClientAddress(pub String);

impl<S: Send + Sync> FromRequestParts<S> for ClientAddress {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        Ok(Self(
            parts
                .extensions
                .get::<ConnectInfo<SocketAddr>>()
                .map_or_else(|| "unknown".to_string(), |info| info.0.ip().to_string()),
        ))
    }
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
