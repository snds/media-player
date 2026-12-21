//! A fake for every adapter in the contract (core/05 section 1 rule 5).
//!
//! Each fake is built from the capabilities it reports, and keeps the rules: calls the
//! capabilities rule out answer `NotSupported`, long work returns a number at once and finishes
//! later on the fake's own thread, and events never come from inside a call. Work always
//! succeeds. [`Faults`] makes a fake break one rule, for the tests that show a suite catches it.

use core_api::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};

/// Rules a fake can be told to break.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Faults {
    /// Answers calls its capabilities rule out, instead of `NotSupported`.
    pub ignores_caps: bool,
    /// Sends events from inside the call that caused them.
    pub calls_back_inside: bool,
    /// Sends every outcome twice (and `Started` twice).
    pub double_outcome: bool,
    /// Refuses a call the contract says always works: `restore`, `clear`, `cancel`, `emit`,
    /// `free_mib`, keeping a 4 KB secret.
    pub refuses_must_work: bool,
}

type Listener = Arc<Mutex<Option<Arc<dyn AdapterEvents>>>>;

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// What every fake shares: its faults, its work numbers, and a thread that delivers events in
/// order once the call that caused them has returned.
struct Base {
    faults: Faults,
    next_work: AtomicU32,
    listener: Listener,
    outbox: Mutex<Sender<AdapterEvent>>,
}

impl std::fmt::Debug for Base {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Base")
            .field("faults", &self.faults)
            .field("next_work", &self.next_work)
            .finish_non_exhaustive()
    }
}

impl Base {
    fn new(faults: Faults) -> Base {
        let listener: Listener = Arc::new(Mutex::new(None));
        let (tx, rx) = channel::<AdapterEvent>();
        let to = listener.clone();
        // Ends when the fake, and so the sender, is dropped.
        std::thread::spawn(move || {
            for event in rx {
                let l = locked(&to).clone();
                if let Some(l) = l {
                    l.on_event(event);
                }
            }
        });
        Base {
            faults,
            next_work: AtomicU32::new(1),
            listener,
            outbox: Mutex::new(tx),
        }
    }

    fn listen(&self, events: Arc<dyn AdapterEvents>) {
        *locked(&self.listener) = Some(events);
    }

    /// Sends an event after the current call returns, or inside it with `calls_back_inside`.
    fn emit(&self, event: AdapterEvent) {
        if self.faults.calls_back_inside {
            let l = locked(&self.listener).clone();
            if let Some(l) = l {
                l.on_event(event);
            }
        } else {
            let _ = locked(&self.outbox).send(event);
        }
    }

    /// Sends an outcome: once, or twice with `double_outcome`.
    fn outcome(&self, event: AdapterEvent) {
        if self.faults.double_outcome {
            self.emit(event.clone());
        }
        self.emit(event);
    }

    /// A new work number, finished with `WorkDone` later.
    fn work(&self) -> u32 {
        let work = self.next_work.fetch_add(1, Ordering::Relaxed);
        self.outcome(AdapterEvent::WorkDone { work });
        work
    }

    /// `NotSupported` unless `allowed`, or `ignores_caps`.
    fn gate(&self, allowed: bool) -> Result<(), AdapterError> {
        if allowed || self.faults.ignores_caps {
            Ok(())
        } else {
            Err(AdapterError::NotSupported)
        }
    }

    /// `Ok`, unless `refuses_must_work`.
    fn must_work(&self) -> Result<(), AdapterError> {
        if self.faults.refuses_must_work {
            Err(AdapterError::NotSupported)
        } else {
            Ok(())
        }
    }
}

fn fact(name: &str) -> FactName {
    FactName {
        name: name.to_owned(),
        state: FactState::Yes,
        source: FactSource::Probe,
    }
}

fn flag(state: FactState) -> FactFlag {
    FactFlag {
        state,
        source: FactSource::Default,
    }
}

