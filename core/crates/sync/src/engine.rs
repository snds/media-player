//! What a device uses: user actions in, pushes and pulls out.
//!
//! The order on reconnect is push, then pull. The engine does no I/O: the caller
//! sends what [`SyncEngine::next_push`] returns, then feeds the replies back in.

use crate::event::{
    Ack, Change, Cursor, DeviceId, Event, EventId, ItemId, Payload, PlaylistId, PlaylistOp,
    ProfileId,
};
use crate::hlc::{Clock, Hlc, RemoteTime};
use crate::merge::{ItemView, View};
use crate::queue;
use crate::replica::{Inserted, Replica};
use crate::rules::{ClientClockGuard, QueueCompaction, Rules, ServerCopy};
use crate::server::PullPage;
use crate::store::{ClockState, StoreError, SyncStore};
use std::collections::BTreeMap;

/// What a person did. See the table in `core/docs/sync-rules.md`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum UserAction {
    /// Playback, seeking forward and an ordinary rewind are all this. A rewind sends no
    /// reset, so it never lowers the synced position.
    ReportProgress {
        position_secs: u32,
    },
    /// Clears the progress seen so far. Watched stays as it was.
    StartOver,
    /// Same event as Start over, for a finished item. Watched stays as it was.
    PlayAgain,
    /// Clears the progress seen so far, and sets watched to false.
    MarkUnwatched,
    MarkWatched,
    SetRating(u8),
    SetTrack(u32),
    RemoveFromContinueWatching,
    CountPlay,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct EngineConfig {
    pub rules: Rules,
    pub profile: ProfileId,
    /// Soft cap on the queue. Compaction starts, and a warning shows, at 80% of this.
    /// Working number, sized for the 500 KB tvOS journal at about 250 bytes an event.
    pub queue_cap: usize,
}

impl EngineConfig {
    pub const DEFAULT_QUEUE_CAP: usize = 2_000;

