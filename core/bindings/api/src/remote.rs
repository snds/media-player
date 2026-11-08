//! Syncing with a real server (CORE-159): the link `Action::UseServer` sets, the device number
//! the server gives, and the core's own event channel.
//!
//! Rules (the merge rules themselves are in `core/docs/sync-rules.md`):
//!
//! - **A round is push, then pull until a page comes back empty.** The facade's lock is never
//!   held across the network, and only one round runs at a time; a round asked for while
//!   another runs waits for it, then runs, so a change that arrived meanwhile is still pulled.
//! - **The first round with a server takes a new device number** from it
//!   (`POST /api/v1/sync/device-ids`), and the profile's number from the session. With a data
//!   folder (CORE-161) the number, and the server it came from, are saved with the clock state,
//!   so later starts keep it. Without one the store is in memory, its clock state is lost on
//!   every restart, and section 2 of the rules says such a device must never reuse its old
//!   number, so each start's first round takes a new one.
//! - **Events written before that first round are kept.** Nothing has seen them yet, so they
//!   are renamed to the new number and profile, in order, with their times. A reset's marks for
//!   the old number move with them. Renaming and recording the server is one atomic step.
//! - **A core that has synced with one server won't switch to another.** Its events now carry
//!   that server's numbers. With a data folder that holds across restarts too, until
//!   `Action::SignOut` or `Action::ForgetServer` forgets it (CORE-169).
//! - **The access token is a secret.** It is kept in memory only, never saved, and blanked
//!   from every log line, problem text and `Debug` output the core makes. Sign-out overwrites
//!   the core's copies with zeros.
//! - **Both clients refresh by themselves** (CORE-024), through one refresher per link, so the
//!   sync round, the event channel and live progress reports cause one refresh between them.
//!   The rules are in [`crate::auth`].

use crate::auth::{HostTokens, Keeper};
use crate::local::{Binding, LocalStore};
use crate::types::*;
use core_api_client::events::{ChannelSettings, EventChannel, EventSink};
use core_api_client::sync::SyncCallError;
use core_api_client::{ApiClient, ApiError, PlainHttp, Refresher, RetryPolicy, TokenRefresher};
use core_sync::{
    Change, ClockState, DeviceId, EngineConfig, Event, Payload, ProfileId, SyncEngine, SyncStore,
};
use std::collections::BTreeSet;
use std::sync::Arc;

/// The server this core syncs with.
pub(crate) struct ServerLink {
    pub url: String,
    pub client: Arc<ApiClient<PlainHttp>>,
    /// The same server and token, for live progress reports (`crate::report`). It tries each
    /// request once, with a short timeout: the reporter waits between failures itself.
    pub report: Arc<ApiClient<PlainHttp>>,
    /// Refreshes for both clients, once for many callers (CORE-024).
    pub refresher: Arc<TokenRefresher<PlainHttp>>,
}

impl ServerLink {
    /// `access_token` is `None` after a restart, when only the refresh token in secure storage
    /// is left: the first call then refreshes.
    pub fn new(url: String, access_token: Option<String>, tokens: &Arc<HostTokens>) -> ServerLink {
        let refresher = Arc::new(TokenRefresher::new(
            ApiClient::new(&url, PlainHttp::default()),
            Box::new(Keeper(Arc::clone(tokens))),
        ));
        let client = ApiClient::new(&url, PlainHttp::default());
        let report = ApiClient::new(&url, PlainHttp::default()).with_policy(RetryPolicy {
            max_attempts: 1,
            request_timeout: std::time::Duration::from_secs(5),
            ..RetryPolicy::default()
        });
        for c in [&client, &report] {
            c.set_refresher(Some(Arc::clone(&refresher) as Arc<dyn Refresher>));
        }
        let link = ServerLink {
            url,
            client: Arc::new(client),
            report: Arc::new(report),
            refresher,
        };
        if let Some(token) = access_token {
            link.set_access_token(token);
        }
        link
    }

    pub fn set_access_token(&self, access_token: String) {
        self.refresher.use_token(&access_token);
        self.client.set_access_token(Some(access_token.clone()));
        self.report.set_access_token(Some(access_token));
    }

    /// Drops the token from both clients, overwriting it first (CORE-169), and refreshes no more.
    /// A thread still holding a client, such as an event channel on its way out, then has no
    /// token to send and can't get one.
    pub fn forget_token(&self) {
        self.refresher.end(ApiError::NotSignedIn);
        self.client.set_access_token(None);
        self.report.set_access_token(None);
    }
}

/// Asks the server to sign this device out, so its access and refresh tokens stop working
/// (`POST /api/v1/auth/sign-out`). Tried once, for at most 5 s, with the report client; a
/// failure is only logged, because sign-out never waits on the network.
pub(crate) fn revoke(link: &ServerLink) -> Result<(), ApiError> {
    link.report.sign_out()
}

/// The problem a failed call shows on `SyncStatus`, with the catalogue code of what went wrong.
pub(crate) fn call_problem(e: &SyncCallError) -> CoreError {
    let code = match e {
        SyncCallError::Api(e) => e.error_code(),
        SyncCallError::BadCursor(_) => core_errors::ErrorCode::ApiUnexpectedAnswer,
    };
    CoreError::from_catalogue(
        code,
        format!("Your watch history couldn't sync with the server. ({e})"),
    )
}

