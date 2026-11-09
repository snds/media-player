//! Everything that crosses the boundary. A small real start on core/07 section 5.
//!
//! Numbers stay at 32 bits or less, because JavaScript has no exact 64-bit number in JSON.
//! Ids are strings for the same reason.

use std::fmt;

api_record! {
    /// What a host passes to `start`.
    pub struct CoreConfig {
        /// A stable random id for this install, made by the host.
        pub install_id: String,
        pub profile_id: String,
        pub app_version: String,
        /// For example `tvos` or `web`, from core/05.
        pub surface: String,
    }
}

api_enum! {
    @own_debug
    /// What a surface can ask for. Each one maps to the action table in
    /// core/docs/sync-rules.md. Its Rust `Debug` blanks every token and password.
    pub enum Action {
        ReportProgress { item: String, position_secs: u32 },
        StartOver { item: String },
        PlayAgain { item: String },
        MarkUnwatched { item: String },
        MarkWatched { item: String },
        SetRating { item: String, rating: u8 },
        RemoveFromContinueWatching { item: String },
        /// What the player did, at 1 to 4 a second at most (CORE-060). The core decides when
        /// progress saves: at least every 10 s while playing, and on pause and stop. Each save
        /// goes through the sync engine, like `ReportProgress`. One session runs at a time:
        /// `started` for another item stops the one before, and reports for any other item
        /// are ignored.
        Player { item: String, position_secs: u32, event: PlayerEvent },
        /// Playback failed with this error catalogue code, such as one the server sent. Saves
        /// the position and ends the session. A code this build doesn't know is logged as
        /// `API.UNKNOWN_PROBLEM`.
        PlayerFailed { item: String, position_secs: u32, code: String },
        /// One text message from the server's event channel (CORE-022), for a host that holds
        /// the WebSocket itself, such as a browser. The core reads it as a `ServerEvent`: types
        /// it doesn't know are counted and skipped, and a message it can't read is counted and
        /// logged, never fatal. The `LiveEvents` screen shows the result.
        ServerEvent { text: String },
        /// Where the host's event channel stands. After a reconnect the core asks for a sync
        /// pull, because events sent while disconnected are lost.
        EventChannel { state: EventChannelState },
        /// Sync with this server, signed in with this access token (CORE-159). `server_url`
        /// is the address the app signed in to, such as `http://192.168.1.20:8096`. Send it
        /// again with the new token after a refresh. Nothing goes over the network until
        /// `SyncNow`. Once the core has synced with one server it won't switch to another: with
        /// a data folder (`startWithDataDir`) that holds across restarts, and without one until
        /// the next start. The token is kept in memory only, never saved, and blanked from the
        /// core's logs, its problem texts and this type's Rust `Debug` output.
        UseServer { server_url: String, access_token: String },
        /// Push this device's queued changes, then pull and apply everyone else's, until
        /// caught up (CORE-159, `core/docs/sync-rules.md` section 5). The first time, the core
        /// asks the server for a new device number to write under. A failure shows as the
        /// `SyncStatus` problem, and nothing queued is lost; send it again to retry. The
        /// core's own event channel sends this by itself when another device changes watch
        /// state, and after a reconnect. It waits on the network, so call it off the main
        /// thread.
        SyncNow,
        /// This item plays in this server playback session: the `session_id` that
        /// `POST /api/v1/playback/sessions` gave the host. While the core's own session for
        /// the item runs (`Player`), the core tells the server where the player is, for the
        /// admins' live list of sessions (SRV-292): a change of state at once, a position at
        /// most every 10 s, and the last position when the session ends. Send it before or
        /// after `Player` `started`; a newer one replaces it, and it lasts until that session
        /// ends. Nothing is sent without a server (`UseServer`), and resume points never come
        /// from it: they are the watch history `SyncNow` keeps. Native builds only for now.
        ServerSession { item: String, session_id: String },
        /// Sign this device out of the server `UseServer` named, and forget it (CORE-169,
        /// `core/docs/sync-rules.md` section 14). In order: the core's event channel and live
        /// progress reports stop, and a running playback session ends. If changes haven't
        /// reached the server, one last `SyncNow` sends them; if some still haven't, sign-out
        /// is refused and `SyncStatus` shows `CORE.UNSENT_CHANGES` ("2 changes haven't reached
        /// the server yet"), and nothing is forgotten. Offer trying again, or signing out anyway
        /// with `forget_unsent: true`, which skips the last sync and loses them. Then the server
        /// is asked to sign this device out, so its tokens stop working; that is tried once,
        /// for at most 5 s, and a failure never stops the sign-out. Last, the core forgets the
        /// token, the server, the device number, the pull cursor and all watch history on this
        /// device, on disk too, so the next sign-in, to any server, starts fresh. Watch history
        /// that reached the server stays there. It waits on the network, so call it off the
        /// main thread. The app removes its own copy of the refresh token.
        SignOut { forget_unsent: bool },
        /// Forget the server for good, when it is gone and won't come back: as `SignOut` with
        /// `forget_unsent: true`, but nothing goes over the network. Changes it never got are
        /// lost.
        ForgetServer,
        /// The app signed in to this server (with a password, a device code or a passkey) and got
        /// this pair (CORE-024). As `UseServer`, and the core also keeps `refresh_token` in the
        /// app's secure storage (`useSecureStore`) and refreshes by itself from then on: a call
        /// that gets `AUTH.TOKEN_EXPIRED` refreshes once and is sent once more, and many calls
        /// at once cause one refresh. If the server refuses the refresh, the core signs the
        /// device out with no network, as `ForgetServer` does, deletes the refresh token, and
        /// `SyncStatus` shows `CORE.SIGN_IN_ENDED`. Neither token is ever written to a file, the
        /// core's store or its log. Without secure storage the refresh token is kept in memory
        /// only, so the next start needs a new sign-in.
        SignedIn { server_url: String, access_token: String, refresh_token: String },
        /// After a restart: sync with this server again, with the refresh token `SignedIn` kept
        /// in secure storage (CORE-024). Nothing goes over the network yet; the first call
        /// refreshes, and then it is as after `SignedIn`. With nothing kept, calls fail as not
        /// signed in.
        ResumeSignIn { server_url: String },
        /// Ask the server for this catalogue answer again (CORE-031,
        /// `core/docs/sync-rules.md` section 18). A screen reads the cached answer at once with
        /// `snapshot`, then sends this; its `Catalogue` screen changes only if the answer did,
        /// or a problem came or went. The answer is kept for the profile it was fetched for,
        /// and thrown away if the profile changed while it was on its way. It waits on the
        /// network, so call it off the main thread.
        RefreshCatalogue { query: CatalogueQuery },
        /// Move this device to another profile of the account, with that profile's PIN when it
        /// needs one (CORE-031, SRV-037). From the moment this starts until the server answers,
        /// every `Catalogue` screen shows nothing cached; then it shows only the new profile's
        /// answers, marked stale, until a refresh. A refused switch (a wrong PIN, say) goes
        /// back to the profile before and shows the problem on `SyncStatus`. The PIN is blanked
        /// like a token. It waits on the network, so call it off the main thread.
        SwitchProfile { profile_id: String, pin: Option<String> },
    }
}

