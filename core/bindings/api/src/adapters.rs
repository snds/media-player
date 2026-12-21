//! The surface adapter contract, v0 (CORE-127, engineering/core/05-surface-adapter-contract.md).
//!
//! What the core needs from a device, as interfaces each app implements. They are listed once,
//! in [`core_adapters!`](crate::core_adapters): that list becomes the Rust traits below (and,
//! through UniFFI, Swift protocols and Kotlin interfaces) and, through `meta::ADAPTERS`, the
//! TypeScript interfaces `core-api-gen` writes. `SecureStore` came first (CORE-024) and stays
//! where it is, in `auth` and the UniFFI crate.
//!
//! **Rules every adapter keeps** (core/05 section 1):
//!
//! 1. **Capabilities first.** `capabilities()` says what this device has. A call the answer
//!    rules out must answer [`AdapterError::NotSupported`], and a call it allows must not. "Not
//!    supported here" is a valid adapter.
//! 2. **Never blocks.** Every call returns at once. Work that takes time (loading a film,
//!    switching the display mode, a permission prompt, a background download) returns a work
//!    number at once, and its outcome comes later through the [`AdapterEvents`] the core gave to
//!    `listen`: exactly one `WorkDone` or `WorkFailed` (or `DisplaySwitched`) per work number.
//! 3. **Never calls back from inside a call.** Events come after the call that caused them has
//!    returned, so an adapter can never re-enter the core while the core is calling it.
//! 4. **Facts with provenance.** What describes hardware is a fact: Yes, No or Unknown, and where
//!    that came from ([`FactFlag`], [`FactCount`], [`FactName`]; core/02 section 2). A list of
//!    facts leaves out what is No; an entry it can't tell about is listed as Unknown.
//! 5. **Has a fake and a contract suite** in `core/sim` (CORE-128), which a real adapter must pass.
//!
//! Numbers stay at 32 bits or less, as in `types`. Calls the contract names but the core does not
//! use yet are left out of v0 and listed as reserved in core/05 section 3.

api_names! {
    /// Whether a fact holds (core/02 section 2).
    #[repr(u8)]
    pub enum FactState {
        Yes = 1,
        No = 2,
        /// Nobody could tell. What that means for a decision is the core's call.
        Unknown = 3,
    }
}

api_names! {
    /// Where a fact came from, weakest first (core/02 section 2.2).
    #[repr(u8)]
    pub enum FactSource {
        /// Nobody checked; the platform's usual answer.
        Default = 1,
        /// The device was asked at run time.
        Probe = 2,
        /// The core's table of known models.
        ModelTable = 3,
        /// The person set it by hand.
        UserOverride = 4,
    }
}

api_record! {
    /// A yes-or-no fact about the hardware.
    pub struct FactFlag {
        pub state: FactState,
        pub source: FactSource,
    }
}

api_record! {
    /// A number about the hardware, such as the most PCM channels or the peak brightness.
    pub struct FactCount {
        pub value: u32,
        pub state: FactState,
        pub source: FactSource,
    }
}

api_record! {
    /// One named thing the hardware may accept, such as `hdr10` or `eac3`, in the core's
    /// capability names (core/02 section 2.1), camelCase.
    pub struct FactName {
        pub name: String,
        pub state: FactState,
        pub source: FactSource,
    }
}

api_error! {
    /// Why an adapter call didn't do what was asked. No field may be named `message` (CORE-002).
    pub enum AdapterError {
        /// Not on this device. Only for what `capabilities()` already ruled out.
        NotSupported,
        /// It is supported, but it failed this time.
        Failed { reason: String },
    }
}

impl std::fmt::Display for AdapterError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AdapterError::NotSupported => f.write_str("not supported on this device"),
            AdapterError::Failed { reason } => write!(f, "failed: {reason}"),
        }
    }
}

impl std::error::Error for AdapterError {}

/// A Swift or Kotlin adapter that threw something it shouldn't have.
#[cfg(feature = "uniffi")]
impl From<uniffi::UnexpectedUniFFICallbackError> for AdapterError {
    fn from(e: uniffi::UnexpectedUniFFICallbackError) -> AdapterError {
        AdapterError::Failed { reason: e.reason }
    }
}

// ---- Events --------------------------------------------------------------------------------

