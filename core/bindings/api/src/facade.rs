//! What the facade calls do, in plain Rust with no binding code.
//!
//! This is the small real start of the boundary. It drives the real sync engine. Its store is
//! SQLite in the host's data folder when the host names one (`Core::start_in`, CORE-161), the
//! browser's IndexedDB when the WebAssembly host opens it (`Core::start_on_kv`, CORE-118), and
//! memory otherwise; [`crate::local`] has the rules. The runtime actor from core/01 does not
//! exist yet, so calls run in place, under a lock, rather than on a single worker.
//!
//! Every `CoreError` the facade hands a surface is also written to the local log ring
//! (CORE-082), with its catalogue code, so a diagnostics bundle (CORE-083) can show it later.
//! Nothing is sent anywhere. Hosts keep the ring across restarts with the facade calls
//! `logs_json_lines` and `restore_logs`.
//!
//! **Playback sessions (CORE-060, CORE-061).** A host reports what its player does with
//! `Action::Player`. A [`PlaybackSession`] decides when progress saves, and each save goes
//! through the sync engine like `ReportProgress`. Rules:
//!
//! - One session at a time. `started` for any item stops the session before it, saving its
//!   last reported position. Reports for an item with no session are ignored.
//! - A screen change is sent only when progress saved, so 1 to 4 ticks a second don't wake
//!   every screen.
//! - `PlayerFailed` logs the error with its catalogue code, saves the position and ends the
//!   session.
//! - Each session writes its own lines to the log ring (see `core_diagnostics::session`):
//!   start, the plan, switches, seeks, pauses, stalls with how long they took, errors and the
//!   stop. Ticks write nothing. The plan is the latest one `PlanPlayback` made: before the
//!   session starts it is the session's `decision`; while the session runs, a new plan is a
//!   `switch`. No line names the item, so no title or address reaches the log.
//!
//! **Live progress for admins (SRV-292).** `Action::ServerSession` names the server playback
//! session an item plays in. While the core's session for that item runs, [`crate::report`] tells
//! the server where the player is, from its own thread. It never touches watch history.
//!
//! **Syncing with a server (CORE-159).** `Action::UseServer` names the server and token, and
//! `Action::SyncNow` pushes and pulls. The rules are in [`crate::remote`]. A round changes the
//! `SyncStatus` screen, and the `PlayState` screen of every item a pulled event touched.
//!
//! **The metadata cache (CORE-031).** `Catalogue` screens read the catalogue answer kept for
//! the profile this device is on, at once, and `Action::RefreshCatalogue` asks the server
//! again. Server events mark what they touch as stale. The rules, and the profile rule above
//! all, are in [`catalogue`] and `core/docs/sync-rules.md` section 18.
//!
//! **Sync after a profile switch.** `Action::SwitchProfile` also moves sync to the new
//! profile: unsent changes go to the server first, and what can't go is set aside under its
//! own profile, never sent as another's, until that profile is on again. The steps are on
//! `Core::switch_profile` and in `core/docs/sync-rules.md` section 19.

use crate::auth::{HostTokens, Secrets, SecureStore};
use crate::device::DeviceFlow;
use crate::live::{LiveState, Touched, channel_state};
use crate::local::{self, Binding, LocalStore, OpenProblem, Opened};
use crate::remote::{self, ServerLink};
use crate::report::{Clock, PlayState, Report, Reporter};
use crate::types::*;
use core_api_client::events::{
    ChannelState, ChannelStop, DecodeError, EventSink, ReceivedEvent, decode_event,
};
use core_api_client::{ApiClient, PlainHttp, wipe_secret};
use core_diagnostics::session::{PlanNote, SessionEvent};
use core_diagnostics::{Level, LogEntry, LogLimits, LogRing};
use core_store::{CacheLimits, Change, MetadataCache};
use core_sync::{
    Cursor, DeviceId, ItemId, Payload, PlaybackSession, PlayerReport, ProfileId, StoreError,
    SyncEngine, SyncStore, UserAction,
};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

mod catalogue;

/// The most pages one sync round pulls, 200 events each. A server still sending after that is
/// pulled again by the next round, so a broken cursor can't spin forever.
const MAX_PULL_PAGES: u32 = 10_000;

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
    engine: SyncEngine<LocalStore>,
    versions: BTreeMap<String, u32>,
    problem: Option<CoreError>,
    pending: Vec<ScreenChange>,
    /// The playback session running now, if any.
    session: Option<ActiveSession>,
    /// The latest plan made with no session running. The next session logs it.
    next_plan: Option<PlanNote>,
    sessions_started: u32,
    /// What the event channel brought (CORE-022).
    live: LiveState,
    /// The profile number the engine writes under.
    profile: ProfileId,
    /// The server `UseServer` named, if any (CORE-159).
    link: Option<ServerLink>,
    /// The server whose numbers the engine writes under, once a round has bound to one. Kept
    /// in the store with a data folder, so it holds across restarts (CORE-161).
    bound_to: Option<String>,
    /// A server session named before its item's playback started: `(item, session_id)`.
    next_server_session: Option<(String, String)>,
    /// Live progress reports made by this call, for [`Reporter`] once the lock is let go.
    reports: Vec<Report>,
    /// The profile and device numbers this install writes under before any server gives it
    /// its own. A sign-out goes back to them (CORE-169).
    own: (ProfileId, DeviceId),
    /// The metadata cache's rules over the records in the engine's store (CORE-031).
    catalogue: MetadataCache,
    /// Moves on at every profile or server change. A refresh that started in an earlier one
    /// is thrown away when it comes back.
    catalogue_epoch: u64,
    /// Why each screen's last refresh failed, by query key.
    catalogue_problems: BTreeMap<String, CoreError>,
    /// Every `Catalogue` screen read or refreshed since the start, by query key, so a profile
    /// change can tell each one to read again.
    catalogue_shown: BTreeMap<String, CatalogueQuery>,
    /// A profile switch may or may not have reached the server, so the next round asks the
    /// server which profile it is on before it pushes or pulls (sync rules, section 19).
    sync_profile_unsure: bool,
}

struct ActiveSession {
    item: String,
    /// The `correlation_id` of every log line this session writes.
    id: String,
    tracker: PlaybackSession,
    plan: Option<PlanNote>,
    stalled_since_ms: Option<u64>,
    /// The server playback session this one reports live progress to (SRV-292), if any.
    server_session: Option<String>,
    play_state: PlayState,
}

pub struct Core {
    inner: Mutex<Inner>,
    log: Mutex<LogRing>,
    time: Clock,
    /// Sends live progress for the admin view, from its own thread (SRV-292).
    reporter: Arc<Reporter>,
    /// Held for a whole sync round, so only one runs at a time. `inner` is never held
    /// across the network.
    sync_round: Mutex<()>,
    /// Every token the host has given or a refresh made, newest last. Blanked from every log
    /// line and problem text the core makes, whatever its form. Wiped at sign-out.
    secrets: Arc<Secrets>,
    /// The host's secure storage and what refreshes reported (CORE-024).
    tokens: Arc<HostTokens>,
    /// A way to stop each event channel opened on this core, for sign-out (CORE-169). Only
    /// the stop handles: the host holds the channels, and each channel holds the core.
    channels: Mutex<Vec<ChannelStop>>,
    /// Signing in with a code (CORE-023), shared with its polling thread.
    device: Arc<DeviceFlow>,
    /// `CoreConfig::surface`, sent as the platform when signing in with a code.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    surface: String,
    /// Held for a whole profile switch, so two never overlap (CORE-031).
    profile_switch: Mutex<()>,
}

/// Shorter "secrets" aren't blanked: blanking every `a` would wreck the log, and no real token
/// is this short.
const SECRET_MIN_LEN: usize = 4;

/// Blanks each secret out of `text`.
fn blank(text: &str, secrets: &[String]) -> String {
    let mut out = text.to_owned();
    for s in secrets.iter().rev() {
        if s.len() >= SECRET_MIN_LEN && out.contains(s.as_str()) {
            out = out.replace(s.as_str(), "[redacted]");
        }
    }
    out
}