api_enum! {
    /// One catalogue question a screen asks (CORE-031). The answer is the first page the
    /// server gives, as its JSON.
    pub enum CatalogueQuery {
        /// `GET /api/v1/libraries`.
        Libraries,
        /// `GET /api/v1/libraries/{library_id}/items`: films and shows, or with `parent_id`
        /// a show's seasons or a season's episodes.
        LibraryItems { library_id: String, parent_id: Option<String> },
        /// `GET /api/v1/items/{item_id}`: one item's details and files.
        Item { item_id: String },
        /// `GET /api/v1/home`: the home rails.
        Home,
        /// `GET /api/v1/search?q=…`: the first page of every group.
        Search { text: String },
    }
}

/// Is a field with this name a secret? By name, so a new token or password field is blanked
/// without anyone remembering to add it.
fn is_secret_field(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    // `pin` as a whole name only: as a part it would catch `mapping` or `shipping`.
    name == "pin"
        || ["token", "password", "secret", "passphrase"]
            .iter()
            .any(|word| name.contains(word))
}

/// Blanks, in place, the value of every field whose name says it holds a secret, at any depth.
pub(crate) fn redact_secrets(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Object(fields) => {
            for (name, field) in fields.iter_mut() {
                if is_secret_field(name) {
                    *field = serde_json::Value::String("[redacted]".to_owned());
                } else {
                    redact_secrets(field);
                }
            }
        }
        serde_json::Value::Array(items) => items.iter_mut().for_each(redact_secrets),
        _ => {}
    }
}

