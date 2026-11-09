//! Runs one seeded scenario: three devices and one server, with random offline periods,
//! reordering, duplicates, lost replies, clock skew, restarts and purges. Each run ends
//! with everything delivered. Then it is judged against what really happened in
//! simulated true time, which the device clocks cannot fake.
//!
//! The random draws follow the spike's order on purpose, so a spike row can be compared
//! run for run with the spike's saved results.

use crate::oracle::replay;
use crate::rng::Rng;
use crate::scenario::{
    Config, CursorKind, DAY, HOUR, MIN, PurgeLoss, SEC, ServerCompaction, Workload,
};
use core_store::{KvStore, SqliteStore};
use core_sync::rules::{Dedup, TieBreak};
use core_sync::server::Compaction;
use core_sync::{
    Ack, Change, ChangeKind, ClockState, Cursor, DeviceId, EngineConfig, Event, EventId, Hlc,
    Ingested, ItemId, MemoryStore, Order, Payload, PlaylistId, PlaylistOp, ProfileId, Replica,
    ServerConfig, ServerLog, SyncEngine, SyncStore, UserAction, View,
};
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash, Hasher};

pub const ITEMS: u64 = 3;
pub const DURATION: u32 = 7200;
/// The "watched" point: 90%. An assumption; the experience plan says the server owns it.
pub const WATCHED_POS: u32 = DURATION * 9 / 10;
pub const T0: u64 = 1_800_000_000_000;
const PROFILE: ProfileId = ProfileId(1);
const FIRST_REPLACEMENT_DEVICE: u64 = 1_000;

#[derive(Clone, Default, Debug)]
pub struct Outcome {
    pub converged: bool,
    pub replay_ok: bool,
    pub shuffle_ok: bool,
    /// Final state equals a replay of every event ever written, compacted or not.
    pub truth_ok: bool,
    pub plays_ok: bool,
    /// Items whose final position is below progress made after the last reset.
    pub lost_items: u32,
    pub lost_secs_max: u32,
    pub reset_items: u32,
    pub resets_undone: u32,
    pub cw_later_progress: u32,
    pub cw_hidden: u32,
    pub lww_inversions: u32,
    pub lww_checked: u32,
    pub unwatched_past_point: u32,
    pub clock_violations: u32,
    /// Of those, where the earlier event's own time was within the 1-hour limit.
    pub clock_violations_plausible: u32,
    pub events: u32,
    pub pushed: u32,
    pub dup_deliveries: u32,
    pub late_arrivals: u32,
    pub restarts: u32,
    pub purges: u32,
    pub offline_periods: u32,
    pub longest_offline_ms: u64,
    pub ties: u32,
    pub max_marks: usize,
    pub max_hlc_lead_ms: u64,
    pub retimed: u32,
    pub clock_recoveries: u32,
    pub ignored_remote_times: u32,
    pub sign_outs: u32,
    /// Only in an audited run: a device showed something else after its store was opened again.
    pub reopen_changed_view: bool,
    /// Only in an audited run ([`run_audited`]): what each device held, step by step.
    pub checkpoints: Vec<Checkpoint>,
    pub trace: Vec<String>,
}

/// One device's state at one point of an audited run, as a hash. Two stores that behave the
/// same give the same checkpoints, in the same order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Checkpoint {
    /// The step of the run, counting from 0. The quiet-down at the end counts on from there.
    pub step: u32,
    pub device: u8,
    pub what: Taken,
    pub hash: u64,
}

/// Which state a [`Checkpoint`] took.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Taken {
    /// The batch the device offered to send, before the network shuffled it.
    Batch,
    /// What the user sees (the view), the clock, the cursor and the unsent queue, after a step.
    Step,
    /// All of that and the whole event log, just after a restart opened the store again.
    Restart,
    /// The same, just after a sign-out erased the store and a new sign-in opened it.
    SignOut,
    /// The same, at the end, after every device restarted once more.
    End,
}

/// What the simulator needs from a backend, on top of [`SyncStore`]: its restart, purge,
/// lost-clock and sign-out events.
pub trait SimStore: SyncStore {
    fn purge(&mut self);
    fn lose_clock(&mut self);
    fn set_clock(&mut self, clock: ClockState);
    fn restart(self) -> Self;
    /// Forget everything, as a sign-out does (CORE-169).
    fn sign_out(&mut self);
}

impl SimStore for MemoryStore {
    fn purge(&mut self) {
        self.purge_cache();
    }
    fn lose_clock(&mut self) {
        self.forget_clock();
    }
    fn set_clock(&mut self, clock: ClockState) {
        self.overwrite_clock(clock);
    }
    fn restart(self) -> Self {
        self
    }
    fn sign_out(&mut self) {
        *self = MemoryStore::new();
    }
}

impl SimStore for SqliteStore {
    fn purge(&mut self) {
        self.purge_cache().expect("store");
    }
    fn lose_clock(&mut self) {
        self.forget_clock().expect("store");
    }
    fn set_clock(&mut self, clock: ClockState) {
        self.overwrite_clock(clock).expect("store");
    }
    /// A file-backed store really closes and opens again here.
    fn restart(self) -> Self {
        self.reopened().expect("store")
    }
    fn sign_out(&mut self) {
        self.erase_everything().expect("store");
    }
}

/// The browser's store (CORE-118) as the browser's host runs it, with a plain map standing in
/// for IndexedDB. After every call that changes something, the host writes what the store
/// handed out. A restart is a page reload: the store is dropped, and a new one is loaded from
/// the map alone. So anything the store forgot to hand out is gone after a restart, as it
/// would be in the browser.
#[derive(Debug)]
pub struct KvHost {
    store: KvStore,
    saved: BTreeMap<String, String>,
    /// A broken host, for the negative controls: writes to keys starting with this are lost.
    loses: Option<&'static str>,
}