/// What a sync round changed.
#[derive(Default)]
struct RoundReport {
    items: BTreeSet<String>,
    unreadable: usize,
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

/// What `SyncStatus` shows when the saved state couldn't be used at start (CORE-161).
fn open_problem(problem: &OpenProblem) -> CoreError {
    // A damaged file is a warning: the core has already started fresh, and the server has the
    // rest. Nothing kept at all is the real failure.
    match problem {
        OpenProblem::StartedFresh(e) => CoreError::from_catalogue(
            core_errors::ErrorCode::StoreReset,
            format!(
                "Your unsent changes on this device may have been lost; syncing again. ({})",
                e.detail
            ),
        ),
        OpenProblem::MemoryOnly(e) => CoreError::from_catalogue(
            core_errors::ErrorCode::StoreFailed,
            format!(
                "Your progress can't be kept on this device, so changes last only until the \
                 app closes. ({})",
                e.detail
            ),
        ),
    }
}

/// Why a sign-out was refused (CORE-169): `count` changes are still on this device only.
fn unsent_changes(count: usize, aside: usize, why: Option<&CoreError>) -> CoreError {
    let what = if count == 1 {
        "1 change hasn't".to_owned()
    } else {
        format!("{count} changes haven't")
    };
    // Changes set aside for another profile (sync rules, section 19) can only go while that
    // profile is on.
    let aside = match aside {
        0 => String::new(),
        1 => " 1 of them belongs to another profile on this device: switch to it to send it."
            .to_owned(),
        n => format!(
            " {n} of them belong to other profiles on this device: switch to each to send them."
        ),
    };
    let why = why.map_or(String::new(), |CoreError::Failed { user_text, .. }| {
        format!(" ({user_text})")
    });
    CoreError::from_catalogue(
        core_errors::ErrorCode::UnsentChanges,
        format!(
            "{what} reached the server yet. Try again when it can be reached, or sign out \
             anyway and lose them.{aside}{why}"
        ),
    )
}

/// The server refused a push as another profile's events (`SYNC.WRONG_PROFILE`).
fn is_wrong_profile(e: &core_api_client::sync::SyncCallError) -> bool {
    matches!(e, core_api_client::sync::SyncCallError::Api(e)
        if e.error_code() == core_errors::ErrorCode::SyncWrongProfile)
}

fn is_sign_in_ended(problem: Option<&CoreError>) -> bool {
    matches!(
        problem,
        Some(CoreError::Failed {
            code: ErrorCode::SignInEnded,
            ..
        })
    )
}

/// The secure store didn't keep a refresh token (CORE-024). The core holds it in memory, so
/// syncing goes on until the app closes.
fn not_kept(why: &str) -> CoreError {
    CoreError::from_catalogue(
        core_errors::ErrorCode::StoreFailed,
        format!(
            "Your sign-in couldn't be saved on this device, so you'll need to sign in again \
             after the app closes. ({why})"
        ),
    )
}

fn screen_key(screen: &ScreenId) -> String {
    match screen {
        ScreenId::SyncStatus => "syncStatus".to_owned(),
        ScreenId::PlayState { item } => format!("playState/{item}"),
        ScreenId::LiveEvents => "liveEvents".to_owned(),
        ScreenId::DeviceSignIn => "deviceSignIn".to_owned(),
        ScreenId::Catalogue { query } => format!("catalogue/{}", catalogue::to_cache(query).key()),
    }
}

/// The log line for an error the facade hands a surface, with its catalogue code.
fn problem_entry(error: &CoreError, now_ms: u64) -> LogEntry {
    let CoreError::Failed {
        code,
        severity,
        user_text,
        ..
    } = error;
    let id = core_errors::ErrorCode::from(*code).id();
    LogEntry::new(now_ms, log_level(*severity), "core", user_text).with_code(id)
}

/// The log line for an event message the core couldn't read. None of its text goes in.
fn rejected_entry(now_ms: u64) -> LogEntry {
    LogEntry::new(
        now_ms,
        Level::Warn,
        "events",
        "A message from the server's event channel could not be read, so it was skipped.",
    )
}

fn log_level(severity: Severity) -> Level {
    match severity {
        Severity::Info => Level::Info,
        Severity::Warn => Level::Warn,
        Severity::Blocking => Level::Error,
    }
}

fn user_action(action: Action) -> Option<(String, UserAction)> {
    Some(match action {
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
        Action::Player { .. }
        | Action::PlayerFailed { .. }
        | Action::ServerEvent { .. }
        | Action::EventChannel { .. }
        | Action::UseServer { .. }
        | Action::SyncNow
        | Action::ServerSession { .. }
        | Action::SignOut { .. }
        | Action::ForgetServer
        | Action::SignedIn { .. }
        | Action::ResumeSignIn { .. }
        | Action::RefreshCatalogue { .. }
        | Action::SwitchProfile { .. } => return None,
    })
}

/// What a plan said, for the session log: labels and reason codes only.
fn plan_note(plan: &PlanView) -> PlanNote {
    PlanNote {
        status: match plan.status {
            PlanStatusView::Ready => "ready",
            PlanStatusView::Unplayable => "unplayable",
        }
        .to_owned(),
        delivery: plan.delivery.clone(),
        container: plan.delivery_container.clone(),
        engine: plan.engine.clone(),
        video: plan.video.clone(),
        audio: plan.audio.clone(),
        subtitles: plan.subtitles.clone(),
        picture: plan.picture.clone(),
        ladder_step: plan.ladder_step,
        rules_version: plan.decision_rules_version,
        reasons: plan.reasons.iter().map(|r| r.code.clone()).collect(),
    }
}

impl Inner {
    /// Names the screens an event channel change touched.
    fn touch_live(&mut self, touched: Touched) {
        if touched.live {
            self.touch(ScreenId::LiveEvents);
        }
        if touched.sync_status {
            self.touch(ScreenId::SyncStatus);
        }
    }

    fn touch(&mut self, screen: ScreenId) {
        let version = self.versions.entry(screen_key(&screen)).or_insert(0);
        *version += 1;
        let version = *version;
        self.pending.push(ScreenChange { screen, version });
    }

    /// Whether the cache records "unknown" for this server's profile, which only a profile
    /// switch that may or may not have landed leaves (CORE-031). It is kept in the store, so
    /// it outlives a restart.
    fn catalogue_profile_in_doubt(&self) -> bool {
        let (Some(link), Some(owner)) = (&self.link, self.catalogue.owner()) else {
            return false;
        };
        owner.server_url == link.url && owner.profile.is_none()
    }

    /// Whether sync must ask the server which profile it is on before its next round: a
    /// switch was in doubt, in this run or before a restart (sync rules, section 19).
    fn sync_profile_in_doubt(&self) -> bool {
        self.sync_profile_unsure || self.catalogue_profile_in_doubt()
    }

    /// Every item the engine's log has an event for.
    fn logged_items(&mut self) -> BTreeSet<String> {
        self.engine
            .store_mut()
            .all_events()
            .unwrap_or_default()
            .into_iter()
            .filter_map(|e| match e.payload {
                Payload::Item { item, .. } => Some(item.0),
                Payload::Playlist { .. } => None,
            })
            .collect()
    }

    /// Moves sync to profile `to` (sync rules, section 19): this profile's unsent changes are
    /// set aside under it, and `to`'s own come back. Every item either profile has events for
    /// is named as changed. If the store can't make the change, sync stays where it was.
    fn move_sync_to(&mut self, to: ProfileId) -> Result<(), StoreError> {
        if self.engine.profile() == to {
            return Ok(());
        }
        let mut items = self.logged_items();
        let moved = self.engine.switch_profile(to);
        self.profile = self.engine.profile();
        items.extend(self.logged_items());
        for item in items {
            self.touch(ScreenId::PlayState { item });
        }
        self.touch(ScreenId::SyncStatus);
        moved
    }

    /// Saves one user action through the sync engine, and names the screens it changed.
    fn act(&mut self, item: String, action: UserAction, now: u64, log: &mut Vec<LogEntry>) {
        let outcome = self.engine.act(&ItemId(item.clone()), action, now);
        match outcome {
            Err(e) => {
                let problem = store_problem(&e);
                log.push(problem_entry(&problem, now));
                self.problem = Some(problem);
            }
            // A saved action clears the problem, except a sign-in that ended (CORE-024): that
            // shows until the next sign-in or sync, so a person sees why they were signed out.
            Ok(_) if is_sign_in_ended(self.problem.as_ref()) => {}
            Ok(_) => self.problem = None,
        }
        self.touch(ScreenId::PlayState { item });
        self.touch(ScreenId::SyncStatus);
    }

    /// Ends the running session, if any, at the last position its player reported.
    fn end_session(&mut self, now: u64, log: &mut Vec<LogEntry>) {
        let Some(mut session) = self.session.take() else {
            return;
        };
        let position_secs = session.tracker.position_secs();
        self.report_end(&session, position_secs);
        log.push(SessionEvent::Stop { position_secs }.entry(now, &session.id));
        if let Some(save) = session
            .tracker
            .report(PlayerReport::Stopped { position_secs }, now)
        {
            self.act(session.item, save, now, log);
        }
    }

