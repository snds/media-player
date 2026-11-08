//! What the facade calls do, in plain Rust with no binding code.
//!
//! This is the small real start of the boundary. It drives the real sync engine with the
//! simple in-memory store until CORE-030. The runtime actor from core/01 does not exist
//! yet, so calls run in place, under a lock, rather than on a single worker.
//!
//! Every `CoreError` the facade hands a surface is also written to the local log ring
//! (CORE-082), with its catalogue code, so a diagnostics bundle (CORE-083) can show it later.
//! Nothing is sent anywhere. Hosts keep the ring across restarts with
//! [`Core::logs_json_lines`] and [`Core::restore_logs`]. Those are Rust-side hooks for now;
//! they cross the boundary with CORE-083.

use crate::types::*;
use core_diagnostics::{Level, LogEntry, LogLimits, LogRing};
use core_sync::{
    DeviceId, EngineConfig, ItemId, MemoryStore, ProfileId, StoreError, SyncEngine, UserAction,
};
use std::collections::BTreeMap;
use std::sync::Mutex;

/// The host's clock. WebAssembly has no system clock of its own, so each host brings one.
pub trait TimeSource: Send + Sync {
    fn now_ms(&self) -> u64;
}

/// FNV-1a. Turns the host's string ids into the numbers the sync engine uses, the same
/// way on every platform.
fn stable_id(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

struct Inner {
    engine: SyncEngine<MemoryStore>,
    versions: BTreeMap<String, u32>,
    problem: Option<CoreError>,
    pending: Vec<ScreenChange>,
}

pub struct Core {
    inner: Mutex<Inner>,
    log: Mutex<LogRing>,
    time: Box<dyn TimeSource>,
}

impl std::fmt::Debug for Core {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Core").finish_non_exhaustive()
    }
}

fn store_problem(e: &StoreError) -> CoreError {
    CoreError::from_catalogue(
        core_errors::ErrorCode::StoreFailed,
        format!(
            "Your progress could not be saved on this device. ({})",
            e.detail
        ),
    )
}

fn screen_key(screen: &ScreenId) -> String {
    match screen {
        ScreenId::SyncStatus => "syncStatus".to_owned(),
        ScreenId::PlayState { item } => format!("playState/{item}"),
    }
}

impl Inner {
    fn touch(&mut self, screen: ScreenId) {
        let version = self.versions.entry(screen_key(&screen)).or_insert(0);
        *version += 1;
        let version = *version;
        self.pending.push(ScreenChange { screen, version });
    }
}

impl Core {
    pub fn start(config: CoreConfig, time: Box<dyn TimeSource>) -> Result<Core, CoreError> {
        let device = DeviceId(stable_id(&config.install_id));
        let profile = ProfileId(stable_id(&config.profile_id));
        let engine = SyncEngine::open(MemoryStore::new(), EngineConfig::new(profile), || device)
            .map_err(|e| store_problem(&e))?;
        Ok(Core {
            inner: Mutex::new(Inner {
                engine,
                versions: BTreeMap::new(),
                problem: None,
                pending: Vec::new(),
            }),
            log: Mutex::new(LogRing::default()),
            time,
        })
    }

    fn log(&self) -> std::sync::MutexGuard<'_, LogRing> {
        self.log
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Writes one error to the log ring, with its catalogue code.
    fn note(&self, error: &CoreError) {
        let CoreError::Failed {
            code,
            severity,
            user_text,
            ..
        } = error;
        let level = match severity {
            Severity::Info => Level::Info,
            Severity::Warn => Level::Warn,
            Severity::Blocking => Level::Error,
        };
        let id = core_errors::ErrorCode::from(*code).id();
        let entry = LogEntry::new(self.time.now_ms(), level, "core", user_text).with_code(id);
        self.log().push(entry);
    }

    /// The log ring as JSON lines, oldest first, for the host to keep in its own storage.
    pub fn logs_json_lines(&self) -> String {
        let mut log = self.log();
        log.prune(self.time.now_ms());
        log.to_json_lines()
    }