/// Written as its JSON form, with secrets blanked, so `{:?}` never shows an access token.
impl fmt::Debug for Action {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut value = serde_json::to_value(self).map_err(|_| fmt::Error)?;
        redact_secrets(&mut value);
        write!(f, "Action {value}")
    }
}

api_names! {
    /// Where the event channel stands (CORE-022).
    #[repr(u8)]
    pub enum EventChannelState {
        /// Not open, or closed by the app.
        Offline = 1,
        /// Opening for the first time.
        Connecting = 2,
        /// Open: `connection.ready` arrived.
        Connected = 3,
        /// Dropped, and waiting or trying to open again.
        Reconnecting = 4,
        /// The server closed it because this device was signed out. It won't reopen.
        SignedOut = 5,
        /// The same device opened another channel. It won't reopen.
        Replaced = 6,
        /// The server refused the token or ticket. Sign in or refresh, then open it again.
        NotSignedIn = 7,
        /// The server refused this device, or the address can't be reached at all.
        Refused = 8,
    }
}

api_names! {
    /// Where a library scan stands, from `library.scan_progressed`.
    #[repr(u8)]
    pub enum ScanStateView {
        Running = 1,
        Finished = 2,
        /// Stopped before the end, such as by an error or a cancel.
        Ended = 3,
        /// A state this build doesn't know yet.
        Unknown = 4,
    }
}

api_record! {
    /// The latest progress of one library's scan.
    pub struct ScanProgressView {
        pub library_id: String,
        pub state: ScanStateView,
        pub files_seen: u32,
        pub files_done: u32,
    }
}

api_record! {
    /// One item a scan added or brought up to date. Fetch it again to show it.
    pub struct ChangedItemView {
        pub library_id: String,
        pub item_id: String,
        /// `movie`, `show`, `season`, `episode`, or `other` for a kind this build doesn't know.
        pub kind: String,
        pub parent_id: Option<String>,
        /// New, rather than brought up to date.
        pub added: bool,
    }
}

api_names! {
    /// What a player reports with `Action::Player`.
    #[repr(u8)]
    pub enum PlayerEvent {
        /// Playback began. This position counts as saved already.
        Started = 1,
        /// A regular update while playing.
        Tick = 2,
        /// The person jumped. The next save sends the new position.
        Seeked = 3,
        Paused = 4,
        Resumed = 5,
        /// Playback ended, or the person left the player.
        Stopped = 6,
        /// The player stopped to buffer.
        Stalled = 7,
        /// Buffering ended.
        StallEnded = 8,
    }
}

api_enum! {
    pub enum ScreenId {
        SyncStatus,
        PlayState { item: String },
        /// What the event channel brought: its state, scans and changed items (CORE-022).
        LiveEvents,
        /// Signing in with a code (CORE-023): the code to show, and where it stands.
        DeviceSignIn,
        /// One catalogue answer, from the metadata cache (CORE-031).
        Catalogue { query: CatalogueQuery },
    }
}

api_names! {
    /// Where signing in with a code stands (CORE-023). Each one is a screen an app can draw.
    #[repr(u8)]
    pub enum DeviceSignInState {
        /// Nothing started since the core did.
        Idle = 1,
        /// Asking the server for a code.
        Starting = 2,
        /// Showing the code, and asking the server at its interval whether someone approved.
        Waiting = 3,
        /// Someone approved, and the core is signed in, as after `Action::SignedIn`. Done.
        Approved = 4,
        /// The code ran out before anyone approved it. Offer a new one. Done.
        Expired = 5,
        /// Someone turned this device down on the server. Done.
        Denied = 6,
        /// The app cancelled, or signed out. Done.
        Cancelled = 7,
        /// The last try to reach the server failed. The code still shows, and the core keeps
        /// trying, waiting longer each time, until the code runs out. `problem` says what failed.
        NetworkTrouble = 8,
        /// It couldn't start, or the server gave an answer that ends it. `problem` says why, and
        /// whether starting again can help. Done.
        Failed = 9,
    }
}