    fn player(
        &mut self,
        item: String,
        position_secs: u32,
        event: PlayerEvent,
        now: u64,
        log: &mut Vec<LogEntry>,
    ) {
        if event == PlayerEvent::Started {
            self.end_session(now, log);
            self.sessions_started = self.sessions_started.wrapping_add(1);
            let id = format!("ps-{now:x}-{}", self.sessions_started);
            log.push(SessionEvent::Start { position_secs }.entry(now, &id));
            let plan = self.next_plan.take();
            if let Some(plan) = &plan {
                log.push(SessionEvent::Decision { plan: plan.clone() }.entry(now, &id));
            }
            // A server session named ahead for this item is this one's; one for another item
            // is stale.
            let server_session = self
                .next_server_session
                .take()
                .filter(|(named, _)| *named == item)
                .map(|(_, session_id)| session_id);
            self.session = Some(ActiveSession {
                item,
                id,
                tracker: PlaybackSession::start(position_secs, now),
                plan,
                stalled_since_ms: None,
                server_session,
                play_state: PlayState::Playing,
            });
            self.report_now(position_secs);
            return;
        }
        let Some(session) = self.session.as_mut().filter(|s| s.item == item) else {
            return;
        };
        let id = session.id.clone();
        let mut line = |event: SessionEvent| log.push(event.entry(now, &id));
        let report = match event {
            PlayerEvent::Started | PlayerEvent::Tick => PlayerReport::Tick { position_secs },
            PlayerEvent::Seeked => {
                line(SessionEvent::Seek { position_secs });
                PlayerReport::Seeked { position_secs }
            }
            PlayerEvent::Paused => {
                line(SessionEvent::Pause { position_secs });
                session.play_state = PlayState::Paused;
                PlayerReport::Paused { position_secs }
            }
            PlayerEvent::Resumed => {
                line(SessionEvent::Resume { position_secs });
                session.play_state = PlayState::Playing;
                PlayerReport::Playing { position_secs }
            }
            PlayerEvent::Stopped => {
                line(SessionEvent::Stop { position_secs });
                PlayerReport::Stopped { position_secs }
            }
            PlayerEvent::Stalled => {
                if session.stalled_since_ms.is_none() {
                    session.stalled_since_ms = Some(now);
                    line(SessionEvent::Stall { position_secs });
                }
                session.play_state = PlayState::Buffering;
                PlayerReport::Tick { position_secs }
            }
            PlayerEvent::StallEnded => {
                let took_ms = session
                    .stalled_since_ms
                    .take()
                    .map_or(0, |since| now.saturating_sub(since));
                line(SessionEvent::StallEnd {
                    position_secs,
                    took_ms,
                });
                session.play_state = PlayState::Playing;
                PlayerReport::Tick { position_secs }
            }
        };
        let save = session.tracker.report(report, now);
        if event == PlayerEvent::Stopped {
            if let Some(session) = self.session.take() {
                self.report_end(&session, position_secs);
            }
        } else {
            self.report_now(position_secs);
        }
        if let Some(save) = save {
            self.act(item, save, now, log);
        }
    }

    fn player_failed(
        &mut self,
        item: String,
        position_secs: u32,
        code: &str,
        now: u64,
        log: &mut Vec<LogEntry>,
    ) {
        // Only a catalogue code reaches the log, never the host's own text.
        let code = core_errors::ErrorCode::from_id(code.trim())
            .unwrap_or(core_errors::ErrorCode::ApiUnknownProblem);
        let level = log_level(code.entry().severity.into());
        let session = self.session.take_if(|s| s.item == item);
        if let Some(session) = &session {
            self.report_end(session, position_secs);
        }
        log.push(SessionEvent::error_entry(
            now,
            session.as_ref().map(|s| s.id.as_str()),
            position_secs,
            code.id(),
            level,
        ));
        if let Some(mut session) = session
            && let Some(save) = session
                .tracker
                .report(PlayerReport::Stopped { position_secs }, now)
        {
            self.act(item, save, now, log);
        }
    }

    /// Where the running session's player is now, for its server session, if it has one. The
    /// reporter decides whether it is due.
    fn report_now(&mut self, position_secs: u32) {
        let Some(session) = &self.session else {
            return;
        };
        if let Some(session_id) = &session.server_session {
            self.reports.push(Report::At {
                session_id: session_id.clone(),
                position_ms: u64::from(position_secs) * 1000,
                state: session.play_state,
                last: false,
            });
        }
    }

    /// The last report for a session that is ending. The server has no stopped state, so it
    /// goes as paused; ending the server session is the host's.
    fn report_end(&mut self, session: &ActiveSession, position_secs: u32) {
        if let Some(session_id) = &session.server_session {
            self.reports.push(Report::At {
                session_id: session_id.clone(),
                position_ms: u64::from(position_secs) * 1000,
                state: PlayState::Paused,
                last: true,
            });
        }
    }

    /// `Action::ServerSession`: the running session for this item reports to it from now on,
    /// or the next one to start for it does. An empty id forgets the item's server session.
    fn server_session(&mut self, item: String, session_id: String) {
        let session_id = Some(session_id).filter(|id| !id.trim().is_empty());
        match (&mut self.session, session_id) {
            (Some(session), Some(session_id)) if session.item == item => {
                self.reports.push(Report::Attach {
                    session_id: session_id.clone(),
                });
                session.server_session = Some(session_id);
                let position_secs = session.tracker.position_secs();
                self.report_now(position_secs);
            }
            (Some(session), None) if session.item == item => session.server_session = None,
            (_, Some(session_id)) => {
                self.reports.push(Report::Attach {
                    session_id: session_id.clone(),
                });
                self.next_server_session = Some((item, session_id));
            }
            (_, None) => {
                self.next_server_session = self
                    .next_server_session
                    .take()
                    .filter(|(named, _)| *named != item);
            }
        }
    }

    /// Forgets the server, the account's numbers and every event this device kept, in the
    /// store too, and goes back to this install's own numbers, as on a first start
    /// (CORE-169). Returns the items whose screens change, and whether the store was erased.
    /// If it couldn't be, the engine runs on an empty store in memory instead, so nothing of
    /// the old account is used again while the app runs.
    fn forget_everything(&mut self) -> (BTreeSet<String>, Result<(), StoreError>) {
        let (profile, device) = self.own;
        let fresh = |store: LocalStore| {
            SyncEngine::open(store, core_sync::EngineConfig::new(profile), || device)
        };
        let placeholder = fresh(LocalStore::memory()).expect("an empty memory store opens");
        let mut store = std::mem::replace(&mut self.engine, placeholder).into_store();
        let items = store
            .all_events()
            .unwrap_or_default()
            .into_iter()
            .filter_map(|e| match e.payload {
                Payload::Item { item, .. } => Some(item.0),
                Payload::Playlist { .. } => None,
            })
            .collect();
        let erased = store.erase().and_then(|()| fresh(store));
        let erased = match erased {
            Ok(engine) => {
                self.engine = engine;
                Ok(())
            }
            // `self.engine` is already the empty memory one.
            Err(e) => Err(e),
        };
        self.link = None;
        self.bound_to = None;
        self.profile = profile;
        // The cache's records went with the store; its rules forget them too, and every
        // screen that showed one reads again, to nothing.
        self.catalogue.reset();
        self.catalogue_epoch += 1;
        self.catalogue_problems.clear();
        self.touch_catalogue();
        self.live = LiveState::default();
        self.session = None;
        self.next_server_session = None;
        self.next_plan = None;
        self.reports.clear();
        (items, erased)
    }

    /// A plan was made. While a session runs it is a switch; otherwise the next session's.
    fn plan_made(&mut self, plan: PlanNote, now: u64, log: &mut Vec<LogEntry>) {
        match &mut self.session {
            Some(session) => {
                let from = session.plan.replace(plan.clone());
                log.push(SessionEvent::Switch { from, to: plan }.entry(now, &session.id));
            }
            None => self.next_plan = Some(plan),
        }
    }
}

impl Core {
    /// Starts with the sync state in memory: a restart loses what wasn't synced, and the first
    /// round after it takes a new device number. The WebAssembly build starts this way for
    /// `CoreHandle.start`, and for a shared-computer sign-in; `CoreHandle.open` uses
    /// [`Core::start_on_kv`] instead.
    pub fn start(config: CoreConfig, time: Box<dyn TimeSource>) -> Result<Core, CoreError> {
        let (profile, device) = Self::own_numbers(&config);
        let opened = local::in_memory(profile, device).map_err(|e| store_problem(&e))?;
        Ok(Self::with(opened, (profile, device), time, config.surface))
    }

