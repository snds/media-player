//! Seeded simulation: 3 devices and 1 server. Random offline periods, reordering,
//! duplicates, lost acknowledgements, clock skew and restarts. Each run ends with
//! everything delivered, then the oracles compare the result with what really
//! happened in simulated true time.
use crate::hlc::{Clock, Hlc};
use crate::merge::*;
use crate::rng::Rng;
use std::collections::BTreeSet;

pub const ITEMS: u64 = 3;
pub const DURATION: u32 = 7200;
/// The "watched" point: 90%, an assumption in experience/01-golden-path-tv.md.
pub const WATCHED_POS: u32 = DURATION * 9 / 10;
pub const T0: u64 = 1_800_000_000_000;
const SEC: u64 = 1000;
const MIN: u64 = 60 * SEC;
const HOUR: u64 = 60 * MIN;
const DAY: u64 = 24 * HOUR;
pub const YEAR_MS: i64 = 365 * 24 * 3600 * 1000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CursorKind {
    /// Position in the server's arrival order.
    Seq,
    /// Largest event time seen. "Pull since cursor" does not rule this out.
    HlcTime,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Gc {
    None,
    /// Server drops redundant old events but keeps the newest reset and tombstone.
    KeepMarkers,
    /// Server drops resets and tombstones older than the horizon, the classic way.
    DropMarkers,
}

#[derive(Clone, Debug)]
pub struct Config {
    pub name: &'static str,
    pub note: &'static str,
    pub skew_ms: u64,
    /// Fixed offset for device 0, on top of `skew_ms` for the others.
    pub bad_clock: Option<i64>,
    pub resets: bool,
    pub max_offline_ms: u64,
    pub purge_pct: u64,
    pub lose_hlc_on_purge: bool,
    pub restart_new_skew: bool,
    pub clock_gran_ms: u64,
    pub compact: Compact,
    pub cursor: CursorKind,
    pub gc: Gc,
    /// Candidate: server gives a new time to events more than this far ahead of it.
    pub guard_ms: Option<u64>,
    pub rules: Rules,
}

impl Config {
    pub fn base(name: &'static str, note: &'static str) -> Self {
        Config {
            name,
            note,
            skew_ms: 10 * MIN,
            bad_clock: None,
            resets: true,
            max_offline_ms: 30 * DAY,
            purge_pct: 20,
            lose_hlc_on_purge: false,
            restart_new_skew: false,
            clock_gran_ms: 1,
            compact: Compact::None,
            cursor: CursorKind::Seq,
            gc: Gc::None,
            guard_ms: None,
            rules: Rules::PLAN,
        }
    }
}

pub fn matrix() -> Vec<Config> {
    let b = Config::base;
    let observed = Rules { reset: ResetRule::Observed, ..Rules::PLAN };
    vec![
        // Ticket scope: ±10 min skew and 30-day offline are the plans' own scenarios.
        Config { resets: false, ..b("a1-plan-no-reset", "Acceptance: plan rules, nobody presses Start over") },
        b("a2-plan-with-reset", "Acceptance: plan rules, Start over used, ±10 min skew"),
        Config { skew_ms: 0, ..b("c1-zero-skew-reset", "Control: same as a2 with perfect clocks") },
        // Negative controls: these must fail, or the oracles cannot see anything.
        Config { rules: Rules { progress: ProgressRule::Lww, ..Rules::PLAN }, ..b("n1-lww-position", "Tech-stack §4.12 rule: resume position is last writer wins") },
        Config { compact: Compact::Latest, ..b("n2-compact-latest", "core/03 §2.2 queue compaction: latest per item") },
        Config { compact: Compact::Max, ..b("n3-compact-max", "Queue compaction that keeps only the largest position") },
        Config { cursor: CursorKind::HlcTime, ..b("n4-cursor-hlc", "Pull cursor is an HLC time, not an arrival number") },
        Config { gc: Gc::DropMarkers, ..b("n5-gc-drop-markers", "Server forgets resets and tombstones after 7 days") },
        // How the loss grows with skew.
        Config { skew_ms: 2 * SEC, ..b("s1-skew-2s", "±2 seconds skew, a healthy synced device") },
        Config { skew_ms: MIN, ..b("s2-skew-1min", "±1 minute skew") },
        // Attacks on clocks.
        Config { skew_ms: HOUR, ..b("x1-skew-1h", "±1 hour skew") },
        Config { skew_ms: 7 * DAY, ..b("x2-skew-7d", "±7 days skew") },
        Config { bad_clock: Some(YEAR_MS), ..b("x3-future-1y", "Device 0 clock one year ahead") },
        Config { bad_clock: Some(YEAR_MS), resets: false, ..b("x4-future-1y-no-reset", "Device 0 one year ahead, no Start over") },
        Config { bad_clock: Some(-30 * YEAR_MS), ..b("x5-past-30y", "Device 0 clock 30 years behind (no battery clock)") },
        Config { restart_new_skew: true, skew_ms: DAY, ..b("x6-clock-jumps", "Clock jumps within ±1 day at each restart") },
        Config { lose_hlc_on_purge: true, purge_pct: 60, restart_new_skew: true, ..b("x7-purge-loses-hlc", "Purge also loses the saved HLC, clock jumps") },
        // Attacks on ties and identity. Whole-second clocks make equal times common.
        Config { clock_gran_ms: 1000, skew_ms: 0, rules: Rules { tie: TieBreak::FirstArrival, ..Rules::PLAN }, ..b("x8-no-tie-break", "Whole-second clocks, no tie-break rule") },
        Config { clock_gran_ms: 1000, skew_ms: 0, ..b("x9-device-tie-break", "Whole-second clocks, device-then-id tie-break") },
        Config { clock_gran_ms: 1000, skew_ms: 2 * SEC, lose_hlc_on_purge: true, purge_pct: 80, restart_new_skew: true, rules: Rules { dedup: Dedup::ByTuple, ..Rules::PLAN }, ..b("x10-tuple-idempotency", "Idempotency key from (entity, field, HLC, device)") },
        // Candidate fixes. None of these is in the plans.
        Config { rules: observed, ..b("f1-observed-reset", "Candidate: reset clears only what its device had seen") },
        Config { rules: observed, skew_ms: 7 * DAY, ..b("f2-observed-skew-7d", "f1 under ±7 days skew") },
        Config { rules: observed, bad_clock: Some(YEAR_MS), ..b("f3-observed-future-1y", "f1 with device 0 one year ahead") },
        Config { guard_ms: Some(HOUR), bad_clock: Some(YEAR_MS), ..b("f4-guard-future-1y", "Candidate: server re-times events over 1 h ahead, plan reset rule") },
        Config { guard_ms: Some(HOUR), rules: observed, bad_clock: Some(YEAR_MS), ..b("f5-guard-observed-1y", "f1 and f4 together, device 0 one year ahead") },
        Config { compact: Compact::Frontier, ..b("f6-compact-frontier", "Candidate: queue compaction keeps the frontier") },
        Config { compact: Compact::Frontier, rules: observed, ..b("f8-frontier-observed", "f6 and f1 together") },
        Config { gc: Gc::KeepMarkers, ..b("f7-gc-keep-markers", "Candidate: server compaction keeps newest reset and tombstone forever") },
    ]
}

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
    pub events: u32,
    pub dup_deliveries: u32,
    pub late_arrivals: u32,
    pub restarts: u32,
    pub purges: u32,
    pub offline_periods: u32,
    pub longest_offline_ms: u64,
    pub ties: u32,
    pub max_frontier: usize,
    pub max_hlc_lead_ms: u64,
    pub trace: Vec<String>,
}

