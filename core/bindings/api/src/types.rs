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
        /// Read subtitle settings for a settings screen. The JSON is in
        /// `core_decision::SubtitleSettings`'s form, the same as `subtitle_settings` in a plan
        /// request. Reads only: connecting a service is SRV-269 and SRV-270.
        ReadSubtitleSettings { settings_json: String },
    }
}

api_enum! {
    // A reply lives for one call, and the generators need the plan by value, not boxed.
    #[allow(clippy::large_enum_variant)]
    pub enum DirectReply {
        ServerAddress { host: String, port: u16 },
        PlaybackPlan { plan: PlanView },
        SubtitleSettings { settings: SubtitleSettingsView },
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
    pub enum SubtitleServiceKindView {
        /// Existing subtitles, such as OpenSubtitles.
        Library,
        /// New subtitles written from the film's sound.
        AiGenerator,
    }
}

api_names! {
    pub enum SubtitleServiceAbilityView {
        Search,
        GenerateNow,
        AddToQueue,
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