    /// Starts with the sync state in `data_dir`, a folder the app keeps for the core
    /// (CORE-161): the unsent queue, the pull cursor and the device number survive a restart.
    /// The folder is made if missing. A saved file that can't be read is moved aside and a
    /// fresh one started; that, or a folder that can't be written, shows as the `SyncStatus`
    /// problem, and the app still starts. Native builds only.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn start_in(
        config: CoreConfig,
        time: Box<dyn TimeSource>,
        data_dir: &std::path::Path,
    ) -> Result<Core, CoreError> {
        let (profile, device) = Self::own_numbers(&config);
        let opened = local::on_disk(data_dir, profile, device, time.now_ms())
            .map_err(|e| store_problem(&e))?;
        Ok(Self::with(opened, (profile, device), time, config.surface))
    }

    /// Starts on the browser's key-value store (CORE-118): what the WebAssembly host read from
    /// IndexedDB, or why it couldn't. The host then writes [`Core::take_kv_writes`] after each
    /// call. A damaged store starts fresh and shows `CORE.STORE_RESET`; nothing kept at all
    /// runs in memory and shows `CORE.STORE_FAILED`. The app still starts either way.
    pub fn start_on_kv(
        config: CoreConfig,
        time: Box<dyn TimeSource>,
        start: crate::KvStart,
    ) -> Result<Core, CoreError> {
        let (profile, device) = Self::own_numbers(&config);
        let opened = local::on_kv(start, profile, device).map_err(|e| store_problem(&e))?;
        Ok(Self::with(opened, (profile, device), time, config.surface))
    }

    /// What the browser's store changed since the last call, for the host to write in one
    /// transaction. Empty for any other store.
    pub fn take_kv_writes(&self) -> core_store::KvWrites {
        match self.lock().engine.store_mut() {
            LocalStore::Kv(store) => store.take_writes(),
            _ => core_store::KvWrites::default(),
        }
    }

    /// The host couldn't write `writes`. They are kept, to be written before anything newer at
    /// the next try, and `SyncStatus` shows `CORE.STORE_FAILED` until an action succeeds.
    pub fn kv_writes_failed(&self, writes: core_store::KvWrites, why: &str) {
        let now = self.time.now_ms();
        let problem = store_problem(&StoreError {
            detail: why.to_owned(),
        });
        let line = problem_entry(&problem, now);
        {
            let mut inner = self.lock();
            if let LocalStore::Kv(store) = inner.engine.store_mut() {
                store.give_back(writes);
            }
            inner.problem = Some(problem);
            inner.touch(ScreenId::SyncStatus);
        }
        self.write_log(vec![line]);
    }

    /// The numbers this device writes under before any server gives it its own.
    fn own_numbers(config: &CoreConfig) -> (ProfileId, DeviceId) {
        (
            ProfileId(stable_id(&config.profile_id)),
            DeviceId(stable_id(&config.install_id)),
        )
    }

    fn with(
        opened: Opened,
        own: (ProfileId, DeviceId),
        time: Box<dyn TimeSource>,
        surface: String,
    ) -> Core {
        let Opened {
            mut engine,
            binding,
            problem,
        } = opened;
        let catalogue = MetadataCache::open(engine.store_mut(), CacheLimits::default());
        let problem = problem.as_ref().map(open_problem);
        let mut log = LogRing::default();
        if let Some(problem) = &problem {
            log.push(problem_entry(problem, time.now_ms()));
        }
        let (profile, bound_to) = match binding {
            Some(Binding {
                server_url,
                profile,
            }) => (profile, Some(server_url)),
            None => (own.0, None),
        };
        let secrets = Arc::new(Secrets::default());
        Core {
            tokens: Arc::new(HostTokens::new(Arc::clone(&secrets))),
            secrets,
            inner: Mutex::new(Inner {
                engine,
                versions: BTreeMap::new(),
                problem,
                pending: Vec::new(),
                session: None,
                next_plan: None,
                sessions_started: 0,
                live: LiveState::default(),
                profile,
                link: None,
                bound_to,
                next_server_session: None,
                reports: Vec::new(),
                own,
                catalogue,
                catalogue_epoch: 0,
                catalogue_problems: BTreeMap::new(),
                catalogue_shown: BTreeMap::new(),
                sync_profile_unsure: false,
            }),
            log: Mutex::new(log),
            time: Arc::from(time),
            reporter: Reporter::new(),
            sync_round: Mutex::new(()),
            channels: Mutex::new(Vec::new()),
            device: Arc::new(DeviceFlow::default()),
            surface,
            profile_switch: Mutex::new(()),
        }
    }

    /// Remembers how to stop an event channel opened on this core, for sign-out. Handles of
    /// channels that have already stopped are dropped here.
    pub(crate) fn keep_channel_stop(&self, stop: ChannelStop) {
        let mut channels = self
            .channels
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        channels.retain(|c| !c.is_stopped());
        channels.push(stop);
    }