api_enum! {
    /// What an adapter tells the core through [`AdapterEvents`]. Never from inside a call.
    pub enum AdapterEvent {
        /// Work that returned `work` moved on. `percent` is 0 to 100 where known.
        WorkProgress { work: u32, percent: Option<u8> },
        /// Work that returned `work` finished.
        WorkDone { work: u32 },
        /// Work that returned `work` failed. Sent instead of `WorkDone`, never as well.
        WorkFailed { work: u32, reason: String },
        /// `PlayerEngine`: the engine's state changed.
        EngineState { state: EngineState },
        /// `PlayerEngine`: where playback is, 1 to 4 times a second while playing.
        EnginePosition { position_ms: u32 },
        /// `PlayerEngine`: the film reached its end. Once per load.
        EngineEnded,
        /// `PlayerEngine`: playback stopped with an error.
        EngineError { reason: String },
        /// `DisplayCaps`: what the screen accepts changed (hot-plug, a setting). Ask again.
        DisplayChanged,
        /// `DisplayCaps`: how the switch that returned `work` ended.
        DisplaySwitched { work: u32, outcome: SwitchOutcome },
        /// `AudioOutputCaps`: the audio route changed. Ask `capabilities()` again.
        AudioRouteChanged { route: String },
        /// `MediaSession`: the system asked for this, from a remote, headset or lock screen.
        /// `position_ms` comes with `SeekTo`.
        MediaCommand { command: MediaCommandKind, position_ms: Option<u32> },
        /// `FileStore`: free space ran low.
        LowSpace { free_mib: u32 },
        /// `NetworkAccess`: the local-network permission changed.
        LocalNetworkChanged { status: LocalNetworkStatus },
        /// `NetworkAccess`: the connection changed.
        NetworkChanged { state: NetState },
        /// `LauncherIntegration`: the app was opened at this link.
        DeepLink { uri: String },
        /// `A11yBridge`: an accessibility setting changed.
        A11ySettingsChanged { settings: A11ySettings },
        /// `CastHandoff`: the targets in reach changed.
        CastTargetsChanged { targets: Vec<CastTarget> },
        /// `Lifecycle`: the app's life moved on.
        Lifecycle { event: LifecycleEvent },
    }
}

// ---- PlayerEngine (core/05 section 3.1) ----------------------------------------------------

api_record! {
    /// What one playback engine can do (core/02 section 2.1). Lists leave out what is No.
    pub struct PlayerEngineCaps {
        /// For example `avplayer`, `media3` or `libmpv`.
        pub engine_id: String,
        pub containers: Vec<FactName>,
        pub video: Vec<FactName>,
        pub audio: Vec<FactName>,
        pub subtitles: Vec<FactName>,
        /// `select_audio` and `select_subtitle` work.
        pub select_tracks: bool,
        /// `set_rate` works.
        pub set_rate: bool,
    }
}

api_record! {
    /// What to play, and from where in it.
    pub struct EngineLoad {
        pub url: String,
        pub start_ms: u32,
    }
}

api_names! {
    #[repr(u8)]
    pub enum EngineState {
        Idle = 1,
        Loading = 2,
        Ready = 3,
        Playing = 4,
        Paused = 5,
        Buffering = 6,
        Ended = 7,
        Failed = 8,
    }
}

// ---- DisplayCaps (3.2) ---------------------------------------------------------------------

api_names! {
    /// How far the app may change the display mode.
    #[repr(u8)]
    pub enum DisplayControl {
        /// Not at all.
        NoControl = 1,
        /// The TV follows the content by itself (webOS, Tizen). The core skips the switch.
        Automatic = 2,
        /// Only switches that don't blank the screen.
        SeamlessOnly = 3,
        Full = 4,
    }
}

api_record! {
    /// What the screen accepts now.
    pub struct DisplayCapsReport {
        pub control: DisplayControl,
        /// HDR formats the screen accepts now, such as `hdr10`, `hlg`, `dolbyVision`.
        pub hdr_accepted: Vec<FactName>,
        /// The person's "match frame rate" setting, or the platform's.
        pub match_frame_rate: FactFlag,
        pub peak_nits: Option<FactCount>,
    }
}