struct Device {
    id: u8,
    skew: i64,
    clock: Clock,
    store: Store,
    outbox: Vec<Event>,
    cur_seq: u64,
    cur_hlc: Option<Order>,
    offline_until: u64,
    seen: Vec<u64>,
}

struct Truth {
    t: u64,
    event: Event,
    past: Vec<u64>,
}

struct LogEntry {
    seq: u64,
    arrived: u64,
    event: Event,
}

struct Sim<'a> {
    cfg: &'a Config,
    rng: Rng,
    t: u64,
    next_id: u32,
    next_seq: u64,
    devices: Vec<Device>,
    server: Store,
    server_clock: Clock,
    log: Vec<LogEntry>,
    ids: BTreeSet<u32>,
    newest: Option<Order>,
    in_flight: Vec<Event>,
    truth: Vec<Truth>,
    out: Outcome,
    tracing: bool,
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

impl<'a> Sim<'a> {
    fn trace(&mut self, f: impl FnOnce() -> String) {
        if self.tracing {
            let line = format!("t+{:>10}s {}", (self.t - T0) / SEC, f());
            self.out.trace.push(line);
        }
    }

    fn physical(&self, d: usize) -> u64 {
        let raw = (self.t as i64 + self.devices[d].skew).max(0) as u64;
        raw - raw % self.cfg.clock_gran_ms
    }