    fn secrets(&self) -> std::sync::MutexGuard<'_, Vec<String>> {
        self.secrets.lock()
    }

    /// Remembers a secret the host gave, so nothing the core writes can show it.
    pub(crate) fn keep_secret(&self, secret: &str) {
        self.secrets.keep(secret);
    }

    /// The host's secure storage, where the core keeps the refresh token from now on: the
    /// Keychain on Apple, Keystore-backed storage on Android (CORE-024). Give it before
    /// `SignedIn` or `ResumeSignIn`. A refresh token kept in memory before moves there.
    pub fn use_secure_store(&self, store: Arc<dyn SecureStore>) {
        self.tokens.use_store(store);
    }

    /// The same error, with every secret blanked from its text.
    pub(crate) fn scrubbed(&self, error: CoreError) -> CoreError {
        let CoreError::Failed {
            code,
            severity,
            retryable,
            user_text,
            fix,
        } = error;
        CoreError::Failed {
            code,
            severity,
            retryable,
            user_text: blank(&user_text, &self.secrets()),
            fix,
        }
    }

    /// The client for the server `UseServer` named, for the core's own event channel.
    pub(crate) fn server_client(&self) -> Option<Arc<ApiClient<PlainHttp>>> {
        self.lock().link.as_ref().map(|l| Arc::clone(&l.client))
    }

    /// Names the server, with an access token, or none after a restart (`ResumeSignIn`). False
    /// if the core is bound to another server, which `SyncStatus` then shows.
    fn use_server(&self, server_url: String, access_token: Option<String>) -> bool {
        if let Some(token) = &access_token {
            self.keep_secret(token);
        }
        let mut inner = self.lock();
        if is_sign_in_ended(inner.problem.as_ref()) {
            inner.problem = None;
        }
        let url = server_url.trim().trim_end_matches('/').to_owned();
        let now = self.time.now_ms();
        let mut lines = Vec::new();
        let accepted = match (&inner.link, &inner.bound_to) {
            (Some(link), _) if link.url == url => {
                if let Some(token) = access_token {
                    link.set_access_token(token);
                }
                true
            }
            (_, Some(bound)) if *bound != url => {
                inner.problem = Some(remote::other_server());
                false
            }
            _ => {
                // Answers cached from another server go first (CORE-031).
                inner.adopt_server(&url, now, &mut lines);
                inner.link = Some(ServerLink::new(url, access_token, &self.tokens));
                // A server named again after a restart: its profile's answers show again.
                inner.touch_catalogue();
                true
            }
        };
        inner.touch(ScreenId::SyncStatus);
        drop(inner);
        self.write_log(lines);
        accepted
    }

    /// `Action::SignedIn` (CORE-024): the server and access token as `UseServer`, and the
    /// refresh token into the host's secure storage, for the core's own refreshes. Signing in
    /// with a code (CORE-023) ends here too. False if the core syncs with another server, when
    /// neither token is kept.
    pub(crate) fn signed_in(
        &self,
        server_url: String,
        access_token: String,
        refresh_token: String,
    ) -> bool {
        self.keep_secret(&refresh_token);
        self.tokens.clear_refused();
        if !self.use_server(server_url, Some(access_token)) {
            wipe_secret(refresh_token);
            return false;
        }
        let kept = self.tokens.keep(&refresh_token);
        wipe_secret(refresh_token);
        if let Err(why) = kept {
            self.show_problem(not_kept(&why));
        }
        true
    }

    /// Signing in with a code (CORE-023).
    pub(crate) fn device_flow(&self) -> &Arc<DeviceFlow> {
        &self.device
    }

    /// `CoreConfig::surface`.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(crate) fn surface(&self) -> &str {
        &self.surface
    }

    /// The host's clock.
    pub(crate) fn now_ms(&self) -> u64 {
        self.time.now_ms()
    }

    /// Names a screen as changed, for the host's next `take_changes`.
    pub(crate) fn touch_screen(&self, screen: ScreenId) {
        self.lock().touch(screen);
    }

    /// Writes lines to the log, with every secret blanked.
    pub(crate) fn log_lines(&self, lines: Vec<LogEntry>) {
        self.write_log(lines);
    }

    /// Shows a problem on `SyncStatus`, and logs it.
    fn show_problem(&self, problem: CoreError) {
        let problem = self.scrubbed(problem);
        let line = problem_entry(&problem, self.time.now_ms());
        {
            let mut inner = self.lock();
            inner.problem = Some(problem);
            inner.touch(ScreenId::SyncStatus);
        }
        self.write_log(vec![line]);
    }

    /// If a refresh was refused since the last call, the sign-in is over: sign this device out
    /// with no network, as `ForgetServer` does, and say why (CORE-024).
    fn end_refused_sign_in(&self) {
        let Some(refusal) = self.tokens.take_refused() else {
            return;
        };
        let lost = self.unsent();
        self.sign_out(true, false);
        let lost = match lost {
            0 => String::new(),
            1 => " 1 change that hadn't reached the server was lost.".to_owned(),
            n => format!(" {n} changes that hadn't reached the server were lost."),
        };
        self.show_problem(CoreError::from_catalogue(
            core_errors::ErrorCode::SignInEnded,
            format!(
                "This device was signed out, because the server no longer accepts its sign-in \
                 ({}). Sign in again.{lost}",
                refusal.error_code().id()
            ),
        ));
    }

    /// One sync round: bind to the server's numbers if not yet, push, then pull until caught
    /// up. The outcome shows on `SyncStatus`.
    fn sync_now(&self) {
        let _one_round = self
            .sync_round
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut report = RoundReport::default();
        let outcome = self.sync_round(&mut report);
        let now = self.time.now_ms();
        let mut lines = Vec::new();
        // A refresh token the secure store didn't keep shows once the round is otherwise fine.
        let outcome = outcome.and_then(|()| match self.tokens.take_keep_failure() {
            Some(why) => Err(not_kept(&why)),
            None => Ok(()),
        });
        let outcome = outcome.map_err(|e| self.scrubbed(e));
        let mut inner = self.lock();
        inner.problem = outcome.err();
        if let Some(problem) = &inner.problem {
            lines.push(problem_entry(problem, now));
        }
        if report.unreadable > 0 {
            lines.push(LogEntry::new(
                now,
                Level::Warn,
                "sync",
                &format!(
                    "{} sync events from the server could not be read, so they were skipped.",
                    report.unreadable
                ),
            ));
        }
        for item in std::mem::take(&mut report.items) {
            inner.touch(ScreenId::PlayState { item });
        }
        inner.touch(ScreenId::SyncStatus);
        drop(inner);
        self.write_log(lines);
    }

    fn sync_round(&self, report: &mut RoundReport) -> Result<(), CoreError> {
        let store = |e: StoreError| store_problem(&e);
        let (client, url, bound) = {
            let inner = self.lock();
            let link = inner.link.as_ref().ok_or_else(remote::not_linked)?;
            let bound = inner.bound_to.as_deref() == Some(link.url.as_str());
            (Arc::clone(&link.client), link.url.clone(), bound)
        };
        if !bound {
            // The profile's number from the session, and a fresh device number.
            let session = client.session().map_err(remote::api_problem)?;
            let profile = ProfileId(remote::server_number(session.profile.sync_id)?);
            let fresh = client
                .create_sync_device_id()
                .map_err(remote::api_problem)?;
            let device = DeviceId(remote::server_number(fresh.sync_device_id)?);
            let mut inner = self.lock();
            let Inner {
                engine,
                profile: profile_now,
                link,
                bound_to,
                ..
            } = &mut *inner;
            link.as_ref()
                .filter(|l| Arc::ptr_eq(&l.client, &client) && bound_to.is_none())
                .ok_or_else(remote::other_server)?;
            let binding = Binding {
                server_url: url.clone(),
                profile,
            };
            if !remote::rebind(engine, *profile_now, &binding, device).map_err(store)? {
                return Err(remote::other_server());
            }
            *profile_now = profile;
            *bound_to = Some(url);
            // The profile just came from the server.
            inner.sync_profile_unsure = false;
        } else if self.lock().sync_profile_in_doubt() {
            self.align_sync_profile(&client)?;
        }
        let me = self.lock().engine.device();
        let batch = self.lock().engine.next_push().map_err(store)?;
        if !batch.is_empty() {
            let acks = match core_api_client::sync::push(&client, &batch) {
                // The server is on another profile than sync is: a switch this core didn't
                // see land. Sync moves there, setting this queue aside, and sends that
                // profile's own instead. The refused batch stored nothing (section 19).
                Err(e) if is_wrong_profile(&e) => {
                    if !self.align_sync_profile(&client)? {
                        return Err(remote::call_problem(&e));
                    }
                    let batch = self.lock().engine.next_push().map_err(store)?;
                    if batch.is_empty() {
                        Vec::new()
                    } else {
                        core_api_client::sync::push(&client, &batch)
                            .map_err(|e| remote::call_problem(&e))?
                    }
                }
                acks => acks.map_err(|e| remote::call_problem(&e))?,
            };
            self.lock().engine.acknowledge(&acks).map_err(store)?;
        }
        let mut realigned = false;
        for _ in 0..MAX_PULL_PAGES {
            let cursor: Cursor = self.lock().engine.cursor().map_err(store)?;
            let pulled = core_api_client::sync::pull(&client, cursor)
                .map_err(|e| remote::call_problem(&e))?;
            // Another profile's events: the server is on another profile than sync is. Move
            // there once, and pull that profile from its start, before applying anything.
            let profile = self.lock().engine.profile();
            if !realigned && pulled.page.events.iter().any(|e| e.profile != profile) {
                realigned = true;
                if self.align_sync_profile(&client)? {
                    continue;
                }
            }
            let now = self.time.now_ms();
            self.lock()
                .engine
                .apply_pull(&pulled.page, now)
                .map_err(store)?;
            report.unreadable += pulled.unreadable;
            // This device's own events coming back change nothing it shows.
            for e in pulled.page.events.iter().filter(|e| e.id.device != me) {
                if let Payload::Item { item, .. } = &e.payload {
                    report.items.insert(item.0.clone());
                }
            }
            let read = pulled.page.events.len() + pulled.unreadable;
            if read == 0 || pulled.page.next_cursor == cursor {
                break;
            }
        }
        Ok(())
    }

    /// Asks the server which profile this device is on, and moves sync there if it is on
    /// another (sync rules, section 19). Returns whether sync moved.
    fn align_sync_profile(&self, client: &ApiClient<PlainHttp>) -> Result<bool, CoreError> {
        let session = client.session().map_err(remote::api_problem)?;
        let on = ProfileId(remote::server_number(session.profile.sync_id)?);
        let now = self.time.now_ms();
        let mut lines = Vec::new();
        let mut inner = self.lock();
        inner.sync_profile_unsure = false;
        // The cache's doubt ends with the same answer. No switch can run meanwhile: a switch
        // holds the sync round's lock, as this round does.
        if inner.catalogue_profile_in_doubt()
            && let Some(url) = inner.link.as_ref().map(|l| l.url.clone())
        {
            inner.set_profile(&url, Some(session.profile.id), now, &mut lines);
        }
        let moved = if inner.engine.profile() == on {
            Ok(false)
        } else {
            inner
                .move_sync_to(on)
                .map_err(|e| store_problem(&e))
                .map(|()| true)
        };
        drop(inner);
        self.write_log(lines);
        moved
    }

    /// How many changes haven't reached the server: this profile's queue, and what is set
    /// aside for other profiles (section 19). A store that can't say counts as none: it
    /// couldn't send them either.
    fn unsent(&self) -> usize {
        // One guard at a time: a guard lives to the end of its statement.
        let queued = self.lock().engine.queue_status().map_or(0, |s| s.len);
        queued + self.set_aside()
    }

    /// How many changes are set aside for other profiles on this device.
    fn set_aside(&self) -> usize {
        self.lock().engine.set_aside().map_or(0, |e| e.len())
    }

    /// `SignOut` and `ForgetServer` (CORE-169). The steps and why are in the type's docs and
    /// `core/docs/sync-rules.md` section 14. `network` is false for `ForgetServer`: no last
    /// sync and no sign-out call.
    fn sign_out(&self, forget_unsent: bool, network: bool) {
        // 0. A sign-in with a code still waiting stops, so its tokens can't arrive after this.
        self.cancel_device_sign_in();
        // 1. The event channels first, so none starts a round while this one waits for it.
        let stops = std::mem::take(
            &mut *self
                .channels
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        );
        for stop in &stops {
            stop.stop();
        }
        let _one_round = self
            .sync_round
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let now = self.time.now_ms();
        let mut lines = Vec::new();
        // 2. Playback ends, saving where it got to, so the last sync below can send it. Live
        // progress stops, including anything waiting to be retried.
        {
            let mut inner = self.lock();
            inner.end_session(now, &mut lines);
            inner.next_server_session = None;
            inner.next_plan = None;
            inner.reports.clear();
        }
        self.reporter.forget();

        // 3. One last round for what hasn't reached the server. If some still hasn't, refuse,
        // and forget nothing.
        if network && !forget_unsent && self.unsent() > 0 {
            let mut report = RoundReport::default();
            let why = self.sync_round(&mut report).err();
            let left = self.unsent();
            if left > 0 {
                let problem = self.scrubbed(unsent_changes(left, self.set_aside(), why.as_ref()));
                lines.push(problem_entry(&problem, now));
                let mut inner = self.lock();
                inner.problem = Some(problem);
                for item in std::mem::take(&mut report.items) {
                    inner.touch(ScreenId::PlayState { item });
                }
                inner.touch(ScreenId::SyncStatus);
                drop(inner);
                self.write_log(lines);
                return;
            }
        }

        // 4. Ask the server to sign this device out. Best effort: a failure is only logged.
        let link = self.lock().link.take();
        if let Some(link) = &link {
            if network && let Err(e) = remote::revoke(link) {
                lines.push(LogEntry::new(
                    now,
                    Level::Warn,
                    "sync",
                    &format!(
                        "The server couldn't be told about the sign-out, so its sign-in for this \
                         device may still work until it ends. ({e})"
                    ),
                ));
            }
            link.forget_token();
        }
        drop(link);
        // The refresh token, from the host's secure storage too (CORE-024).
        self.tokens.forget();

        // 5. Forget everything this device kept for that server and account.
        let mut inner = self.lock();
        let (items, erased) = inner.forget_everything();
        inner.problem = erased.err().map(|e| {
            CoreError::from_catalogue(
                core_errors::ErrorCode::StoreFailed,
                format!(
                    "Signed out, but the watch history saved on this device couldn't be \
                     cleared, so it may come back when the app restarts. ({})",
                    e.detail
                ),
            )
        });
        if let Some(problem) = &inner.problem {
            lines.push(problem_entry(problem, now));
        }
        for item in items {
            inner.touch(ScreenId::PlayState { item });
        }
        inner.touch(ScreenId::SyncStatus);
        inner.touch(ScreenId::LiveEvents);
        drop(inner);
        lines.push(LogEntry::new(
            now,
            Level::Info,
            "sync",
            if network {
                "Signed out. This device's sync state was cleared."
            } else {
                "The server was forgotten. This device's sync state was cleared."
            },
        ));
        self.write_log(lines);
        self.forget_secrets();
    }

    /// Blanks every token from the log once more, then wipes them from memory: after a
    /// sign-out the core holds no copy (CORE-169).
    fn forget_secrets(&self) {
        let secrets = std::mem::take(&mut *self.secrets());
        {
            let mut log = self.log();
            let mut ring = LogRing::new(log.limits());
            for entry in log.entries() {
                let mut entry = entry.clone();
                entry.message = blank(&entry.message, &secrets);
                entry.target = blank(&entry.target, &secrets);
                ring.push(entry);
            }
            *log = ring;
        }
        for secret in secrets {
            wipe_secret(secret);
        }
    }

    fn log(&self) -> std::sync::MutexGuard<'_, LogRing> {
        self.log
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Writes one error to the log ring, with its catalogue code.
    fn note(&self, error: &CoreError) {
        let entry = problem_entry(error, self.time.now_ms());
        self.write_log(vec![entry]);
    }

    /// Every line goes in with the host's secrets blanked. The ring blanks anything that looks
    /// like a token as well; this catches a secret in any form.
    fn write_log(&self, lines: Vec<LogEntry>) {
        if lines.is_empty() {
            return;
        }
        let secrets = self.secrets().clone();
        let mut log = self.log();
        for mut line in lines {
            line.message = blank(&line.message, &secrets);
            line.target = blank(&line.target, &secrets);
            log.push(line);
        }
    }

    /// The log ring as JSON lines, oldest first, for the host to keep in its own storage.
    /// Blanked again on the way out, since lines restored from before a restart, or written
    /// before the host named its token, never passed through [`Core::write_log`] with it.
    pub fn logs_json_lines(&self) -> String {
        let secrets = self.secrets().clone();
        let mut log = self.log();
        log.prune(self.time.now_ms());
        blank(&log.to_json_lines(), &secrets)
    }

    /// Puts back what [`Core::logs_json_lines`] wrote before a restart, ahead of anything
    /// logged since. A damaged line is skipped, never fatal.
    pub fn restore_logs(&self, json_lines: String) {
        let mut log = self.log();
        let mut ring = LogRing::from_json_lines(&json_lines, LogLimits::default());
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
        // A refresh refused on another thread since the last call, such as the event channel's.
        self.end_refused_sign_in();
        let action = match action {
            Action::UseServer {
                server_url,
                access_token,
            } => {
                self.use_server(server_url, Some(access_token));
                return;
            }
            Action::SignedIn {
                server_url,
                access_token,
                refresh_token,
            } => {
                self.signed_in(server_url, access_token, refresh_token);
                return;
            }
            Action::ResumeSignIn { server_url } => {
                self.use_server(server_url, None);
                return;
            }
            Action::SyncNow => {
                self.sync_now();
                return self.end_refused_sign_in();
            }
            Action::SignOut { forget_unsent } => return self.sign_out(forget_unsent, true),
            Action::ForgetServer => return self.sign_out(true, false),
            Action::RefreshCatalogue { query } => {
                self.refresh_catalogue(query);
                return self.end_refused_sign_in();
            }
            Action::SwitchProfile { profile_id, pin } => {
                self.switch_profile(profile_id, pin);
                return self.end_refused_sign_in();
            }
            other => other,
        };
        let now = self.time.now_ms();
        let mut lines = Vec::new();
        let mut inner = self.lock();
        match action {
            Action::Player {
                item,
                position_secs,
                event,
            } => inner.player(item, position_secs, event, now, &mut lines),
            Action::PlayerFailed {
                item,
                position_secs,
                code,
            } => inner.player_failed(item, position_secs, &code, now, &mut lines),
            Action::ServerEvent { text } => match decode_event(&text) {
                Ok(event) => {
                    let touched = inner.live.event(&event);
                    inner.touch_live(touched);
                    if let Some(change) = catalogue::change_for(&event) {
                        inner.catalogue_change(&change, now, &mut lines);
                    }
                }
                Err(_) => {
                    let touched = inner.live.rejected();
                    inner.touch_live(touched);
                    lines.push(rejected_entry(now));
                }
            },
            Action::EventChannel { state } => {
                let touched = inner.live.channel(state);
                inner.touch_live(touched);
                // A reconnect: events sent while it was down are lost.
                if touched.sync_status {
                    inner.catalogue_change(&Change::Everything, now, &mut lines);
                }
            }
            Action::ServerSession { item, session_id } => inner.server_session(item, session_id),
            other => {
                if let Some((item, action)) = user_action(other) {
                    inner.act(item, action, now, &mut lines);
                }
            }
        }
        let reports = std::mem::take(&mut inner.reports);
        let client = inner.link.as_ref().map(|l| Arc::clone(&l.report));
        drop(inner);
        if !reports.is_empty() {
            self.reporter.take(client, reports, &self.time);
        }
        self.write_log(lines);
    }

    pub fn snapshot(&self, screen: ScreenId) -> ViewState {
        let now = self.time.now_ms();
        let mut inner = self.lock();
        match screen {
            ScreenId::SyncStatus => {
                let status = inner.engine.queue_status().ok();
                ViewState::SyncStatus {
                    queued_events: status.map_or(0, |s| u32::try_from(s.len).unwrap_or(u32::MAX)),
                    queue_nearly_full: status.is_some_and(|s| s.warn),
                    problem: inner.problem.clone(),
                }
            }
            ScreenId::LiveEvents => inner.live.view(),
            ScreenId::DeviceSignIn => {
                // Its own lock, never taken while `inner` is held.
                drop(inner);
                self.device_sign_in_view()
            }
            ScreenId::Catalogue { query } => inner.catalogue_view(query, now),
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
        match &reply {
            Err(e) => self.note(e),
            Ok(DirectReply::PlaybackPlan { plan }) => {
                let mut lines = Vec::new();
                let now = self.time.now_ms();
                self.lock().plan_made(plan_note(plan), now, &mut lines);
                self.write_log(lines);
            }
            Ok(_) => {}
        }
        reply
    }

    /// Screens changed since the last call. Each transport delivers these in its own way.
    pub fn take_changes(&self) -> Vec<ScreenChange> {
        std::mem::take(&mut self.lock().pending)
    }
}

