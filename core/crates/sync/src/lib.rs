//! Sync for the shared core: every change a person makes becomes an event, events
//! reach every device, and every device works out the same answer.
//!
//! The rules live in one place, `core/docs/sync-rules.md`. This crate has no I/O,
//! no threads and no clock of its own. The caller passes the time in, so the same
//! code runs on phones, TVs, browsers and in the simulator.
//!
//! - [`hlc`]: the clock that puts events in order.
//! - [`event`]: what an event is, and how two events are compared.
//! - [`rules`]: the rule set that ships.
//! - [`merge`]: how events turn into what a screen shows.
//! - [`queue`]: which queued events are redundant.
//! - [`store`]: the storage trait, and a simple in-memory backend.
//! - [`replica`]: a merge state kept in step with a store.
//! - [`engine`]: what a device uses. User actions in; pushes and pulls out.
//! - [`server`]: the server's side of the rules.
//! - [`session`]: playback session tracking, which decides when progress saves.

pub mod engine;
pub mod event;
pub mod hlc;
pub mod merge;
pub mod queue;
pub mod replica;
pub mod rules;
pub mod server;
pub mod session;
pub mod store;

pub use engine::{EngineConfig, PullOutcome, QueueStatus, SyncEngine, UserAction};
pub use event::{
    Ack, Change, ChangeKind, Cursor, DeviceId, Event, EventId, ItemId, Order, Payload, PlaylistId,
    PlaylistOp, ProfileId, Target,
};
pub use hlc::{Clock, Hlc, MAX_REMOTE_LEAD_MS};
pub use merge::{ItemState, ItemView, State, View};
pub use replica::{Inserted, Replica};
pub use rules::{ResetRule, Rules, START_OVER_RULE};
pub use server::{Ingested, PullPage, PushReply, ServerConfig, ServerLog};
pub use session::{PlaybackSession, PlayerReport, SAVE_EVERY_MS, SessionState};
pub use store::{ClockState, MemoryStore, StoreError, SyncStore};
