//! The shared error catalogue (CORE-080).
//!
//! Every error a surface can be shown has one entry here: a stable code, how serious it is,
//! whether trying again can help, and the one next step the person can take (core/01
//! section 8.1). The words for each code belong to design (CORE-081), so the catalogue holds
//! no user-facing text.
//!
//! Codes come from five places, named by [`Source`]:
//! - the core itself, such as a bad server address;
//! - the API client, when no usable answer came back from the server;
//! - a server problem document's `code`, or a rejected field's `errors[].code`;
//! - a background job's `error_code`, which only admins see;
//! - a server advice code, which tells a screen what to say.
//!
//! The `server_drift` test reads the server's OpenAPI document and its source, and fails when
//! the server can send a code this list doesn't have. Playback reason codes are not here:
//! they are `core_decision::ReasonCode`, which has its own severities.
//!
//! The list is written once, in [`error_catalogue!`], and every other form is expanded from
//! it: the Rust [`ErrorCode`] here, and the `ErrorCode` the bindings carry to Swift, Kotlin
//! and TypeScript. They can't list different codes.

use std::fmt;

/// How serious an error is (core/01 section 8.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    /// Nothing for the person to do. The core usually handles it, such as waiting for a
    /// pairing approval.
    Info,
    /// Something to fix or note, and the screen carries on, such as a field to correct.
    Warn,
    /// What the person asked for can't happen. A [`FixAction`] is always given.
    Blocking,
}

/// Who an error is meant for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Audience {
    Everyone,
    /// Server settings, library folders and background jobs. Only admins see these.
    Admin,
}

/// Where a code comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Source {
    /// The core made it, without asking the server.
    Core,
    /// The API client made it, because no usable answer came back.
    Client,
    /// A problem document's `code`, or a rejected field's `errors[].code`.
    ServerProblem,
    /// A background job's `error_code`.
    ServerJob,
    /// An advice code: what a screen should tell the person.
    ServerAdvice,
}

impl Source {
    /// Did the server send this code?
    pub fn from_server(self) -> bool {
        matches!(
            self,
            Source::ServerProblem | Source::ServerJob | Source::ServerAdvice
        )
    }
}

/// The fix actions, written once. Expands to `$callback! { variants }`, so the bindings
/// can declare the same list.
#[macro_export]
macro_rules! fix_actions {
    ($callback:ident) => {
        $callback! {
            /// Try the same thing again now.
            Retry,
            /// Try again after a wait. The server's `Retry-After` says how long, when it sent one.
            WaitAndRetry,
            /// Check the server address that was typed.
            CheckAddress,
            /// Check that the server is on and reachable from this device.
            CheckServer,
            /// Restart the app.
            Restart,
            /// Update the app, because it and the server don't understand each other.
            UpdateApp,
            /// Sign in again.
            SignIn,
            /// Refresh the sign-in. The core does this itself, without asking.
            RefreshSignIn,
            /// Enter the password again before a sensitive change.
            ConfirmPassword,
            /// Correct the field the error names.
            FixInput,
            /// Go back and pick again: what was asked for is no longer there.
            GoBack,
            /// Scan the library again.
            RescanLibrary,
            /// Start pairing again to get a new code.
            GetNewCode,
            /// Finish setting up the server.
            FinishSetup,
            /// Stop another film playing on this profile.
            StopAnotherStream,
            /// Ask the server's owner or an admin.
            AskAdmin,
            /// For admins: the server's log has the details.
            CheckServerLog,
        }
    };
}