    fn emit(&mut self, d: usize, entity: u16, payload: Payload) {
        let pt = self.physical(d);
        let hlc = self.devices[d].clock.now(pt);
        let id = self.next_id;
        self.next_id += 1;
        let event = Event { id, hlc, device: self.devices[d].id, entity, payload };
        self.trace(|| format!("d{d} writes #{id} {:?} on {entity} at {hlc:?}", event.payload));
        let dev = &mut self.devices[d];
        let past = dev.seen.clone();
        set_bit(&mut dev.seen, id);
        dev.store.insert(&event);
        dev.outbox.push(event.clone());
        self.truth.push(Truth { t: self.t, event, past });
    }

    fn user_action(&mut self, d: usize) {
        let item = self.rng.below(ITEMS) as u16;
        match self.rng.below(100) {
            0..=54 => self.progress(d, item),
            55..=61 if self.cfg.resets => {
                let seen = self.devices[d].store.seen_for(item);
                self.emit(d, item, Payload::Reset { seen });
                if self.rng.chance(70) {
                    let pos = self.rng.range(10, 300) as u32;
                    self.emit(d, item, Payload::Progress { pos });
                }
            }
            55..=61 => self.progress(d, item),
            62..=69 => {
                let v = self.rng.chance(50);
                self.emit(d, item, Payload::Watched(v));
            }
            70..=75 => {
                let v = self.rng.range(1, 5) as u8;
                self.emit(d, item, Payload::Rating(v));
            }
            76..=81 => {
                let v = self.rng.range(1, 8) as u8;
                self.emit(d, item, Payload::Track(v));
            }
            82..=87 => self.emit(d, item, Payload::CwRemove),
            88..=93 => self.emit(d, item, Payload::PlayCount),
            _ => {
                let a = self.rng.below(5) as u16;
                let after = self.rng.chance(50).then(|| self.rng.below(5) as u16);
                let op = match self.rng.below(3) {
                    0 => PlOp::Add { item: a, after },
                    1 => PlOp::Remove { item: a },
                    _ => PlOp::Move { item: a, after },
                };
                self.emit(d, PLAYLIST, Payload::Playlist(op));
            }
        }
    }

    fn progress(&mut self, d: usize, item: u16) {
        let local = self.devices[d].store.position(item);
        let pos = match self.rng.below(100) {
            0..=9 => local.saturating_sub(self.rng.range(1, 1800) as u32), // Rewind.
            10..=14 => local + self.rng.range(600, 3600) as u32,           // Skip ahead.
            _ => local + self.rng.range(10, 900) as u32,
        }
        .min(DURATION);
        self.emit(d, item, Payload::Progress { pos });
        if pos >= WATCHED_POS && local < WATCHED_POS {
            self.emit(d, item, Payload::Watched(true)); // Interpretation: crossing 90% marks watched.
        }
    }

