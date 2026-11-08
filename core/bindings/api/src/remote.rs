//! Syncing with a real server (CORE-159): the link `Action::UseServer` sets, the device number
//! the server gives, and the core's own event channel.
//!
//! Rules (the merge rules themselves are in `core/docs/sync-rules.md`):
//!
//! - **A round is push, then pull until a page comes back empty.** The facade's lock is never
//!   held across the network, and only one round runs at a time; a round asked for while
//!   another runs waits for it, then runs, so a change that arrived meanwhile is still pulled.
//! - **The first round of each start takes a new device number** from the server
//!   (`POST /api/v1/sync/device-ids`), and the profile's number from the session. The facade's
//!   store is in memory, so its clock state is lost on every restart, and section 2 of the
//!   rules says a device that lost its clock state must never reuse its old number.
//! - **Events written before that first round are kept.** Nothing has seen them yet, so they
//!   are renamed to the new number and profile, in order, with their times. A reset's marks for
//!   the old number move with them.
//! - **A core that has synced with one server won't switch to another.** Its events now carry
//!   that server's numbers. It asks for a restart instead.

use crate::types::*;
use core_api_client::events::{ChannelSettings, EventChannel, EventSink};
use core_api_client::sync::SyncCallError;
use core_api_client::{ApiClient, ApiError, PlainHttp};
use core_sync::{
    Change, ClockState, DeviceId, EngineConfig, Event, MemoryStore, Payload, ProfileId, SyncEngine,
    SyncStore,
};
use std::collections::BTreeSet;
use std::sync::Arc;

/// The server this core syncs with.
pub(crate) struct ServerLink {
    pub url: String,
    pub client: Arc<ApiClient<PlainHttp>>,
    /// The engine now writes under this server's numbers.
    pub bound: bool,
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
        "This app already syncs with another server. Restart it to use this one.".to_owned(),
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

/// Moves the engine to the server's device and profile numbers. Allowed only while every event
/// it holds is its own and unsent, and it has never pulled. Otherwise the engine is left as it
/// was and the answer is `Ok(false)`.
pub(crate) fn rebind(
    engine: &mut SyncEngine<MemoryStore>,
    profile_now: ProfileId,
    device: DeviceId,
    profile: ProfileId,
) -> Result<bool, core_sync::StoreError> {
    let from = engine.device();
    if from == device && profile_now == profile {
        return Ok(true);
    }
    let placeholder = SyncEngine::open(MemoryStore::new(), EngineConfig::new(profile), || device)?;
    let store = std::mem::replace(engine, placeholder).into_store();
    let queue = store.queue()?;
    let log = store.all_events()?;
    let queued: BTreeSet<_> = queue.iter().map(|e| e.id).collect();
    let untouched = store.load_cursor()?.0 == 0
        && log.len() == queue.len()
        && log
            .iter()
            .all(|e| e.id.device == from && queued.contains(&e.id));
    let Some(clock) = store.load_clock()?.filter(|_| untouched) else {
        *engine = SyncEngine::open(store, EngineConfig::new(profile_now), || from)?;
        return Ok(false);
    };
    let events: Vec<Event> = queue
        .into_iter()
        .map(|e| renamed(e, from, device, profile))
        .collect();
    let mut fresh = MemoryStore::new();
    fresh.commit_local(
        &events,
        &ClockState {
            device,
            hlc: clock.hlc,
            next_seq: clock.next_seq,
        },
    )?;
    *engine = SyncEngine::open(fresh, EngineConfig::new(profile), || device)?;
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
    let sink = Arc::new(Notifying {
        core: Arc::clone(&core),
        after: Arc::clone(&after),
    });
    let pull = move || {
        core.dispatch(Action::SyncNow);
        after();
    };
    let sink = core_api_client::events::PullOnWatchState::new(sink, pull);
    Ok(EventChannel::open(client, settings, Arc::new(sink)))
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