impl Default for KvHost {
    fn default() -> Self {
        KvHost::new()
    }
}

impl KvHost {
    pub fn new() -> KvHost {
        let mut host = KvHost {
            store: KvStore::new(),
            saved: BTreeMap::new(),
            loses: None,
        };
        host.write();
        host
    }

    /// A host that never writes keys starting with `prefix`. Only to prove the checks see it.
    pub fn losing(prefix: &'static str) -> KvHost {
        KvHost {
            loses: Some(prefix),
            ..KvHost::new()
        }
    }

    /// What the host has written: the browser's IndexedDB.
    pub fn saved(&self) -> &BTreeMap<String, String> {
        &self.saved
    }

    fn write(&mut self) {
        let mut writes = self.store.take_writes();
        if let Some(prefix) = self.loses {
            writes.entries.retain(|k, _| !k.starts_with(prefix));
        }
        writes.apply_to(&mut self.saved);
    }

    fn reload(&mut self) {
        self.write();
        self.store = KvStore::load(self.saved.clone()).expect("the saved entries load");
        // Loading writes nothing, except the format into a map that had nothing at all.
        self.write();
    }

    fn written<T>(
        &mut self,
        result: Result<T, core_sync::StoreError>,
    ) -> Result<T, core_sync::StoreError> {
        self.write();
        result
    }
}

impl SyncStore for KvHost {
    fn load_clock(&self) -> Result<Option<ClockState>, core_sync::StoreError> {
        self.store.load_clock()
    }
    fn save_clock(&mut self, clock: &ClockState) -> Result<(), core_sync::StoreError> {
        let r = self.store.save_clock(clock);
        self.written(r)
    }
    fn commit_local(
        &mut self,
        events: &[Event],
        clock: &ClockState,
    ) -> Result<(), core_sync::StoreError> {
        let r = self.store.commit_local(events, clock);
        self.written(r)
    }
    fn queue(&self) -> Result<Vec<Event>, core_sync::StoreError> {
        self.store.queue()
    }
    fn queue_len(&self) -> Result<usize, core_sync::StoreError> {
        self.store.queue_len()
    }
    fn remove_from_queue(&mut self, ids: &[EventId]) -> Result<(), core_sync::StoreError> {
        let r = self.store.remove_from_queue(ids);
        self.written(r)
    }
    fn forget_queued(&mut self, ids: &[EventId]) -> Result<(), core_sync::StoreError> {
        let r = self.store.forget_queued(ids);
        self.written(r)
    }
    fn load_cursor(&self) -> Result<Cursor, core_sync::StoreError> {
        self.store.load_cursor()
    }
    fn save_cursor(&mut self, cursor: Cursor) -> Result<(), core_sync::StoreError> {
        let r = self.store.save_cursor(cursor);
        self.written(r)
    }
    fn event_hlc(&self, id: EventId) -> Result<Option<Hlc>, core_sync::StoreError> {
        self.store.event_hlc(id)
    }
    fn put_event(&mut self, event: &Event) -> Result<(), core_sync::StoreError> {
        let r = self.store.put_event(event);
        self.written(r)
    }
    fn all_events(&self) -> Result<Vec<Event>, core_sync::StoreError> {
        self.store.all_events()
    }
    fn events_for(&self, target: &core_sync::Target) -> Result<Vec<Event>, core_sync::StoreError> {
        self.store.events_for(target)
    }
    fn switch_profile(&mut self, to: core_sync::ProfileId) -> Result<(), core_sync::StoreError> {
        let r = self.store.switch_profile(to);
        self.written(r)
    }
    fn set_aside(&self) -> Result<Vec<Event>, core_sync::StoreError> {
        self.store.set_aside()
    }
}

impl SimStore for KvHost {
    fn purge(&mut self) {
        self.store.purge_cache();
        self.write();
    }
    /// The clock's entry is gone from IndexedDB, and the page reloads without it.
    fn lose_clock(&mut self) {
        self.write();
        self.saved.remove("clock");
        self.reload();
    }
    fn set_clock(&mut self, clock: ClockState) {
        self.store.save_clock(&clock).expect("store");
        self.write();
    }
    fn restart(mut self) -> Self {
        self.reload();
        self
    }
    fn sign_out(&mut self) {
        self.store.erase_everything();
        self.write();
    }
}

struct Device<S> {
    skew: i64,
    engine: SyncEngine<S>,
    cur_seq: Cursor,
    cur_time: Option<Order>,
    offline_until: u64,
    seen: Vec<u64>,
}

struct Truth {
    t: u64,
    event: Event,
    past: Vec<u64>,
}

struct Sim<'a, S> {
    cfg: &'a Config,
    make: &'a dyn Fn() -> S,
    rng: Rng,
    t: u64,
    next_replacement_device: u64,
    devices: Vec<Device<S>>,
    server: ServerLog,
    /// Which truth entry each id belongs to. Repeated ids keep the newest.
    index: BTreeMap<EventId, u32>,
    newest: Option<Order>,
    retimed: BTreeSet<EventId>,
    in_flight: Vec<Event>,
    truth: Vec<Truth>,
    out: Outcome,
    tracing: bool,
    /// Take a checkpoint after every step (CORE-119). Off in the big matrix runs: it costs time.
    audit: bool,
    step_no: u32,
    items: Vec<ItemId>,
    playlist: PlaylistId,
}