/// Declares a fake: its struct, `new(caps)`, `with_faults` and `capabilities()`.
macro_rules! fake {
    ($(#[$meta:meta])* $fake:ident, $caps:ty { $($field:ident : $ty:ty = $init:expr),* $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug)]
        pub struct $fake {
            pub caps: $caps,
            base: Base,
            $($field: $ty,)*
        }

        impl $fake {
            pub fn new(caps: $caps) -> $fake {
                $fake { caps, base: Base::new(Faults::default()), $($field: $init,)* }
            }

            /// The same fake, breaking the rules `faults` names.
            pub fn with_faults(mut self, faults: Faults) -> $fake {
                self.base = Base::new(faults);
                self
            }
        }
    };
}

// ---- PlayerEngine --------------------------------------------------------------------------

fake!(
    /// Loads anything, at once. Plays nothing.
    FakePlayerEngine, PlayerEngineCaps { state: Mutex<EngineState> = Mutex::new(EngineState::Idle) }
);

impl FakePlayerEngine {
    /// Every call works.
    pub fn full() -> FakePlayerEngine {
        FakePlayerEngine::new(PlayerEngineCaps {
            engine_id: "fake".into(),
            containers: vec![fact("mkv"), fact("mp4")],
            video: vec![fact("h264"), fact("hevc")],
            audio: vec![fact("aac"), fact("eac3")],
            subtitles: vec![fact("srt")],
            select_tracks: true,
            set_rate: true,
        })
    }

    /// No track selection and no rate.
    pub fn none() -> FakePlayerEngine {
        FakePlayerEngine::new(PlayerEngineCaps {
            engine_id: "fake-basic".into(),
            containers: vec![fact("mp4")],
            video: vec![fact("h264")],
            audio: vec![fact("aac")],
            subtitles: vec![],
            select_tracks: false,
            set_rate: false,
        })
    }

    fn set(&self, state: EngineState) {
        *locked(&self.state) = state;
        self.base.emit(AdapterEvent::EngineState { state });
    }
}

impl PlayerEngine for FakePlayerEngine {
    fn capabilities(&self) -> PlayerEngineCaps {
        self.caps.clone()
    }
    fn listen(&self, events: Arc<dyn AdapterEvents>) {
        self.base.listen(events);
    }
    fn load(&self, _request: EngineLoad) -> Result<u32, AdapterError> {
        self.set(EngineState::Loading);
        let work = self.base.work();
        self.set(EngineState::Ready);
        Ok(work)
    }
    fn play(&self) -> Result<(), AdapterError> {
        self.set(EngineState::Playing);
        Ok(())
    }
    fn pause(&self) -> Result<(), AdapterError> {
        self.set(EngineState::Paused);
        Ok(())
    }
    fn seek(&self, position_ms: u32) -> Result<(), AdapterError> {
        self.base.emit(AdapterEvent::EnginePosition { position_ms });
        Ok(())
    }
    fn select_audio(&self, _track: String) -> Result<(), AdapterError> {
        self.base.gate(self.caps.select_tracks)
    }
    fn select_subtitle(&self, _track: Option<String>) -> Result<(), AdapterError> {
        self.base.gate(self.caps.select_tracks)
    }
    fn set_rate(&self, _rate: f32) -> Result<(), AdapterError> {
        self.base.gate(self.caps.set_rate)
    }
    fn stop(&self) -> Result<(), AdapterError> {
        self.set(EngineState::Idle);
        Ok(())
    }
}

// ---- DisplayCaps ---------------------------------------------------------------------------

fake!(
    /// Switches at once, and always takes 10 ms.
    FakeDisplayCaps, DisplayCapsReport {}
);

impl FakeDisplayCaps {
    pub fn full() -> FakeDisplayCaps {
        FakeDisplayCaps::new(DisplayCapsReport {
            control: DisplayControl::Full,
            hdr_accepted: vec![fact("hdr10"), fact("hlg")],
            match_frame_rate: flag(FactState::Yes),
            peak_nits: Some(FactCount {
                value: 1000,
                state: FactState::Yes,
                source: FactSource::ModelTable,
            }),
        })
    }

    pub fn none() -> FakeDisplayCaps {
        FakeDisplayCaps::new(DisplayCapsReport {
            control: DisplayControl::NoControl,
            hdr_accepted: vec![],
            match_frame_rate: flag(FactState::Unknown),
            peak_nits: None,
        })
    }
}

impl DisplayCaps for FakeDisplayCaps {
    fn capabilities(&self) -> DisplayCapsReport {
        self.caps.clone()
    }
    fn listen(&self, events: Arc<dyn AdapterEvents>) {
        self.base.listen(events);
    }
    fn request(&self, _request: DisplayRequest) -> Result<u32, AdapterError> {
        self.base.gate(matches!(
            self.caps.control,
            DisplayControl::SeamlessOnly | DisplayControl::Full
        ))?;
        let work = self.base.next_work.fetch_add(1, Ordering::Relaxed);
        self.base.outcome(AdapterEvent::DisplaySwitched {
            work,
            outcome: SwitchOutcome::Done { took_ms: 10 },
        });
        Ok(work)
    }
    fn restore(&self) -> Result<(), AdapterError> {
        self.base.must_work()
    }
}

// ---- AudioOutputCaps -----------------------------------------------------------------------

fake!(FakeAudioOutputCaps, AudioOutputReport {});

impl FakeAudioOutputCaps {
    pub fn full() -> FakeAudioOutputCaps {
        FakeAudioOutputCaps::new(AudioOutputReport {
            control: AudioControl::Exclusive,
            route: "hdmi".into(),
            passthrough: vec![fact("ac3"), fact("eac3"), fact("truehd")],
            pcm_max_channels: FactCount {
                value: 8,
                state: FactState::Yes,
                source: FactSource::Probe,
            },
            spatial: flag(FactState::No),
            mat_available: flag(FactState::No),
        })
    }

    pub fn none() -> FakeAudioOutputCaps {
        FakeAudioOutputCaps::new(AudioOutputReport {
            control: AudioControl::NoControl,
            route: "speaker".into(),
            passthrough: vec![],
            pcm_max_channels: FactCount {
                value: 2,
                state: FactState::Unknown,
                source: FactSource::Default,
            },
            spatial: flag(FactState::Unknown),
            mat_available: flag(FactState::Unknown),
        })
    }
}

impl AudioOutputCaps for FakeAudioOutputCaps {
    fn capabilities(&self) -> AudioOutputReport {
        self.caps.clone()
    }
    fn listen(&self, events: Arc<dyn AdapterEvents>) {
        self.base.listen(events);
    }
    fn prepare(&self, request: AudioRequest) -> Result<u32, AdapterError> {
        let allowed = match self.caps.control {
            AudioControl::NoControl => false,
            AudioControl::Passthrough => !request.exclusive,
            AudioControl::Exclusive => true,
        };
        self.base.gate(allowed)?;
        Ok(self.base.work())
    }
}

// ---- MediaSession --------------------------------------------------------------------------

fake!(FakeMediaSession, MediaSessionCaps { shown: Mutex<Option<NowPlaying>> = Mutex::new(None) });

impl FakeMediaSession {
    pub fn full() -> FakeMediaSession {
        FakeMediaSession::new(MediaSessionCaps {
            now_playing: true,
            commands: vec![
                MediaCommandKind::Play,
                MediaCommandKind::Pause,
                MediaCommandKind::SeekTo,
            ],
        })
    }

    pub fn none() -> FakeMediaSession {
        FakeMediaSession::new(MediaSessionCaps {
            now_playing: false,
            commands: vec![],
        })
    }
}

impl MediaSession for FakeMediaSession {
    fn capabilities(&self) -> MediaSessionCaps {
        self.caps.clone()
    }
    fn listen(&self, events: Arc<dyn AdapterEvents>) {
        self.base.listen(events);
    }
    fn publish(&self, now: NowPlaying) -> Result<(), AdapterError> {
        self.base.gate(self.caps.now_playing)?;
        *locked(&self.shown) = Some(now);
        Ok(())
    }
    fn clear(&self) -> Result<(), AdapterError> {
        self.base.must_work()?;
        *locked(&self.shown) = None;
        Ok(())
    }
}

// ---- SecureStore ---------------------------------------------------------------------------

/// The core's own `SecureStore` trait (CORE-024), in memory.
#[derive(Debug, Default)]
pub struct FakeSecureStore {
    kept: Mutex<HashMap<String, String>>,
    faults: Faults,
}

impl FakeSecureStore {
    pub fn with_faults(faults: Faults) -> FakeSecureStore {
        FakeSecureStore {
            kept: Mutex::default(),
            faults,
        }
    }
}

impl SecureStore for FakeSecureStore {
    fn get(&self, key: String) -> Option<String> {
        locked(&self.kept).get(&key).cloned()
    }
    fn set(&self, key: String, value: String) -> bool {
        // With `refuses_must_work`, a store too small for a 4 KB value.
        if self.faults.refuses_must_work && value.len() > 1024 {
            return false;
        }
        locked(&self.kept).insert(key, value);
        true
    }
    fn delete(&self, key: String) {
        locked(&self.kept).remove(&key);
    }
}

// ---- FileStore -----------------------------------------------------------------------------

fake!(FakeFileStore, FileStoreCaps {});

impl FakeFileStore {
    /// A phone or desktop: everything durable, with downloads.
    pub fn full() -> FakeFileStore {
        let durable = |p: &str| StoreLocation {
            path: Some(p.into()),
            durability: Durability::Durable,
        };
        FakeFileStore::new(FileStoreCaps {
            database: durable("/data/db"),
            cache: StoreLocation {
                path: Some("/data/cache".into()),
                durability: Durability::Purgeable,
            },
            downloads: Some(durable("/data/downloads")),
            guaranteed_kib: None,
        })
    }

    /// tvOS: the database is purgeable, about 500 KB is kept, no downloads.
    pub fn none() -> FakeFileStore {
        let purgeable = |p: &str| StoreLocation {
            path: Some(p.into()),
            durability: Durability::Purgeable,
        };
        FakeFileStore::new(FileStoreCaps {
            database: purgeable("/Caches/db"),
            cache: purgeable("/Caches/cache"),
            downloads: None,
            guaranteed_kib: Some(500),
        })
    }
}

impl FileStore for FakeFileStore {
    fn capabilities(&self) -> FileStoreCaps {
        self.caps.clone()
    }
    fn listen(&self, events: Arc<dyn AdapterEvents>) {
        self.base.listen(events);
    }
    fn free_mib(&self) -> Result<u32, AdapterError> {
        self.base.must_work()?;
        Ok(2048)
    }
}

// ---- NetworkAccess -------------------------------------------------------------------------

fake!(FakeNetworkAccess, NetworkCaps {
    status: Mutex<LocalNetworkStatus> = Mutex::new(LocalNetworkStatus::NotAsked)
});

impl FakeNetworkAccess {
    /// iOS: asks before the LAN, has mDNS. The person says yes.
    pub fn full() -> FakeNetworkAccess {
        FakeNetworkAccess::new(NetworkCaps {
            local_network_prompt: true,
            mdns: true,
            ssdp: true,
            cleartext_lan: true,
            self_signed_pinning: true,
            allowed_domains: vec![],
        })
    }

    /// The browser: nothing.
    pub fn none() -> FakeNetworkAccess {
        let fake = FakeNetworkAccess::new(NetworkCaps {
            local_network_prompt: false,
            mdns: false,
            ssdp: false,
            cleartext_lan: false,
            self_signed_pinning: false,
            allowed_domains: vec![],
        });
        *locked(&fake.status) = LocalNetworkStatus::NotNeeded;
        fake
    }
}

impl NetworkAccess for FakeNetworkAccess {
    fn capabilities(&self) -> NetworkCaps {
        self.caps.clone()
    }
    fn listen(&self, events: Arc<dyn AdapterEvents>) {
        self.base.listen(events);
    }
    fn local_network_status(&self) -> Result<LocalNetworkStatus, AdapterError> {
        Ok(*locked(&self.status))
    }
    fn request_local_network(&self) -> Result<u32, AdapterError> {
        self.base.gate(self.caps.local_network_prompt)?;
        *locked(&self.status) = LocalNetworkStatus::Granted;
        self.base.emit(AdapterEvent::LocalNetworkChanged {
            status: LocalNetworkStatus::Granted,
        });
        Ok(self.base.work())
    }
    fn reachability(&self) -> Result<NetState, AdapterError> {
        Ok(NetState {
            kind: NetKind::Wifi,
            metered: false,
            constrained: false,
        })
    }
}

// ---- BackgroundWork ------------------------------------------------------------------------

fake!(FakeBackgroundWork, BackgroundCaps {});

impl FakeBackgroundWork {
    pub fn full() -> FakeBackgroundWork {
        FakeBackgroundWork::new(BackgroundCaps {
            kinds: vec![BgKind::Download, BgKind::SyncPush, BgKind::Housekeeping],
            survives_relaunch: true,
        })
    }

    /// tvOS and TV web.
    pub fn none() -> FakeBackgroundWork {
        FakeBackgroundWork::new(BackgroundCaps {
            kinds: vec![],
            survives_relaunch: false,
        })
    }
}

impl BackgroundWork for FakeBackgroundWork {
    fn capabilities(&self) -> BackgroundCaps {
        self.caps.clone()
    }
    fn listen(&self, events: Arc<dyn AdapterEvents>) {
        self.base.listen(events);
    }
    fn schedule(&self, task: BgTask) -> Result<u32, AdapterError> {
        self.base.gate(self.caps.kinds.contains(&task.kind))?;
        Ok(self.base.work())
    }
    fn cancel(&self, _work: u32) -> Result<(), AdapterError> {
        self.base.must_work()
    }
}

// ---- LauncherIntegration -------------------------------------------------------------------

fake!(FakeLauncherIntegration, LauncherCaps {});

impl FakeLauncherIntegration {
    pub fn full() -> FakeLauncherIntegration {
        FakeLauncherIntegration::new(LauncherCaps {
            hooks: vec![LauncherHook {
                name: "engage".into(),
                max_items: Some(5),
            }],
            deep_links: true,
        })
    }

    pub fn none() -> FakeLauncherIntegration {
        FakeLauncherIntegration::new(LauncherCaps {
            hooks: vec![],
            deep_links: false,
        })
    }
}

impl LauncherIntegration for FakeLauncherIntegration {
    fn capabilities(&self) -> LauncherCaps {
        self.caps.clone()
    }
    fn listen(&self, events: Arc<dyn AdapterEvents>) {
        self.base.listen(events);
    }
    fn publish(&self, _feed: BrowseFeed) -> Result<(), AdapterError> {
        self.base.gate(!self.caps.hooks.is_empty())
    }
}

// ---- InputModel ----------------------------------------------------------------------------

fake!(FakeInputModel, InputCaps {});

impl FakeInputModel {
    /// A TV remote.
    pub fn full() -> FakeInputModel {
        let yes = flag(FactState::Yes);
        let no = flag(FactState::No);
        FakeInputModel::new(InputCaps {
            dpad: yes.clone(),
            pointer: no.clone(),
            touch: no.clone(),
            keyboard: no.clone(),
            gamepad: no.clone(),
            voice_search: yes.clone(),
            number_keys: no.clone(),
            color_keys: no.clone(),
            media_keys: yes.clone(),
            back_key: yes,
            menu_key: no,
        })
    }

    /// Nobody knows anything.
    pub fn none() -> FakeInputModel {
        let unknown = flag(FactState::Unknown);
        FakeInputModel::new(InputCaps {
            dpad: unknown.clone(),
            pointer: unknown.clone(),
            touch: unknown.clone(),
            keyboard: unknown.clone(),
            gamepad: unknown.clone(),
            voice_search: unknown.clone(),
            number_keys: unknown.clone(),
            color_keys: unknown.clone(),
            media_keys: unknown.clone(),
            back_key: unknown.clone(),
            menu_key: unknown,
        })
    }
}

impl InputModel for FakeInputModel {
    fn capabilities(&self) -> InputCaps {
        self.caps.clone()
    }
    fn key_map(&self) -> Result<Vec<KeyBinding>, AdapterError> {
        if self.caps.back_key.state != FactState::Yes {
            return Ok(vec![]);
        }
        let mut keys = vec![
            KeyBinding {
                code: 461,
                verb: InputVerb::Back,
            },
            KeyBinding {
                code: 13,
                verb: InputVerb::Select,
            },
        ];
        if self.base.faults.ignores_caps {
            // A second meaning for the same key.
            keys.push(KeyBinding {
                code: 461,
                verb: InputVerb::Menu,
            });
        }
        Ok(keys)
    }
    fn text_entry_routes(&self) -> Result<Vec<TextEntryRoute>, AdapterError> {
        Ok(vec![TextEntryRoute::OnScreenKeyboard])
    }
}

// ---- A11yBridge ----------------------------------------------------------------------------

fake!(FakeA11yBridge, A11yCaps {});

impl FakeA11yBridge {
    pub fn full() -> FakeA11yBridge {
        FakeA11yBridge::new(A11yCaps {
            announce: true,
            settings: true,
        })
    }

    pub fn none() -> FakeA11yBridge {
        FakeA11yBridge::new(A11yCaps {
            announce: false,
            settings: false,
        })
    }
}

impl A11yBridge for FakeA11yBridge {
    fn capabilities(&self) -> A11yCaps {
        self.caps.clone()
    }
    fn listen(&self, events: Arc<dyn AdapterEvents>) {
        self.base.listen(events);
    }
    fn settings(&self) -> Result<A11ySettings, AdapterError> {
        self.base.gate(self.caps.settings)?;
        Ok(A11ySettings {
            screen_reader: false,
            reduce_motion: true,
            larger_text: false,
            bold_text: false,
            high_contrast: false,
        })
    }
    fn announce(&self, _text: String, _politeness: Politeness) -> Result<(), AdapterError> {
        self.base.gate(self.caps.announce)
    }
}

// ---- Notifications -------------------------------------------------------------------------

fake!(FakeNotifications, NotificationCaps {
    showing: Mutex<Vec<String>> = Mutex::new(Vec::new())
});

impl FakeNotifications {
    pub fn full() -> FakeNotifications {
        FakeNotifications::new(NotificationCaps {
            local: true,
            push: PushChannel::Apns,
        })
    }

    pub fn none() -> FakeNotifications {
        FakeNotifications::new(NotificationCaps {
            local: false,
            push: PushChannel::NoPush,
        })
    }
}

impl Notifications for FakeNotifications {
    fn capabilities(&self) -> NotificationCaps {
        self.caps.clone()
    }
    fn notify(&self, notification: LocalNotification) -> Result<(), AdapterError> {
        self.base.gate(self.caps.local)?;
        let mut showing = locked(&self.showing);
        showing.retain(|id| *id != notification.id);
        showing.push(notification.id);
        Ok(())
    }
    fn cancel(&self, id: String) -> Result<(), AdapterError> {
        self.base.gate(self.caps.local)?;
        locked(&self.showing).retain(|shown| *shown != id);
        Ok(())
    }
}

// ---- CastHandoff ---------------------------------------------------------------------------

fake!(FakeCastHandoff, CastCaps {});

impl FakeCastHandoff {
    pub fn full() -> FakeCastHandoff {
        FakeCastHandoff::new(CastCaps {
            sender: true,
            receiver: true,
            target_kinds: vec![CastTargetKind::OurApp, CastTargetKind::CastReceiver],
        })
    }

    /// A TV: a target only.
    pub fn none() -> FakeCastHandoff {
        FakeCastHandoff::new(CastCaps {
            sender: false,
            receiver: true,
            target_kinds: vec![],
        })
    }
}

impl CastHandoff for FakeCastHandoff {
    fn capabilities(&self) -> CastCaps {
        self.caps.clone()
    }
    fn listen(&self, events: Arc<dyn AdapterEvents>) {
        self.base.listen(events);
    }
    fn targets(&self) -> Result<Vec<CastTarget>, AdapterError> {
        self.base.gate(self.caps.sender)?;
        let mut targets = vec![CastTarget {
            id: "living-room".into(),
            name: "Living room".into(),
            kind: CastTargetKind::OurApp,
        }];
        if self.base.faults.ignores_caps {
            // A kind it never said it sends to.
            targets.push(CastTarget {
                id: "kitchen".into(),
                name: "Kitchen".into(),
                kind: CastTargetKind::AirPlayReceiver,
            });
        }
        Ok(targets)
    }
    fn send(&self, _session_id: String, _target_id: String) -> Result<u32, AdapterError> {
        self.base.gate(self.caps.sender)?;
        Ok(self.base.work())
    }
}

// ---- Entitlements --------------------------------------------------------------------------

fake!(FakeEntitlements, EntitlementCaps {});

impl FakeEntitlements {
    pub fn full() -> FakeEntitlements {
        FakeEntitlements::new(EntitlementCaps { store: true })
    }

    /// The default: free, nothing to buy.
    pub fn none() -> FakeEntitlements {
        FakeEntitlements::new(EntitlementCaps { store: false })
    }
}

impl Entitlements for FakeEntitlements {
    fn capabilities(&self) -> EntitlementCaps {
        self.caps.clone()
    }
    fn current(&self) -> Result<Entitlement, AdapterError> {
        if self.caps.store || self.base.faults.ignores_caps {
            Ok(Entitlement::Paid {
                product_id: "plus".into(),
            })
        } else {
            Ok(Entitlement::Free)
        }
    }
}

// ---- TelemetrySink -------------------------------------------------------------------------

fake!(FakeTelemetrySink, TelemetryCaps { ring: Mutex<Vec<String>> = Mutex::new(Vec::new()) });

impl FakeTelemetrySink {
    /// The default: the local ring only.
    pub fn full() -> FakeTelemetrySink {
        FakeTelemetrySink::new(TelemetryCaps {
            destination: TelemetryDestination::LocalRing,
        })
    }

    pub fn none() -> FakeTelemetrySink {
        FakeTelemetrySink::full()
    }
}

impl TelemetrySink for FakeTelemetrySink {
    fn capabilities(&self) -> TelemetryCaps {
        self.caps.clone()
    }
    fn emit(&self, event_json: String) -> Result<(), AdapterError> {
        self.base.must_work()?;
        locked(&self.ring).push(event_json);
        Ok(())
    }
}

// ---- Lifecycle -----------------------------------------------------------------------------

fake!(FakeLifecycle, LifecycleCaps {});

impl FakeLifecycle {
    pub fn full() -> FakeLifecycle {
        FakeLifecycle::new(LifecycleCaps {
            suspend_deadline: true,
            memory_warnings: true,
            os_user: true,
        })
    }

    pub fn none() -> FakeLifecycle {
        FakeLifecycle::new(LifecycleCaps {
            suspend_deadline: false,
            memory_warnings: false,
            os_user: false,
        })
    }
}

impl Lifecycle for FakeLifecycle {
    fn capabilities(&self) -> LifecycleCaps {
        self.caps.clone()
    }
    fn listen(&self, events: Arc<dyn AdapterEvents>) {
        self.base.listen(events);
        self.base.outcome(AdapterEvent::Lifecycle {
            event: LifecycleEvent::Started {
                cold: true,
                launch_uri: None,
            },
        });
    }
}
