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
///
/// Each action has a fixed number, which is also the number Swift and Kotlin send for it.
/// Follow the rule on [`error_catalogue!`]: add new actions at the end, one past the last
/// number, and never renumber or remove one.
#[macro_export]
macro_rules! fix_actions {
    ($callback:ident) => {
        $callback! {
            /// Try the same thing again now.
            Retry = 1,
            /// Try again after a wait. The server's `Retry-After` says how long, when it sent one.
            WaitAndRetry = 2,
            /// Check the server address that was typed.
            CheckAddress = 3,
            /// Check that the server is on and reachable from this device.
            CheckServer = 4,
            /// Restart the app.
            Restart = 5,
            /// Update the app, because it and the server don't understand each other.
            UpdateApp = 6,
            /// Sign in again.
            SignIn = 7,
            /// Refresh the sign-in. The core does this itself, without asking.
            RefreshSignIn = 8,
            /// Enter the password again before a sensitive change.
            ConfirmPassword = 9,
            /// Correct the field the error names.
            FixInput = 10,
            /// Go back and pick again: what was asked for is no longer there.
            GoBack = 11,
            /// Scan the library again.
            RescanLibrary = 12,
            /// Start pairing again to get a new code.
            GetNewCode = 13,
            /// Finish setting up the server.
            FinishSetup = 14,
            /// Stop another film playing on this profile.
            StopAnotherStream = 15,
            /// Ask the server's owner or an admin.
            AskAdmin = 16,
            /// For admins: the server's log has the details.
            CheckServerLog = 17,
        }
    };
}