fn set_bit(bits: &mut Vec<u64>, i: u32) {
    let w = (i / 64) as usize;
    if bits.len() <= w {
        bits.resize(w + 1, 0);
    }
    bits[w] |= 1 << (i % 64);
}

fn pick_skew(rng: &mut Rng, skew_ms: u64) -> i64 {
    rng.range(0, skew_ms * 2) as i64 - skew_ms as i64
}

fn engine_config(cfg: &Config) -> EngineConfig {
    EngineConfig {
        rules: cfg.rules,
        profile: PROFILE,
        // Parity with the spike, which compacted only when pushing.
        queue_cap: usize::MAX / 8,
    }
}

impl<S: SimStore> Sim<'_, S> {
    fn trace(&mut self, f: impl FnOnce() -> String) {
        if self.tracing {
            let line = format!("t+{:>10}s {}", (self.t - T0) / SEC, f());
            self.out.trace.push(line);
        }
    }

    /// A hash of what device `d` holds, if this run is audited. `whole_log` adds the event log,
    /// which is the expensive part, so only restarts, sign-outs and the end take it.
    fn checkpoint(&mut self, d: usize, what: Taken) {
        if !self.audit {
            return;
        }
        let whole_log = what != Taken::Step;
        let engine = &mut self.devices[d].engine;
        let mut h = DefaultHasher::new();
        format!(
            "{:?} {:?} {:?} {:?}",
            engine.device(),
            engine.hlc(),
            engine.cursor(),
            engine.view()
        )
        .hash(&mut h);
        let store = engine.store_mut();
        format!("{:?} {:?}", store.load_clock(), store.queue()).hash(&mut h);
        if whole_log {
            let mut log = store.all_events().expect("store");
            log.sort_by_key(|e| e.id);
            format!("{log:?}").hash(&mut h);
        }
        self.out.checkpoints.push(Checkpoint {
            step: self.step_no,
            device: d as u8,
            what,
            hash: h.finish(),
        });
    }

    fn checkpoint_batch(&mut self, d: usize, batch: &[Event]) {
        if self.audit {
            let mut h = DefaultHasher::new();
            format!("{batch:?}").hash(&mut h);
            self.out.checkpoints.push(Checkpoint {
                step: self.step_no,
                device: d as u8,
                what: Taken::Batch,
                hash: h.finish(),
            });
        }
    }

    fn physical(&self, d: usize) -> u64 {
        let raw = (self.t as i64 + self.devices[d].skew).max(0) as u64;
        raw - raw % self.cfg.clock_gran_ms
    }

    /// Log what the engine just wrote, as the true history of the run.
    fn remember(&mut self, d: usize, events: Vec<Event>) {
        for event in events {
            let idx = self.truth.len() as u32;
            let t = self.t;
            self.trace(|| {
                format!(
                    "d{d} writes {:?} {:?} at {:?}",
                    event.id, event.payload, event.hlc
                )
            });
            let dev = &mut self.devices[d];
            let past = dev.seen.clone();
            set_bit(&mut dev.seen, idx);
            self.index.insert(event.id, idx);
            self.truth.push(Truth { t, event, past });
        }
    }

    fn act(&mut self, d: usize, item: &ItemId, action: UserAction) {
        let pt = self.physical(d);
        let written = self.devices[d].engine.act(item, action, pt).expect("store");
        self.remember(d, written);
    }

    fn user_action(&mut self, d: usize) {
        let item = self.items[self.rng.below(ITEMS) as usize].clone();
        match self.rng.below(100) {
            0..=54 => self.progress(d, &item),
            55..=61 if self.cfg.resets => {
                self.act(d, &item, UserAction::StartOver);
                if self.rng.chance(70) {
                    let position_secs = self.rng.range(10, 300) as u32;
                    self.act(d, &item, UserAction::ReportProgress { position_secs });
                }
            }
            55..=61 => self.progress(d, &item),
            62..=69 => {
                let v = self.rng.chance(50);
                if v {
                    self.act(d, &item, UserAction::MarkWatched);
                } else if self.cfg.workload == Workload::ActionTable && self.cfg.resets {
                    self.act(d, &item, UserAction::MarkUnwatched);
                } else {
                    let pt = self.physical(d);
                    let written = self.devices[d]
                        .engine
                        .record_raw(&item, Change::Watched(false), pt)
                        .expect("store");
                    self.remember(d, written);
                }
            }
            70..=75 => {
                let v = self.rng.range(1, 5) as u8;
                self.act(d, &item, UserAction::SetRating(v));
            }
            76..=81 => {
                let v = self.rng.range(1, 8) as u32;
                self.act(d, &item, UserAction::SetTrack(v));
            }
            82..=87 => self.act(d, &item, UserAction::RemoveFromContinueWatching),
            88..=93 => self.act(d, &item, UserAction::CountPlay),
            _ => {
                let name = |n: u64| ItemId(format!("song{n}"));
                let a = name(self.rng.below(5));
                let after = self.rng.chance(50).then(|| name(self.rng.below(5)));
                let op = match self.rng.below(3) {
                    0 => PlaylistOp::Add { item: a, after },
                    1 => PlaylistOp::Remove { item: a },
                    _ => PlaylistOp::Move { item: a, after },
                };
                let pt = self.physical(d);
                let playlist = self.playlist.clone();
                let written = self.devices[d]
                    .engine
                    .edit_playlist(&playlist, op, pt)
                    .expect("store");
                self.remember(d, written);
            }
        }
    }

    fn progress(&mut self, d: usize, item: &ItemId) {
        let local = self.devices[d].engine.position(item);
        let position_secs = match self.rng.below(100) {
            0..=9 => local.saturating_sub(self.rng.range(1, 1800) as u32), // Rewind.
            10..=14 => local + self.rng.range(600, 3600) as u32,           // Skip ahead.
            _ => local + self.rng.range(10, 900) as u32,
        }
        .min(DURATION);
        self.act(d, item, UserAction::ReportProgress { position_secs });
        if position_secs >= WATCHED_POS && local < WATCHED_POS {
            self.act(d, item, UserAction::MarkWatched); // Interpretation: crossing 90%.
        }
    }

    fn ingest(&mut self, e: Event) -> Ack {
        let incoming = e.order();
        let id = e.id;
        let ingested = self.server.ingest(e, self.t);
        let ack = Ack {
            id,
            hlc: ingested.stored(),
        };
        match ingested {
            Ingested::Duplicate { .. } => {
                self.out.dup_deliveries += 1;
            }
            Ingested::Accepted { retimed, .. } => {
                if self.newest.is_some_and(|n| incoming < n) {
                    self.out.late_arrivals += 1;
                }
                if retimed {
                    self.out.retimed += 1;
                    self.retimed.insert(id);
                }
                let stored = self.server.entries().last().map(|l| l.event.order());
                self.newest = self.newest.max(stored);
            }
        }
        ack
    }

    fn push(&mut self, d: usize) {
        let mut batch = self.devices[d].engine.next_push().expect("store");
        if batch.is_empty() {
            return;
        }
        self.checkpoint_batch(d, &batch);
        self.rng.shuffle(&mut batch);
        let n = self.rng.range(1, batch.len() as u64) as usize;
        batch.truncate(n);
        self.out.pushed += n as u32;
        let mut delivered = Vec::new();
        for e in batch {
            if self.rng.chance(15) {
                self.in_flight.push(e); // Delayed, not acknowledged; may also be resent.
                continue;
            }
            if self.rng.chance(5) {
                self.ingest(e.clone()); // Network duplicate.
            }
            delivered.push(self.ingest(e));
        }
        if self.rng.chance(85) {
            self.devices[d]
                .engine
                .acknowledge(&delivered)
                .expect("store");
        } // Otherwise the acknowledgement was lost: the events go again later.
        if self.cfg.compact_every_push {
            self.server_compact();
        }
    }

    fn pull_batch(&self, d: usize, n: usize) -> Vec<Event> {
        let dev = &self.devices[d];
        match self.cfg.cursor {
            CursorKind::Arrival => self.server.pull(dev.cur_seq, n, self.t).events,
            CursorKind::EventTime => {
                let mut v: Vec<Event> = self
                    .server
                    .entries()
                    .iter()
                    .filter(|l| dev.cur_time.is_none_or(|c| l.event.order() > c))
                    .map(|l| l.event.clone())
                    .collect();
                v.sort_by_key(|e| e.order());
                v.truncate(n);
                v
            }
        }
    }

    fn receive(&mut self, d: usize, batch: &[Event]) {
        let pt = self.physical(d);
        let outcome = self.devices[d]
            .engine
            .apply_events(batch, self.t, pt)
            .expect("store");
        self.out.clock_recoveries += u32::from(outcome.clock_recovered);
        self.out.ignored_remote_times += outcome.ignored_times as u32;
        for e in batch {
            if let Some(idx) = self.index.get(&e.id).copied() {
                set_bit(&mut self.devices[d].seen, idx);
            }
        }
    }

    fn advance_cursor(&mut self, d: usize, count: usize) {
        match self.cfg.cursor {
            CursorKind::Arrival => {
                let page = self.server.pull(self.devices[d].cur_seq, count, self.t);
                self.devices[d].cur_seq = page.next_cursor;
                self.devices[d]
                    .engine
                    .save_cursor(page.next_cursor)
                    .expect("store");
            }
            CursorKind::EventTime => {
                let batch = self.pull_batch(d, count);
                if let Some(e) = batch.last() {
                    self.devices[d].cur_time = Some(e.order());
                }
            }
        }
    }

    fn pull(&mut self, d: usize) {
        let n = self.rng.range(1, 20) as usize;
        let mut batch = self.pull_batch(d, n);
        if batch.is_empty() || self.rng.chance(10) {
            return; // Response lost.
        }
        let count = batch.len();
        if self.rng.chance(5) {
            batch.push(batch[0].clone());
        }
        self.rng.shuffle(&mut batch);
        if self.cfg.cursor == CursorKind::EventTime {
            self.advance_cursor(d, count);
            self.receive(d, &batch);
            return;
        }
        self.receive(d, &batch);
        if !self.rng.chance(5) {
            self.advance_cursor(d, count); // 5%: crash before saving the cursor.
        }
    }

    /// Every restart reopens the engine from its store, so the restore path is real.
    fn restart(&mut self, d: usize) {
        self.out.restarts += 1;
        if self.cfg.restart_new_skew {
            let s = pick_skew(&mut self.rng, self.cfg.skew_ms);
            let bad = d == 0 && self.cfg.bad_clock.is_some();
            if !bad {
                self.devices[d].skew = s;
            }
        }
        let purge = self.rng.chance(self.cfg.purge_pct);
        if purge {
            self.out.purges += 1;
            self.trace(|| format!("d{d} cache purged"));
        }
        let cfg = engine_config(self.cfg);
        let replacement = DeviceId(self.next_replacement_device);
        let dev = &mut self.devices[d];
        let device = dev.engine.device();
        let placeholder = SyncEngine::open((self.make)(), cfg, || device).expect("store");
        let engine = std::mem::replace(&mut dev.engine, placeholder);
        let mut store = engine.into_store();
        if purge {
            store.purge();
            dev.cur_seq = Cursor::default();
            dev.cur_time = None;
            let next_seq = store.load_clock().expect("store").map_or(0, |c| c.next_seq);
            match self.cfg.purge_loss {
                PurgeLoss::Nothing => {}
                PurgeLoss::Hlc => store.set_clock(ClockState {
                    device,
                    hlc: Hlc::default(),
                    next_seq,
                }),
                PurgeLoss::ClockStateNewDevice => store.lose_clock(),
                PurgeLoss::ClockStateSameDevice => {
                    store.set_clock(ClockState {
                        device,
                        hlc: Hlc::default(),
                        next_seq: 0,
                    });
                }
            }
        }
        let mut took_new_id = false;
        let store = store.restart();
        dev.engine = SyncEngine::open(store, cfg, || {
            took_new_id = true;
            replacement
        })
        .expect("store");
        if took_new_id {
            self.next_replacement_device += 1;
            // This device has forgotten what it saw, apart from what it still queues.
            let mut still_known = Vec::new();
            for e in dev.engine.next_push().expect("store") {
                if let Some(idx) = self.index.get(&e.id) {
                    set_bit(&mut still_known, *idx);
                }
            }
            dev.seen = still_known;
        }
        self.checkpoint(d, Taken::Restart);
    }

    /// A sign-out (CORE-169), then signing in again to the same account. As in the app, one last
    /// round sends what is unsent first. The store is then erased, so the device takes a new
    /// number and pulls everything again from the start.
    fn sign_out(&mut self, d: usize) {
        let batch = self.devices[d].engine.next_push().expect("store");
        self.checkpoint_batch(d, &batch);
        self.out.pushed += batch.len() as u32;
        let acks: Vec<Ack> = batch.into_iter().map(|e| self.ingest(e)).collect();
        self.devices[d].engine.acknowledge(&acks).expect("store");
        if self.devices[d].engine.queue_status().expect("store").len > 0 {
            return; // The app refuses to sign out and forgets nothing.
        }
        self.out.sign_outs += 1;
        self.trace(|| format!("d{d} signs out and in again"));
        let cfg = engine_config(self.cfg);
        let replacement = DeviceId(self.next_replacement_device);
        self.next_replacement_device += 1;
        let dev = &mut self.devices[d];
        let device = dev.engine.device();
        let placeholder = SyncEngine::open((self.make)(), cfg, || device).expect("store");
        let mut store = std::mem::replace(&mut dev.engine, placeholder).into_store();
        store.sign_out();
        let store = store.restart();
        dev.engine = SyncEngine::open(store, cfg, || replacement).expect("store");
        assert_eq!(
            dev.engine.device(),
            replacement,
            "a sign-out keeps no number"
        );
        dev.cur_seq = Cursor::default();
        dev.cur_time = None;
        dev.seen = Vec::new();
        self.checkpoint(d, Taken::SignOut);
    }

    fn go_offline(&mut self, d: usize) {
        // Log-uniform: mostly short, sometimes the full 30 days.
        let span = (self.cfg.max_offline_ms as f64 / MIN as f64).ln();
        let ms = (MIN as f64 * (self.rng.below(1000) as f64 / 1000.0 * span).exp()) as u64;
        self.devices[d].offline_until = self.t + ms;
        self.out.offline_periods += 1;
        self.out.longest_offline_ms = self.out.longest_offline_ms.max(ms);
        self.trace(|| format!("d{d} offline for {}s", ms / SEC));
    }

    fn deliver_one_in_flight(&mut self) {
        if !self.in_flight.is_empty() {
            let i = self.rng.below(self.in_flight.len() as u64) as usize;
            let e = self.in_flight.swap_remove(i);
            self.ingest(e); // A delayed copy. Its reply went nowhere.
        }
    }

    fn server_compact(&mut self) {
        let cutoff = self.t.saturating_sub(self.cfg.compaction_horizon_ms);
        match self.cfg.compaction {
            ServerCompaction::Off => {}
            ServerCompaction::KeepNeeded => self.server.compact(cutoff, Compaction::KeepNeeded),
            ServerCompaction::KeepNewestResetOnly => {
                self.server.compact(cutoff, Compaction::KeepNewestResetOnly);
            }
            ServerCompaction::DropOldMarkers => {
                self.server.compact(cutoff, Compaction::DropOldMarkers)
            }
        }
    }

    fn step(&mut self) {
        self.t += match self.rng.below(100) {
            0..=4 => 0, // Simultaneous actions, for ties.
            5..=64 => self.rng.range(1, 30) * SEC,
            65..=94 => self.rng.range(1, 10) * MIN,
            95..=98 => self.rng.range(1, 6) * HOUR,
            _ => self.rng.range(1, 3) * DAY,
        };
        let d = self.rng.below(3) as usize;
        let online = self.t >= self.devices[d].offline_until;
        match self.rng.below(100) {
            0..=44 => self.user_action(d),
            45..=64 if online => self.push(d),
            65..=84 if online => self.pull(d),
            85..=89 if online => self.go_offline(d),
            // Only rows with sign-outs draw for them, so every other row keeps its numbers.
            90..=94
                if online
                    && self.cfg.sign_out_pct > 0
                    && self.rng.chance(self.cfg.sign_out_pct) =>
            {
                self.sign_out(d)
            }
            90..=94 => self.restart(d),
            95..=98 => self.deliver_one_in_flight(),
            99 => self.server_compact(),
            _ => {}
        }
        self.checkpoint(d, Taken::Step);
        self.step_no += 1;
    }

    fn quiesce(&mut self) {
        for d in &mut self.devices {
            d.offline_until = 0;
        }
        for _ in 0..3 {
            self.t += SEC;
            for e in std::mem::take(&mut self.in_flight) {
                self.ingest(e);
            }
            for d in 0..3 {
                let batch = self.devices[d].engine.next_push().expect("store");
                self.checkpoint_batch(d, &batch);
                self.out.pushed += batch.len() as u32;
                let acks: Vec<Ack> = batch.into_iter().map(|e| self.ingest(e)).collect();
                self.devices[d].engine.acknowledge(&acks).expect("store");
            }
            for d in 0..3 {
                loop {
                    let batch = self.pull_batch(d, 50);
                    if batch.is_empty() {
                        break;
                    }
                    let n = batch.len();
                    if self.cfg.cursor == CursorKind::EventTime {
                        self.advance_cursor(d, n);
                    }
                    self.receive(d, &batch);
                    if self.cfg.cursor == CursorKind::Arrival {
                        self.advance_cursor(d, n);
                    }
                }
            }
            self.step_no += 1;
        }
    }

    /// The end of an audited run: every device restarts once more, so what each store kept is
    /// what is compared, not only what the engine had in memory.
    fn restart_all_and_compare(&mut self) {
        if !self.audit {
            return;
        }
        let cfg = engine_config(self.cfg);
        for d in 0..self.devices.len() {
            let dev = &mut self.devices[d];
            let device = dev.engine.device();
            let before = dev.engine.view();
            let placeholder = SyncEngine::open((self.make)(), cfg, || device).expect("store");
            let store = std::mem::replace(&mut dev.engine, placeholder)
                .into_store()
                .restart();
            dev.engine = SyncEngine::open(store, cfg, || device).expect("store");
            self.out.reopen_changed_view |= dev.engine.view() != before;
            self.checkpoint(d, Taken::End);
        }
    }

    fn check(&mut self) {
        let final_view = self.server.view();
        let device_views: Vec<View> = self.devices.iter().map(|d| d.engine.view()).collect();
        self.out.converged = device_views.iter().all(|v| *v == final_view);
        if !self.out.converged && self.tracing {
            for (i, v) in device_views.iter().enumerate() {
                let line = format!("device {i} final: {v:?}");
                self.out.trace.push(line);
            }
            let line = format!("server final: {final_view:?}");
            self.out.trace.push(line);
        }

        // The log, replayed naively, must give what the incremental state holds.
        let log: Vec<Event> = self
            .server
            .entries()
            .iter()
            .map(|l| l.event.clone())
            .collect();
        let tie_is_arrival = self.cfg.rules.tie == TieBreak::FirstArrival;
        self.out.replay_ok = tie_is_arrival
            || self.cfg.rules.dedup == Dedup::ByFields
            || replay(&log, self.cfg.rules) == final_view;

        // Any arrival order, with duplicates, must give the same answer.
        let mut shuffled = log.clone();
        let dups: Vec<Event> = shuffled
            .iter()
            .filter(|_| self.rng.chance(20))
            .cloned()
            .collect();
        shuffled.extend(dups);
        self.rng.shuffle(&mut shuffled);
        let mut fresh = Replica::new(MemoryStore::new(), self.cfg.rules);
        for e in &shuffled {
            fresh.insert(e).expect("store");
        }
        self.out.shuffle_ok = fresh.state().view() == final_view;

        // Compaction may drop events only if the answer stays what it would have been
        // with every event kept. Server re-timing changes stamps, so skip it there.
        let all: Vec<Event> = self.truth.iter().map(|w| w.event.clone()).collect();
        self.out.truth_ok =
            tie_is_arrival || self.out.retimed > 0 || replay(&all, self.cfg.rules) == final_view;

        self.out.events = self.truth.len() as u32;
        self.out.max_marks = self
            .devices
            .iter()
            .map(|d| d.engine.max_marks())
            .chain([self.server.state().max_marks()])
            .max()
            .unwrap_or(0);
        let mut times: Vec<(Hlc, DeviceId)> = log.iter().map(|e| (e.hlc, e.id.device)).collect();
        times.sort();
        self.out.ties = times
            .windows(2)
            .filter(|w| w[0].0 == w[1].0 && w[0].1 != w[1].1)
            .count() as u32;
        // How far ahead of true time the healthy devices' HLCs ended up.
        let healthy = if self.cfg.bad_clock.is_some() { 1 } else { 0 };
        let lead = self.devices[healthy..]
            .iter()
            .map(|d| d.engine.hlc().wall_ms.saturating_sub(self.t))
            .max();
        self.out.max_hlc_lead_ms = lead.unwrap_or(0);

        // HLC guarantee: if a device had seen e when it wrote f, e sorts before f. Events
        // the server re-timed are left out, because the server changes their stamps.
        for f in &self.truth {
            if self.retimed.contains(&f.event.id) {
                continue;
            }
            for (w, word) in f.past.iter().enumerate() {
                let mut bits = *word;
                while bits != 0 {
                    let idx = w as u32 * 64 + bits.trailing_zeros();
                    bits &= bits - 1;
                    let e = &self.truth[idx as usize].event;
                    if !self.retimed.contains(&e.id) && e.hlc >= f.event.hlc {
                        self.out.clock_violations += 1;
                        let t_e = self.truth[idx as usize].t;
                        if e.hlc.wall_ms <= t_e + core_sync::MAX_REMOTE_LEAD_MS {
                            self.out.clock_violations_plausible += 1;
                        }
                    }
                }
            }
        }

        self.oracles(&final_view);
    }

    fn oracles(&mut self, view: &View) {
        // True order: later in true time, or written later on the same device. Two
        // devices acting at the same instant are neither before nor after.
        fn truly_after(a: &Truth, b: &Truth) -> bool {
            a.t > b.t
                || (a.t == b.t
                    && a.event.id.device == b.event.id.device
                    && a.event.id.seq > b.event.id.seq)
        }
        let kind_of = |w: &Truth| w.event.change().map(Change::kind);
        for item_id in self.items.clone() {
            let of = |k: ChangeKind| -> Vec<&Truth> {
                self.truth
                    .iter()
                    .filter(|w| matches!(&w.event.payload, Payload::Item { item, .. } if *item == item_id))
                    .filter(|w| kind_of(w) == Some(k))
                    .collect()
            };
            let item = view.items.get(&item_id).cloned().unwrap_or_default();
            let (progress, resets, tombs) = (
                of(ChangeKind::Progress),
                of(ChangeKind::Reset),
                of(ChangeKind::ContinueWatchingRemoved),
            );

            // No lost progress, judged in true time, which the clocks cannot fake.
            let pos = |w: &Truth| match w.event.change() {
                Some(Change::Progress { position_secs }) => *position_secs,
                _ => 0,
            };
            let floor = progress
                .iter()
                .filter(|p| resets.iter().all(|r| truly_after(p, r)))
                .map(|p| pos(p))
                .max()
                .unwrap_or(0);
            let mut lost_items = 0;
            let mut lost_secs = 0;
            if item.position_secs < floor {
                lost_items = 1;
                lost_secs = floor - item.position_secs;
            }
            let reset_item = u32::from(!resets.is_empty());
            let undone = u32::from(!resets.is_empty() && item.position_secs > floor);

            // A removal must not hide progress truly made after it.
            let mut later = 0;
            let mut hidden = 0;
            if !tombs.is_empty()
                && progress
                    .iter()
                    .any(|p| tombs.iter().all(|t| truly_after(p, t)))
            {
                later = 1;
                hidden = u32::from(!item.in_continue_watching());
            }

            // Last writer wins, judged against the truly last write. Writes from two
            // devices at the same instant have no true last, so they are skipped.
            let mut lww_checked = 0;
            let mut lww_wrong = 0;
            let have_w = item.watched.map(u32::from);
            let have_r = item.rating.map(u32::from);
            let have_t = item.track;
            for (k, have) in [
                (ChangeKind::Watched, have_w),
                (ChangeKind::Rating, have_r),
                (ChangeKind::Track, have_t),
            ] {
                let writes = of(k);
                let last: Vec<&&Truth> = writes
                    .iter()
                    .filter(|w| !writes.iter().any(|o| truly_after(o, w)))
                    .collect();
                if last.len() != 1 {
                    continue;
                }
                let v = match last[0].event.change() {
                    Some(Change::Watched(b)) => u32::from(*b),
                    Some(Change::Rating(v)) => u32::from(*v),
                    Some(Change::Track(v)) => *v,
                    _ => 0,
                };
                lww_checked += 1;
                if have != Some(v) {
                    lww_wrong += 1;
                }
            }
            let past_point =
                u32::from(item.watched == Some(false) && item.position_secs >= WATCHED_POS);

            self.out.lost_items += lost_items;
            self.out.lost_secs_max = self.out.lost_secs_max.max(lost_secs);
            self.out.reset_items += reset_item;
            self.out.resets_undone += undone;
            self.out.cw_later_progress += later;
            self.out.cw_hidden += hidden;
            self.out.lww_checked += lww_checked;
            self.out.lww_inversions += lww_wrong;
            self.out.unwatched_past_point += past_point;
        }
        // Every play recorded, exactly once.
        let plays: u32 = view.items.values().map(|i| i.plays).sum();
        let truth_plays = self
            .truth
            .iter()
            .filter(|w| {
                w.event
                    .change()
                    .is_some_and(|c| c.kind() == ChangeKind::PlayCounted)
            })
            .count() as u32;
        self.out.plays_ok = plays == truth_plays;
    }
}