api_record! {
    /// The mode the core wants for this film.
    pub struct DisplayRequest {
        /// Frames per 1000 seconds, so 23.976 fps is 23976.
        pub frame_rate_milli: Option<u32>,
        /// `sdr`, `hdr10`, `hlg` or `dolbyVision`.
        pub dynamic_range: Option<String>,
    }
}

api_enum! {
    pub enum SwitchOutcome {
        Done { took_ms: u32 },
        Declined { reason: String },
        TimedOut,
    }
}

// ---- AudioOutputCaps (3.3) -----------------------------------------------------------------

api_names! {
    #[repr(u8)]
    pub enum AudioControl {
        /// The app can't choose; the TV or OS decides.
        NoControl = 1,
        /// The app can send compressed audio through.
        Passthrough = 2,
        /// The app can take the device for itself (WASAPI exclusive) as well.
        Exclusive = 3,
    }
}

api_record! {
    /// What the audio route accepts now.
    pub struct AudioOutputReport {
        pub control: AudioControl,
        /// For example `hdmi`, `speaker`, `bluetooth`.
        pub route: String,
        /// Formats that pass through untouched: `ac3`, `eac3`, `truehd`, `dtsHdMa`, `mat` …
        pub passthrough: Vec<FactName>,
        pub pcm_max_channels: FactCount,
        pub spatial: FactFlag,
        pub mat_available: FactFlag,
    }
}

api_record! {
    pub struct AudioRequest {
        /// Formats to pass through, from `AudioOutputReport::passthrough`.
        pub passthrough: Vec<String>,
        /// Take the device for this app alone. Needs `AudioControl::Exclusive`.
        pub exclusive: bool,
    }
}

// ---- MediaSession (3.4) --------------------------------------------------------------------

api_names! {
    #[repr(u8)]
    pub enum MediaCommandKind {
        Play = 1,
        Pause = 2,
        TogglePlayPause = 3,
        Stop = 4,
        Next = 5,
        Previous = 6,
        SkipForward = 7,
        SkipBackward = 8,
        SeekTo = 9,
    }
}

api_record! {
    pub struct MediaSessionCaps {
        /// The system shows Now Playing (`publish` works).
        pub now_playing: bool,
        /// The commands the system can send. Empty when there are none.
        pub commands: Vec<MediaCommandKind>,
    }
}

api_record! {
    /// The one Now Playing model the core sends. The adapter maps it.
    pub struct NowPlaying {
        pub title: String,
        pub subtitle: Option<String>,
        pub artwork_url: Option<String>,
        pub position_ms: u32,
        pub duration_ms: Option<u32>,
        /// 1.0 is normal speed, 0.0 is paused.
        pub rate: f32,
    }
}

// ---- FileStore (3.6) -----------------------------------------------------------------------

api_names! {
    #[repr(u8)]
    pub enum Durability {
        /// Kept until the app removes it.
        Durable = 1,
        /// The OS may remove it when space runs low (tvOS Caches).
        Purgeable = 2,
        /// Gone at the next start, or sooner.
        Temporary = 3,
    }
}

api_record! {
    pub struct StoreLocation {
        /// A folder, or none where the host gives a key-value store instead (web).
        pub path: Option<String>,
        pub durability: Durability,
    }
}

api_record! {
    pub struct FileStoreCaps {
        pub database: StoreLocation,
        pub cache: StoreLocation,
        /// None where the app can't keep downloads.
        pub downloads: Option<StoreLocation>,
        /// Space that is never purged, in KiB, where the platform caps it (tvOS about 500).
        pub guaranteed_kib: Option<u32>,
    }
}

// ---- NetworkAccess (3.7) -------------------------------------------------------------------

api_names! {
    #[repr(u8)]
    pub enum LocalNetworkStatus {
        /// This platform has no such permission.
        NotNeeded = 1,
        NotAsked = 2,
        Granted = 3,
        Denied = 4,
    }
}

api_names! {
    #[repr(u8)]
    pub enum NetKind {
        Offline = 1,
        Wifi = 2,
        Ethernet = 3,
        Cellular = 4,
        Other = 5,
    }
}

api_record! {
    pub struct NetState {
        pub kind: NetKind,
        pub metered: bool,
        /// Low Data Mode, Data Saver and the like.
        pub constrained: bool,
    }
}