    fn ingest(&mut self, mut e: Event) {
        if !self.ids.insert(e.id) {
            self.out.dup_deliveries += 1;
            return;
        }
        if self.newest.is_some_and(|n| e.order() < n) {
            self.out.late_arrivals += 1;
        }
        if let Some(limit) = self.cfg.guard_ms {
            if e.hlc.wall > self.t + limit {
                e.hlc = self.server_clock.now(self.t);
            }
        }
        self.newest = self.newest.max(Some(e.order()));
        self.server.insert(&e);
        self.log.push(LogEntry { seq: self.next_seq, arrived: self.t, event: e });
        self.next_seq += 1;
    }

    fn push(&mut self, d: usize) {
        if self.devices[d].outbox.is_empty() {
            return;
        }
        compact(&mut self.devices[d].outbox, self.cfg.compact);
        let mut batch = self.devices[d].outbox.clone();
        self.rng.shuffle(&mut batch);
        let n = self.rng.range(1, batch.len() as u64) as usize;
        batch.truncate(n);
        let mut delivered = Vec::new();
        for e in batch {
            if self.rng.chance(15) {
                self.in_flight.push(e); // Delayed, not acknowledged; may also be resent.
                continue;
            }
            delivered.push(e.id);
            if self.rng.chance(5) {
                self.ingest(e.clone()); // Network duplicate.
            }
            self.ingest(e);
        }
        if self.rng.chance(85) {
            self.devices[d].outbox.retain(|e| !delivered.contains(&e.id));
        } // Otherwise the acknowledgement was lost: the events go again later.
    }