pub fn run(cfg: &Config, seed: u64, tracing: bool) -> Outcome {
    run_on(cfg, seed, tracing, &MemoryStore::new)
}

/// One run with each device's store made by `make`. The random draws don't depend on the store,
/// so two sound backends must give the same outcome, seed for seed.
pub fn run_on<S: SimStore>(
    cfg: &Config,
    seed: u64,
    tracing: bool,
    make: &dyn Fn() -> S,
) -> Outcome {
    run_with(cfg, seed, tracing, false, make)
}

/// [`run_on`], taking a [`Checkpoint`] of the acting device after every step, of every batch
/// it offers to send, and of each whole store after every restart and sign-out, and restarting
/// every device once more at the end (CORE-119). The random draws are the same, so the outcome
/// is too: two stores that behave alike give equal outcomes and equal checkpoints.
pub fn run_audited<S: SimStore>(cfg: &Config, seed: u64, make: &dyn Fn() -> S) -> Outcome {
    run_with(cfg, seed, false, true, make)
}

fn run_with<S: SimStore>(
    cfg: &Config,
    seed: u64,
    tracing: bool,
    audit: bool,
    make: &dyn Fn() -> S,
) -> Outcome {
    let mut rng = Rng::new(seed);
    let engine_cfg = engine_config(cfg);
    let devices = (0..3u64)
        .map(|id| {
            let skew = match (id, cfg.bad_clock) {
                (0, Some(bad)) => bad,
                _ => pick_skew(&mut rng, cfg.skew_ms),
            };
            Device {
                skew,
                engine: SyncEngine::open(make(), engine_cfg, || DeviceId(id)).expect("store"),
                cur_seq: Cursor::default(),
                cur_time: None,
                offline_until: 0,
                seen: Vec::new(),
            }
        })
        .collect();
    let steps = rng.range(60, 240);
    let mut sim = Sim {
        cfg,
        make,
        rng,
        t: T0,
        next_replacement_device: FIRST_REPLACEMENT_DEVICE,
        devices,
        server: ServerLog::new(ServerConfig {
            rules: cfg.rules,
            retime_limit_ms: cfg.retime_ms,
        }),
        index: BTreeMap::new(),
        newest: None,
        retimed: BTreeSet::new(),
        in_flight: Vec::new(),
        truth: Vec::new(),
        out: Outcome::default(),
        tracing,
        audit,
        step_no: 0,
        items: (0..ITEMS).map(|i| ItemId(format!("item{i}"))).collect(),
        playlist: PlaylistId::from("playlist"),
    };
    for _ in 0..steps {
        sim.step();
    }
    sim.quiesce();
    sim.check();
    sim.restart_all_and_compare();
    sim.out
}