api_record! {
    pub struct NetworkCaps {
        /// The OS asks the person before the app may reach the LAN (`request_local_network`).
        pub local_network_prompt: bool,
        pub mdns: bool,
        pub ssdp: bool,
        /// Plain HTTP to LAN addresses is allowed.
        pub cleartext_lan: bool,
        /// A self-signed server certificate can be pinned.
        pub self_signed_pinning: bool,
        /// Domains the platform limits the app to (Vega manifest). Empty means no limit.
        pub allowed_domains: Vec<String>,
    }
}

// ---- BackgroundWork (3.8) ------------------------------------------------------------------

api_names! {
    #[repr(u8)]
    pub enum BgKind {
        Download = 1,
        SyncPush = 2,
        Housekeeping = 3,
    }
}

api_record! {
    pub struct BackgroundCaps {
        /// Kinds the device can run while the app is not in front. Empty on tvOS and TV web.
        pub kinds: Vec<BgKind>,
        /// Outcomes still arrive after the app is relaunched.
        pub survives_relaunch: bool,
    }
}

api_record! {
    pub struct BgTask {
        pub kind: BgKind,
        pub wifi_only: bool,
        pub charging: bool,
        /// Milliseconds from now.
        pub deadline_ms: Option<u32>,
    }
}

// ---- LauncherIntegration (3.9) -------------------------------------------------------------

api_record! {
    /// One place outside the app that shows the core's feed: Top Shelf, Engage, a widget …
    pub struct LauncherHook {
        pub name: String,
        /// The most items it shows, where it has a limit (Engage 5, Smart Hub 40).
        pub max_items: Option<u32>,
    }
}

api_record! {
    pub struct LauncherCaps {
        /// Empty when the device has none; `publish` then answers `NotSupported`.
        pub hooks: Vec<LauncherHook>,
        /// The app can be opened at a link (`DeepLink` events).
        pub deep_links: bool,
    }
}

api_names! {
    #[repr(u8)]
    pub enum BrowseRowKind {
        ContinueWatching = 1,
        RecentlyAdded = 2,
        UpNext = 3,
    }
}

api_record! {
    pub struct BrowseItem {
        pub id: String,
        pub title: String,
        pub image_url: Option<String>,
        /// 0.0 to 1.0, for Continue Watching.
        pub progress: Option<f32>,
        pub deep_link: String,
    }
}

api_record! {
    pub struct BrowseRow {
        pub kind: BrowseRowKind,
        pub items: Vec<BrowseItem>,
    }
}

api_record! {
    /// The core's single feed (core/01 section 2.1). The adapter trims it to each hook's limit.
    pub struct BrowseFeed {
        pub rows: Vec<BrowseRow>,
    }
}

// ---- InputModel (3.10) ---------------------------------------------------------------------

api_record! {
    /// What input the device has.
    pub struct InputCaps {
        pub dpad: FactFlag,
        pub pointer: FactFlag,
        pub touch: FactFlag,
        pub keyboard: FactFlag,
        pub gamepad: FactFlag,
        pub voice_search: FactFlag,
        pub number_keys: FactFlag,
        pub color_keys: FactFlag,
        pub media_keys: FactFlag,
        pub back_key: FactFlag,
        pub menu_key: FactFlag,
    }
}

api_names! {
    /// What a key means to the core.
    #[repr(u8)]
    pub enum InputVerb {
        Up = 1,
        Down = 2,
        Left = 3,
        Right = 4,
        Select = 5,
        Back = 6,
        Menu = 7,
        PlayPause = 8,
        Play = 9,
        Pause = 10,
        Stop = 11,
        FastForward = 12,
        Rewind = 13,
        Next = 14,
        Previous = 15,
        Search = 16,
    }
}

api_record! {
    /// One platform key code and what it means (webOS Back 461, Tizen Back 10009 …).
    pub struct KeyBinding {
        pub code: u32,
        pub verb: InputVerb,
    }
}

api_names! {
    #[repr(u8)]
    pub enum TextEntryRoute {
        OnScreenKeyboard = 1,
        /// Continuity Keyboard and the like.
        PlatformKeyboard = 2,
        /// The phone remote (`remote` crate).
        PhoneRemote = 3,
        VoiceDictation = 4,
    }
}

// ---- A11yBridge (3.11) ---------------------------------------------------------------------

