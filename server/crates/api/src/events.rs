//! The WebSocket event channel (SRV-022): how a connection opens, stays alive, filters and closes.
//!
//! **Signing in.** A browser can't set headers on a WebSocket, and a token must never go in a URL or a
//! log (threat model TOK-1). So a signed-in device first asks `POST /api/v1/events/tickets` for a ticket
//! and opens `GET /api/v1/events?ticket=…`. A ticket is 256 random bits, kept only as its hash, in
//! memory. It works once, for the device that asked, for [`EventSettings::ticket_life`]: redeeming it
//! removes it whether it was still good or not. It names a device, not a token, so the device is looked
//! up afresh, and a ticket of a device signed out since is refused. Native apps may send their bearer
//! token on the upgrade instead. The request log carries only the route pattern, never the query, so
//! the ticket stays out of the log, and `tests/event_channel_logs.rs` checks it. No cookie opens the
//! channel, so another site can't open one in a visitor's browser: it has no way to get a ticket.
//!
//! **What each connection sees.** The bus hands every connection every event, and the connection
//! decides what its profile may see, just before sending, with the profile as it is now:
//!
//! - Items changed: only items its profile reaches by library and rating ceiling, the same SQL filter
//!   as `GET /api/v1/items/{item_id}` ([`mp_db::Db::item_filtered`]). An event left with no items isn't sent.
//! - Scan progress: only for accounts with [`Permission::ViewJobs`], on libraries they reach.
//! - Watch state: only the connection's own profile, and not the device that made the change.
//! - The pairing queue (SRV-039): only accounts with [`Permission::ManageDevices`], the same ones that
//!   may read it.
//! - Playback sessions (SRV-292): only accounts with [`Permission::ManagePlayback`], and of those
//!   only for sessions the admin list shows them: their own profile's, and those of accounts they
//!   may stop. Each account's role is looked up once per check of the device.
//! - Health checks (SRV-048): only accounts with [`Permission::ManageServer`], the same ones that
//!   may read `GET /api/v1/admin/health`.
//! - Remote-control commands (SRV-023): only the device they're for. Who may send one is checked
//!   in `crate::remote` before it's published.
//!
//! Every [`EventSettings::recheck_every`] the device is looked up again. A device signed out, or an
//! account disabled, closes the connection, and a changed ceiling or library grant applies from then.
//! Signing out through the API, revoking a device, disabling an account or changing a password close
//! the connections they end at once.
//!
//! **Keeping it alive, and bounded.** The server pings every [`EventSettings::heartbeat`]. A connection
//! that sends nothing for [`EventSettings::idle_timeout`], not even a pong, is closed. Each connection's
//! queue holds [`EventSettings::queue_capacity`] events: one that falls behind is closed as too slow
//! (`mp_events`), and a send that can't finish within the idle timeout ends it too. So a client that
//! stops reading costs a bounded amount of memory, and then nothing. Messages from the client are
//! limited to 4 KiB.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::http::StatusCode;
use axum::response::Response;
use mp_auth::policy::Role;
use mp_auth::{AuthError, Permission, Principal};
use mp_events::{
    Bus, CloseReason, Event, HealthCheck, LibraryChange, Listener, Next, PairingChange,
    RemoteAction, RemoteCommand, ScanState, SessionChange, Subscription,
};
use sha2::{Digest, Sha256};

use crate::AppState;
use crate::problem::ApiError;
use crate::routes::events::{
    ChangedItem, CloseReasonView, ConnectionClosing, ConnectionReady, EventData, HealthCheckView,
    ItemChangeView, LibraryChangeView, LibraryChanged, LibraryItemsChanged, LibraryScanProgress,
    PairingChangeView, PairingQueueChanged, PlaybackSessionChanged, ProfileSettingsChanged,
    RemoteCommandMessage, ScanStateView, ServerEvent, ServerHealthChanged, SessionChangeView,
    WatchStateChanged,
};
use crate::routes::items::kind_view;
use crate::routes::playback::play_state_view;