macro_rules! declare_fix_actions {
    ($($(#[$meta:meta])* $name:ident,)*) => {
        /// The one next step for an error (core/01 section 8.1).
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum FixAction { $($(#[$meta])* $name,)* }

        impl FixAction {
            pub const ALL: &'static [FixAction] = &[$(FixAction::$name,)*];
        }
    };
}

fix_actions!(declare_fix_actions);

impl FixAction {
    /// The name the server uses in a problem document's `fix`, when it has one.
    pub fn server_name(self) -> Option<&'static str> {
        match self {
            FixAction::SignIn => Some("sign_in"),
            FixAction::RefreshSignIn => Some("refresh"),
            FixAction::ConfirmPassword => Some("confirm_password"),
            _ => None,
        }
    }

    /// Reads a problem document's `fix`. `None` for a name this core doesn't know.
    pub fn from_server_name(name: &str) -> Option<FixAction> {
        FixAction::ALL
            .iter()
            .copied()
            .find(|f| f.server_name() == Some(name))
    }
}

/// The catalogue, written once. Each row is:
///
/// `Variant = "AREA.NAME", Source, Severity, retryable, FixAction or None, Audience;`
///
/// Expands to `$callback! { rows }`, so the bindings can declare the same codes. The variant
/// name is the code in CamelCase, without the `CORE.` area for the core's own codes.
///
/// `retryable` is what the server sets for its codes. For a problem document, the server's
/// own `retryable` wins over this one.
#[macro_export]
macro_rules! error_catalogue {
    ($callback:ident) => {
        $callback! {
            // Made by the core.
            BadServerAddress = "CORE.BAD_SERVER_ADDRESS", Core, Warn, false, CheckAddress, Everyone;
            StoreFailed = "CORE.STORE_FAILED", Core, Blocking, true, Restart, Everyone;
            BadRequest = "CORE.BAD_REQUEST", Core, Blocking, false, Restart, Everyone;

            // Made by the API client, one for each kind of `ApiError` with no server code.
            NetServerUnreachable = "NET.SERVER_UNREACHABLE", Client, Blocking, true, CheckServer, Everyone;
            NetTimedOut = "NET.TIMED_OUT", Client, Blocking, true, Retry, Everyone;
            NetConnectionBroken = "NET.CONNECTION_BROKEN", Client, Blocking, true, Retry, Everyone;
            NetAddressUnsupported = "NET.ADDRESS_UNSUPPORTED", Client, Blocking, false, CheckAddress, Everyone;
            ApiUnreadableError = "API.UNREADABLE_ERROR", Client, Blocking, false, Retry, Everyone;
            ApiUnexpectedAnswer = "API.UNEXPECTED_ANSWER", Client, Blocking, false, UpdateApp, Everyone;
            /// A problem code this build doesn't know, such as one from a newer server.
            ApiUnknownProblem = "API.UNKNOWN_PROBLEM", Client, Blocking, false, Retry, Everyone;
            ApiNotSignedIn = "API.NOT_SIGNED_IN", Client, Blocking, false, SignIn, Everyone;
            ApiBadInput = "API.BAD_INPUT", Client, Blocking, false, Restart, Everyone;

            // Server problem codes: signing in.
            AuthBadCredentials = "AUTH.BAD_CREDENTIALS", ServerProblem, Warn, false, FixInput, Everyone;
            AuthLocked = "AUTH.LOCKED", ServerProblem, Blocking, true, WaitAndRetry, Everyone;
            AuthTokenInvalid = "AUTH.TOKEN_INVALID", ServerProblem, Blocking, false, SignIn, Everyone;
            AuthTokenExpired = "AUTH.TOKEN_EXPIRED", ServerProblem, Info, false, RefreshSignIn, Everyone;
            AuthTokenRevoked = "AUTH.TOKEN_REVOKED", ServerProblem, Blocking, false, SignIn, Everyone;
            AuthForbidden = "AUTH.FORBIDDEN", ServerProblem, Blocking, false, AskAdmin, Everyone;
            /// The browser's refresh cookie was asked for or sent without passing the same-origin checks (WEB-105).
            AuthCookieRefused = "AUTH.COOKIE_REFUSED", ServerProblem, Blocking, false, Restart, Everyone;
            AuthFreshCheckRequired = "AUTH.FRESH_CHECK_REQUIRED", ServerProblem, Warn, false, ConfirmPassword, Everyone;
            AuthPasswordTooShort = "AUTH.PASSWORD_TOO_SHORT", ServerProblem, Warn, false, FixInput, Everyone;
            AuthPasswordIsUsername = "AUTH.PASSWORD_IS_USERNAME", ServerProblem, Warn, false, FixInput, Everyone;

            // Setup, users and profiles.
            SetupRequired = "SETUP.REQUIRED", ServerProblem, Blocking, false, FinishSetup, Everyone;
            SetupCodeWrong = "SETUP.CODE_WRONG", ServerProblem, Warn, false, FixInput, Admin;
            SetupAlreadyDone = "SETUP.ALREADY_DONE", ServerProblem, Blocking, false, SignIn, Admin;
            UserUsernameTaken = "USER.USERNAME_TAKEN", ServerProblem, Warn, false, FixInput, Admin;
            UserNotFound = "USER.NOT_FOUND", ServerProblem, Warn, false, FixInput, Admin;
            UserRoleNeedsDifferentSignIn = "USER.ROLE_NEEDS_DIFFERENT_SIGN_IN", ServerProblem, Warn, false, FixInput, Admin;
            PolicyChildNeedsNamedLibraries = "POLICY.CHILD_NEEDS_NAMED_LIBRARIES", ServerProblem, Warn, false, FixInput, Admin;

            // Pairing a device with a code.
            DeviceAuthorizationPending = "DEVICE.AUTHORIZATION_PENDING", ServerProblem, Info, true, WaitAndRetry, Everyone;
            DeviceSlowDown = "DEVICE.SLOW_DOWN", ServerProblem, Info, true, WaitAndRetry, Everyone;
            DeviceCodeExpired = "DEVICE.CODE_EXPIRED", ServerProblem, Blocking, false, GetNewCode, Everyone;
            DeviceAccessDenied = "DEVICE.ACCESS_DENIED", ServerProblem, Blocking, false, AskAdmin, Everyone;
            DeviceTooManyPending = "DEVICE.TOO_MANY_PENDING", ServerProblem, Blocking, true, WaitAndRetry, Everyone;

            // The request itself.
            RequestNotFound = "REQUEST.NOT_FOUND", ServerProblem, Blocking, false, GoBack, Everyone;
            RequestMethodNotAllowed = "REQUEST.METHOD_NOT_ALLOWED", ServerProblem, Blocking, false, UpdateApp, Everyone;
            RequestHostNotAllowed = "REQUEST.HOST_NOT_ALLOWED", ServerProblem, Blocking, false, CheckAddress, Everyone;
            RequestInvalid = "REQUEST.INVALID", ServerProblem, Warn, false, FixInput, Everyone;
            RequestInvalidBody = "REQUEST.INVALID_BODY", ServerProblem, Blocking, false, UpdateApp, Everyone;
            RequestInvalidQuery = "REQUEST.INVALID_QUERY", ServerProblem, Blocking, false, UpdateApp, Everyone;
            RequestTooLarge = "REQUEST.TOO_LARGE", ServerProblem, Blocking, false, UpdateApp, Everyone;
            RequestMissing = "REQUEST.MISSING", ServerProblem, Warn, false, FixInput, Everyone;
            RequestOutOfRange = "REQUEST.OUT_OF_RANGE", ServerProblem, Warn, false, FixInput, Everyone;
            RequestNotAllowed = "REQUEST.NOT_ALLOWED", ServerProblem, Warn, false, FixInput, Everyone;
            PageCursorInvalid = "PAGE.CURSOR_INVALID", ServerProblem, Warn, false, Retry, Everyone;
            ServerInternal = "SERVER.INTERNAL", ServerProblem, Blocking, true, Retry, Everyone;

            // Libraries and jobs.
            LibraryNotFound = "LIBRARY.NOT_FOUND", ServerProblem, Blocking, false, GoBack, Everyone;
            LibraryFolderNotAbsolute = "LIBRARY.FOLDER_NOT_ABSOLUTE", ServerProblem, Warn, false, FixInput, Admin;
            LibraryFolderUnreadable = "LIBRARY.FOLDER_UNREADABLE", ServerProblem, Warn, false, FixInput, Admin;
            LibraryNotAFolder = "LIBRARY.NOT_A_FOLDER", ServerProblem, Warn, false, FixInput, Admin;
            LibraryFolderNotUnicode = "LIBRARY.FOLDER_NOT_UNICODE", ServerProblem, Warn, false, FixInput, Admin;
            LibraryFolderInUse = "LIBRARY.FOLDER_IN_USE", ServerProblem, Warn, false, FixInput, Admin;
            ItemNotFound = "ITEM.NOT_FOUND", ServerProblem, Blocking, false, GoBack, Everyone;
            JobNotFound = "JOB.NOT_FOUND", ServerProblem, Blocking, false, GoBack, Admin;

            // Playback.
            PlaybackFileNotFound = "PLAYBACK.FILE_NOT_FOUND", ServerProblem, Blocking, false, GoBack, Everyone;
            PlaybackFileMissing = "PLAYBACK.FILE_MISSING", ServerProblem, Blocking, false, RescanLibrary, Everyone;
            PlaybackFileUnreadable = "PLAYBACK.FILE_UNREADABLE", ServerProblem, Blocking, false, AskAdmin, Everyone;
            PlaybackFileChanged = "PLAYBACK.FILE_CHANGED", ServerProblem, Blocking, false, RescanLibrary, Everyone;
            PlaybackStartFailed = "PLAYBACK.START_FAILED", ServerProblem, Blocking, false, Retry, Everyone;
            PlaybackTooManyStreams = "PLAYBACK.TOO_MANY_STREAMS", ServerProblem, Blocking, true, StopAnotherStream, Everyone;
            PlaybackServerBusy = "PLAYBACK.SERVER_BUSY", ServerProblem, Blocking, true, WaitAndRetry, Everyone;
            PlaybackCapsVersionUnknown = "PLAYBACK.CAPS_VERSION_UNKNOWN", ServerProblem, Blocking, false, UpdateApp, Everyone;
            PlaybackStillTesting = "PLAYBACK.STILL_TESTING", ServerProblem, Info, true, WaitAndRetry, Everyone;
            PlaybackFileSlow = "PLAYBACK.FILE_SLOW", ServerProblem, Warn, true, WaitAndRetry, Everyone;
            PlaybackFactsUnavailable = "PLAYBACK.FACTS_UNAVAILABLE", ServerProblem, Blocking, true, AskAdmin, Everyone;
            PlaybackSessionNotFound = "PLAYBACK.SESSION_NOT_FOUND", ServerProblem, Blocking, false, Retry, Everyone;

            // Watch-state sync.
            SyncWrongProfile = "SYNC.WRONG_PROFILE", ServerProblem, Blocking, false, SignIn, Everyone;
            SyncWrongDevice = "SYNC.WRONG_DEVICE", ServerProblem, Blocking, false, SignIn, Everyone;
            SyncEventInvalid = "SYNC.EVENT_INVALID", ServerProblem, Warn, false, UpdateApp, Everyone;

            // Server settings. `CONFIG.INVALID` is the problem; the rest name each setting at fault.
            ConfigInvalid = "CONFIG.INVALID", ServerProblem, Warn, false, FixInput, Admin;
            ConfigInvalidValue = "CONFIG.INVALID_VALUE", ServerProblem, Warn, false, FixInput, Admin;
            ConfigOutOfRange = "CONFIG.OUT_OF_RANGE", ServerProblem, Warn, false, FixInput, Admin;
            ConfigWrongType = "CONFIG.WRONG_TYPE", ServerProblem, Warn, false, FixInput, Admin;
            ConfigUnknownSetting = "CONFIG.UNKNOWN_SETTING", ServerProblem, Warn, false, FixInput, Admin;
            ConfigNotEditable = "CONFIG.NOT_EDITABLE", ServerProblem, Warn, false, FixInput, Admin;
            ConfigSetByEnvironment = "CONFIG.SET_BY_ENVIRONMENT", ServerProblem, Warn, false, FixInput, Admin;
            ConfigNotLoopback = "CONFIG.NOT_LOOPBACK", ServerProblem, Warn, false, FixInput, Admin;
            ConfigFileNotFound = "CONFIG.FILE_NOT_FOUND", ServerProblem, Warn, false, FixInput, Admin;
            ConfigFileUnreadable = "CONFIG.FILE_UNREADABLE", ServerProblem, Warn, false, FixInput, Admin;

            // Background jobs, seen in a job's `error_code`.
            JobCrashed = "JOB.CRASHED", ServerJob, Warn, true, CheckServerLog, Admin;
            JobPanicked = "JOB.PANICKED", ServerJob, Warn, false, CheckServerLog, Admin;
            JobUnknownKind = "JOB.UNKNOWN_KIND", ServerJob, Warn, false, CheckServerLog, Admin;
            ScanBadPayload = "SCAN.BAD_PAYLOAD", ServerJob, Warn, false, CheckServerLog, Admin;
            ScanProbeNotConfigured = "SCAN.PROBE_NOT_CONFIGURED", ServerJob, Warn, false, CheckServerLog, Admin;
            ScanProbeUnavailable = "SCAN.PROBE_UNAVAILABLE", ServerJob, Warn, true, CheckServerLog, Admin;
            ScanDatabaseError = "SCAN.DATABASE_ERROR", ServerJob, Warn, true, CheckServerLog, Admin;
            AuthCleanupFailed = "AUTH.CLEANUP_FAILED", ServerJob, Warn, true, CheckServerLog, Admin;
            SyncCompactFailed = "SYNC.COMPACT_FAILED", ServerJob, Warn, true, CheckServerLog, Admin;

            // Advice: what a screen should say.
            /// Only approve a device you can see in front of you (threat model TOK-5).
            DeviceOnlyApproveWhatYouCanSee = "DEVICE.ONLY_APPROVE_WHAT_YOU_CAN_SEE", ServerAdvice, Info, false, None, Everyone;
        }
    };
}

macro_rules! fix_of {
    (None) => {
        None
    };
    ($fix:ident) => {
        Some(FixAction::$fix)
    };
}

macro_rules! declare_catalogue {
    ($(
        $(#[$meta:meta])*
        $name:ident = $id:literal, $source:ident, $severity:ident, $retryable:literal, $fix:ident, $audience:ident;
    )*) => {
        /// Every error code. The string form, [`ErrorCode::id`], is the stable one.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum ErrorCode { $($(#[$meta])* $name,)* }

        /// The whole catalogue, in the order it's written.
        pub const CATALOGUE: &[Entry] = &[$(Entry {
            code: ErrorCode::$name,
            id: $id,
            source: Source::$source,
            severity: Severity::$severity,
            retryable: $retryable,
            fix: fix_of!($fix),
            audience: Audience::$audience,
        },)*];
    };
}

error_catalogue!(declare_catalogue);

/// One catalogue entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    pub code: ErrorCode,
    /// The stable code, such as `AUTH.TOKEN_REVOKED`.
    pub id: &'static str,
    pub source: Source,
    pub severity: Severity,
    /// Whether trying again can help. A server problem's own `retryable` wins over this.
    pub retryable: bool,
    /// Always set when `severity` is [`Severity::Blocking`].
    pub fix: Option<FixAction>,
    pub audience: Audience,
}

impl ErrorCode {
    /// This code's entry.
    pub fn entry(self) -> &'static Entry {
        // The catalogue is written in the enum's order, so the index is the discriminant.
        &CATALOGUE[self as usize]
    }

    /// The stable string form, such as `AUTH.TOKEN_REVOKED`.
    pub fn id(self) -> &'static str {
        self.entry().id
    }

    /// Reads a code's string form. `None` for a code this build doesn't know.
    pub fn from_id(id: &str) -> Option<ErrorCode> {
        CATALOGUE.iter().find(|e| e.id == id).map(|e| e.code)
    }

    /// Reads a code the server sent. Anything unknown, or a code only the core makes, becomes
    /// [`ErrorCode::ApiUnknownProblem`], so a surface always has an entry to show.
    pub fn from_server(id: &str) -> ErrorCode {
        ErrorCode::from_id(id)
            .filter(|c| c.entry().source.from_server())
            .unwrap_or(ErrorCode::ApiUnknownProblem)
    }
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.id())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn camel(id: &str) -> String {
        id.split(['.', '_'])
            .map(|word| {
                let mut chars = word.chars();
                let first = chars.next().unwrap();
                first.to_string() + &chars.as_str().to_lowercase()
            })
            .collect()
    }

    #[test]
    fn entries_line_up_with_the_enum() {
        for (i, entry) in CATALOGUE.iter().enumerate() {
            assert_eq!(entry.code as usize, i, "{}", entry.id);
            assert_eq!(entry.code.entry(), entry);
            assert_eq!(ErrorCode::from_id(entry.id), Some(entry.code));
        }
    }

    #[test]
    fn codes_are_unique_and_well_formed() {
        let mut seen = BTreeSet::new();
        for entry in CATALOGUE {
            assert!(seen.insert(entry.id), "{} is listed twice", entry.id);
            let (area, name) = entry.id.split_once('.').expect("AREA.NAME");
            let upper = |s: &str| {
                !s.is_empty()
                    && s.starts_with(|c: char| c.is_ascii_uppercase())
                    && s.chars()
                        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
            };
            assert!(upper(area) && upper(name), "{}", entry.id);
        }
    }

    #[test]
    fn variant_names_follow_the_code() {
        for entry in CATALOGUE {
            let expected = match entry.source {
                Source::Core => camel(entry.id.strip_prefix("CORE.").expect("core codes")),
                _ => camel(entry.id),
            };
            assert_eq!(format!("{:?}", entry.code), expected, "{}", entry.id);
        }
    }

    #[test]
    fn every_blocking_error_says_what_to_do() {
        // core/01 section 8.1: `fix` is required for every Blocking error.
        for entry in CATALOGUE {
            if entry.severity == Severity::Blocking {
                assert!(entry.fix.is_some(), "{} is blocking with no fix", entry.id);
            }
        }
    }

    #[test]
    fn the_server_never_uses_the_cores_own_areas() {
        // So a server code can't be mistaken for one the core made.
        for entry in CATALOGUE {
            let area = entry.id.split('.').next().unwrap();
            let own = matches!(area, "CORE" | "NET" | "API");
            assert_eq!(own, !entry.source.from_server(), "{}", entry.id);
        }
    }

    #[test]
    fn server_codes_read_back_and_unknown_ones_fall_back() {
        assert_eq!(
            ErrorCode::from_server("AUTH.TOKEN_REVOKED"),
            ErrorCode::AuthTokenRevoked
        );
        assert_eq!(
            ErrorCode::from_server("AUTH.FROM_THE_FUTURE"),
            ErrorCode::ApiUnknownProblem
        );
        // A server can't claim one of the core's own codes.
        assert_eq!(
            ErrorCode::from_server("CORE.STORE_FAILED"),
            ErrorCode::ApiUnknownProblem
        );
        assert_eq!(
            ErrorCode::AuthTokenRevoked.to_string(),
            "AUTH.TOKEN_REVOKED"
        );
    }

    #[test]
    fn server_fix_names_round_trip() {
        let named: Vec<_> = FixAction::ALL
            .iter()
            .filter_map(|f| f.server_name().map(|n| (n, *f)))
            .collect();
        assert_eq!(named.len(), 3);
        for (name, fix) in named {
            assert_eq!(FixAction::from_server_name(name), Some(fix));
        }
        assert_eq!(FixAction::from_server_name("dance"), None);
    }
}