api_record! {
    pub struct A11yCaps {
        /// `announce` works.
        pub announce: bool,
        /// `settings` works.
        pub settings: bool,
    }
}

api_record! {
    pub struct A11ySettings {
        pub screen_reader: bool,
        pub reduce_motion: bool,
        pub larger_text: bool,
        pub bold_text: bool,
        pub high_contrast: bool,
    }
}

api_names! {
    #[repr(u8)]
    pub enum Politeness {
        /// Waits for the screen reader to finish.
        Polite = 1,
        /// Interrupts it.
        Assertive = 2,
    }
}

// ---- Notifications (3.12) ------------------------------------------------------------------

api_names! {
    #[repr(u8)]
    pub enum PushChannel {
        NoPush = 1,
        Apns = 2,
        Fcm = 3,
        WebPush = 4,
    }
}

api_record! {
    pub struct NotificationCaps {
        /// `notify` and `cancel` work.
        pub local: bool,
        pub push: PushChannel,
    }
}

api_record! {
    pub struct LocalNotification {
        /// The app's own id. A second `notify` with the same id replaces the first.
        pub id: String,
        pub title: String,
        pub body: String,
        pub deep_link: Option<String>,
    }
}

// ---- CastHandoff (3.13) --------------------------------------------------------------------

api_names! {
    #[repr(u8)]
    pub enum CastTargetKind {
        /// One of our own apps, through a server session.
        OurApp = 1,
        CastReceiver = 2,
        AirPlayReceiver = 3,
    }
}

api_record! {
    pub struct CastTarget {
        pub id: String,
        pub name: String,
        /// So the decision uses the right fixed limits (core/02 section 2.4).
        pub kind: CastTargetKind,
    }
}

api_record! {
    pub struct CastCaps {
        /// `targets` and `send` work.
        pub sender: bool,
        /// Other devices can hand playback to this one.
        pub receiver: bool,
        /// Kinds of target this device can send to.
        pub target_kinds: Vec<CastTargetKind>,
    }
}

// ---- Entitlements (3.14) -------------------------------------------------------------------

api_record! {
    pub struct EntitlementCaps {
        /// A store is wired up. False by default: free, nothing to buy.
        pub store: bool,
    }
}

api_enum! {
    pub enum Entitlement {
        Free,
        Paid { product_id: String },
    }
}

// ---- TelemetrySink (3.15) ------------------------------------------------------------------

api_names! {
    #[repr(u8)]
    pub enum TelemetryDestination {
        /// The local ring buffer only. The default.
        LocalRing = 1,
        /// The person opted in: their own server.
        UserServer = 2,
        /// The owner chose our cloud as well.
        OwnerCloud = 3,
    }
}

api_record! {
    pub struct TelemetryCaps {
        pub destination: TelemetryDestination,
    }
}

// ---- Lifecycle (3.16) ----------------------------------------------------------------------

api_record! {
    pub struct LifecycleCaps {
        /// `Suspending` comes with a real deadline.
        pub suspend_deadline: bool,
        pub memory_warnings: bool,
        /// `OsUserChanged` comes (tvOS, Google TV).
        pub os_user: bool,
    }
}

api_enum! {
    pub enum LifecycleEvent {
        /// Always the first event after `listen`, once.
        Started { cold: bool, launch_uri: Option<String> },
        Foreground,
        Background,
        /// The app is about to be suspended. Persist before `deadline_ms` from now.
        Suspending { deadline_ms: u32 },
        /// 1 is a hint, 3 is about to be killed.
        MemoryWarning { level: u8 },
        Terminating,
        OsUserChanged { id: String },
        AppUpdated { from: String, to: String },
        /// Locale or size class changed.
        ConfigChanged,
    }
}

// ---- The interfaces ------------------------------------------------------------------------