/// The largest message a client may send. It has nothing to say but pongs and close.
const MAX_CLIENT_MESSAGE: usize = 4 * 1024;
/// Tickets waiting to be used, across all devices. Each is small, but there must be a ceiling.
const MAX_TICKETS: usize = 10_000;
/// Tickets waiting per device. Asking for more drops that device's oldest.
const MAX_TICKETS_PER_DEVICE: usize = 4;
/// Checks of the device in a row that may fail, because the database was busy, before the connection
/// is closed. A failed check says nothing either way.
const FAILED_CHECKS_ALLOWED: u32 = 1;
/// How long the server waits to say goodbye. A client too slow for events gets less.
const GOODBYE_TIME: Duration = Duration::from_secs(1);
const GOODBYE_TIME_TOO_SLOW: Duration = Duration::from_millis(100);

/// The event channel's timings and limits.
#[derive(Debug, Clone)]
pub struct EventSettings {
    /// How often the server pings.
    pub heartbeat: Duration,
    /// How long a connection may send nothing before it's closed.
    pub idle_timeout: Duration,
    /// How often a connection's device is looked up again.
    pub recheck_every: Duration,
    /// How long a ticket works.
    pub ticket_life: Duration,
    /// How many events a connection may have waiting before it counts as too slow.
    pub queue_capacity: usize,
}

impl Default for EventSettings {
    /// Working numbers. A phone on mobile data may sleep a socket for longer than the heartbeat, so the
    /// idle limit allows two missed pongs and a bit.
    fn default() -> Self {
        Self {
            heartbeat: Duration::from_secs(30),
            idle_timeout: Duration::from_secs(75),
            recheck_every: Duration::from_secs(30),
            ticket_life: Duration::from_secs(30),
            queue_capacity: 256,
        }
    }
}

/// The event channel's shared state.
pub struct Events {
    /// The bus everything publishes to.
    pub bus: Bus,
    pub(crate) tickets: Tickets,
    /// Remote-control commands waiting for their target's answer (SRV-023).
    pub(crate) commands: crate::remote::Waiting,
    settings: EventSettings,
}

impl Events {
    /// A channel with its own bus.
    pub fn new(settings: EventSettings) -> Self {
        Self {
            bus: Bus::new(settings.queue_capacity),
            tickets: Tickets::new(settings.ticket_life),
            commands: crate::remote::Waiting::default(),
            settings,
        }
    }

    /// How long a remote-control command waits for its target's answer, in place of
    /// [`crate::remote::ANSWER_WAIT`], so a test of a target that never answers takes a moment.
    pub fn set_command_answer_wait(&self, wait: Duration) {
        self.commands.set_wait(wait);
    }

    /// Its settings.
    pub fn settings(&self) -> &EventSettings {
        &self.settings
    }
}

struct Ticket {
    device_id: String,
    /// Its place in the order tickets were issued, so the oldest can go first.
    order: u64,
    expires_at_ms: i64,
}

#[derive(Default)]
struct Waiting {
    issued: u64,
    by_hash: HashMap<String, Ticket>,
}

impl Waiting {
    /// Drops the oldest of the tickets `which` picks.
    fn drop_oldest(&mut self, which: impl Fn(&Ticket) -> bool) {
        let oldest = self
            .by_hash
            .iter()
            .filter(|(_, t)| which(t))
            .min_by_key(|(_, t)| t.order)
            .map(|(hash, _)| hash.clone());
        if let Some(hash) = oldest {
            self.by_hash.remove(&hash);
        }
    }
}

/// One-time tickets, kept as hashes.
pub(crate) struct Tickets {
    life: Duration,
    waiting: Mutex<Waiting>,
}

