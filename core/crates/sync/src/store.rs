//! Storage behind a trait. SQLite and the browser's key-value store (CORE-118) are in
//! `core-store`, with the contract every backend has to pass. [`MemoryStore`] is the simple
//! backend, for tests and the simulator.
//!
//! Two lifetimes matter on tvOS, which can delete its cache at any time:
//! - **Durable:** the clock state and the unsent queue. These must survive a purge.
//! - **Cache:** the event log and the pull cursor. These can be rebuilt from the server.
//!
//! A store syncs one profile at a time (sync rules, section 19). Unsent events of the others
//! are **set aside**, durable, each under the profile it names, until that profile is on
//! again: [`SyncStore::switch_profile`].

use crate::event::{Cursor, DeviceId, Event, EventId, ProfileId, Target};
use crate::hlc::Hlc;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

/// What must be saved so the clock and event ids carry on correctly after a restart.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct ClockState {
    pub device: DeviceId,
    pub hlc: Hlc,
    pub next_seq: u64,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct StoreError {
    pub detail: String,
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "sync store failed: {}", self.detail)
    }
}

impl std::error::Error for StoreError {}

pub trait SyncStore {
    /// Durable. `None` means this device has no saved clock state.
    fn load_clock(&self) -> Result<Option<ClockState>, StoreError>;
    /// Durable.
    fn save_clock(&mut self, clock: &ClockState) -> Result<(), StoreError>;
    /// Save new local events to the log and the queue, and the clock state, as one
    /// atomic step. If this fails, nothing may be saved.
    fn commit_local(&mut self, events: &[Event], clock: &ClockState) -> Result<(), StoreError>;
    /// Durable. The unsent queue, oldest first.
    fn queue(&self) -> Result<Vec<Event>, StoreError>;
    fn queue_len(&self) -> Result<usize, StoreError>;
    fn remove_from_queue(&mut self, ids: &[EventId]) -> Result<(), StoreError>;
    /// Remove redundant events from the queue and the log, as one atomic step. The server
    /// will never send these back unless an earlier push reached it, which is harmless.
    fn forget_queued(&mut self, ids: &[EventId]) -> Result<(), StoreError>;
    /// Cache.
    fn load_cursor(&self) -> Result<Cursor, StoreError>;
    fn save_cursor(&mut self, cursor: Cursor) -> Result<(), StoreError>;
    /// Cache. The time currently stored for an event, if the event is known.
    fn event_hlc(&self, id: EventId) -> Result<Option<Hlc>, StoreError>;
    /// Cache. Insert, or replace after the server re-timed the event.
    fn put_event(&mut self, event: &Event) -> Result<(), StoreError>;
    fn all_events(&self) -> Result<Vec<Event>, StoreError>;
    fn events_for(&self, target: &Target) -> Result<Vec<Event>, StoreError>;
    /// Moves the store to profile `to`, as one atomic step: every unsent event is set aside
    /// under the profile it names, the log and the cursor are emptied, and whatever was set
    /// aside for `to` becomes the queue again, oldest first, and goes back in the log. The
    /// clock state stays: it belongs to the device, not the profile. A store that records a
    /// server binding now names `to` there. If this fails, nothing may change.
    fn switch_profile(&mut self, to: ProfileId) -> Result<(), StoreError>;
    /// Durable. The unsent events set aside for profiles other than the current one, oldest
    /// first.
    fn set_aside(&self) -> Result<Vec<Event>, StoreError>;
}

/// Everything in memory. Good for tests and the simulator.
#[derive(Clone, Debug, Default)]
pub struct MemoryStore {
    clock: Option<ClockState>,
    queue: Vec<Event>,
    log: BTreeMap<EventId, Event>,
    cursor: Cursor,
    set_aside: Vec<Event>,
}

impl MemoryStore {
    pub fn new() -> MemoryStore {
        MemoryStore::default()
    }

    /// What a tvOS cache purge does: the log and the cursor go, the durable parts stay.
    pub fn purge_cache(&mut self) {
        self.log.clear();
        self.cursor = Cursor::default();
    }

    /// Lose the saved clock state too. The queue stays. Used to test the worst case.
    pub fn forget_clock(&mut self) {
        self.clock = None;
    }

    /// Overwrite the saved clock state. Used to test bad restores.
    pub fn overwrite_clock(&mut self, clock: ClockState) {
        self.clock = Some(clock);
    }
}

impl SyncStore for MemoryStore {
    fn load_clock(&self) -> Result<Option<ClockState>, StoreError> {
        Ok(self.clock)
    }

    fn save_clock(&mut self, clock: &ClockState) -> Result<(), StoreError> {
        self.clock = Some(*clock);
        Ok(())
    }

    fn commit_local(&mut self, events: &[Event], clock: &ClockState) -> Result<(), StoreError> {
        for e in events {
            self.log.insert(e.id, e.clone());
            self.queue.push(e.clone());
        }
        self.clock = Some(*clock);
        Ok(())
    }

    fn queue(&self) -> Result<Vec<Event>, StoreError> {
        Ok(self.queue.clone())
    }

    fn queue_len(&self) -> Result<usize, StoreError> {
        Ok(self.queue.len())
    }

    fn remove_from_queue(&mut self, ids: &[EventId]) -> Result<(), StoreError> {
        self.queue.retain(|e| !ids.contains(&e.id));
        Ok(())
    }

    fn forget_queued(&mut self, ids: &[EventId]) -> Result<(), StoreError> {
        self.queue.retain(|e| !ids.contains(&e.id));
        for id in ids {
            self.log.remove(id);
        }
        Ok(())
    }

    fn load_cursor(&self) -> Result<Cursor, StoreError> {
        Ok(self.cursor)
    }

    fn save_cursor(&mut self, cursor: Cursor) -> Result<(), StoreError> {
        self.cursor = cursor;
        Ok(())
    }

    fn event_hlc(&self, id: EventId) -> Result<Option<Hlc>, StoreError> {
        Ok(self.log.get(&id).map(|e| e.hlc))
    }

    fn put_event(&mut self, event: &Event) -> Result<(), StoreError> {
        self.log.insert(event.id, event.clone());
        Ok(())
    }

    fn all_events(&self) -> Result<Vec<Event>, StoreError> {
        Ok(self.log.values().cloned().collect())
    }

    fn events_for(&self, target: &Target) -> Result<Vec<Event>, StoreError> {
        Ok(self
            .log
            .values()
            .filter(|e| &e.target() == target)
            .cloned()
            .collect())
    }

    fn switch_profile(&mut self, to: ProfileId) -> Result<(), StoreError> {
        self.set_aside.append(&mut self.queue);
        self.log.clear();
        self.cursor = Cursor::default();
        let (back, kept) = std::mem::take(&mut self.set_aside)
            .into_iter()
            .partition(|e| e.profile == to);
        self.set_aside = kept;
        self.queue = back;
        for e in &self.queue {
            self.log.insert(e.id, e.clone());
        }
        Ok(())
    }

    fn set_aside(&self) -> Result<Vec<Event>, StoreError> {
        Ok(self.set_aside.clone())
    }
}
