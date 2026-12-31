//! Accounts, roles, passwords, passkeys, tokens and device pairing (SRV-030, SRV-031, SRV-032,
//! SRV-033, SRV-035, SRV-036). OIDC comes later. The threat model is `engineering/server-threat-model.md`.
//!
//! - [`address_group`]: which addresses count as one caller for limits and lockouts (SRV-262).
//! - [`policy`]: the one place that says who may do what.
//! - [`secret`]: password hashes, opaque tokens and pairing codes.
//! - [`media_links`]: signed media links for players that can't send a header (SRV-223).
//! - [`time_windows`]: when a profile may be used, in the server's time zone (SRV-037).
//! - Scoped tokens for scripts, tools and plugins (SRV-221): [`TokenScope`] and `scoped_tokens`.
//! - [`passkeys`]: WebAuthn registration and sign-in, and where they can work (SRV-031).
//! - [`Auth`]: the operations, which the HTTP API calls and which check the policy themselves.

mod address;
mod cleanup;
mod device_flow;
pub mod media_links;
pub mod passkeys;
mod pins;
pub mod policy;
mod scoped_tokens;
pub mod secret;
mod service;
pub mod time_windows;
mod users;

pub use address::address_group;
pub use cleanup::{CLEANUP_JOB_KIND, CleanupJobHandler};
pub use device_flow::{
    DeviceCodeLookup, MAX_QUEUED_PER_ADDRESS, MAX_QUEUED_REQUESTS, PollOutcome, QueueChange,
    QueuedRequest, StartedDeviceCode, StartedLanRequest,
};
pub use media_links::{
    MEDIA_LINK_LIFE_MS, MEDIA_LINK_PARAMETER, MEDIA_LINK_PREFIX, MediaLinkKeys, MediaTarget,
};
pub use passkeys::{
    PasskeyInfo, PasskeySignIn, PasskeysUnavailable, RelyingParty, StartedCeremony,
};
pub use pins::{MAX_PIN_DIGITS, MIN_PIN_DIGITS};
pub use policy::{
    DeviceScope, LibraryScope, Limits, Permission, Principal, ProfileScope, Role, TokenScope,
    TokenScopes,
};
pub use scoped_tokens::{
    IssuedScopedToken, SCOPED_TOKEN_DEFAULT_DAYS, SCOPED_TOKEN_MAX_DAYS, ScopedTokenRequest,
};
pub use service::{
    ACCESS_TOKEN_LIFE_SECS, Auth, DeviceInfo, FRESH_CHECK_LIFE_MS, IssuedTokens,
    REFRESH_TOKEN_LIFE_SECS, SetupRequest,
};
pub use time_windows::{ServerZone, TimeWindow};
pub use users::{NewUserRequest, SettingsAccess, SettingsTarget, UserChange};

use mp_db::DbError;

/// Why an operation was refused. The API crate turns each into a problem document.
#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    /// Wrong username or password. Deliberately doesn't say which.
    #[error("wrong username or password")]
    BadCredentials,
    /// Too many failures. Try again after this many seconds.
    #[error("too many attempts")]
    Locked {
        /// Seconds to wait.
        retry_after_secs: u64,
    },
    /// No token, or one this server never issued.
    #[error("not signed in")]
    TokenInvalid,
    /// A real token past its expiry.
    #[error("token expired")]
    TokenExpired,
    /// The device was revoked or the account disabled.
    #[error("token revoked")]
    TokenRevoked,
    /// A refresh token came back after being used. The device is now revoked (threat model TOK-3).
    #[error("refresh token reused")]
    RefreshReused,
    /// A scoped token that was revoked, or whose account was disabled (SRV-221).
    #[error("scoped token revoked")]
    ScopedTokenRevoked,
    /// A scoped token past its expiry. It can't be refreshed; a new one has to be made.
    #[error("scoped token expired")]
    ScopedTokenExpired,
    /// A scoped token used on a route none of its scopes opens (SRV-221).
    #[error("outside the token's scopes")]
    OutsideTokenScopes,
    /// Signed in, and allowed to know this exists, but not allowed to do it.
    #[error("not allowed")]
    Forbidden,
    /// A profile PIN was wrong or missing (SRV-037).
    #[error("wrong PIN")]
    WrongPin,
    /// The profile has time windows, and none of them holds now (SRV-037).
    #[error("outside the profile's time windows")]
    OutsideTimeWindow,
    /// This action needs a recent password check (threat model T-2).
    #[error("recent password check needed")]
    FreshCheckRequired,
    /// Doesn't exist, or the caller may not know that it exists.
    #[error("not found")]
    NotFound,
    /// The setup code was wrong.
    #[error("wrong setup code")]
    SetupCodeWrong,
    /// Setup has already been done.
    #[error("setup already done")]
    SetupDone,
    /// That username is taken.
    #[error("username taken")]
    UsernameTaken,
    /// A field was rejected.
    #[error("invalid field {field}")]
    Invalid {
        /// The field at fault.
        field: &'static str,
        /// The stable code.
        code: &'static str,
        /// Plain-language text.
        message: String,
    },
    /// Passkeys can't work with this server's settings (SRV-031).
    #[error("passkeys unavailable: {0:?}")]
    PasskeysUnavailable(PasskeysUnavailable),
    /// The passkey ceremony is unknown, used already, out of time, or was begun by someone else.
    #[error("passkey ceremony unknown")]
    PasskeyCeremonyUnknown,
    /// The browser's passkey answer didn't pass. `reason` is a short stable name, such as
    /// `origin_mismatch` or `signature_counter`, that holds no secret.
    #[error("passkey refused: {reason}")]
    PasskeyRejected {
        /// Why.
        reason: &'static str,
    },
    /// That would leave the account no way to sign in: no password and no other passkey.
    #[error("last sign-in method")]
    LastSignInMethod,
    /// A pairing poll came too soon, or is still waiting, or the code is finished.
    #[error("device code: {0:?}")]
    DeviceCode(DeviceCodeProblem),
    /// A database failure.
    #[error(transparent)]
    Db(#[from] DbError),
    /// Hashing or randomness failed.
    #[error("internal: {0}")]
    Internal(String),
}

/// How a device-code poll or use can fail, following RFC 8628 section 3.5.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceCodeProblem {
    /// Nobody has answered yet. Keep polling.
    AuthorizationPending,
    /// Polling too fast. Wait longer.
    SlowDown,
    /// Expired, used already, or never existed. Start again.
    Expired,
    /// The person said no.
    Denied,
    /// Too many codes are already waiting on this server.
    TooManyPending,
}