/// Stops the live progress thread with the core.
impl Drop for Core {
    fn drop(&mut self) {
        self.reporter.close();
    }
}

/// The core's own event channel on native targets (CORE-022) delivers here, from its thread.
/// Screens change exactly as for `Action::ServerEvent` and `Action::EventChannel`.
impl EventSink for Core {
    fn on_event(&self, event: &ReceivedEvent) {
        let now = self.time.now_ms();
        let mut lines = Vec::new();
        let mut inner = self.lock();
        let touched = inner.live.event(event);
        inner.touch_live(touched);
        if let Some(change) = catalogue::change_for(event) {
            inner.catalogue_change(&change, now, &mut lines);
        }
        drop(inner);
        self.write_log(lines);
    }

    fn on_state(&self, state: &ChannelState) {
        let now = self.time.now_ms();
        let mut lines = Vec::new();
        let mut inner = self.lock();
        let touched = inner.live.channel(channel_state(state));
        inner.touch_live(touched);
        // A reconnect: events sent while it was down are lost.
        if touched.sync_status {
            inner.catalogue_change(&Change::Everything, now, &mut lines);
        }
        drop(inner);
        self.write_log(lines);
    }

    fn on_rejected(&self, _: &DecodeError) {
        let now = self.time.now_ms();
        let mut inner = self.lock();
        let touched = inner.live.rejected();
        inner.touch_live(touched);
        drop(inner);
        self.write_log(vec![rejected_entry(now)]);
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
        restarted.restore_logs(format!("{kept}not json\n"));
        let codes: Vec<_> = logged(&restarted)
            .into_iter()
            .map(|e| e.code.unwrap())
            .collect();
        assert_eq!(codes, ["CORE.STORE_FAILED", "CORE.BAD_SERVER_ADDRESS"]);
    }