api_enum! {
    /// One variant per screen. Immutable data, with no behaviour.
    pub enum ViewState {
        SyncStatus {
            queued_events: u32,
            /// True at 80% of the queue cap.
            queue_nearly_full: bool,
            /// Set if the last action could not be saved.
            problem: Option<CoreError>,
        },
        PlayState {
            item: String,
            position_secs: u32,
            watched: Option<bool>,
            rating: Option<u8>,
            in_continue_watching: bool,
        },
        LiveEvents {
            channel: EventChannelState,
            /// The latest progress of each library's scan, by library id.
            scans: Vec<ScanProgressView>,
            /// Items changed since the channel opened, newest last, at most 100.
            changed_items: Vec<ChangedItemView>,
            /// How many times the core wanted a sync pull: another device changed this
            /// profile's watch state, or the channel reconnected. The pull itself is CORE-159.
            sync_pulls_wanted: u32,
            /// Events of a type, or a version, this build doesn't read.
            ignored_events: u32,
            /// Messages that weren't valid events.
            rejected_events: u32,
        },
        /// Signing in with a code (CORE-023, RFC 8628). Show `user_code` large, with
        /// `verification_uri` as text and `verification_uri_complete` as a QR code. The code
        /// fields are set only while `Waiting` or `NetworkTrouble`.
        DeviceSignIn {
            state: DeviceSignInState,
            /// The short code a person types on another device, such as `BCDF-GHJK`.
            user_code: Option<String>,
            /// Where they type it, such as `http://192.168.1.20:8096/link`.
            verification_uri: Option<String>,
            /// The same address with the code filled in. Show it as a QR code.
            verification_uri_complete: Option<String>,
            /// The code's whole life, as the server gave it.
            expires_in_secs: u32,
            /// What is left of it when this was read. Count down from it on the app's own timer:
            /// the screen changes when the state does, not every second.
            seconds_left: u32,
            /// The wait before the next question to the server: the server's interval, longer
            /// after `DEVICE.SLOW_DOWN`, and longer still while the network is in trouble.
            poll_every_secs: u32,
            /// Why it is `NetworkTrouble`, `Expired`, `Denied` or `Failed`.
            problem: Option<CoreError>,
        },
        /// One catalogue answer from the metadata cache (CORE-031), at once, for the profile
        /// this device is on. Read `body_json` with the server's own types (the OpenAPI
        /// document's `LibraryList`, `ItemList`, `ItemDetail`, `Home` or `SearchResults`).
        /// Then send `Action::RefreshCatalogue`.
        Catalogue {
            query: CatalogueQuery,
            /// The server's JSON, or none: nothing kept yet for this profile, or no profile
            /// known for certain, as in the middle of a switch.
            body_json: Option<String>,
            /// How old the answer is, in seconds, when this was read.
            age_secs: Option<u32>,
            /// A server event said it may be out of date. It still shows until a refresh.
            stale: bool,
            /// Why the last refresh failed. The cached answer, if any, still shows.
            problem: Option<CoreError>,
        },
    }
}

api_record! {
    /// One screen changed. The surface re-reads it with `snapshot`.
    pub struct ScreenChange {
        pub screen: ScreenId,
        pub version: u32,
    }
}

api_enum! {
    pub enum DirectCall {
        ValidateServerAddress { address: String },
        /// Plan one playback. The request is JSON in `core_decision::Request`'s form. Hosts
        /// won't write it by hand: the capability adapters (CORE-107) fill it in.
        PlanPlayback { request_json: String },
        /// Read subtitle settings for a settings screen. The JSON is in
        /// `core_decision::SubtitleSettings`'s form, the same as `subtitle_settings` in a plan
        /// request. Reads only: connecting a service is SRV-269 and SRV-270.
        ReadSubtitleSettings { settings_json: String },
        /// Look up one code in the error catalogue, such as a problem `code` the server sent.
        /// A code this build doesn't know gives the `API.UNKNOWN_PROBLEM` entry, so there is
        /// always something to show.
        DescribeError { code: String },
    }
}

api_enum! {
    // A reply lives for one call, and the generators need the plan by value, not boxed.
    #[allow(clippy::large_enum_variant)]
    pub enum DirectReply {
        ServerAddress { host: String, port: u16 },
        PlaybackPlan { plan: PlanView },
        SubtitleSettings { settings: SubtitleSettingsView },
        ErrorEntry { entry: ErrorEntryView },
    }
}