    pub fn new(profile: ProfileId) -> EngineConfig {
        EngineConfig {
            rules: Rules::SHIPPED,
            profile,
            queue_cap: Self::DEFAULT_QUEUE_CAP,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct QueueStatus {
    pub len: usize,
    pub cap: usize,
    /// At or above 80% of the cap, after compaction (CORE-120).
    pub warn: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PullOutcome {
    pub new_events: usize,
    pub duplicates: usize,
    pub retimed: usize,
    /// Remote times too far ahead to believe. The events still count; the clock did not move.
    pub ignored_times: usize,
    /// Events for another profile. Dropped. Should not happen.
    pub wrong_profile: usize,
    /// The saved clock was too far ahead of the server and was lowered.
    pub clock_recovered: bool,
}

#[derive(Debug)]
pub struct SyncEngine<S> {
    config: EngineConfig,
    device: DeviceId,
    clock: Clock,
    next_seq: u64,
    replica: Replica<S>,
}

impl<S: SyncStore> SyncEngine<S> {
    /// Open from whatever the store holds. `new_device` is called only if the store has
    /// no saved clock state: taking a new id is what stops old event ids ever repeating.
    pub fn open(
        store: S,
        config: EngineConfig,
        new_device: impl FnOnce() -> DeviceId,
    ) -> Result<SyncEngine<S>, StoreError> {
        let saved = store.load_clock()?;
        let mut replica = Replica::load(store, config.rules)?;
        let (device, clock, next_seq) = match saved {
            Some(c) => (c.device, Clock::restored(c.hlc), c.next_seq),
            None => {
                // The clock is gone. Sort after everything this device still holds, the
                // events set aside for other profiles too.
                let mut clock = Clock::default();
                let store = replica.store();
                for e in store.all_events()?.iter().chain(&store.set_aside()?) {
                    clock.observe(e.hlc, 0);
                }
                let device = new_device();
                let state = ClockState {
                    device,
                    hlc: clock.last(),
                    next_seq: 0,
                };
                replica.store_mut().save_clock(&state)?;
                (device, clock, 0)
            }
        };
        Ok(SyncEngine {
            config,
            device,
            clock,
            next_seq,
            replica,
        })
    }

    pub fn device(&self) -> DeviceId {
        self.device
    }

    /// The profile this engine writes under and accepts events for.
    pub fn profile(&self) -> ProfileId {
        self.config.profile
    }

    /// Moves sync to another profile (sync rules, section 19). Unsent events are set aside
    /// under the profile each names, never sent as `to`'s; the log and the cursor start
    /// again, since the server's arrival order is per profile; and what was set aside for
    /// `to` is queued again. The device number, the clock and the next event number stay:
    /// they belong to the device, so no event id is ever used twice, whatever the profile.
    /// If the store can't make the change, nothing changes.
    pub fn switch_profile(&mut self, to: ProfileId) -> Result<(), StoreError> {
        self.replica.store_mut().switch_profile(to)?;
        self.config.profile = to;
        self.replica.rebuild(self.config.rules)
    }

    /// Unsent events set aside for profiles other than this one, oldest first.
    pub fn set_aside(&self) -> Result<Vec<Event>, StoreError> {
        self.replica.store().set_aside()
    }

    pub fn hlc(&self) -> Hlc {
        self.clock.last()
    }

    pub fn cursor(&self) -> Result<Cursor, StoreError> {
        self.replica.store().load_cursor()
    }

    pub fn position(&self, item: &ItemId) -> u32 {
        self.replica.state().position(item)
    }

    pub fn item_view(&self, item: &ItemId) -> ItemView {
        self.replica.state().item_view(item)
    }

    pub fn view(&self) -> View {
        self.replica.state().view()
    }

    pub fn max_marks(&self) -> usize {
        self.replica.state().max_marks()
    }

    pub fn into_store(self) -> S {
        self.replica.into_store()
    }

    /// The store, for a host that must reach it in place: the browser's store hands its
    /// pending writes out through this (CORE-118). Changing what it holds behind the
    /// engine's back breaks the engine.
    pub fn store_mut(&mut self) -> &mut S {
        self.replica.store_mut()
    }

    /// Turn a user action into events, per the table in `core/docs/sync-rules.md`.
    pub fn act(
        &mut self,
        item: &ItemId,
        action: UserAction,
        physical_ms: u64,
    ) -> Result<Vec<Event>, StoreError> {
        let changes = match action {
            UserAction::ReportProgress { position_secs } => {
                vec![Change::Progress { position_secs }]
            }
            UserAction::StartOver | UserAction::PlayAgain => vec![self.reset_for(item)],
            UserAction::MarkUnwatched => vec![self.reset_for(item), Change::Watched(false)],
            UserAction::MarkWatched => vec![Change::Watched(true)],
            UserAction::SetRating(v) => vec![Change::Rating(v)],
            UserAction::SetTrack(v) => vec![Change::Track(v)],
            UserAction::RemoveFromContinueWatching => vec![Change::ContinueWatchingRemoved],
            UserAction::CountPlay => vec![Change::PlayCounted],
        };
        let payloads = changes
            .into_iter()
            .map(|change| Payload::Item {
                item: item.clone(),
                change,
            })
            .collect();
        self.commit(payloads, physical_ms)
    }

    /// Write one change exactly as given, skipping the action table. Only for the
    /// simulator's comparison with the spike's workload.
    #[cfg(feature = "rule-variants")]
    pub fn record_raw(
        &mut self,
        item: &ItemId,
        change: Change,
        physical_ms: u64,
    ) -> Result<Vec<Event>, StoreError> {
        let payload = Payload::Item {
            item: item.clone(),
            change,
        };
        self.commit(vec![payload], physical_ms)
    }

    pub fn edit_playlist(
        &mut self,
        playlist: &PlaylistId,
        op: PlaylistOp,
        physical_ms: u64,
    ) -> Result<Vec<Event>, StoreError> {
        let payload = Payload::Playlist {
            playlist: playlist.clone(),
            op,
        };
        self.commit(vec![payload], physical_ms)
    }

    fn reset_for(&self, item: &ItemId) -> Change {
        Change::Reset {
            seen: self.replica.state().seen_for(item),
        }
    }

    fn commit(
        &mut self,
        payloads: Vec<Payload>,
        physical_ms: u64,
    ) -> Result<Vec<Event>, StoreError> {
        let mut clock = self.clock.clone();
        let mut next_seq = self.next_seq;
        let mut events = Vec::with_capacity(payloads.len());
        for payload in payloads {
            events.push(Event {
                id: EventId {
                    device: self.device,
                    seq: next_seq,
                },
                hlc: clock.now(physical_ms),
                profile: self.config.profile,
                payload,
            });
            next_seq += 1;
        }
        // Saved first. If saving fails, memory stays as it was and no id is used up.
        let saved = ClockState {
            device: self.device,
            hlc: clock.last(),
            next_seq,
        };
        self.replica.store_mut().commit_local(&events, &saved)?;
        self.clock = clock;
        self.next_seq = next_seq;
        for e in &events {
            self.replica.state_mut().apply(e);
        }
        if self.near_cap(self.replica.store().queue_len()?) {
            self.compact_queue()?;
        }
        Ok(events)
    }

    fn near_cap(&self, len: usize) -> bool {
        len.saturating_mul(5) >= self.config.queue_cap.saturating_mul(4)
    }

    fn compact_queue(&mut self) -> Result<(), StoreError> {
        let queued = self.replica.store().queue()?;
        let drop = queue::droppable(&queued, self.config.rules.queue);
        if drop.is_empty() {
            return Ok(());
        }
        // The event leaves the local log too. A redundant event changes nothing today,
        // but if the server re-times a later one and this device rebuilds the item, a
        // leftover copy with its old time would make this device differ from the server.
        match self.config.rules.queue {
            QueueCompaction::NonRedundant => self.replica.store_mut().forget_queued(&drop)?,
            #[cfg(feature = "rule-variants")]
            _ => self.replica.store_mut().remove_from_queue(&drop)?,
        }
        Ok(())
    }

    pub fn queue_status(&self) -> Result<QueueStatus, StoreError> {
        let len = self.replica.store().queue_len()?;
        Ok(QueueStatus {
            len,
            cap: self.config.queue_cap,
            warn: self.near_cap(len),
        })
    }

    /// Compact the queue and return what to send, oldest first. Events stay queued
    /// until acknowledged, so a lost reply only causes a harmless retry.
    pub fn next_push(&mut self) -> Result<Vec<Event>, StoreError> {
        self.compact_queue()?;
        self.replica.store().queue()
    }

    /// The server has these events. They leave the queue, and if the server stored one
    /// with a new time, this device takes that time too.
    pub fn acknowledge(&mut self, acks: &[Ack]) -> Result<(), StoreError> {
        if self.config.rules.server_copy == ServerCopy::Adopt {
            let stored: BTreeMap<EventId, Hlc> = acks.iter().map(|a| (a.id, a.hlc)).collect();
            for mut queued in self.replica.store().queue()? {
                if let Some(hlc) = stored.get(&queued.id) {
                    queued.hlc = *hlc;
                    self.replica.insert(&queued)?;
                }
            }
        }
        let ids: Vec<EventId> = acks.iter().map(|a| a.id).collect();
        self.replica.store_mut().remove_from_queue(&ids)
    }

    /// Apply a pull page and save its cursor.
    pub fn apply_pull(
        &mut self,
        page: &PullPage,
        physical_ms: u64,
    ) -> Result<PullOutcome, StoreError> {
        let outcome = self.apply_events(&page.events, page.server_now_ms, physical_ms)?;
        self.save_cursor(page.next_cursor)?;
        Ok(outcome)
    }

    /// Apply events without moving the cursor. If the device crashes before
    /// [`Self::save_cursor`], the same events simply arrive again.
    pub fn apply_events(
        &mut self,
        events: &[Event],
        server_now_ms: u64,
        physical_ms: u64,
    ) -> Result<PullOutcome, StoreError> {
        let mut out = PullOutcome::default();
        for e in events {
            if e.profile != self.config.profile {
                out.wrong_profile += 1;
                continue;
            }
            match self.config.rules.client_clock {
                ClientClockGuard::On => {
                    let seen = self
                        .clock
                        .observe_checked(e.hlc, physical_ms, server_now_ms);
                    out.ignored_times += usize::from(seen == RemoteTime::Ignored);
                }
                #[cfg(feature = "rule-variants")]
                ClientClockGuard::Off => {
                    self.clock.observe(e.hlc, physical_ms);
                }
            }
            match self.replica.insert(e)? {
                Inserted::New => out.new_events += 1,
                Inserted::Duplicate => out.duplicates += 1,
                Inserted::Retimed => out.retimed += 1,
            }
        }
        if self.config.rules.server_copy == ServerCopy::Adopt {
            let ids: Vec<EventId> = events.iter().map(|e| e.id).collect();
            self.replica.store_mut().remove_from_queue(&ids)?;
        }
        if self.config.rules.client_clock == ClientClockGuard::On {
            out.clock_recovered = self.clock.recover_if_ahead(server_now_ms);
        }
        let state = ClockState {
            device: self.device,
            hlc: self.clock.last(),
            next_seq: self.next_seq,
        };
        self.replica.store_mut().save_clock(&state)?;
        Ok(out)
    }

    pub fn save_cursor(&mut self, cursor: Cursor) -> Result<(), StoreError> {
        self.replica.store_mut().save_cursor(cursor)
    }
}