macro_rules! declare_fix_actions {
    ($($(#[$meta:meta])* $name:ident = $num:literal,)*) => {
        /// The one next step for an error (core/01 section 8.1).
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        #[repr(u8)]
        pub enum FixAction { $($(#[$meta])* $name = $num,)* }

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
/// `Variant = number, "AREA.NAME", Source, Severity, retryable, FixAction or None, Audience;`
///
/// Expands to `$callback! { rows }`, so the bindings can declare the same codes. The variant
/// name is the code in CamelCase, without the `CORE.` area for the core's own codes.
///
/// **The numbers are append-only (core/01 section 8.2).** The number is the code's
/// discriminant here and in the bindings, and Swift and Kotlin carry it as the enum's raw
/// value. UniFFI sends an enum case across the boundary as its place in the list, counting
/// from 1, so the number must equal that place. A new code therefore goes at the very end,
/// numbered one past the last, with a comment naming its area, even when its area is
/// written further up. Never renumber, reorder or remove a row: that changes what an app
/// built against the old list reads, and needs a MAJOR `CORE_ABI` bump. The
/// `entries_line_up_with_the_enum` test and `core/scripts/abi-check.py` both check this.
/// The string form, such as `AUTH.TOKEN_REVOKED`, is what the server and TypeScript use,
/// and it never changes either.
///
/// `retryable` is what the server sets for its codes. For a problem document, the server's
/// own `retryable` wins over this one.
#[macro_export]
macro_rules! error_catalogue {
    ($callback:ident) => {
        $callback! {
            // Made by the core.
            BadServerAddress = 1, "CORE.BAD_SERVER_ADDRESS", Core, Warn, false, CheckAddress, Everyone;
            StoreFailed = 2, "CORE.STORE_FAILED", Core, Blocking, true, Restart, Everyone;
            BadRequest = 3, "CORE.BAD_REQUEST", Core, Blocking, false, Restart, Everyone;

            // Made by the API client, one for each kind of `ApiError` with no server code.
            NetServerUnreachable = 4, "NET.SERVER_UNREACHABLE", Client, Blocking, true, CheckServer, Everyone;
            NetTimedOut = 5, "NET.TIMED_OUT", Client, Blocking, true, Retry, Everyone;
            NetConnectionBroken = 6, "NET.CONNECTION_BROKEN", Client, Blocking, true, Retry, Everyone;
            NetAddressUnsupported = 7, "NET.ADDRESS_UNSUPPORTED", Client, Blocking, false, CheckAddress, Everyone;
            ApiUnreadableError = 8, "API.UNREADABLE_ERROR", Client, Blocking, false, Retry, Everyone;
            ApiUnexpectedAnswer = 9, "API.UNEXPECTED_ANSWER", Client, Blocking, false, UpdateApp, Everyone;
            /// A problem code this build doesn't know, such as one from a newer server.
            ApiUnknownProblem = 10, "API.UNKNOWN_PROBLEM", Client, Blocking, false, Retry, Everyone;
            ApiNotSignedIn = 11, "API.NOT_SIGNED_IN", Client, Blocking, false, SignIn, Everyone;
            ApiBadInput = 12, "API.BAD_INPUT", Client, Blocking, false, Restart, Everyone;

            // Server problem codes: signing in.
            AuthBadCredentials = 13, "AUTH.BAD_CREDENTIALS", ServerProblem, Warn, false, FixInput, Everyone;
            AuthLocked = 14, "AUTH.LOCKED", ServerProblem, Blocking, true, WaitAndRetry, Everyone;
            AuthTokenInvalid = 15, "AUTH.TOKEN_INVALID", ServerProblem, Blocking, false, SignIn, Everyone;
            AuthTokenExpired = 16, "AUTH.TOKEN_EXPIRED", ServerProblem, Info, false, RefreshSignIn, Everyone;
            AuthTokenRevoked = 17, "AUTH.TOKEN_REVOKED", ServerProblem, Blocking, false, SignIn, Everyone;
            AuthForbidden = 18, "AUTH.FORBIDDEN", ServerProblem, Blocking, false, AskAdmin, Everyone;
            /// The browser's refresh cookie was asked for or sent without passing the same-origin checks (WEB-105).
            AuthCookieRefused = 19, "AUTH.COOKIE_REFUSED", ServerProblem, Blocking, false, Restart, Everyone;
            AuthFreshCheckRequired = 20, "AUTH.FRESH_CHECK_REQUIRED", ServerProblem, Warn, false, ConfirmPassword, Everyone;
            AuthPasswordTooShort = 21, "AUTH.PASSWORD_TOO_SHORT", ServerProblem, Warn, false, FixInput, Everyone;
            AuthPasswordIsUsername = 22, "AUTH.PASSWORD_IS_USERNAME", ServerProblem, Warn, false, FixInput, Everyone;

            // Setup, users and profiles.
            SetupRequired = 23, "SETUP.REQUIRED", ServerProblem, Blocking, false, FinishSetup, Everyone;
            SetupCodeWrong = 24, "SETUP.CODE_WRONG", ServerProblem, Warn, false, FixInput, Admin;
            SetupAlreadyDone = 25, "SETUP.ALREADY_DONE", ServerProblem, Blocking, false, SignIn, Admin;
            UserUsernameTaken = 26, "USER.USERNAME_TAKEN", ServerProblem, Warn, false, FixInput, Admin;
            UserNotFound = 27, "USER.NOT_FOUND", ServerProblem, Warn, false, FixInput, Admin;
            UserRoleNeedsDifferentSignIn = 28, "USER.ROLE_NEEDS_DIFFERENT_SIGN_IN", ServerProblem, Warn, false, FixInput, Admin;
            PolicyChildNeedsNamedLibraries = 29, "POLICY.CHILD_NEEDS_NAMED_LIBRARIES", ServerProblem, Warn, false, FixInput, Admin;

            // Pairing a device with a code.
            DeviceAuthorizationPending = 30, "DEVICE.AUTHORIZATION_PENDING", ServerProblem, Info, true, WaitAndRetry, Everyone;
            DeviceSlowDown = 31, "DEVICE.SLOW_DOWN", ServerProblem, Info, true, WaitAndRetry, Everyone;
            DeviceCodeExpired = 32, "DEVICE.CODE_EXPIRED", ServerProblem, Blocking, false, GetNewCode, Everyone;
            DeviceAccessDenied = 33, "DEVICE.ACCESS_DENIED", ServerProblem, Blocking, false, AskAdmin, Everyone;
            DeviceTooManyPending = 34, "DEVICE.TOO_MANY_PENDING", ServerProblem, Blocking, true, WaitAndRetry, Everyone;

            // The request itself.
            RequestNotFound = 35, "REQUEST.NOT_FOUND", ServerProblem, Blocking, false, GoBack, Everyone;
            RequestMethodNotAllowed = 36, "REQUEST.METHOD_NOT_ALLOWED", ServerProblem, Blocking, false, UpdateApp, Everyone;
            RequestHostNotAllowed = 37, "REQUEST.HOST_NOT_ALLOWED", ServerProblem, Blocking, false, CheckAddress, Everyone;
            RequestInvalid = 38, "REQUEST.INVALID", ServerProblem, Warn, false, FixInput, Everyone;
            RequestInvalidBody = 39, "REQUEST.INVALID_BODY", ServerProblem, Blocking, false, UpdateApp, Everyone;
            RequestInvalidQuery = 40, "REQUEST.INVALID_QUERY", ServerProblem, Blocking, false, UpdateApp, Everyone;
            RequestTooLarge = 41, "REQUEST.TOO_LARGE", ServerProblem, Blocking, false, UpdateApp, Everyone;
            RequestMissing = 42, "REQUEST.MISSING", ServerProblem, Warn, false, FixInput, Everyone;
            RequestOutOfRange = 43, "REQUEST.OUT_OF_RANGE", ServerProblem, Warn, false, FixInput, Everyone;
            RequestNotAllowed = 44, "REQUEST.NOT_ALLOWED", ServerProblem, Warn, false, FixInput, Everyone;
            PageCursorInvalid = 45, "PAGE.CURSOR_INVALID", ServerProblem, Warn, false, Retry, Everyone;
            ServerInternal = 46, "SERVER.INTERNAL", ServerProblem, Blocking, true, Retry, Everyone;

            // Libraries and jobs.
            LibraryNotFound = 47, "LIBRARY.NOT_FOUND", ServerProblem, Blocking, false, GoBack, Everyone;
            LibraryFolderNotAbsolute = 48, "LIBRARY.FOLDER_NOT_ABSOLUTE", ServerProblem, Warn, false, FixInput, Admin;
            LibraryFolderUnreadable = 49, "LIBRARY.FOLDER_UNREADABLE", ServerProblem, Warn, false, FixInput, Admin;
            LibraryNotAFolder = 50, "LIBRARY.NOT_A_FOLDER", ServerProblem, Warn, false, FixInput, Admin;
            LibraryFolderNotUnicode = 51, "LIBRARY.FOLDER_NOT_UNICODE", ServerProblem, Warn, false, FixInput, Admin;
            LibraryFolderInUse = 52, "LIBRARY.FOLDER_IN_USE", ServerProblem, Warn, false, FixInput, Admin;
            ItemNotFound = 53, "ITEM.NOT_FOUND", ServerProblem, Blocking, false, GoBack, Everyone;
            JobNotFound = 54, "JOB.NOT_FOUND", ServerProblem, Blocking, false, GoBack, Admin;

            // Playback.
            PlaybackFileNotFound = 55, "PLAYBACK.FILE_NOT_FOUND", ServerProblem, Blocking, false, GoBack, Everyone;
            PlaybackFileMissing = 56, "PLAYBACK.FILE_MISSING", ServerProblem, Blocking, false, RescanLibrary, Everyone;
            PlaybackFileUnreadable = 57, "PLAYBACK.FILE_UNREADABLE", ServerProblem, Blocking, false, AskAdmin, Everyone;
            PlaybackFileChanged = 58, "PLAYBACK.FILE_CHANGED", ServerProblem, Blocking, false, RescanLibrary, Everyone;
            PlaybackStartFailed = 59, "PLAYBACK.START_FAILED", ServerProblem, Blocking, false, Retry, Everyone;
            PlaybackTooManyStreams = 60, "PLAYBACK.TOO_MANY_STREAMS", ServerProblem, Blocking, true, StopAnotherStream, Everyone;
            PlaybackServerBusy = 61, "PLAYBACK.SERVER_BUSY", ServerProblem, Blocking, true, WaitAndRetry, Everyone;
            PlaybackCapsVersionUnknown = 62, "PLAYBACK.CAPS_VERSION_UNKNOWN", ServerProblem, Blocking, false, UpdateApp, Everyone;
            PlaybackStillTesting = 63, "PLAYBACK.STILL_TESTING", ServerProblem, Info, true, WaitAndRetry, Everyone;
            PlaybackFileSlow = 64, "PLAYBACK.FILE_SLOW", ServerProblem, Warn, true, WaitAndRetry, Everyone;
            PlaybackFactsUnavailable = 65, "PLAYBACK.FACTS_UNAVAILABLE", ServerProblem, Blocking, true, AskAdmin, Everyone;
            PlaybackSessionNotFound = 66, "PLAYBACK.SESSION_NOT_FOUND", ServerProblem, Blocking, false, Retry, Everyone;

            // Watch-state sync.
            SyncWrongProfile = 67, "SYNC.WRONG_PROFILE", ServerProblem, Blocking, false, SignIn, Everyone;
            SyncWrongDevice = 68, "SYNC.WRONG_DEVICE", ServerProblem, Blocking, false, SignIn, Everyone;
            SyncEventInvalid = 69, "SYNC.EVENT_INVALID", ServerProblem, Warn, false, UpdateApp, Everyone;

            // Server settings. `CONFIG.INVALID` is the problem; the rest name each setting at fault.
            ConfigInvalid = 70, "CONFIG.INVALID", ServerProblem, Warn, false, FixInput, Admin;
            ConfigInvalidValue = 71, "CONFIG.INVALID_VALUE", ServerProblem, Warn, false, FixInput, Admin;
            ConfigOutOfRange = 72, "CONFIG.OUT_OF_RANGE", ServerProblem, Warn, false, FixInput, Admin;
            ConfigWrongType = 73, "CONFIG.WRONG_TYPE", ServerProblem, Warn, false, FixInput, Admin;
            ConfigUnknownSetting = 74, "CONFIG.UNKNOWN_SETTING", ServerProblem, Warn, false, FixInput, Admin;
            ConfigNotEditable = 75, "CONFIG.NOT_EDITABLE", ServerProblem, Warn, false, FixInput, Admin;
            ConfigSetByEnvironment = 76, "CONFIG.SET_BY_ENVIRONMENT", ServerProblem, Warn, false, FixInput, Admin;
            ConfigNotLoopback = 77, "CONFIG.NOT_LOOPBACK", ServerProblem, Warn, false, FixInput, Admin;
            ConfigFileNotFound = 78, "CONFIG.FILE_NOT_FOUND", ServerProblem, Warn, false, FixInput, Admin;
            ConfigFileUnreadable = 79, "CONFIG.FILE_UNREADABLE", ServerProblem, Warn, false, FixInput, Admin;

            // Background jobs, seen in a job's `error_code`.
            JobCrashed = 80, "JOB.CRASHED", ServerJob, Warn, true, CheckServerLog, Admin;
            JobPanicked = 81, "JOB.PANICKED", ServerJob, Warn, false, CheckServerLog, Admin;
            JobUnknownKind = 82, "JOB.UNKNOWN_KIND", ServerJob, Warn, false, CheckServerLog, Admin;
            ScanBadPayload = 83, "SCAN.BAD_PAYLOAD", ServerJob, Warn, false, CheckServerLog, Admin;
            ScanProbeNotConfigured = 84, "SCAN.PROBE_NOT_CONFIGURED", ServerJob, Warn, false, CheckServerLog, Admin;
            ScanProbeUnavailable = 85, "SCAN.PROBE_UNAVAILABLE", ServerJob, Warn, true, CheckServerLog, Admin;
            ScanDatabaseError = 86, "SCAN.DATABASE_ERROR", ServerJob, Warn, true, CheckServerLog, Admin;
            AuthCleanupFailed = 87, "AUTH.CLEANUP_FAILED", ServerJob, Warn, true, CheckServerLog, Admin;
            SyncCompactFailed = 88, "SYNC.COMPACT_FAILED", ServerJob, Warn, true, CheckServerLog, Admin;

            // Advice: what a screen should say.
            /// Only approve a device you can see in front of you (threat model TOK-5).
            DeviceOnlyApproveWhatYouCanSee = 89, "DEVICE.ONLY_APPROVE_WHAT_YOU_CAN_SEE", ServerAdvice, Info, false, None, Everyone;

            // Request area: a rate limit (SRV-026). Sent with `429` and `Retry-After`.
            RequestRateLimited = 90, "REQUEST.RATE_LIMITED", ServerProblem, Blocking, true, WaitAndRetry, Everyone;

            // Pairing from the local network (SRV-039). The admin queue won't take this device's
            // request: the server isn't announcing itself, or the device isn't on its local network.
            DeviceLanPairingUnavailable = 91, "DEVICE.LAN_PAIRING_UNAVAILABLE", ServerProblem, Blocking, false, GetNewCode, Everyone;

            // Made by the core (CORE-161). The sync state saved on this device couldn't be read,
            // so the core set it aside and started fresh. Unsent changes may be gone; the rest
            // comes back from the server on the next sync. Nothing for the person to do.
            StoreReset = 92, "CORE.STORE_RESET", Core, Warn, false, None, Everyone;

            // Made by the core (CORE-169). Sign-out was refused: changes on this device haven't
            // reached the server, and the last try to send them failed. The app offers trying
            // again, or signing out anyway, which loses them (`SignOut { forget_unsent: true }`).
            UnsentChanges = 93, "CORE.UNSENT_CHANGES", Core, Blocking, true, Retry, Everyone;

            // Made by the core (CORE-024). The server refused this device's refresh token: it was
            // signed out or revoked, or the sign-in ran out. The core has signed the device out
            // and deleted the refresh token from secure storage. The text names the server's code.
            SignInEnded = 94, "CORE.SIGN_IN_ENDED", Core, Blocking, false, SignIn, Everyone;

            // Policy (SRV-037). A child's profile is outside the time windows a grown-up set for it,
            // so its libraries, search, home and playback answer 403 with this. Sent from a `403`.
            PolicyOutsideTimeWindow = 95, "POLICY.OUTSIDE_TIME_WINDOW", ServerProblem, Blocking, false, AskAdmin, Everyone;

            // Made by the core (CORE-023). This build of the core can't sign in with a code: the
            // WebAssembly build has no threads to poll from and no network of its own. The app
            // signs in another way, or runs the code flow itself, and sends `SignedIn`.
            DeviceSignInUnavailable = 96, "CORE.DEVICE_SIGN_IN_UNAVAILABLE", Core, Blocking, false, UpdateApp, Everyone;

            // A profile's personal settings (SRV-294). The quality ceiling saved is above the
            // profile's own limit, which a grown-up or admin sets. Sent from a `400`.
            ProfileQualityAboveLimit = 97, "PROFILE.QUALITY_ABOVE_LIMIT", ServerProblem, Warn, false, FixInput, Everyone;

            // A profile's personal settings (SRV-294). A child on its own profile tried to change
            // more than how subtitles look; a grown-up sets the rest. Sent from a `403`.
            ProfileSettingLocked = 98, "PROFILE.SETTING_LOCKED", ServerProblem, Warn, false, AskAdmin, Everyone;

            // Remote control between a household's own devices (SRV-023). The session or device
            // a command named isn't there: it ended, was signed out, or isn't this account's.
            // Sent from a `404`.
            RemoteTargetGone = 99, "REMOTE.TARGET_GONE", ServerProblem, Blocking, false, GoBack, Everyone;
            // Remote control (SRV-023). The target is signed in but its app's event channel isn't
            // open, so no command can reach it now. Sent from a `409`.
            RemoteTargetNotListening = 100, "REMOTE.TARGET_NOT_LISTENING", ServerProblem, Blocking, true, Retry, Everyone;
            // Remote control (SRV-023). This device may not control that one: a child's profile,
            // or a TV with nobody signed in, controls only its own profile's. Sent from a `403`.
            RemoteNotAllowed = 101, "REMOTE.NOT_ALLOWED", ServerProblem, Blocking, false, GoBack, Everyone;
            // Remote control (SRV-023). The target's profile is outside its viewing hours, so it
            // can't be told to play. Sent from a `403`.
            RemoteTargetOutsideTimeWindow = 102, "REMOTE.TARGET_OUTSIDE_TIME_WINDOW", ServerProblem, Blocking, false, AskAdmin, Everyone;
            // Remote control (SRV-023). The target's profile can't reach the film, by library or
            // rating ceiling. Sent from a `403`.
            RemoteTargetCantPlay = 103, "REMOTE.TARGET_CANT_PLAY", ServerProblem, Blocking, false, GoBack, Everyone;
            // Remote control (SRV-023). The target didn't answer the command in time. Sent from
            // a `504`.
            RemoteNoAnswer = 104, "REMOTE.NO_ANSWER", ServerProblem, Blocking, true, Retry, Everyone;
            // Remote control (SRV-023). The target answered that it couldn't do it. Sent from a
            // `409`.
            RemoteCommandFailed = 105, "REMOTE.COMMAND_FAILED", ServerProblem, Warn, false, Retry, Everyone;
            // Remote control (SRV-023). An answer to a command nobody is waiting on from this
            // device: answered already, given up on, or another device's. Sent from a `404`.
            RemoteCommandNotFound = 106, "REMOTE.COMMAND_NOT_FOUND", ServerProblem, Info, false, None, Everyone;
            // Subtitles (SRV-100). The track is pictures (PGS, VobSub, DVB), which can't be turned
            // into WebVTT. The film plays on; the app offers another track. Sent from a `409`.
            SubtitleImageOnly = 107, "SUBTITLE.IMAGE_ONLY", ServerProblem, Warn, false, GoBack, Everyone;
            // Subtitles (SRV-100). The track couldn't be read, pulled out of the film or turned
            // into WebVTT. The film plays on; the app offers another track. Sent from a `409`.
            SubtitleUnreadable = 108, "SUBTITLE.UNREADABLE", ServerProblem, Warn, false, GoBack, Everyone;

            // Fix match (SRV-055). Moving these files would leave an item with watch history and
            // no files, which would hide the history. The problem's `params.profiles` says how
            // many profiles have it. The fix: move the other item's files here instead, or set
            // this item's title, year and IDs. Sent from a `409`.
            ItemMoveWouldHideWatchHistory = 109, "ITEM.MOVE_WOULD_HIDE_WATCH_HISTORY", ServerProblem, Warn, false, FixInput, Admin;
            // Fix match (SRV-055). A file named holds several episodes (`S01E03-E04`), and such a
            // file can't be split or moved yet. The fix: pick other files. Sent from a `409`.
            ItemFileHoldsSeveralEpisodes = 110, "ITEM.FILE_HOLDS_SEVERAL_EPISODES", ServerProblem, Warn, false, FixInput, Admin;
            // Fix match (SRV-055). A split named every one of the item's files, which would leave
            // it with none. The fix: leave at least one file, or set the item's title, year or IDs
            // instead. Sent from a `409`.
            ItemSplitLeavesNoFiles = 111, "ITEM.SPLIT_LEAVES_NO_FILES", ServerProblem, Warn, false, FixInput, Admin;

            // Passkeys (SRV-031). The server has no address a browser would allow passkeys on
            // (`server.public_url` unset, an IP address, or plain HTTP off localhost); `detail` says
            // which. The ceremony ran out, was used, or was begun elsewhere: start again. The
            // passkey's answer failed a check, such as the origin or the signature counter. The
            // account's last way to sign in can't be removed.
            AuthPasskeysUnavailable = 112, "AUTH.PASSKEYS_UNAVAILABLE", ServerProblem, Blocking, false, AskAdmin, Everyone;
            AuthPasskeyCeremonyUnknown = 113, "AUTH.PASSKEY_CEREMONY_UNKNOWN", ServerProblem, Blocking, true, Retry, Everyone;
            AuthPasskeyRejected = 114, "AUTH.PASSKEY_REJECTED", ServerProblem, Blocking, false, Retry, Everyone;
            AuthLastSignInMethod = 115, "AUTH.LAST_SIGN_IN_METHOD", ServerProblem, Warn, false, None, Everyone;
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
        $name:ident = $num:literal, $id:literal, $source:ident, $severity:ident, $retryable:literal, $fix:ident, $audience:ident;
    )*) => {
        /// Every error code. The string form, [`ErrorCode::id`], is the stable one. The
        /// number is fixed too: see [`error_catalogue!`].
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        #[repr(u16)]
        pub enum ErrorCode { $($(#[$meta])* $name = $num,)* }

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
        // Codes are numbered from 1 in the order they're written, so the entry sits one
        // before its number. `entries_line_up_with_the_enum` checks this.
        &CATALOGUE[self as usize - 1]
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
        // The append-only rule: each code's number is its place in the list, from 1, which is
        // also the number UniFFI sends for it.
        for (i, entry) in CATALOGUE.iter().enumerate() {
            assert_eq!(entry.code as usize, i + 1, "{}", entry.id);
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
    fn fix_actions_are_numbered_in_order_from_one() {
        // Same append-only rule as the codes: the number is the place in the list.
        for (i, fix) in FixAction::ALL.iter().enumerate() {
            assert_eq!(*fix as usize, i + 1, "{fix:?}");
        }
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