api_names! {
    #[repr(u8)]
    pub enum PlanStatusView {
        Ready = 1,
        /// A reason with `presented` set says why.
        Unplayable = 2,
    }
}

api_record! {
    /// One branch the decision took, such as `DV.PROFILE7_CONVERTED`. The code is stable. The
    /// words for it come from design (CORE-047).
    pub struct ReasonView {
        pub code: String,
        /// This one stopped playback, so a screen shows it as a stop. `subtitle_error` is the one
        /// other thing a screen shows. Everything else is for the session timeline and Stats.
        pub presented: bool,
        /// For admins and the support bundle only.
        pub admin_only: bool,
        /// A subtitle error state with the film still playing, never a stop (DR-58). The plan's
        /// `subtitle_error` has the details.
        pub subtitle_error: bool,
        /// Details as `name=value`, such as `limit_kbps=8000`.
        pub params: Vec<String>,
    }
}

api_record! {
    /// Something the person can pick instead.
    pub struct AlternativeView {
        /// `OtherVersion`, `ConvertAudioOnly` and so on.
        pub kind: String,
        /// Goes back as the `choice` of the next request, to get this plan.
        pub choice_json: String,
        pub delivery: String,
        pub picture: String,
        pub atmos: bool,
    }
}

api_names! {
    #[repr(u8)]
    pub enum SubtitleServiceKindView {
        /// Existing subtitles, such as OpenSubtitles.
        Library = 1,
        /// New subtitles written from the film's sound.
        AiGenerator = 2,
    }
}

api_names! {
    #[repr(u8)]
    pub enum SubtitleServiceAbilityView {
        Search = 1,
        GenerateNow = 2,
        AddToQueue = 3,
    }
}

api_enum! {
    /// Something the person can do about a subtitle error. Each is only an offer: nothing runs
    /// until they pick it.
    pub enum SubtitleNextStepView {
        /// Another track in this file, which does show.
        OtherTrack {
            track: u32,
            /// Goes back as the `choice` of the next request, to get that plan.
            choice_json: String,
        },
        /// Use a connected service. Say first if this sends the film's sound to it.
        UseService {
            service_id: String,
            ability: SubtitleServiceAbilityView,
            sends_audio: bool,
        },
        /// Nothing connected can help, so point to subtitle settings.
        ConnectService,
        /// Go without subtitles. Every subtitle error offers this. Picking it changes nothing about
        /// the picture or the sound. The words and where it goes are up to each app.
        TurnSubtitlesOff {
            /// Goes back as the `choice` of the next request, to get that plan.
            choice_json: String,
        },
    }
}

api_record! {
    /// A wanted subtitle track that can't be shown (DR-58). The film keeps playing, so a screen
    /// shows this without stopping anything.
    pub struct SubtitleErrorView {
        pub track: u32,
        /// `Pgs`, `Srt` and so on. None if the file has no such track.
        pub format: Option<String>,
        pub language: Option<String>,
        pub forced: bool,
        /// A stable id, such as `transcoding-off`. The words come from design (CORE-047).
        pub why: String,
        pub next_steps: Vec<SubtitleNextStepView>,
    }
}

api_record! {
    /// One service someone connected in subtitle settings (CORE-167).
    pub struct ConnectedSubtitleServiceView {
        pub id: String,
        pub name: String,
        pub kind: SubtitleServiceKindView,
        pub abilities: Vec<SubtitleServiceAbilityView>,
        /// One of its abilities would send the film's sound to it, once someone picks that.
        pub can_send_audio: bool,
    }
}

api_record! {
    /// What subtitle settings hold. Every surface reads this one model.
    pub struct SubtitleSettingsView {
        pub services: Vec<ConnectedSubtitleServiceView>,
    }
}