#[derive(Clone, Default, Debug)]
pub struct Tally {
    pub runs: u64,
    pub diverged: u64,
    pub replay_bad: u64,
    pub shuffle_bad: u64,
    pub truth_bad: u64,
    pub plays_bad: u64,
    pub lost_runs: u64,
    pub lost_items: u64,
    pub lost_secs_max: u32,
    pub reset_items: u64,
    pub resets_undone: u64,
    pub cw_later_progress: u64,
    pub cw_hidden: u64,
    pub lww_inversions: u64,
    pub lww_checked: u64,
    pub unwatched_past_point: u64,
    pub clock_violation_runs: u64,
    pub clock_violation_plausible_runs: u64,
    pub events: u64,
    pub pushed: u64,
    pub dups: u64,
    pub late: u64,
    pub restarts: u64,
    pub purges: u64,
    pub offline: u64,
    pub longest_offline_ms: u64,
    pub ties: u64,
    pub max_marks: usize,
    pub max_lead_ms: u64,
    pub retimed: u64,
    pub clock_recoveries: u64,
    pub ignored_remote_times: u64,
    pub sign_outs: u64,
    pub first_diverged_seed: Option<u64>,
    pub first_lost_seed: Option<u64>,
    pub secs: f64,
}

impl Tally {
    /// Share of items with a reset that still show progress from before it.
    pub fn undone_pct(&self) -> f64 {
        100.0 * self.resets_undone as f64 / self.reset_items.max(1) as f64
    }
}