/// The adapter contract, listed once. Each generator expands it: [`define_adapters`] into Rust
/// traits (UniFFI callback interfaces or foreign traits under the `uniffi` feature), `meta` into
/// the list the TypeScript generator reads. `host` marks what the app implements, `core` what
/// the core implements and hands to the app. Every method takes `&self`; arguments and returns
/// are written as UniFFI sees them. A new method or adapter is a MINOR `CORE_ABI` bump; changing one is MAJOR.
#[macro_export]
macro_rules! core_adapters {
    ($callback:ident) => {
        $callback! {
            core
            /// Where an adapter sends its events. The core implements it and passes it to
            /// `listen`; a second `listen` replaces the first. Never call it from inside a call
            /// the core made; any thread is fine.
            trait AdapterEvents {
                fn on_event(event: AdapterEvent) -> ();
            }

            host
            /// Loads, plays, seeks and reports (core/05 section 3.1). Subtitles are drawn by the
            /// engine side; the core only selects and times them.
            trait PlayerEngine {
                fn capabilities() -> PlayerEngineCaps;
                fn listen(events: Arc<dyn AdapterEvents>) -> ();
                /// Returns a work number at once; `WorkDone` when ready to play.
                fn load(request: EngineLoad) -> Result<u32, AdapterError>;
                fn play() -> Result<(), AdapterError>;
                fn pause() -> Result<(), AdapterError>;
                fn seek(position_ms: u32) -> Result<(), AdapterError>;
                /// Only if `capabilities()` allows choosing tracks.
                fn select_audio(track: String) -> Result<(), AdapterError>;
                /// None turns subtitles off. Only if `capabilities()` allows choosing tracks.
                fn select_subtitle(track: Option<String>) -> Result<(), AdapterError>;
                /// Only if `capabilities()` allows changing the rate.
                fn set_rate(rate: f32) -> Result<(), AdapterError>;
                fn stop() -> Result<(), AdapterError>;
            }

            host
            /// What the screen accepts, and switching its mode (3.2).
            trait DisplayCaps {
                fn capabilities() -> DisplayCapsReport;
                fn listen(events: Arc<dyn AdapterEvents>) -> ();
                /// Needs `SeamlessOnly` or `Full`. The outcome comes as `DisplaySwitched`.
                fn request(request: DisplayRequest) -> Result<u32, AdapterError>;
                /// Puts back the mode from before. Safe at any time, any number of times, and
                /// on every device, even one with no control.
                fn restore() -> Result<(), AdapterError>;
            }

            host
            /// What the audio route accepts (3.3).
            trait AudioOutputCaps {
                fn capabilities() -> AudioOutputReport;
                fn listen(events: Arc<dyn AdapterEvents>) -> ();
                /// Needs `Passthrough`, or `Exclusive` when asked for. `WorkDone` once ready.
                fn prepare(request: AudioRequest) -> Result<u32, AdapterError>;
            }

            host
            /// Now Playing and the system's media controls (3.4).
            trait MediaSession {
                fn capabilities() -> MediaSessionCaps;
                fn listen(events: Arc<dyn AdapterEvents>) -> ();
                /// Only if `capabilities()` says the system shows Now Playing.
                fn publish(now: NowPlaying) -> Result<(), AdapterError>;
                /// Safe at any time.
                fn clear() -> Result<(), AdapterError>;
            }

            host
            /// Where the core's files go, and how long they last (3.6).
            trait FileStore {
                fn capabilities() -> FileStoreCaps;
                fn listen(events: Arc<dyn AdapterEvents>) -> ();
                fn free_mib() -> Result<u32, AdapterError>;
            }

            host
            /// The local network and the connection (3.7). HTTP and WebSocket run in the core.
            trait NetworkAccess {
                fn capabilities() -> NetworkCaps;
                fn listen(events: Arc<dyn AdapterEvents>) -> ();
                fn local_network_status() -> Result<LocalNetworkStatus, AdapterError>;
                /// Only where the OS asks before the app may reach the LAN. `WorkDone` once the
                /// person answered, after a `LocalNetworkChanged`.
                fn request_local_network() -> Result<u32, AdapterError>;
                fn reachability() -> Result<NetState, AdapterError>;
            }

            host
            /// Downloads and sync while the app is not in front (3.8).
            trait BackgroundWork {
                fn capabilities() -> BackgroundCaps;
                fn listen(events: Arc<dyn AdapterEvents>) -> ();
                /// Needs the task's kind in `kinds`.
                fn schedule(task: BgTask) -> Result<u32, AdapterError>;
                /// Safe for work that already ended. Cancelled work sends `WorkFailed`.
                fn cancel(work: u32) -> Result<(), AdapterError>;
            }

            host
            /// Home rows, Top Shelf, widgets, and links into the app (3.9).
            trait LauncherIntegration {
                fn capabilities() -> LauncherCaps;
                fn listen(events: Arc<dyn AdapterEvents>) -> ();
                /// Needs at least one hook.
                fn publish(feed: BrowseFeed) -> Result<(), AdapterError>;
            }

            host
            /// What input exists and what keys mean (3.10). Focus stays in the surface.
            trait InputModel {
                fn capabilities() -> InputCaps;
                /// Each code once. A device whose `back_key` is Yes maps a key to `Back`.
                fn key_map() -> Result<Vec<KeyBinding>, AdapterError>;
                fn text_entry_routes() -> Result<Vec<TextEntryRoute>, AdapterError>;
            }

            host
            /// Screen readers and accessibility settings (3.11).
            trait A11yBridge {
                fn capabilities() -> A11yCaps;
                fn listen(events: Arc<dyn AdapterEvents>) -> ();
                /// Needs `settings`.
                fn settings() -> Result<A11ySettings, AdapterError>;
                /// Needs `announce`.
                fn announce(text: String, politeness: Politeness) -> Result<(), AdapterError>;
            }

            host
            /// Local notifications (3.12). Push registration is reserved.
            trait Notifications {
                fn capabilities() -> NotificationCaps;
                /// Needs `local`.
                fn notify(notification: LocalNotification) -> Result<(), AdapterError>;
                /// Needs `local`. Safe for an id that isn't showing.
                fn cancel(id: String) -> Result<(), AdapterError>;
            }

            host
            /// Sending playback to another screen (3.13). The receiver side is reserved.
            trait CastHandoff {
                fn capabilities() -> CastCaps;
                fn listen(events: Arc<dyn AdapterEvents>) -> ();
                /// Needs `sender`. Only kinds `capabilities()` lists.
                fn targets() -> Result<Vec<CastTarget>, AdapterError>;
                /// Needs `sender`. `WorkDone` once the target has it.
                fn send(session_id: String, target_id: String) -> Result<u32, AdapterError>;
            }

            host
            /// Store purchases, if the business model needs them (3.14).
            trait Entitlements {
                fn capabilities() -> EntitlementCaps;
                /// `Free` when there is no store.
                fn current() -> Result<Entitlement, AdapterError>;
            }

            host
            /// Where telemetry goes: the local ring buffer unless the person opted in (3.15).
            trait TelemetrySink {
                fn capabilities() -> TelemetryCaps;
                /// One event from the core's schema, as JSON. Never `NotSupported`.
                fn emit(event_json: String) -> Result<(), AdapterError>;
            }

            host
            /// Start, foreground, background, suspend, low memory (3.16). Events only.
            trait Lifecycle {
                fn capabilities() -> LifecycleCaps;
                /// `Started` comes first, once, even when the app started before `listen`.
                fn listen(events: Arc<dyn AdapterEvents>) -> ();
            }
        }
    };
}