    fn pull_batch(&self, d: usize, n: usize) -> Vec<Event> {
        let dev = &self.devices[d];
        match self.cfg.cursor {
            CursorKind::Seq => self
                .log
                .iter()
                .filter(|l| l.seq >= dev.cur_seq)
                .take(n)
                .map(|l| l.event.clone())
                .collect(),
            CursorKind::HlcTime => {
                let mut v: Vec<Event> = self
                    .log
                    .iter()
                    .filter(|l| dev.cur_hlc.map_or(true, |c| l.event.order() > c))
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
        let dev = &mut self.devices[d];
        for e in batch {
            dev.clock.observe(e.hlc, pt);
            dev.store.insert(e);
            set_bit(&mut dev.seen, e.id);
        }
    }

    fn advance_cursor(&mut self, d: usize, count: usize) {
        match self.cfg.cursor {
            CursorKind::Seq => {
                let cur = self.devices[d].cur_seq;
                let last = self.log.iter().filter(|l| l.seq >= cur).take(count).last().map(|l| l.seq);
                if let Some(s) = last {
                    self.devices[d].cur_seq = s + 1;
                }
            }
            CursorKind::HlcTime => {
                let batch = self.pull_batch(d, count);
                if let Some(e) = batch.last() {
                    self.devices[d].cur_hlc = Some(e.order());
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
        if self.cfg.cursor == CursorKind::HlcTime {
            self.advance_cursor(d, count);
            self.receive(d, &batch);
            return;
        }
        self.receive(d, &batch);
        if !self.rng.chance(5) {
            self.advance_cursor(d, count); // 5%: crash before saving the cursor.
        }
    }

    fn restart(&mut self, d: usize) {
        self.out.restarts += 1;
        if self.cfg.restart_new_skew {
            let s = pick_skew(&mut self.rng, self.cfg.skew_ms);
            let bad = d == 0 && self.cfg.bad_clock.is_some();
            if !bad {
                self.devices[d].skew = s;
            }
        }
        if self.rng.chance(self.cfg.purge_pct) {
            self.out.purges += 1;
            self.trace(|| format!("d{d} cache purged"));
            let rules = self.cfg.rules;
            let dev = &mut self.devices[d];
            // Per core/03 §2.2 the unsent journal survives; the rest is a cache.
            dev.store = Store::new(rules);
            dev.cur_seq = 0;
            dev.cur_hlc = None;
            let pending = dev.outbox.clone();
            for e in &pending {
                dev.store.insert(e);
            }
            if self.cfg.lose_hlc_on_purge {
                dev.clock = Clock::default();
            }
        }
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
            self.ingest(e);
        }
    }

    fn server_gc(&mut self) {
        let cutoff = self.t.saturating_sub(7 * DAY);
        let old = |l: &LogEntry| l.arrived < cutoff;
        match self.cfg.gc {
            Gc::None => {}
            Gc::KeepMarkers => {
                let mut keep = BTreeSet::new();
                for it in self.server.items.values() {
                    keep.extend(it.frontier.iter().map(|f| f.0 .2));
                    keep.extend(it.reset.map(|o| o.2));
                    keep.extend(it.watched.map(|r| r.0 .2));
                    keep.extend(it.rating.map(|r| r.0 .2));
                    keep.extend(it.track.map(|r| r.0 .2));
                    keep.extend(it.tomb.map(|o| o.2));
                    keep.extend(it.last_progress.map(|o| o.2));
                }
                self.log.retain(|l| {
                    !old(l) || l.event.payload.kind() >= 6 || keep.contains(&l.event.id)
                });
            }
            Gc::DropMarkers => {
                let mut gone = BTreeSet::new();
                for l in self.log.iter().filter(|l| old(l)) {
                    if matches!(l.event.payload, Payload::Reset { .. } | Payload::CwRemove) {
                        gone.insert(l.event.id);
                    }
                    if l.event.payload.kind() == 1 {
                        let reset = l.event.order();
                        for p in &self.log {
                            if p.event.entity == l.event.entity
                                && p.event.payload.kind() == 0
                                && p.event.order() < reset
                            {
                                gone.insert(p.event.id);
                            }
                        }
                    }
                }
                if !gone.is_empty() {
                    self.log.retain(|l| !gone.contains(&l.event.id));
                    self.server.remove_and_rebuild(&gone);
                }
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
            90..=94 => self.restart(d),
            95..=98 => self.deliver_one_in_flight(),
            99 => self.server_gc(),
            _ => {}
        }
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
                compact(&mut self.devices[d].outbox, self.cfg.compact);
                for e in std::mem::take(&mut self.devices[d].outbox) {
                    self.ingest(e);
                }
            }
            for d in 0..3 {
                loop {
                    let batch = self.pull_batch(d, 50);
                    if batch.is_empty() {
                        break;
                    }
                    let n = batch.len();
                    if self.cfg.cursor == CursorKind::HlcTime {
                        self.advance_cursor(d, n);
                    }
                    self.receive(d, &batch);
                    if self.cfg.cursor == CursorKind::Seq {
                        self.advance_cursor(d, n);
                    }
                }
            }
        }
    }

    fn check(&mut self) {
        let final_view = self.server.view();
        let device_views: Vec<View> = self.devices.iter().map(|d| d.store.view()).collect();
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
        let log: Vec<Event> = self.log.iter().map(|l| l.event.clone()).collect();
        let tie_is_arrival = self.cfg.rules.tie == TieBreak::FirstArrival;
        self.out.replay_ok = tie_is_arrival
            || self.cfg.rules.dedup == Dedup::ByTuple
            || replay(&log, self.cfg.rules) == final_view;

        // Any arrival order, with duplicates, must give the same answer.
        let mut shuffled = log.clone();
        let dups: Vec<Event> = shuffled.iter().filter(|_| self.rng.chance(20)).cloned().collect();
        shuffled.extend(dups);
        self.rng.shuffle(&mut shuffled);
        let mut fresh = Store::new(self.cfg.rules);
        for e in &shuffled {
            fresh.insert(e);
        }
        self.out.shuffle_ok = fresh.view() == final_view;

        // Compaction may drop events only if the answer stays what it would have
        // been with every event kept. Server re-timing changes stamps, so skip it.
        let all: Vec<Event> = self.truth.iter().map(|w| w.event.clone()).collect();
        self.out.truth_ok = tie_is_arrival
            || self.cfg.guard_ms.is_some()
            || replay(&all, self.cfg.rules) == final_view;

        self.out.events = self.truth.len() as u32;
        self.out.max_frontier = self
            .devices
            .iter()
            .map(|d| d.store.max_frontier)
            .chain([self.server.max_frontier])
            .max()
            .unwrap_or(0);
        let mut times: Vec<(Hlc, u8)> = log.iter().map(|e| (e.hlc, e.device)).collect();
        times.sort();
        self.out.ties = times.windows(2).filter(|w| w[0].0 == w[1].0 && w[0].1 != w[1].1).count() as u32;
        // How far ahead of true time the healthy devices' HLCs ended up.
        let healthy = if self.cfg.bad_clock.is_some() { 1 } else { 0 };
        let lead = self.devices[healthy..].iter().map(|d| d.clock.last.wall.saturating_sub(self.t)).max();
        self.out.max_hlc_lead_ms = lead.unwrap_or(0);

        // HLC guarantee: if a device had seen e when it wrote f, e sorts before f.
        // Skipped when the server re-times events, because it changes the stamps.
        if self.cfg.guard_ms.is_none() {
            for f in &self.truth {
                for (w, word) in f.past.iter().enumerate() {
                    let mut bits = *word;
                    while bits != 0 {
                        let e = w as u32 * 64 + bits.trailing_zeros();
                        bits &= bits - 1;
                        if self.truth[e as usize].event.hlc >= f.event.hlc {
                            self.out.clock_violations += 1;
                        }
                    }
                }
            }
        }

        self.oracles(&final_view);
    }

    fn oracles(&mut self, view: &View) {
        // True order: later in true time, or written later on the same device.
        // Two devices acting at the same instant are neither before nor after.
        fn truly_after(a: &Truth, b: &Truth) -> bool {
            a.t > b.t || (a.t == b.t && a.event.device == b.event.device && a.event.id > b.event.id)
        }
        for entity in 0..ITEMS as u16 {
            let of = |k: u8| -> Vec<&Truth> {
                self.truth.iter().filter(|w| w.event.entity == entity && w.event.payload.kind() == k).collect()
            };
            let item = view.items.get(&entity).cloned().unwrap_or_default();
            let (progress, resets, tombs) = (of(0), of(1), of(5));

            // No lost progress, judged in true time, which the clocks cannot fake.
            let pos = |w: &Truth| match w.event.payload {
                Payload::Progress { pos } => pos,
                _ => 0,
            };
            let floor = progress
                .iter()
                .filter(|p| resets.iter().all(|r| truly_after(p, r)))
                .map(|p| pos(p))
                .max()
                .unwrap_or(0);
            if item.position < floor {
                self.out.lost_items += 1;
                self.out.lost_secs_max = self.out.lost_secs_max.max(floor - item.position);
            }
            if !resets.is_empty() {
                self.out.reset_items += 1;
                if item.position > floor {
                    self.out.resets_undone += 1;
                }
            }

            // A removal must not hide progress truly made after it.
            if !tombs.is_empty() {
                let later = progress.iter().any(|p| tombs.iter().all(|t| truly_after(p, t)));
                if later {
                    self.out.cw_later_progress += 1;
                    if !item.in_continue_watching() {
                        self.out.cw_hidden += 1;
                    }
                }
            }

            // Last writer wins, judged against the truly last write. Writes from
            // two devices at the same instant have no true last, so they are skipped.
            for (k, have) in [
                (2u8, item.watched.map(|b| b as u8)),
                (3, item.rating),
                (4, item.track),
            ] {
                let writes = of(k);
                let last: Vec<&&Truth> = writes
                    .iter()
                    .filter(|w| !writes.iter().any(|o| truly_after(o, w)))
                    .collect();
                if last.len() != 1 {
                    continue;
                }
                let v = match last[0].event.payload {
                    Payload::Watched(b) => b as u8,
                    Payload::Rating(v) | Payload::Track(v) => v,
                    _ => 0,
                };
                self.out.lww_checked += 1;
                if have != Some(v) {
                    self.out.lww_inversions += 1;
                }
            }

            if item.watched == Some(false) && item.position >= WATCHED_POS {
                self.out.unwatched_past_point += 1;
            }
        }
        // Every play recorded, exactly once.
        let plays: u32 = view.items.values().map(|i| i.plays).sum();
        let truth_plays = self.truth.iter().filter(|w| w.event.payload.kind() == 6).count() as u32;
        self.out.plays_ok = plays == truth_plays;
    }
}

pub fn run(cfg: &Config, seed: u64, tracing: bool) -> Outcome {
    let mut rng = Rng::new(seed);
    let devices = (0..3u8)
        .map(|id| {
            let skew = match (id, cfg.bad_clock) {
                (0, Some(bad)) => bad,
                _ => pick_skew(&mut rng, cfg.skew_ms),
            };
            Device {
                id,
                skew,
                clock: Clock::default(),
                store: Store::new(cfg.rules),
                outbox: Vec::new(),
                cur_seq: 0,
                cur_hlc: None,
                offline_until: 0,
                seen: Vec::new(),
            }
        })
        .collect();
    let steps = rng.range(60, 240);
    let mut sim = Sim {
        cfg,
        rng,
        t: T0,
        next_id: 0,
        next_seq: 0,
        devices,
        server: Store::new(cfg.rules),
        server_clock: Clock::default(),
        log: Vec::new(),
        ids: BTreeSet::new(),
        newest: None,
        in_flight: Vec::new(),
        truth: Vec::new(),
        out: Outcome::default(),
        tracing,
    };
    for _ in 0..steps {
        sim.step();
    }
    sim.quiesce();
    sim.check();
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
    pub events: u64,
    pub dups: u64,
    pub late: u64,
    pub restarts: u64,
    pub purges: u64,
    pub offline: u64,
    pub longest_offline_ms: u64,
    pub ties: u64,
    pub max_frontier: usize,
    pub max_lead_ms: u64,
    pub first_diverged_seed: Option<u64>,
    pub first_lost_seed: Option<u64>,
    pub secs: f64,
}

pub fn run_many(cfg: &Config, runs: u64) -> Tally {
    let start = std::time::Instant::now();
    let mut s = Tally { runs, ..Tally::default() };
    for seed in 0..runs {
        let o = run(cfg, seed, false);
        if !o.converged {
            s.diverged += 1;
            s.first_diverged_seed.get_or_insert(seed);
        }
        s.replay_bad += !o.replay_ok as u64;
        s.shuffle_bad += !o.shuffle_ok as u64;
        s.truth_bad += !o.truth_ok as u64;
        s.plays_bad += !o.plays_ok as u64;
        if o.lost_items > 0 {
            s.lost_runs += 1;
            s.first_lost_seed.get_or_insert(seed);
        }
        s.lost_items += o.lost_items as u64;
        s.lost_secs_max = s.lost_secs_max.max(o.lost_secs_max);
        s.reset_items += o.reset_items as u64;
        s.resets_undone += o.resets_undone as u64;
        s.cw_later_progress += o.cw_later_progress as u64;
        s.cw_hidden += o.cw_hidden as u64;
        s.lww_inversions += o.lww_inversions as u64;
        s.lww_checked += o.lww_checked as u64;
        s.unwatched_past_point += o.unwatched_past_point as u64;
        s.clock_violation_runs += (o.clock_violations > 0) as u64;
        s.events += o.events as u64;
        s.dups += o.dup_deliveries as u64;
        s.late += o.late_arrivals as u64;
        s.restarts += o.restarts as u64;
        s.purges += o.purges as u64;
        s.offline += o.offline_periods as u64;
        s.longest_offline_ms = s.longest_offline_ms.max(o.longest_offline_ms);
        s.ties += o.ties as u64;
        s.max_frontier = s.max_frontier.max(o.max_frontier);
        s.max_lead_ms = s.max_lead_ms.max(o.max_hlc_lead_ms);
    }
    s.secs = start.elapsed().as_secs_f64();
    s
}
