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
    /// What a surface can ask for. Each one maps to the action table in
    /// core/docs/sync-rules.md.
    pub enum Action {
        ReportProgress { item: String, position_secs: u32 },
        StartOver { item: String },
        PlayAgain { item: String },
        MarkUnwatched { item: String },
        MarkWatched { item: String },
        SetRating { item: String, rating: u8 },
        RemoveFromContinueWatching { item: String },
    }
}

api_enum! {
    pub enum ScreenId {
        SyncStatus,
        PlayState { item: String },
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
    }
}

api_enum! {
    // A reply lives for one call, and the generators need the plan by value, not boxed.
    #[allow(clippy::large_enum_variant)]
    pub enum DirectReply {
        ServerAddress { host: String, port: u16 },
        PlaybackPlan { plan: PlanView },
    }
}

api_names! {
    pub enum PlanStatusView {
        Ready,
        /// A reason with `presented` set says why.
        Unplayable,
    }
}

api_record! {
    /// One branch the decision took, such as `DV.PROFILE7_CONVERTED`. The code is stable. The
    /// words for it come from design (CORE-047).
    pub struct ReasonView {
        pub code: String,
        /// This one stopped playback, so a screen shows it. Everything else is for the session
        /// timeline and Stats, and no screen shows it as a message.
        pub presented: bool,
        /// For admins and the support bundle only.
        pub admin_only: bool,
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

api_names! {
    pub enum ErrorCode {
        BadServerAddress,
        StoreFailed,
        BadRequest,
    }
}

api_names! {
    pub enum Severity {
        Info,
        Warn,
        Blocking,
    }
}

api_names! {
    pub enum FixAction {
        Retry,
        CheckAddress,
        Restart,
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