fn ticket_hash(ticket: &str) -> String {
    Sha256::digest(ticket.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn ticket_refused() -> ApiError {
    ApiError::new(
        StatusCode::UNAUTHORIZED,
        "AUTH.TOKEN_INVALID",
        "This ticket is used, unknown or out of date. Ask for a new one.",
    )
}

impl Tickets {
    fn new(life: Duration) -> Self {
        Self {
            life,
            waiting: Mutex::new(Waiting::default()),
        }
    }

    fn waiting(&self) -> std::sync::MutexGuard<'_, Waiting> {
        self.waiting.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A new ticket for this device, and when it runs out. A device has a few waiting at most, and the
    /// server some thousands: past either, the oldest goes.
    pub(crate) fn issue(&self, device_id: &str) -> Result<(String, i64), ApiError> {
        let ticket = mp_auth::secret::new_token("mpe_")?;
        let now = mp_db::now_ms();
        let expires_at_ms = now + self.life.as_millis() as i64;
        let mut waiting = self.waiting();
        waiting.by_hash.retain(|_, t| t.expires_at_ms > now);
        while waiting
            .by_hash
            .values()
            .filter(|t| t.device_id == device_id)
            .count()
            >= MAX_TICKETS_PER_DEVICE
        {
            waiting.drop_oldest(|t| t.device_id == device_id);
        }
        while waiting.by_hash.len() >= MAX_TICKETS {
            waiting.drop_oldest(|_| true);
        }
        waiting.issued += 1;
        let order = waiting.issued;
        waiting.by_hash.insert(
            ticket_hash(&ticket),
            Ticket {
                device_id: device_id.to_string(),
                order,
                expires_at_ms,
            },
        );
        Ok((ticket, expires_at_ms))
    }

    /// The device a ticket was for. The ticket is gone afterwards, good or not.
    pub(crate) fn redeem(&self, ticket: &str, now_ms: i64) -> Result<String, ApiError> {
        let found = self.waiting().by_hash.remove(&ticket_hash(ticket));
        match found {
            Some(t) if t.expires_at_ms > now_ms => Ok(t.device_id),
            _ => Err(ticket_refused()),
        }
    }
}

/// Takes the upgrade for this caller.
pub(crate) fn accept(upgrade: WebSocketUpgrade, state: AppState, principal: Principal) -> Response {
    upgrade
        .max_message_size(MAX_CLIENT_MESSAGE)
        .max_frame_size(MAX_CLIENT_MESSAGE)
        .on_failed_upgrade(|error| tracing::info!(%error, "an event channel upgrade failed"))
        .on_upgrade(move |socket| run(socket, state, principal))
}

/// One connection's view of the server: who it's for, as of the last check.
struct Viewer {
    state: AppState,
    principal: Principal,
    /// Libraries this caller may see scans of, as found since the last check.
    scan_libraries: HashMap<String, bool>,
    /// Roles of accounts whose sessions this caller heard of, as found since the last check.
    session_roles: HashMap<String, Option<Role>>,
    failed_checks: u32,
}

/// What a check of the device found.
enum Checked {
    Fine,
    SignedOut,
    GiveUp,
}

impl Viewer {
    /// Looks the device up again. A changed ceiling or grant applies from now.
    async fn recheck(&mut self) -> Checked {
        match self
            .state
            .auth
            .principal_for_device(&self.principal.device_id)
            .await
        {
            Ok(now) => {
                self.principal = now;
                self.scan_libraries.clear();
                self.session_roles.clear();
                self.failed_checks = 0;
                Checked::Fine
            }
            Err(AuthError::TokenRevoked) => Checked::SignedOut,
            Err(error) => {
                self.failed_checks += 1;
                tracing::warn!(%error, "couldn't check that an event channel may go on");
                if self.failed_checks > FAILED_CHECKS_ALLOWED {
                    Checked::GiveUp
                } else {
                    Checked::Fine
                }
            }
        }
    }

    /// The message this connection gets for an event, if any.
    async fn view(&mut self, event: &Event) -> Option<ServerEvent> {
        match event {
            Event::ScanProgressed(progress) => {
                if !self.may_see_scans_of(&progress.library_id).await {
                    return None;
                }
                Some(message(
                    "library.scan_progressed",
                    EventData {
                        scan: Some(LibraryScanProgress {
                            library_id: progress.library_id.clone(),
                            job_id: progress.job_id.clone(),
                            state: match progress.state {
                                ScanState::Running => ScanStateView::Running,
                                ScanState::Finished => ScanStateView::Finished,
                                ScanState::Ended => ScanStateView::Ended,
                            },
                            files_seen: progress.files_seen,
                            files_done: progress.files_done,
                            files_expected: progress.files_expected,
                        }),
                        ..Default::default()
                    },
                ))
            }
            Event::ItemsChanged { library_id, items } => {
                let scope = self.principal.content_scope().ok()?;
                let mut visible = Vec::new();
                for item in items {
                    match self
                        .state
                        .db
                        .item_filtered(&item.item_id, scope.filter())
                        .await
                    {
                        Ok(Some(_)) => visible.push(ChangedItem {
                            id: item.item_id.clone(),
                            kind: kind_view(&item.kind),
                            parent_id: item.parent_id.clone(),
                            change: if item.added {
                                ItemChangeView::Added
                            } else {
                                ItemChangeView::Updated
                            },
                        }),
                        Ok(None) => {}
                        // Unknown counts as hidden.
                        Err(error) => tracing::warn!(%error, "couldn't check an item for an event"),
                    }
                }
                if visible.is_empty() {
                    return None;
                }
                Some(message(
                    "library.items_changed",
                    EventData {
                        items: Some(LibraryItemsChanged {
                            library_id: library_id.clone(),
                            items: visible,
                        }),
                        ..Default::default()
                    },
                ))
            }
            Event::WatchStateChanged {
                profile_id,
                by_device_id,
            } => {
                let own = *profile_id == self.principal.profile_id
                    && self.principal.allows(Permission::SyncOwnProfile)
                    && *by_device_id != self.principal.device_id;
                own.then(|| {
                    message(
                        "watch_state.changed",
                        EventData {
                            watch_state: Some(WatchStateChanged {
                                profile_id: profile_id.clone(),
                                by_device_id: by_device_id.clone(),
                            }),
                            ..Default::default()
                        },
                    )
                })
            }
            Event::PairingQueueChanged { request_id, change } => {
                self.principal.allows(Permission::ManageDevices).then(|| {
                    message(
                        "pairing.queue_changed",
                        EventData {
                            pairing: Some(PairingQueueChanged {
                                request_id: request_id.clone(),
                                change: match change {
                                    PairingChange::Requested => PairingChangeView::Requested,
                                    PairingChange::Approved => PairingChangeView::Approved,
                                    PairingChange::Denied => PairingChangeView::Denied,
                                },
                            }),
                            ..Default::default()
                        },
                    )
                })
            }
            Event::LibraryChanged {
                library_id,
                change,
                granted_profiles,
            } => {
                let scope = self.principal.library_scope().ok()?;
                let visible = match change {
                    // Its grants are gone, so who could reach it comes with the event.
                    LibraryChange::Deleted => {
                        self.scan_libraries.remove(library_id);
                        self.principal.allows(Permission::ManageLibraries)
                            || matches!(scope.filter(), mp_db::LibraryFilter::All)
                            || granted_profiles.contains(&self.principal.profile_id)
                    }
                    _ => {
                        // Grants may have changed, so this is asked afresh each time.
                        self.scan_libraries.remove(library_id);
                        match self
                            .state
                            .db
                            .library_filtered(library_id, scope.filter())
                            .await
                        {
                            Ok(found) => found.is_some(),
                            Err(error) => {
                                tracing::warn!(%error, "couldn't check a library for an event");
                                false
                            }
                        }
                    }
                };
                visible.then(|| {
                    message(
                        "library.changed",
                        EventData {
                            library: Some(LibraryChanged {
                                library_id: library_id.clone(),
                                change: match change {
                                    LibraryChange::Created => LibraryChangeView::Created,
                                    LibraryChange::Updated => LibraryChangeView::Updated,
                                    LibraryChange::FoldersChanged => {
                                        LibraryChangeView::FoldersChanged
                                    }
                                    LibraryChange::Deleted => LibraryChangeView::Deleted,
                                },
                            }),
                            ..Default::default()
                        },
                    )
                })
            }
            Event::PlaybackSessionChanged(changed) => {
                if !self
                    .may_see_session_of(&changed.user_id, &changed.profile_id)
                    .await
                {
                    return None;
                }
                Some(message(
                    "playback.session_changed",
                    EventData {
                        playback_session: Some(PlaybackSessionChanged {
                            session_id: changed.session_id.clone(),
                            user_id: changed.user_id.clone(),
                            profile_id: changed.profile_id.clone(),
                            device_id: changed.device_id.clone(),
                            change: match changed.change {
                                SessionChange::Started => SessionChangeView::Started,
                                SessionChange::StateChanged => SessionChangeView::StateChanged,
                                SessionChange::Position => SessionChangeView::Position,
                                SessionChange::Ended => SessionChangeView::Ended,
                            },
                            play_state: play_state_view(changed.play_state),
                            position_ms: changed.position_ms,
                        }),
                        ..Default::default()
                    },
                ))
            }
            Event::HealthChanged { check, status } => {
                self.principal.allows(Permission::ManageServer).then(|| {
                    message(
                        "server.health_changed",
                        EventData {
                            health: Some(ServerHealthChanged {
                                check: match check {
                                    HealthCheck::FileWatching => HealthCheckView::FileWatching,
                                },
                                status: (*status).to_string(),
                            }),
                            ..Default::default()
                        },
                    )
                })
            }
            Event::ProfileSettingsChanged {
                user_id,
                profile_id,
                by_device_id,
            } => {
                // The account's own devices that may read these settings, as `settings_target` says:
                // the profile's own, and the account's devices that manage its profiles. Not the device
                // that saved them, which has them already.
                let p = &self.principal;
                let may_read = (*profile_id == p.profile_id && p.allows(Permission::UseOwnSession))
                    || p.allows(Permission::ManageOwnProfiles);
                let shown = *user_id == p.user_id && may_read && *by_device_id != p.device_id;
                shown.then(|| {
                    message(
                        "profile.settings_changed",
                        EventData {
                            profile_settings: Some(ProfileSettingsChanged {
                                profile_id: profile_id.clone(),
                                by_device_id: by_device_id.clone(),
                            }),
                            ..Default::default()
                        },
                    )
                })
            }
            Event::RemoteCommand(command) => {
                // The bus hands it only to its target, and this holds even if that changes.
                if command.target_device_id != self.principal.device_id {
                    return None;
                }
                Some(remote_message(command))
            }
        }
    }

    /// Whether this caller may see a session of this account and profile: the same rule as the
    /// admin list. An account that's gone, has a role this server doesn't know, or can't be looked
    /// up now is a no.
    async fn may_see_session_of(&mut self, user_id: &str, profile_id: &str) -> bool {
        if !self.principal.allows(Permission::ManagePlayback) {
            return false;
        }
        if user_id == self.principal.user_id && profile_id == self.principal.profile_id {
            return true;
        }
        let role = match self.session_roles.get(user_id) {
            Some(role) => *role,
            None => match self.state.db.user(user_id).await {
                Ok(found) => {
                    let role = found.and_then(|user| Role::parse(&user.role));
                    self.session_roles.insert(user_id.to_string(), role);
                    role
                }
                Err(error) => {
                    tracing::warn!(%error, "couldn't check a session's account for an event");
                    return false;
                }
            },
        };
        role.is_some_and(|role| self.principal.may_stop_playback_of(user_id, role))
    }

    async fn may_see_scans_of(&mut self, library_id: &str) -> bool {
        if !self.principal.allows(Permission::ViewJobs) {
            return false;
        }
        if let Some(known) = self.scan_libraries.get(library_id) {
            return *known;
        }
        let Ok(scope) = self.principal.library_scope() else {
            return false;
        };
        let visible = match self
            .state
            .db
            .library_filtered(library_id, scope.filter())
            .await
        {
            Ok(found) => found.is_some(),
            Err(error) => {
                tracing::warn!(%error, "couldn't check a library for an event");
                // Not remembered, so the next event asks again.
                return false;
            }
        };
        self.scan_libraries.insert(library_id.to_string(), visible);
        visible
    }
}

fn message(event_type: &'static str, data: EventData) -> ServerEvent {
    ServerEvent {
        event_type,
        version: 1,
        id: format!("evt_{}", ulid::Ulid::generate()),
        occurred_at_ms: mp_db::now_ms(),
        data,
    }
}

/// The message a remote-control command's target gets (SRV-023).
fn remote_message(command: &RemoteCommand) -> ServerEvent {
    let mut view = RemoteCommandMessage {
        command_id: command.command_id.clone(),
        from_device_id: command.from_device_id.clone(),
        answer_by_ms: command.answer_by_ms,
        session_id: None,
        position_ms: None,
        file_id: None,
        item_id: None,
        from_session_id: None,
    };
    let event_type = match &command.action {
        RemoteAction::Play { session_id } => {
            view.session_id = Some(session_id.clone());
            "remote.play"
        }
        RemoteAction::Pause { session_id } => {
            view.session_id = Some(session_id.clone());
            "remote.pause"
        }
        RemoteAction::Seek {
            session_id,
            position_ms,
        } => {
            view.session_id = Some(session_id.clone());
            view.position_ms = Some(*position_ms);
            "remote.seek"
        }
        RemoteAction::Stop { session_id } => {
            view.session_id = Some(session_id.clone());
            "remote.stop"
        }
        RemoteAction::Handoff {
            from_session_id,
            file_id,
            item_id,
            position_ms,
        } => {
            view.from_session_id = Some(from_session_id.clone());
            view.file_id = Some(file_id.clone());
            view.item_id = item_id.clone();
            view.position_ms = Some(*position_ms);
            "remote.handoff"
        }
    };
    message(
        event_type,
        EventData {
            remote: Some(view),
            ..Default::default()
        },
    )
}

fn text(event: &ServerEvent) -> Message {
    Message::Text(serde_json::to_string(event).unwrap_or_default().into())
}

fn close_code(reason: CloseReason) -> (u16, CloseReasonView, &'static str) {
    match reason {
        CloseReason::SignedOut => (4001, CloseReasonView::SignedOut, "signed_out"),
        CloseReason::Replaced => (4002, CloseReasonView::Replaced, "replaced"),
        CloseReason::TooSlow => (4003, CloseReasonView::TooSlow, "too_slow"),
        CloseReason::Idle => (4004, CloseReasonView::Idle, "idle"),
        CloseReason::ServerStopping => (1001, CloseReasonView::ServerStopping, "server_stopping"),
    }
}

/// Sends one message, unless the subscription closes or the client takes too long to take it.
async fn send(
    socket: &mut WebSocket,
    sub: &Subscription,
    message: Message,
    limit: Duration,
) -> bool {
    tokio::select! {
        sent = tokio::time::timeout(limit, socket.send(message)) => matches!(sent, Ok(Ok(()))),
        _ = sub.closed() => false,
    }
}

/// Says why, and closes.
async fn goodbye(mut socket: WebSocket, reason: CloseReason) {
    let (code, view, name) = close_code(reason);
    let limit = if reason == CloseReason::TooSlow {
        GOODBYE_TIME_TOO_SLOW
    } else {
        GOODBYE_TIME
    };
    let _ = tokio::time::timeout(limit, async {
        if reason != CloseReason::TooSlow {
            let closing = message(
                "connection.closing",
                EventData {
                    closing: Some(ConnectionClosing { reason: view }),
                    ..Default::default()
                },
            );
            socket.send(text(&closing)).await?;
        }
        socket
            .send(Message::Close(Some(CloseFrame {
                code,
                reason: name.into(),
            })))
            .await
    })
    .await;
}

async fn run(mut socket: WebSocket, state: AppState, principal: Principal) {
    let events = state.events.clone();
    let settings = events.settings().clone();
    let mut sub = events.bus.subscribe(Listener {
        user_id: principal.user_id.clone(),
        profile_id: principal.profile_id.clone(),
        device_id: principal.device_id.clone(),
    });
    tracing::info!(open = events.bus.subscriptions(), "an event channel opened");
    let ready = message(
        "connection.ready",
        EventData {
            ready: Some(ConnectionReady {
                device_id: principal.device_id.clone(),
                heartbeat_secs: settings.heartbeat.as_secs(),
                idle_timeout_secs: settings.idle_timeout.as_secs(),
            }),
            ..Default::default()
        },
    );
    let mut viewer = Viewer {
        state,
        principal,
        scan_libraries: HashMap::new(),
        session_roles: HashMap::new(),
        failed_checks: 0,
    };
    let mut heartbeat = tokio::time::interval(settings.heartbeat);
    heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    heartbeat.tick().await;
    let mut recheck = tokio::time::interval(settings.recheck_every);
    recheck.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    recheck.tick().await;
    let mut last_heard = Instant::now();

    let mut ended = None;
    if send(&mut socket, &sub, text(&ready), settings.idle_timeout).await {
        ended = loop {
            tokio::select! {
                next = sub.next() => match next {
                    Next::Event(event) => {
                        if let Some(event) = viewer.view(&event).await
                            && !send(&mut socket, &sub, text(&event), settings.idle_timeout).await
                        {
                            break sub.is_closed().then_some(CloseReason::TooSlow);
                        }
                    }
                    Next::Closed(reason) => break Some(reason),
                },
                incoming = socket.recv() => match incoming {
                    Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break None,
                    Some(Ok(_)) => last_heard = Instant::now(),
                },
                _ = heartbeat.tick() => {
                    if last_heard.elapsed() >= settings.idle_timeout {
                        break Some(CloseReason::Idle);
                    }
                    if !send(&mut socket, &sub, Message::Ping(Default::default()), settings.idle_timeout).await {
                        break sub.is_closed().then_some(CloseReason::TooSlow);
                    }
                }
                _ = recheck.tick() => match viewer.recheck().await {
                    Checked::Fine => {}
                    Checked::SignedOut => break Some(CloseReason::SignedOut),
                    Checked::GiveUp => break None,
                },
            }
        };
    }
    // A subscription the bus closed knows its own reason, which wins.
    if sub.is_closed() {
        ended = Some(sub.closed().await);
    }
    drop(sub);
    tracing::info!(
        reason = ended.map_or("client", |r| close_code(r).2),
        open = events.bus.subscriptions(),
        "an event channel closed"
    );
    match ended {
        Some(reason) => goodbye(socket, reason).await,
        None => {
            let _ = tokio::time::timeout(GOODBYE_TIME, socket.send(Message::Close(None))).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ticket_works_once_for_its_device_and_not_after_it_runs_out() {
        let tickets = Tickets::new(Duration::from_secs(30));
        let (ticket, expires) = tickets.issue("dev_a").unwrap();
        assert!(ticket.starts_with("mpe_"));
        let now = mp_db::now_ms();
        assert_eq!(tickets.redeem(&ticket, now).unwrap(), "dev_a");
        assert!(tickets.redeem(&ticket, now).is_err(), "used twice");
        let (late, expires_late) = tickets.issue("dev_a").unwrap();
        assert!(tickets.redeem(&late, expires_late).is_err(), "out of date");
        // An out-of-date one is gone too, not kept for a second try.
        assert!(tickets.redeem(&late, expires_late - 1).is_err());
        assert!(tickets.redeem("mpe_made_up", now).is_err());
        assert!(expires > now);
    }

    #[test]
    fn only_hashes_are_kept_and_a_device_keeps_its_newest_few() {
        let tickets = Tickets::new(Duration::from_secs(30));
        let issued: Vec<String> = (0..6).map(|_| tickets.issue("dev_a").unwrap().0).collect();
        let other = tickets.issue("dev_b").unwrap().0;
        {
            let waiting = tickets.waiting();
            assert_eq!(waiting.by_hash.len(), MAX_TICKETS_PER_DEVICE + 1);
            for ticket in issued.iter().chain([&other]) {
                assert!(!waiting.by_hash.contains_key(ticket.as_str()));
            }
        }
        let now = mp_db::now_ms();
        let (dropped, kept) = issued.split_at(issued.len() - MAX_TICKETS_PER_DEVICE);
        for ticket in dropped {
            assert!(tickets.redeem(ticket, now).is_err());
        }
        for ticket in kept {
            assert_eq!(tickets.redeem(ticket, now).unwrap(), "dev_a");
        }
        assert_eq!(tickets.redeem(&other, now).unwrap(), "dev_b");
    }
}