pub fn run_many(cfg: &Config, runs: u64) -> Tally {
    run_many_on(cfg, runs, &MemoryStore::new)
}

pub fn run_many_on<S: SimStore>(cfg: &Config, runs: u64, make: &dyn Fn() -> S) -> Tally {
    let start = std::time::Instant::now();
    let mut s = Tally {
        runs,
        ..Tally::default()
    };
    for seed in 0..runs {
        let o = run_on(cfg, seed, false, make);
        if !o.converged {
            s.diverged += 1;
            s.first_diverged_seed.get_or_insert(seed);
        }
        s.replay_bad += u64::from(!o.replay_ok);
        s.shuffle_bad += u64::from(!o.shuffle_ok);
        s.truth_bad += u64::from(!o.truth_ok);
        s.plays_bad += u64::from(!o.plays_ok);
        if o.lost_items > 0 {
            s.lost_runs += 1;
            s.first_lost_seed.get_or_insert(seed);
        }
        s.lost_items += u64::from(o.lost_items);
        s.lost_secs_max = s.lost_secs_max.max(o.lost_secs_max);
        s.reset_items += u64::from(o.reset_items);
        s.resets_undone += u64::from(o.resets_undone);
        s.cw_later_progress += u64::from(o.cw_later_progress);
        s.cw_hidden += u64::from(o.cw_hidden);
        s.lww_inversions += u64::from(o.lww_inversions);
        s.lww_checked += u64::from(o.lww_checked);
        s.unwatched_past_point += u64::from(o.unwatched_past_point);
        s.clock_violation_runs += u64::from(o.clock_violations > 0);
        s.clock_violation_plausible_runs += u64::from(o.clock_violations_plausible > 0);
        s.events += u64::from(o.events);
        s.pushed += u64::from(o.pushed);
        s.dups += u64::from(o.dup_deliveries);
        s.late += u64::from(o.late_arrivals);
        s.restarts += u64::from(o.restarts);
        s.purges += u64::from(o.purges);
        s.offline += u64::from(o.offline_periods);
        s.longest_offline_ms = s.longest_offline_ms.max(o.longest_offline_ms);
        s.ties += u64::from(o.ties);
        s.max_marks = s.max_marks.max(o.max_marks);
        s.max_lead_ms = s.max_lead_ms.max(o.max_hlc_lead_ms);
        s.retimed += u64::from(o.retimed);
        s.clock_recoveries += u64::from(o.clock_recoveries);
        s.ignored_remote_times += u64::from(o.ignored_remote_times);
        s.sign_outs += u64::from(o.sign_outs);
    }
    s.secs = start.elapsed().as_secs_f64();
    s
}