    /// A clock the test moves by hand.
    #[derive(Clone)]
    struct Clock(std::sync::Arc<std::sync::atomic::AtomicU64>);

    impl Clock {
        fn set(&self, ms: u64) {
            self.0.store(ms, std::sync::atomic::Ordering::SeqCst);
        }
    }

    impl TimeSource for Clock {
        fn now_ms(&self) -> u64 {
            self.0.load(std::sync::atomic::Ordering::SeqCst)
        }
    }

    const T0: u64 = 1_800_000_000_000;

    fn clocked_core() -> (Core, Clock) {
        let clock = Clock(std::sync::Arc::new(std::sync::atomic::AtomicU64::new(T0)));
        let config = CoreConfig {
            install_id: "install".to_owned(),
            profile_id: "profile".to_owned(),
            app_version: "0.0.1".to_owned(),
            surface: "test".to_owned(),
        };
        let core = Core::start(config, Box::new(clock.clone())).unwrap();
        (core, clock)
    }

    fn player(core: &Core, item: &str, position_secs: u32, event: PlayerEvent) {
        core.dispatch(Action::Player {
            item: item.to_owned(),
            position_secs,
            event,
        });
    }

    fn position(core: &Core, item: &str) -> u32 {
        let ViewState::PlayState { position_secs, .. } = core.snapshot(ScreenId::PlayState {
            item: item.to_owned(),
        }) else {
            panic!("wrong screen");
        };
        position_secs
    }

    fn queued(core: &Core) -> u32 {
        let ViewState::SyncStatus { queued_events, .. } = core.snapshot(ScreenId::SyncStatus)
        else {
            panic!("wrong screen");
        };
        queued_events
    }

    /// The playback lines in the log, as their events.
    fn session_lines(core: &Core) -> Vec<(core_diagnostics::LogEntry, SessionEvent)> {
        logged(core)
            .into_iter()
            .filter(|e| e.target == core_diagnostics::session::TARGET)
            .map(|e| {
                let event = serde_json::from_str(&e.message).unwrap();
                (e, event)
            })
            .collect()
    }

    #[test]
    fn player_ticks_save_progress_every_ten_seconds_through_the_sync_engine() {
        let (core, clock) = clocked_core();
        player(&core, "film", 0, PlayerEvent::Started);
        assert!(core.take_changes().is_empty(), "starting saves nothing");
        let mut saved_at = Vec::new();
        for s in 1..=25u32 {
            clock.set(T0 + u64::from(s) * 1000);
            player(&core, "film", s, PlayerEvent::Tick);
            let changes = core.take_changes();
            if !changes.is_empty() {
                // A save names the item's screen and the sync status, nothing else.
                assert_eq!(changes.len(), 2, "{changes:?}");
                saved_at.push(position(&core, "film"));
            }
        }
        assert_eq!(saved_at, [10, 20]);
        assert_eq!(position(&core, "film"), 20);
        assert_eq!(queued(&core), 2);
        assert_eq!(session_lines(&core).len(), 1, "ticks write no log lines");
    }

    #[test]
    fn pause_and_stop_save_at_once_and_nothing_saves_after_a_stop() {
        let (core, clock) = clocked_core();
        player(&core, "film", 100, PlayerEvent::Started);
        clock.set(T0 + 3000);
        player(&core, "film", 103, PlayerEvent::Paused);
        assert_eq!(position(&core, "film"), 103);
        clock.set(T0 + 60_000);
        player(&core, "film", 103, PlayerEvent::Resumed);
        clock.set(T0 + 62_000);
        player(&core, "film", 105, PlayerEvent::Stopped);
        assert_eq!(position(&core, "film"), 105);
        core.take_changes();
        clock.set(T0 + 90_000);
        player(&core, "film", 130, PlayerEvent::Tick);
        player(&core, "film", 131, PlayerEvent::Paused);
        assert_eq!(position(&core, "film"), 105, "nothing saves after a stop");
        assert!(core.take_changes().is_empty());
    }

    #[test]
    fn reports_for_another_item_are_ignored() {
        let (core, clock) = clocked_core();
        player(&core, "film", 0, PlayerEvent::Started);
        clock.set(T0 + 30_000);
        player(&core, "other", 500, PlayerEvent::Paused);
        player(&core, "other", 600, PlayerEvent::Stopped);
        assert_eq!(position(&core, "other"), 0);
        assert!(core.take_changes().is_empty());
        // The film's session still runs.
        player(&core, "film", 30, PlayerEvent::Tick);
        assert_eq!(position(&core, "film"), 30);
    }

    #[test]
    fn starting_another_item_stops_the_first_and_saves_where_it_was() {
        let (core, clock) = clocked_core();
        player(&core, "film", 0, PlayerEvent::Started);
        clock.set(T0 + 4000);
        player(&core, "film", 4, PlayerEvent::Tick);
        clock.set(T0 + 5000);
        player(&core, "next", 0, PlayerEvent::Started);
        assert_eq!(position(&core, "film"), 4);
        clock.set(T0 + 6000);
        player(&core, "film", 6, PlayerEvent::Paused);
        assert_eq!(position(&core, "film"), 4, "the old session is over");
        let events: Vec<_> = session_lines(&core).into_iter().map(|(_, e)| e).collect();
        assert_eq!(
            events,
            [
                SessionEvent::Start { position_secs: 0 },
                SessionEvent::Stop { position_secs: 4 },
                SessionEvent::Start { position_secs: 0 },
            ]
        );
    }

    #[test]
    fn a_failure_saves_the_position_and_logs_only_a_catalogue_code() {
        let (core, clock) = clocked_core();
        let title = "A Very Private Film Title";
        player(&core, title, 50, PlayerEvent::Started);
        clock.set(T0 + 2000);
        core.dispatch(Action::PlayerFailed {
            item: title.to_owned(),
            position_secs: 52,
            code: "PLAYBACK.FILE_MISSING".to_owned(),
        });
        assert_eq!(position(&core, title), 52);
        player(&core, title, 60, PlayerEvent::Paused);
        assert_eq!(position(&core, title), 52, "a failure ends the session");

        // Before any session, and with a code this build doesn't know.
        core.dispatch(Action::PlayerFailed {
            item: "x".to_owned(),
            position_secs: 0,
            code: "Bearer mpa_secret_value at /films/A Very Private Film Title.mkv".to_owned(),
        });
        let lines = session_lines(&core);
        let errors: Vec<_> = lines
            .iter()
            .filter(|(_, e)| matches!(e, SessionEvent::Error { .. }))
            .collect();
        assert_eq!(errors.len(), 2);
        assert_eq!(errors[0].0.code.as_deref(), Some("PLAYBACK.FILE_MISSING"));
        assert_eq!(errors[0].0.correlation_id, lines[0].0.correlation_id);
        assert_eq!(errors[1].0.code.as_deref(), Some("API.UNKNOWN_PROBLEM"));
        assert_eq!(errors[1].0.correlation_id, None);
        let all = core.logs_json_lines();
        for secret in ["Private", "mpa_secret", "films", ".mkv"] {
            assert!(!all.contains(secret), "{secret} reached the log: {all}");
        }
    }