api_record! {
    /// What a playback plan says, for the stream panel and the player.
    pub struct PlanView {
        pub status: PlanStatusView,
        pub engine: Option<String>,
        pub version: Option<String>,
        /// `direct-play`, `remux` or `transcode`.
        pub delivery: String,
        /// What the server writes: `FragmentedMp4Hls`, `MpegTs` or `Matroska`. None if it writes
        /// nothing.
        pub delivery_container: Option<String>,
        pub video: String,
        pub audio: String,
        pub subtitles: String,
        /// Set when a wanted subtitle track can't be shown. The film still plays.
        pub subtitle_error: Option<SubtitleErrorView>,
        /// What the screen will show. Never FEL (E7).
        pub picture: String,
        pub atmos: bool,
        pub channels: u8,
        /// The rung of the ladder in core/02 section 3.2. 0 if nothing can play.
        pub ladder_step: u8,
        pub reasons: Vec<ReasonView>,
        pub alternatives: Vec<AlternativeView>,
        pub decision_rules_version: u32,
    }
}

/// Declares the boundary's `ErrorCode` from the shared catalogue, so the two lists can't differ.
macro_rules! binding_error_codes {
    ($(
        $(#[$meta:meta])*
        // `tt`, not `literal`: UniFFI only reads a bare literal, and a `literal` fragment
        // reaches it wrapped in an invisible group.
        $name:ident = $num:tt, $id:literal, $source:ident, $severity:ident, $retryable:literal, $fix:ident, $audience:ident;
    )*) => {
        api_names! {
            /// Every error code, from the shared catalogue in `core_errors` (CORE-080). The
            /// stable string form, such as `AUTH.TOKEN_REVOKED`, comes from `describeError`.
            /// In Swift and Kotlin the raw value is the code's fixed number, and new codes only
            /// ever go at the end. TypeScript has the camelCase name.
            #[repr(u16)]
            pub enum ErrorCode { $($(#[$meta])* $name = $num,)* }
        }

        impl From<core_errors::ErrorCode> for ErrorCode {
            fn from(code: core_errors::ErrorCode) -> ErrorCode {
                match code { $(core_errors::ErrorCode::$name => ErrorCode::$name,)* }
            }
        }

        impl From<ErrorCode> for core_errors::ErrorCode {
            fn from(code: ErrorCode) -> core_errors::ErrorCode {
                match code { $(ErrorCode::$name => core_errors::ErrorCode::$name,)* }
            }
        }
    };
}

core_errors::error_catalogue!(binding_error_codes);

api_names! {
    #[repr(u8)]
    pub enum Severity {
        Info = 1,
        Warn = 2,
        Blocking = 3,
    }
}

impl From<core_errors::Severity> for Severity {
    fn from(severity: core_errors::Severity) -> Severity {
        match severity {
            core_errors::Severity::Info => Severity::Info,
            core_errors::Severity::Warn => Severity::Warn,
            core_errors::Severity::Blocking => Severity::Blocking,
        }
    }
}

/// Declares the boundary's `FixAction` from the shared catalogue.
macro_rules! binding_fix_actions {
    // `tt` for the same reason as `binding_error_codes`.
    ($($(#[$meta:meta])* $name:ident = $num:tt,)*) => {
        api_names! {
            /// The one next step for an error (core/01 section 8.1), from `core_errors`. In
            /// Swift and Kotlin the raw value is the action's fixed number.
            #[repr(u8)]
            pub enum FixAction { $($(#[$meta])* $name = $num,)* }
        }

        impl From<core_errors::FixAction> for FixAction {
            fn from(fix: core_errors::FixAction) -> FixAction {
                match fix { $(core_errors::FixAction::$name => FixAction::$name,)* }
            }
        }
    };
}

core_errors::fix_actions!(binding_fix_actions);

api_record! {
    /// One entry of the error catalogue (CORE-080). The words for each code come from design
    /// (CORE-081), so there is no text here.
    pub struct ErrorEntryView {
        pub code: ErrorCode,
        /// The stable string form, such as `AUTH.TOKEN_REVOKED`.
        pub id: String,
        pub severity: Severity,
        /// Whether trying again can help. A server problem's own `retryable` wins over this.
        pub retryable: bool,
        /// Always set when `severity` is `Blocking`.
        pub fix: Option<FixAction>,
        /// Only admins see this one, such as a server setting or a background job.
        pub admin_only: bool,
        /// The server sends this code, rather than the core making it.
        pub from_server: bool,
    }
}

impl From<&core_errors::Entry> for ErrorEntryView {
    fn from(e: &core_errors::Entry) -> ErrorEntryView {
        ErrorEntryView {
            code: e.code.into(),
            id: e.id.to_owned(),
            severity: e.severity.into(),
            retryable: e.retryable,
            fix: e.fix.map(Into::into),
            admin_only: e.audience == core_errors::Audience::Admin,
            from_server: e.source.from_server(),
        }
    }
}

api_error! {
    /// core/01 section 8.1, in the form every generator can carry. No field may be named
    /// `message`: that broke generated Kotlin in the CORE-002 spike.
    pub enum CoreError {
        Failed {
            code: ErrorCode,
            severity: Severity,
            retryable: bool,
            /// One plain sentence for the person watching.
            user_text: String,
            /// Required when severity is Blocking.
            fix: Option<FixAction>,
        },
    }
}

impl CoreError {
    /// An error with its severity, retry flag and fix taken from the catalogue, so every
    /// error the facade surfaces maps to one entry (CORE-080).
    pub fn from_catalogue(code: core_errors::ErrorCode, user_text: String) -> CoreError {
        let entry = code.entry();
        CoreError::Failed {
            code: code.into(),
            severity: entry.severity.into(),
            retryable: entry.retryable,
            user_text,
            fix: entry.fix.map(Into::into),
        }
    }
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CoreError::Failed {
                code, user_text, ..
            } => write!(f, "{code:?}: {user_text}"),
        }
    }
}

impl std::error::Error for CoreError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_boundary_carries_the_catalogues_numbers() {
        // Swift's raw value and Kotlin's `value` come from these discriminants, so they must
        // be the catalogue's fixed numbers (core/01 section 8.2).
        for entry in core_errors::CATALOGUE {
            assert_eq!(
                ErrorCode::from(entry.code) as u16,
                entry.code as u16,
                "{}",
                entry.id
            );
        }
        for fix in core_errors::FixAction::ALL {
            assert_eq!(FixAction::from(*fix) as u8, *fix as u8, "{fix:?}");
        }
    }

    #[test]
    fn plain_name_enums_are_numbered_from_one_in_order() {
        // The append-only rule: a case's number is its place, which is what UniFFI sends.
        let lists: [&[u8]; 8] = [
            &[
                EventChannelState::Offline as u8,
                EventChannelState::Connecting as u8,
                EventChannelState::Connected as u8,
                EventChannelState::Reconnecting as u8,
                EventChannelState::SignedOut as u8,
                EventChannelState::Replaced as u8,
                EventChannelState::NotSignedIn as u8,
                EventChannelState::Refused as u8,
            ],
            &[
                ScanStateView::Running as u8,
                ScanStateView::Finished as u8,
                ScanStateView::Ended as u8,
                ScanStateView::Unknown as u8,
            ],
            &[
                Severity::Info as u8,
                Severity::Warn as u8,
                Severity::Blocking as u8,
            ],
            &[
                PlanStatusView::Ready as u8,
                PlanStatusView::Unplayable as u8,
            ],
            &[
                SubtitleServiceKindView::Library as u8,
                SubtitleServiceKindView::AiGenerator as u8,
            ],
            &[
                SubtitleServiceAbilityView::Search as u8,
                SubtitleServiceAbilityView::GenerateNow as u8,
                SubtitleServiceAbilityView::AddToQueue as u8,
            ],
            &[
                PlayerEvent::Started as u8,
                PlayerEvent::Tick as u8,
                PlayerEvent::Seeked as u8,
                PlayerEvent::Paused as u8,
                PlayerEvent::Resumed as u8,
                PlayerEvent::Stopped as u8,
                PlayerEvent::Stalled as u8,
                PlayerEvent::StallEnded as u8,
            ],
            &[
                DeviceSignInState::Idle as u8,
                DeviceSignInState::Starting as u8,
                DeviceSignInState::Waiting as u8,
                DeviceSignInState::Approved as u8,
                DeviceSignInState::Expired as u8,
                DeviceSignInState::Denied as u8,
                DeviceSignInState::Cancelled as u8,
                DeviceSignInState::NetworkTrouble as u8,
                DeviceSignInState::Failed as u8,
            ],
        ];
        for list in lists {
            let expected: Vec<u8> = (1..=list.len() as u8).collect();
            assert_eq!(list, expected.as_slice());
        }
    }
}