    /// Puts back what [`Core::logs_json_lines`] wrote before a restart, ahead of anything
    /// logged since. A damaged line is skipped, never fatal.
    pub fn restore_logs(&self, json_lines: &str) {
        let mut log = self.log();
        let mut ring = LogRing::from_json_lines(json_lines, LogLimits::default());
        for entry in log.entries() {
            ring.push(entry.clone());
        }
        ring.prune(self.time.now_ms());
        *log = ring;
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        // A panic while locked leaves the data usable: every step saves before it changes.
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn dispatch(&self, action: Action) {
        let (item, user_action) = match action {
            Action::ReportProgress {
                item,
                position_secs,
            } => (item, UserAction::ReportProgress { position_secs }),
            Action::StartOver { item } => (item, UserAction::StartOver),
            Action::PlayAgain { item } => (item, UserAction::PlayAgain),
            Action::MarkUnwatched { item } => (item, UserAction::MarkUnwatched),
            Action::MarkWatched { item } => (item, UserAction::MarkWatched),
            Action::SetRating { item, rating } => (item, UserAction::SetRating(rating)),
            Action::RemoveFromContinueWatching { item } => {
                (item, UserAction::RemoveFromContinueWatching)
            }
        };
        let now = self.time.now_ms();
        let mut inner = self.lock();
        let outcome = inner.engine.act(&ItemId(item.clone()), user_action, now);
        inner.problem = outcome.err().map(|e| store_problem(&e));
        inner.touch(ScreenId::PlayState { item });
        inner.touch(ScreenId::SyncStatus);
        let problem = inner.problem.clone();
        drop(inner);
        if let Some(problem) = problem {
            self.note(&problem);
        }
    }

    pub fn snapshot(&self, screen: ScreenId) -> ViewState {
        let inner = self.lock();
        match screen {
            ScreenId::SyncStatus => {
                let status = inner.engine.queue_status().ok();
                ViewState::SyncStatus {
                    queued_events: status.map_or(0, |s| u32::try_from(s.len).unwrap_or(u32::MAX)),
                    queue_nearly_full: status.is_some_and(|s| s.warn),
                    problem: inner.problem.clone(),
                }
            }
            ScreenId::PlayState { item } => {
                let view = inner.engine.item_view(&ItemId(item.clone()));
                ViewState::PlayState {
                    item,
                    position_secs: view.position_secs,
                    watched: view.watched,
                    rating: view.rating,
                    in_continue_watching: view.in_continue_watching(),
                }
            }
        }
    }

    pub fn abi_version(&self) -> String {
        crate::CORE_ABI.to_owned()
    }

    /// `async` so the boundary is right from the start. Real calls will wait on the network.
    pub async fn call(&self, request: DirectCall) -> Result<DirectReply, CoreError> {
        let reply = match request {
            DirectCall::ValidateServerAddress { address } => validate_address(&address),
            DirectCall::PlanPlayback { request_json } => plan_playback(&request_json),
            DirectCall::ReadSubtitleSettings { settings_json } => {
                read_subtitle_settings(&settings_json)
            }
            DirectCall::DescribeError { code } => Ok(describe_error(&code)),
        };
        if let Err(e) = &reply {
            self.note(e);
        }
        reply
    }

    /// Screens changed since the last call. Each transport delivers these in its own way.
    pub fn take_changes(&self) -> Vec<ScreenChange> {
        std::mem::take(&mut self.lock().pending)
    }
}

fn bad_request(e: &serde_json::Error) -> CoreError {
    CoreError::from_catalogue(
        core_errors::ErrorCode::BadRequest,
        format!("The app and its core do not match. ({e})"),
    )
}

fn describe_error(code: &str) -> DirectReply {
    let code = core_errors::ErrorCode::from_id(code.trim())
        .unwrap_or(core_errors::ErrorCode::ApiUnknownProblem);
    DirectReply::ErrorEntry {
        entry: code.entry().into(),
    }
}

fn read_subtitle_settings(settings_json: &str) -> Result<DirectReply, CoreError> {
    let settings: core_decision::SubtitleSettings =
        serde_json::from_str(settings_json).map_err(|e| bad_request(&e))?;
    Ok(DirectReply::SubtitleSettings {
        settings: SubtitleSettingsView {
            services: settings.services.iter().map(service_view).collect(),
        },
    })
}

fn ability_view(a: core_decision::SubtitleServiceAbility) -> SubtitleServiceAbilityView {
    use core_decision::SubtitleServiceAbility as A;
    match a {
        A::Search => SubtitleServiceAbilityView::Search,
        A::GenerateNow => SubtitleServiceAbilityView::GenerateNow,
        A::AddToQueue => SubtitleServiceAbilityView::AddToQueue,
    }
}

fn service_view(s: &core_decision::ConnectedSubtitleService) -> ConnectedSubtitleServiceView {
    use core_decision::SubtitleServiceKind as K;
    ConnectedSubtitleServiceView {
        id: s.id.clone(),
        name: s.name.clone(),
        kind: match s.kind {
            K::Library => SubtitleServiceKindView::Library,
            K::AiGenerator => SubtitleServiceKindView::AiGenerator,
        },
        abilities: s.abilities.iter().copied().map(ability_view).collect(),
        can_send_audio: s.abilities.iter().any(|a| a.sends_audio()),
    }
}

fn subtitle_error_view(e: &core_decision::SubtitleError) -> SubtitleErrorView {
    use core_decision::SubtitleNextStep as N;
    SubtitleErrorView {
        track: e.track,
        format: e.format.map(|f| format!("{f:?}")),
        language: e.language.clone(),
        forced: e.forced,
        why: e.problem.as_str().to_owned(),
        next_steps: e
            .next_steps
            .iter()
            .map(|step| match step {
                N::OtherTrack { track, choice } => SubtitleNextStepView::OtherTrack {
                    track: *track,
                    choice_json: serde_json::to_string(choice)
                        .expect("plain data always serialises"),
                },
                N::UseService {
                    service_id,
                    ability,
                    sends_audio,
                } => SubtitleNextStepView::UseService {
                    service_id: service_id.clone(),
                    ability: ability_view(*ability),
                    sends_audio: *sends_audio,
                },
                N::ConnectService => SubtitleNextStepView::ConnectService,
                N::TurnSubtitlesOff { choice } => SubtitleNextStepView::TurnSubtitlesOff {
                    choice_json: serde_json::to_string(choice)
                        .expect("plain data always serialises"),
                },
            })
            .collect(),
    }
}

fn plan_playback(request_json: &str) -> Result<DirectReply, CoreError> {
    let request: core_decision::Request =
        serde_json::from_str(request_json).map_err(|e| bad_request(&e))?;
    Ok(DirectReply::PlaybackPlan {
        plan: plan_view(&core_decision::decide(&request)),
    })
}

fn delivery_label(d: core_decision::Delivery) -> String {
    use core_decision::Delivery as D;
    match d {
        D::DirectPlay => "direct-play",
        D::DirectStream { .. } => "remux",
        D::Transcode { .. } => "transcode",
        D::None => "none",
    }
    .to_owned()
}

fn plan_view(plan: &core_decision::PlaybackPlan) -> PlanView {
    use core_decision::{
        AudioAction as A, Delivery as D, PlanStatus as P, Severity as S, SubAction as Sub,
        VideoAction as V,
    };
    let reason = |r: &core_decision::Reason| ReasonView {
        code: r.code.as_str().to_owned(),
        presented: r.severity.presented(),
        admin_only: r.severity == S::Admin,
        subtitle_error: r.severity.subtitle_error_state(),
        params: r.params.iter().map(|(k, v)| format!("{k}={v}")).collect(),
    };
    let alternative = |a: &core_decision::Alternative| AlternativeView {
        kind: format!("{:?}", a.kind),
        choice_json: serde_json::to_string(&a.choice).expect("plain data always serialises"),
        delivery: delivery_label(a.delivery),
        picture: format!("{:?}", a.expected.picture),
        atmos: a.expected.atmos,
    };
    PlanView {
        status: match plan.status {
            P::Ready => PlanStatusView::Ready,
            P::Unplayable => PlanStatusView::Unplayable,
        },
        engine: plan.engine.clone(),
        version: plan.version.clone(),
        delivery: delivery_label(plan.delivery),
        delivery_container: match plan.delivery {
            D::DirectStream { container } | D::Transcode { container } => {
                Some(format!("{container:?}"))
            }
            D::DirectPlay | D::None => None,
        },
        video: match plan.video {
            V::None => "none".to_owned(),
            V::Copy => "copy".to_owned(),
            V::DvRewrite { to } => format!("dv-rewrite:{to:?}"),
            V::ClientToneMap { to } => format!("client-tone-map:{to:?}"),
            V::ClientConvertPrimaries => "client-convert-primaries".to_owned(),
            V::ToneMap { to, encode } => {
                format!("tone-map:{to:?}:{:?}:{}p", encode.codec, encode.height)
            }
            V::Transcode { encode } => format!("transcode:{:?}:{}p", encode.codec, encode.height),
        },
        audio: match plan.audio {
            A::None => "none".to_owned(),
            A::Copy { .. } => "copy".to_owned(),
            A::Passthrough { bitstream, .. } => format!("passthrough:{bitstream:?}"),
            A::ClientDecodeToPcm { channels, .. } => format!("pcm:{channels}"),
            A::Transcode {
                codec, channels, ..
            } => format!("transcode:{codec:?}:{channels}"),
        },
        subtitles: match plan.subtitles {
            Sub::Off => "off".to_owned(),
            Sub::ClientRender { format, .. } => format!("client:{format:?}"),
            Sub::ConvertToWebVtt { .. } => "webvtt".to_owned(),
            Sub::BurnIn { .. } => "burn-in".to_owned(),
        },
        subtitle_error: plan.subtitle_error.as_ref().map(subtitle_error_view),
        picture: format!("{:?}", plan.expected.picture),
        atmos: plan.expected.atmos,
        channels: plan.expected.channels,
        ladder_step: plan.ladder_step,
        reasons: plan.reasons.iter().map(reason).collect(),
        alternatives: plan.alternatives.iter().map(alternative).collect(),
        decision_rules_version: plan.decision_rules_version,
    }
}

fn validate_address(address: &str) -> Result<DirectReply, CoreError> {
    let bad = || {
        CoreError::from_catalogue(
            core_errors::ErrorCode::BadServerAddress,
            "That doesn't look like a server address. Try a name and port, like media.local:8096."
                .to_owned(),
        )
    };
    let (host, port) = address.trim().rsplit_once(':').ok_or_else(bad)?;
    let port: u16 = port.parse().map_err(|_| bad())?;
    if host.is_empty() || host.contains(char::is_whitespace) || port == 0 {
        return Err(bad());
    }
    Ok(DirectReply::ServerAddress {
        host: host.to_owned(),
        port,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FixedTime(u64);

    impl TimeSource for FixedTime {
        fn now_ms(&self) -> u64 {
            self.0
        }
    }

    fn core() -> Core {
        let config = CoreConfig {
            install_id: "install".to_owned(),
            profile_id: "profile".to_owned(),
            app_version: "0.0.1".to_owned(),
            surface: "test".to_owned(),
        };
        Core::start(config, Box::new(FixedTime(1_800_000_000_000))).unwrap()
    }

    fn play_state(core: &Core) -> ViewState {
        core.snapshot(ScreenId::PlayState {
            item: "film".to_owned(),
        })
    }

    #[test]
    fn actions_reach_the_view_state_and_name_what_changed() {
        let core = core();
        core.dispatch(Action::ReportProgress {
            item: "film".to_owned(),
            position_secs: 3000,
        });
        let ViewState::PlayState {
            position_secs,
            in_continue_watching,
            ..
        } = play_state(&core)
        else {
            panic!("wrong screen");
        };
        assert_eq!(position_secs, 3000);
        assert!(in_continue_watching);
        let changes = core.take_changes();
        assert_eq!(changes.len(), 2);
        assert_eq!(
            changes[0].screen,
            ScreenId::PlayState {
                item: "film".to_owned()
            }
        );
        assert_eq!(changes[0].version, 1);
        assert!(core.take_changes().is_empty());
    }

    #[test]
    fn mark_unwatched_clears_position_and_sets_watched() {
        let core = core();
        core.dispatch(Action::ReportProgress {
            item: "film".to_owned(),
            position_secs: 3000,
        });
        core.dispatch(Action::MarkUnwatched {
            item: "film".to_owned(),
        });
        let ViewState::PlayState {
            position_secs,
            watched,
            ..
        } = play_state(&core)
        else {
            panic!("wrong screen");
        };
        assert_eq!((position_secs, watched), (0, Some(false)));
    }

    #[test]
    fn sync_status_counts_the_queue() {
        let core = core();
        core.dispatch(Action::StartOver {
            item: "film".to_owned(),
        });
        let ViewState::SyncStatus {
            queued_events,
            queue_nearly_full,
            problem,
        } = core.snapshot(ScreenId::SyncStatus)
        else {
            panic!("wrong screen");
        };
        assert_eq!(
            (queued_events, queue_nearly_full, problem),
            (1, false, None)
        );
    }

    #[test]
    fn address_validation() {
        assert_eq!(
            validate_address("media.local:8096"),
            Ok(DirectReply::ServerAddress {
                host: "media.local".to_owned(),
                port: 8096
            })
        );
        for bad in ["", "no port", "host:", ":8096", "host:0", "host:99999"] {
            assert!(validate_address(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn errors_the_facade_makes_follow_the_catalogue() {
        let made = [
            (
                validate_address("nope").unwrap_err(),
                core_errors::ErrorCode::BadServerAddress,
            ),
            (
                plan_playback("{").unwrap_err(),
                core_errors::ErrorCode::BadRequest,
            ),
            (
                store_problem(&StoreError {
                    detail: "test".to_owned(),
                }),
                core_errors::ErrorCode::StoreFailed,
            ),
        ];
        for (error, want) in made {
            let CoreError::Failed {
                code,
                severity,
                retryable,
                fix,
                ..
            } = error;
            let entry = want.entry();
            assert_eq!(core_errors::ErrorCode::from(code), want);
            assert_eq!(severity, Severity::from(entry.severity));
            assert_eq!(retryable, entry.retryable);
            assert_eq!(fix, entry.fix.map(FixAction::from));
        }
    }

    #[test]
    fn every_catalogue_code_crosses_the_boundary() {
        let mut names = std::collections::BTreeSet::new();
        for entry in core_errors::CATALOGUE {
            let code = ErrorCode::from(entry.code);
            assert_eq!(core_errors::ErrorCode::from(code), entry.code);
            let name = serde_json::to_string(&code).unwrap();
            assert!(names.insert(name.clone()), "{name} twice");
            let DirectReply::ErrorEntry { entry: view } = describe_error(entry.id) else {
                panic!("wrong reply");
            };
            assert_eq!(view.id, entry.id);
            assert_eq!(view.code, code);
            if view.severity == Severity::Blocking {
                assert!(view.fix.is_some(), "{}", entry.id);
            }
        }
        assert_eq!(names.len(), core_errors::CATALOGUE.len());
    }

    #[test]
    fn describing_an_unknown_code_still_gives_an_entry() {
        let DirectReply::ErrorEntry { entry } = describe_error("AUTH.TOKEN_REVOKED") else {
            panic!("wrong reply");
        };
        assert_eq!(
            (
                entry.severity,
                entry.fix,
                entry.admin_only,
                entry.from_server
            ),
            (Severity::Blocking, Some(FixAction::SignIn), false, true)
        );
        let DirectReply::ErrorEntry { entry } = describe_error("NOT.A_CODE") else {
            panic!("wrong reply");
        };
        assert_eq!(entry.id, "API.UNKNOWN_PROBLEM");
        assert!(entry.fix.is_some());
    }

    #[test]
    fn a_bad_plan_request_is_an_error_not_a_panic() {
        let e = plan_playback("{not json").unwrap_err();
        let CoreError::Failed { code, fix, .. } = e;
        assert_eq!(code, ErrorCode::BadRequest);
        assert!(fix.is_some());
    }

    #[test]
    fn a_plan_crosses_the_boundary_with_reasons_and_alternatives() {
        use core_decision::*;
        let media_json = r#"{"container":"Matroska","duration_ms":null,"bit_rate_kbps":null,
            "video":[{"index":0,"codec":"H264","profile":"High","level":40,"width":1920,"height":1080,
              "bit_depth":8,"frame_rate":{"num":24,"den":1},"bit_rate_kbps":null,
              "hdr":{"transfer":"Sdr","hdr10plus":false,"dolby_vision":null}}],
            "audio":[],"subtitles":[]}"#;
        let caps_json = r#"{"schema_version":3,"surface":"web","device_class":"App",
            "model":{"make":"","model":"","os_version":""},
            "engines":[{"engine":"mse","refused_pairs":[],
              "matroska_stream":{"reads":{"value":false,"state":"No","source":"Probe"},
                "dolby_vision":{"value":false,"state":"No","source":"Probe"},
                "truehd":{"value":false,"state":"No","source":"Probe"}},"dv_profiles":[],"dv_containers":[],
              "containers":[{"value":"FragmentedMp4Hls","state":"Yes","source":"Probe"}],
              "video":[{"codec":"H264","max_bit_depth":8,"max_width":1920,"max_height":1080,"max_fps":60,
                "max_level":null,"path":"Hardware","state":"Yes","source":"Probe"}],
              "hdr_decode":[],"client_tone_map":[],"audio_decode":[],"subtitle_render":[],
              "can_signal_dv":{"value":false,"state":"No","source":"Probe"},
              "can_emit_mat":{"value":false,"state":"No","source":"Probe"},
              "max_bitrate_kbps":null}],
            "display":{"hdr_accepted":[],"current":{"width":1920,"height":1080,"refresh":{"num":60,"den":1},"dynamic_range":"Sdr"},
              "modes":[],"switching":"None","peak_nits":null,"source":"Unknown"},
            "audio_out":{"route":"Speaker","passthrough":[],
              "pcm_max_channels":{"value":2,"state":"Yes","source":"Probe"},
              "spatial":{"value":false,"state":"No","source":"Probe"},
              "mat_available":{"value":false,"state":"No","source":"Probe"},"latency_ms":null},
            "quirks_applied":[],"probed_at_ms":0,"caps_version":1}"#;
        let request = Request {
            versions: vec![Version {
                id: "main".to_owned(),
                media: serde_json::from_str(media_json).unwrap(),
            }],
            caps: serde_json::from_str(caps_json).unwrap(),
            policy: Policy::default(),
            network: Network {
                route: Route::Lan,
                measured_kbps: None,
            },
            server: ServerAbilities::full(),
            choice: UserChoice::default(),
            subtitle_settings: SubtitleSettings::default(),
        };
        let json = serde_json::to_string(&request).unwrap();
        let Ok(DirectReply::PlaybackPlan { plan }) = plan_playback(&json) else {
            panic!("no plan");
        };
        assert_eq!(plan.status, PlanStatusView::Ready);
        assert_eq!(plan.delivery, "remux");
        assert_eq!(plan.video, "copy");
        assert_eq!(plan.ladder_step, 3);
        assert_eq!(plan.delivery_container.as_deref(), Some("FragmentedMp4Hls"));
        assert_eq!(plan.reasons[0].code, "CONTAINER.UNSUPPORTED");
        assert!(!plan.reasons[0].presented);
        assert_eq!(plan.decision_rules_version, DECISION_RULES_VERSION);
        assert!(
            plan.alternatives
                .iter()
                .any(|a| a.kind == "ConvertOnServer")
        );
        // What an alternative says to send back is a real choice.
        let choice: UserChoice = serde_json::from_str(&plan.alternatives[0].choice_json).unwrap();
        assert!(choice.convert_video);
    }

    /// A request and a PGS track that this engine can't draw and has no way to burn in.
    fn subtitle_error_request(settings: &str) -> String {
        let request = include_str!("../../../scripts/smoke/plan-request.json");
        let mut json: serde_json::Value = serde_json::from_str(request).unwrap();
        json["versions"][0]["media"]["subtitles"] = serde_json::json!([
            {"index": 3, "format": "Pgs", "language": "eng", "default": false, "forced": true,
             "hearing_impaired": false}
        ]);
        json["policy"]["transcode"] = "Off".into();
        json["subtitle_settings"] = serde_json::from_str(settings).unwrap();
        json.to_string()
    }

    #[test]
    fn a_subtitle_error_crosses_the_boundary_and_the_film_still_plays() {
        let none = subtitle_error_request(r#"{"services":[]}"#);
        let Ok(DirectReply::PlaybackPlan { plan }) = plan_playback(&none) else {
            panic!("no plan");
        };
        assert_eq!(plan.status, PlanStatusView::Ready);
        assert_eq!(plan.subtitles, "off");
        let error = plan.subtitle_error.expect("an error state");
        assert_eq!(error.track, 3);
        assert_eq!(error.why, "transcoding-off");
        let [connect, off] = error.next_steps.as_slice() else {
            panic!("{:?}", error.next_steps);
        };
        assert_eq!(*connect, SubtitleNextStepView::ConnectService);
        let SubtitleNextStepView::TurnSubtitlesOff { choice_json } = off else {
            panic!("{off:?}");
        };
        let reason = plan
            .reasons
            .iter()
            .find(|r| r.code == "SUBS.NOT_SHOWN")
            .unwrap();
        assert!(reason.subtitle_error && !reason.presented);

        // What the option says to send back gives the same film, with no error.
        let mut again: serde_json::Value = serde_json::from_str(&none).unwrap();
        again["choice"] = serde_json::from_str(choice_json).unwrap();
        let Ok(DirectReply::PlaybackPlan { plan: off }) = plan_playback(&again.to_string()) else {
            panic!("no plan");
        };
        assert_eq!(off.status, PlanStatusView::Ready);
        assert_eq!(off.subtitle_error, None);
        assert_eq!(off.subtitles, "off");
        assert_eq!((&off.video, &off.audio), (&plan.video, &plan.audio));
        assert!(off.reasons.iter().all(|r| r.code != "SUBS.NOT_SHOWN"));

        let one = subtitle_error_request(
            r#"{"services":[{"id":"ai","name":"Generator","kind":"AiGenerator",
                "abilities":["GenerateNow"]}]}"#,
        );
        let Ok(DirectReply::PlaybackPlan { plan }) = plan_playback(&one) else {
            panic!("no plan");
        };
        let steps = plan.subtitle_error.unwrap().next_steps;
        assert_eq!(steps.len(), 2, "{steps:?}");
        assert_eq!(
            steps[0],
            SubtitleNextStepView::UseService {
                service_id: "ai".to_owned(),
                ability: SubtitleServiceAbilityView::GenerateNow,
                sends_audio: true,
            }
        );
        assert!(matches!(
            steps[1],
            SubtitleNextStepView::TurnSubtitlesOff { .. }
        ));
    }

    #[test]
    fn subtitle_settings_read_as_one_model() {
        let json = r#"{"services":[
            {"id":"os","name":"OpenSubtitles","kind":"Library","abilities":["Search"]},
            {"id":"ai","name":"Generator","kind":"AiGenerator",
             "abilities":["GenerateNow","AddToQueue"]}]}"#;
        let Ok(DirectReply::SubtitleSettings { settings }) = read_subtitle_settings(json) else {
            panic!("no settings");
        };
        assert_eq!(settings.services.len(), 2);
        assert_eq!(settings.services[0].kind, SubtitleServiceKindView::Library);
        assert!(!settings.services[0].can_send_audio);
        assert_eq!(
            settings.services[1].abilities,
            vec![
                SubtitleServiceAbilityView::GenerateNow,
                SubtitleServiceAbilityView::AddToQueue,
            ]
        );
        assert!(settings.services[1].can_send_audio);
        assert!(read_subtitle_settings("{not json").is_err());
    }

    #[test]
    fn every_blocking_error_has_a_fix() {
        let e = store_problem(&StoreError {
            detail: "x".to_owned(),
        });
        let CoreError::Failed { severity, fix, .. } = e;
        assert_eq!(severity, Severity::Blocking);
        assert!(fix.is_some());
    }

    /// Runs a future that never waits, which is every facade call today.
    fn now<F: std::future::Future>(f: F) -> F::Output {
        let mut f = std::pin::pin!(f);
        let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
        match f.as_mut().poll(&mut cx) {
            std::task::Poll::Ready(out) => out,
            std::task::Poll::Pending => panic!("a facade call waited"),
        }
    }

    fn logged(core: &Core) -> Vec<core_diagnostics::LogEntry> {
        core.logs_json_lines()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    #[test]
    fn errors_from_calls_are_written_to_the_log_ring() {
        let core = core();
        let ok = DirectCall::ValidateServerAddress {
            address: "media.local:8096".to_owned(),
        };
        assert!(now(core.call(ok)).is_ok());
        assert!(logged(&core).is_empty(), "a success writes nothing");

        let bad = DirectCall::ValidateServerAddress {
            address: "nope".to_owned(),
        };
        assert!(now(core.call(bad)).is_err());
        let plan = DirectCall::PlanPlayback {
            request_json: "{".to_owned(),
        };
        assert!(now(core.call(plan)).is_err());
        let lines = logged(&core);
        let codes: Vec<_> = lines.iter().map(|e| e.code.as_deref()).collect();
        assert_eq!(
            codes,
            [Some("CORE.BAD_SERVER_ADDRESS"), Some("CORE.BAD_REQUEST")]
        );
        assert_eq!(lines[0].level, Level::Warn);
        assert_eq!(lines[1].level, Level::Error);
        assert_eq!(lines[0].at_ms, 1_800_000_000_000);
        assert!(lines[0].message.contains("server address"));
    }

    #[test]
    fn the_log_blanks_tokens_and_survives_a_restart() {
        let core = core();
        core.note(&CoreError::from_catalogue(
            core_errors::ErrorCode::StoreFailed,
            "failed with Bearer mpa_secret_value".to_owned(),
        ));
        let kept = core.logs_json_lines();
        assert!(!kept.contains("mpa_secret_value"), "{kept}");
        assert_eq!(logged(&core)[0].level, Level::Error);

        let restarted = super::tests::core();
        restarted.note(&CoreError::from_catalogue(
            core_errors::ErrorCode::BadServerAddress,
            "after the restart".to_owned(),
        ));
        restarted.restore_logs(&format!("{kept}not json\n"));
        let codes: Vec<_> = logged(&restarted)
            .into_iter()
            .map(|e| e.code.unwrap())
            .collect();
        assert_eq!(codes, ["CORE.STORE_FAILED", "CORE.BAD_SERVER_ADDRESS"]);
    }
}