    #[test]
    fn a_failure_is_logged_at_the_catalogue_level() {
        let (core, _) = clocked_core();
        player(&core, "film", 0, PlayerEvent::Started);
        core.dispatch(Action::PlayerFailed {
            item: "film".to_owned(),
            position_secs: 0,
            code: "CORE.STORE_FAILED".to_owned(),
        });
        let lines = session_lines(&core);
        let (entry, _) = lines.last().unwrap();
        assert_eq!(entry.code.as_deref(), Some("CORE.STORE_FAILED"));
        assert_eq!(entry.level, Level::Error);
    }

    #[test]
    fn the_session_log_tells_the_whole_story_under_one_id() {
        let (core, clock) = clocked_core();
        let request = include_str!("../../../scripts/smoke/plan-request.json").to_owned();
        let plan = |core: &Core| {
            let Ok(DirectReply::PlaybackPlan { plan }) = now(core.call(DirectCall::PlanPlayback {
                request_json: request.clone(),
            })) else {
                panic!("no plan");
            };
            plan
        };
        let first = plan(&core);
        assert!(
            session_lines(&core).is_empty(),
            "a plan alone writes nothing"
        );
        player(&core, "film", 0, PlayerEvent::Started);
        clock.set(T0 + 1000);
        player(&core, "film", 1, PlayerEvent::Stalled);
        clock.set(T0 + 1500);
        player(&core, "film", 1, PlayerEvent::Stalled);
        clock.set(T0 + 3500);
        player(&core, "film", 1, PlayerEvent::StallEnded);
        clock.set(T0 + 4000);
        player(&core, "film", 600, PlayerEvent::Seeked);
        let again = plan(&core);
        clock.set(T0 + 5000);
        player(&core, "film", 601, PlayerEvent::Paused);
        player(&core, "film", 601, PlayerEvent::Resumed);
        clock.set(T0 + 9000);
        player(&core, "film", 605, PlayerEvent::Stopped);

        let lines = session_lines(&core);
        let id = lines[0].0.correlation_id.clone().expect("a session id");
        assert!(id.starts_with("ps-"), "{id}");
        assert!(
            lines
                .iter()
                .all(|(e, _)| e.correlation_id.as_ref() == Some(&id))
        );
        let events: Vec<_> = lines.iter().map(|(_, e)| e.clone()).collect();
        let note = plan_note(&first);
        assert_eq!(note.reasons[0], first.reasons[0].code);
        assert_eq!(
            events,
            [
                SessionEvent::Start { position_secs: 0 },
                SessionEvent::Decision { plan: note.clone() },
                SessionEvent::Stall { position_secs: 1 },
                SessionEvent::StallEnd {
                    position_secs: 1,
                    took_ms: 2500
                },
                SessionEvent::Seek { position_secs: 600 },
                SessionEvent::Switch {
                    from: Some(note),
                    to: plan_note(&again)
                },
                SessionEvent::Pause { position_secs: 601 },
                SessionEvent::Resume { position_secs: 601 },
                SessionEvent::Stop { position_secs: 605 },
            ]
        );
        assert_eq!(lines[2].0.level, Level::Warn, "a stall is a warning");
        assert_eq!(position(&core, "film"), 605);

        // The next session has its own id, and no plan of its own yet.
        player(&core, "film", 605, PlayerEvent::Started);
        let lines = session_lines(&core);
        let (last, event) = lines.last().unwrap();
        assert_eq!(*event, SessionEvent::Start { position_secs: 605 });
        assert_ne!(last.correlation_id.as_ref(), Some(&id));
    }

    #[test]
    fn a_stall_end_with_no_stall_seen_took_no_time() {
        let (core, clock) = clocked_core();
        player(&core, "film", 0, PlayerEvent::Started);
        clock.set(T0 + 7000);
        player(&core, "film", 7, PlayerEvent::StallEnded);
        let (_, event) = session_lines(&core).pop().unwrap();
        assert_eq!(
            event,
            SessionEvent::StallEnd {
                position_secs: 7,
                took_ms: 0
            }
        );
    }

    #[test]
    fn player_actions_and_the_log_cross_the_json_boundary() {
        let (core, clock) = clocked_core();
        let started = r#"[{"type":"player","item":"film","positionSecs":0,"event":"started"}]"#;
        assert_eq!(
            now(crate::router::invoke(&core, "dispatch", started)),
            r#"{"ok":null}"#
        );
        clock.set(T0 + 2000);
        let paused = r#"[{"type":"player","item":"film","positionSecs":42,"event":"paused"}]"#;
        now(crate::router::invoke(&core, "dispatch", paused));
        assert_eq!(position(&core, "film"), 42);
        let failed = r#"[{"type":"playerFailed","item":"film","positionSecs":42,"code":"x"}]"#;
        now(crate::router::invoke(&core, "dispatch", failed));

        let reply = now(crate::router::invoke(&core, "logs_json_lines", "null"));
        let reply: serde_json::Value = serde_json::from_str(&reply).unwrap();
        let kept = reply["ok"].as_str().unwrap().to_owned();
        assert_eq!(kept.lines().count(), 3, "{kept}");

        let (restarted, _) = clocked_core();
        let args = serde_json::to_string(&[&kept]).unwrap();
        assert_eq!(
            now(crate::router::invoke(&restarted, "restore_logs", &args)),
            r#"{"ok":null}"#
        );
        assert_eq!(restarted.logs_json_lines(), kept);
    }
}

#[cfg(test)]
mod sign_out_tests {
    use super::*;

    struct FixedTime;

    impl TimeSource for FixedTime {
        fn now_ms(&self) -> u64 {
            1_800_000_000_000
        }
    }

    const TOKEN: &str = "a-token-only-this-test-holds";

    fn linked() -> Core {
        let config = CoreConfig {
            install_id: "install".to_owned(),
            profile_id: "profile".to_owned(),
            app_version: "0.0.1".to_owned(),
            surface: "test".to_owned(),
        };
        let core = Core::start(config, Box::new(FixedTime)).unwrap();
        core.dispatch(Action::UseServer {
            server_url: core_sim_server::closed_address(),
            access_token: TOKEN.to_owned(),
        });
        core
    }

    #[test]
    fn after_forgetting_the_server_the_core_holds_no_token() {
        let core = linked();
        assert!(core.secrets().iter().any(|s| s == TOKEN));
        assert!(core.server_client().is_some());
        core.dispatch(Action::ForgetServer);
        assert!(core.secrets().is_empty(), "the blanking list is wiped");
        assert!(
            core.server_client().is_none(),
            "the link and its clients are gone"
        );
        assert!(core.lock().bound_to.is_none());
    }

    #[test]
    fn a_refused_sign_out_keeps_the_token_and_the_server() {
        let core = linked();
        core.dispatch(Action::ReportProgress {
            item: "film".to_owned(),
            position_secs: 30,
        });
        core.dispatch(Action::SignOut {
            forget_unsent: false,
        });
        let problem = core.lock().problem.clone();
        let Some(CoreError::Failed { code, .. }) = problem else {
            panic!("refused");
        };
        assert_eq!(code, ErrorCode::UnsentChanges);
        assert!(core.server_client().is_some(), "still signed in");
        assert!(core.secrets().iter().any(|s| s == TOKEN));
    }

    #[test]
    fn sign_out_drops_a_live_progress_report_waiting_to_be_retried() {
        let core = linked();
        core.dispatch(Action::ServerSession {
            item: "film".to_owned(),
            session_id: "a-session".to_owned(),
        });
        core.dispatch(Action::Player {
            item: "film".to_owned(),
            position_secs: 0,
            event: PlayerEvent::Started,
        });
        // The server can't be reached, so the report fails and waits 5 s to be tried again.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !core.reporter.has_pending() {
            assert!(std::time::Instant::now() < deadline, "the report failed");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        core.dispatch(Action::ForgetServer);
        assert!(!core.reporter.has_pending(), "nothing left to send");
    }
}