/// Expands [`core_adapters!`] into Rust traits. With the `uniffi` feature each one is a foreign
/// trait, so Swift and Kotlin get a protocol or interface to implement.
macro_rules! define_adapters {
    ($(
        $side:ident
        $(#[doc = $td:literal])*
        trait $name:ident {
            $( $(#[doc = $md:literal])* fn $m:ident ( $($a:ident : $at:ty),* ) -> $r:ty ; )*
        }
    )*) => {
        $(
            define_adapter! {
                $side
                $(#[doc = $td])*
                #[allow(clippy::unused_unit)]
                pub trait $name: Send + Sync {
                    $( $(#[doc = $md])* fn $m(&self, $($a: $at),*) -> $r; )*
                }
            }
        )*
    };
}

/// One trait from [`core_adapters!`]. `host` traits are implemented by the app only, so they are
/// UniFFI callback interfaces: one-way, with no wrapper class or handle map for a Rust object
/// passed back out, which keeps the shipped library small (CORE-014). `core` traits are
/// implemented by the core and handed to the app, so they are foreign traits.
macro_rules! define_adapter {
    (host $item:item) => {
        #[cfg_attr(feature = "uniffi", uniffi::export(callback_interface))]
        $item
    };
    (core $item:item) => {
        #[cfg_attr(feature = "uniffi", uniffi::export(with_foreign))]
        $item
    };
}

use std::sync::Arc;

core_adapters!(define_adapters);