pub(crate) fn api_problem(e: ApiError) -> CoreError {
    call_problem(&SyncCallError::Api(e))
}

pub(crate) fn not_linked() -> CoreError {
    CoreError::from_catalogue(
        core_errors::ErrorCode::ApiNotSignedIn,
        "Sign in to a server before syncing.".to_owned(),
    )
}

pub(crate) fn other_server() -> CoreError {
    CoreError::from_catalogue(
        core_errors::ErrorCode::BadRequest,
        "This app already syncs with another server, so it can't sync with this one.".to_owned(),
    )
}

/// A number from the server, which the spec types as a signed integer.
pub(crate) fn server_number(n: i64) -> Result<u64, CoreError> {
    u64::try_from(n).map_err(|_| {
        api_problem(ApiError::Unexpected {
            status: 200,
            detail: format!("a sync number can't be {n}"),
        })
    })
}

fn renamed(mut e: Event, from: DeviceId, device: DeviceId, profile: ProfileId) -> Event {
    e.id.device = device;
    e.profile = profile;
    if let Payload::Item {
        change: Change::Reset { seen },
        ..
    } = &mut e.payload
    {
        for (d, _) in seen.iter_mut() {
            if *d == from {
                *d = device;
            }
        }
    }
    e
}

/// Moves the engine to the server's device and profile numbers, and records the server, as one
/// step in the store (CORE-161). Allowed only while every event it holds is its own and unsent,
/// and it has never pulled. Otherwise, or if saving fails, the engine is left as it was.
pub(crate) fn rebind(
    engine: &mut SyncEngine<LocalStore>,
    profile_now: ProfileId,
    binding: &Binding,
    device: DeviceId,
) -> Result<bool, core_sync::StoreError> {
    let from = engine.device();
    let placeholder =
        SyncEngine::open(LocalStore::memory(), EngineConfig::new(profile_now), || {
            from
        })?;
    let mut store = std::mem::replace(engine, placeholder).into_store();
    let outcome = bind(&mut store, from, binding, device);
    let (profile, device) = match outcome {
        Ok(true) => (binding.profile, device),
        _ => (profile_now, from),
    };
    // Reopened from the store in both cases, so a failed save leaves the engine as it was.
    *engine = SyncEngine::open(store, EngineConfig::new(profile), || device)?;
    outcome
}

fn bind(
    store: &mut LocalStore,
    from: DeviceId,
    binding: &Binding,
    device: DeviceId,
) -> Result<bool, core_sync::StoreError> {
    let queue = store.queue()?;
    let log = store.all_events()?;
    let queued: BTreeSet<_> = queue.iter().map(|e| e.id).collect();
    let untouched = store.load_cursor()?.0 == 0
        && log.len() == queue.len()
        && log
            .iter()
            .all(|e| e.id.device == from && queued.contains(&e.id));
    let Some(clock) = store.load_clock()?.filter(|_| untouched) else {
        return Ok(false);
    };
    let events: Vec<Event> = queue
        .into_iter()
        .map(|e| renamed(e, from, device, binding.profile))
        .collect();
    let clock = ClockState {
        device,
        hlc: clock.hlc,
        next_seq: clock.next_seq,
    };
    store.bind_to_server(&events, &clock, binding)?;
    Ok(true)
}

/// Opens the core's own event channel to the server `Action::UseServer` set, signed in with
/// its access token. Screens change as for `Action::ServerEvent`. When another device changes
/// watch state, and after a reconnect, the channel's thread runs `Action::SyncNow` itself.
/// `after` runs after each delivery, so a host can tell its listeners which screens changed.
///
/// The host keeps the channel; dropping it closes the connection. It holds the core, never
/// the other way round, so nothing keeps the other alive by accident.
pub fn open_event_channel(
    core: Arc<crate::Core>,
    settings: ChannelSettings,
    after: Arc<dyn Fn() + Send + Sync>,
) -> Result<EventChannel, CoreError> {
    let client = core.server_client().ok_or_else(not_linked)?;
    let sink_core = Arc::clone(&core);
    let sink = Arc::new(Notifying {
        core: Arc::clone(&core),
        after: Arc::clone(&after),
    });
    let pull = move || {
        core.dispatch(Action::SyncNow);
        after();
    };
    let sink = core_api_client::events::PullOnWatchState::new(sink, pull);
    let channel = EventChannel::open(client, settings, Arc::new(sink));
    // Only the stop handle, never the channel: the core must not keep its own channel alive.
    sink_core.keep_channel_stop(channel.stopper());
    Ok(channel)
}

/// Hands each delivery to the core, then tells the host.
struct Notifying {
    core: Arc<crate::Core>,
    after: Arc<dyn Fn() + Send + Sync>,
}

impl EventSink for Notifying {
    fn on_event(&self, event: &core_api_client::events::ReceivedEvent) {
        self.core.on_event(event);
        (self.after)();
    }

    fn on_state(&self, state: &core_api_client::events::ChannelState) {
        self.core.on_state(state);
        (self.after)();
    }

    fn on_rejected(&self, error: &core_api_client::events::DecodeError) {
        self.core.on_rejected(error);
        (self.after)();
    }
}
