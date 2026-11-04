//! Events and per-field merge rules.
//!
//! Plan rules (plans/02 §5.4, engineering/core/03 §4.1):
//!   progress = max position unless explicitly reset
//!   watched, rating, track choice = last writer wins (LWW)
//!   playlist order = operation log
//!   Continue Watching removal = tombstone with timestamp
//! Play count = grow-only counter comes from docs/tech-stack-evaluation §4.12.
//!
//! Choices the plans leave open are the enums below, so each reading can be run.
use crate::hlc::Hlc;
use std::collections::{BTreeMap, BTreeSet};

/// Total order on events: time, then device, then event id.
pub type Order = (Hlc, u8, u32);

pub const PLAYLIST: u16 = 999;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ResetRule {
    /// Plain reading: a reset removes every progress event with a lower HLC.
    HlcOrder,
    /// Candidate, not in the plans: a reset carries the newest event its device had
    /// seen from each device, and removes those events and anything older from the
    /// same device. Events it could not have known about survive.
    Observed,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ProgressRule {
    /// plans/02 and core/03.
    MaxPosition,
    /// docs/tech-stack-evaluation §4.12 says "Resume position: last writer wins".
    Lww,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TieBreak {
    /// Equal HLC: higher device id wins, then higher event id.
    DeviceThenId,
    /// No tie-break, which is what the plans literally specify.
    FirstArrival,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dedup {
    /// Each event carries its own unique id.
    ById,
    /// The idempotency key is derived from the plan's event tuple.
    ByTuple,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rules {
    pub reset: ResetRule,
    pub progress: ProgressRule,
    pub tie: TieBreak,
    pub dedup: Dedup,
}

impl Rules {
    pub const PLAN: Rules = Rules {
        reset: ResetRule::HlcOrder,
        progress: ProgressRule::MaxPosition,
        tie: TieBreak::DeviceThenId,
        dedup: Dedup::ById,
    };
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PlOp {
    Add { item: u16, after: Option<u16> },
    Remove { item: u16 },
    Move { item: u16, after: Option<u16> },
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Payload {
    Progress { pos: u32 },
    /// `seen` is used only by ResetRule::Observed: (device, newest event id seen).
    /// Event ids rise with creation, so they stand in for a per-device sequence number.
    Reset { seen: Vec<(u8, u32)> },
    Watched(bool),
    Rating(u8),
    Track(u8),
    CwRemove,
    PlayCount,
    Playlist(PlOp),
}

impl Payload {
    pub fn kind(&self) -> u8 {
        match self {
            Payload::Progress { .. } => 0,
            Payload::Reset { .. } => 1,
            Payload::Watched(_) => 2,
            Payload::Rating(_) => 3,
            Payload::Track(_) => 4,
            Payload::CwRemove => 5,
            Payload::PlayCount => 6,
            Payload::Playlist(_) => 7,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Event {
    pub id: u32,
    pub hlc: Hlc,
    pub device: u8,
    pub entity: u16,
    pub payload: Payload,
}

impl Event {
    pub fn order(&self) -> Order {
        (self.hlc, self.device, self.id)
    }
}

/// What a screen would use. Two devices agree when these are equal.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct ItemView {
    pub position: u32,
    pub watched: Option<bool>,
    pub rating: Option<u8>,
    pub track: Option<u8>,
    pub tomb: Option<Order>,
    pub last_progress: Option<Order>,
    pub plays: u32,
}

impl ItemView {
    /// Interpretation: an item shows in Continue Watching when it has progress
    /// newer than its tombstone. The plan does not say whether later progress
    /// brings back a removed item.
    pub fn in_continue_watching(&self) -> bool {
        match (self.last_progress, self.tomb) {
            (Some(p), Some(t)) => p > t,
            (Some(_), None) => true,
            _ => false,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct View {
    pub items: BTreeMap<u16, ItemView>,
    pub playlist: Vec<u16>,
}

/// The compact per-item state a materialized view would hold (SRV-092). It keeps
/// no log, which is why it must keep the frontier described below.
#[derive(Clone, Default, Debug)]
pub struct ItemMat {
    /// Progress events no other event makes redundant: rising order, falling
    /// position. An event is redundant if a later one has an equal or larger
    /// position, because any reset that spares the older also spares the newer.
    pub frontier: Vec<(Order, u32)>,
    pub reset: Option<Order>,
    pub live: BTreeMap<u32, (Order, u32)>,
    pub seen: BTreeMap<u8, u32>,
    pub lww_pos: Option<(Order, u32)>,
    pub watched: Option<(Order, bool)>,
    pub rating: Option<(Order, u8)>,
    pub track: Option<(Order, u8)>,
    pub tomb: Option<Order>,
    pub last_progress: Option<Order>,
    pub plays: u32,
}

fn wins(tie: TieBreak, new: Order, old: Order) -> bool {
    match tie {
        TieBreak::DeviceThenId => new > old,
        TieBreak::FirstArrival => new.0 > old.0,
    }
}

fn put<T: Copy>(tie: TieBreak, reg: &mut Option<(Order, T)>, o: Order, v: T) {
    if reg.map_or(true, |(old, _)| wins(tie, o, old)) {
        *reg = Some((o, v));
    }
}

impl ItemMat {
    fn frontier_insert(&mut self, o: Order, pos: u32) {
        if self.reset.is_some_and(|r| o < r) {
            return;
        }
        if self.frontier.iter().any(|&(o2, p2)| o2 > o && p2 >= pos) {
            return;
        }
        self.frontier.retain(|&(o2, p2)| !(o2 < o && p2 <= pos));
        let at = self.frontier.partition_point(|&(o2, _)| o2 < o);
        self.frontier.insert(at, (o, pos));
    }

    fn apply(&mut self, rules: Rules, e: &Event) {
        let o = e.order();
        match &e.payload {
            Payload::Progress { pos } => {
                if self.last_progress.map_or(true, |l| wins(rules.tie, o, l)) {
                    self.last_progress = Some(o);
                }
                put(rules.tie, &mut self.lww_pos, o, *pos);
                self.live.insert(e.id, (o, *pos));
                self.frontier_insert(o, *pos);
            }
            Payload::Reset { seen } => {
                for &(d, id) in seen {
                    let v = self.seen.entry(d).or_insert(id);
                    *v = (*v).max(id);
                }
                put(rules.tie, &mut self.lww_pos, o, 0);
                if self.reset.map_or(true, |r| o > r) {
                    self.reset = Some(o);
                    self.frontier.retain(|&(o2, _)| o2 > o);
                }
            }
            Payload::Watched(v) => put(rules.tie, &mut self.watched, o, *v),
            Payload::Rating(v) => put(rules.tie, &mut self.rating, o, *v),
            Payload::Track(v) => put(rules.tie, &mut self.track, o, *v),
            Payload::CwRemove => {
                if self.tomb.map_or(true, |t| wins(rules.tie, o, t)) {
                    self.tomb = Some(o);
                }
            }
            Payload::PlayCount => self.plays += 1,
            Payload::Playlist(_) => {}
        }
    }

    fn position(&self, rules: Rules) -> u32 {
        match (rules.progress, rules.reset) {
            (ProgressRule::Lww, _) => self.lww_pos.map_or(0, |(_, p)| p),
            (_, ResetRule::HlcOrder) => self.frontier.iter().map(|f| f.1).max().unwrap_or(0),
            (_, ResetRule::Observed) => self
                .live
                .iter()
                .filter(|(id, v)| self.seen.get(&v.0 .1).map_or(true, |s| **id > *s))
                .map(|(_, v)| v.1)
                .max()
                .unwrap_or(0),
        }
    }

    fn view(&self, rules: Rules) -> ItemView {
        ItemView {
            position: self.position(rules),
            watched: self.watched.map(|r| r.1),
            rating: self.rating.map(|r| r.1),
            track: self.track.map(|r| r.1),
            tomb: self.tomb,
            last_progress: self.last_progress,
            plays: self.plays,
        }
    }
}

pub fn apply_playlist(list: &mut Vec<u16>, op: PlOp) {
    fn place(list: &mut Vec<u16>, item: u16, after: Option<u16>) {
        let at = after
            .and_then(|a| list.iter().position(|&x| x == a))
            .map_or(0, |i| i + 1);
        list.insert(at, item);
    }
    match op {
        PlOp::Add { item, after } => {
            if !list.contains(&item) {
                place(list, item, after);
            }
        }
        PlOp::Remove { item } => list.retain(|&x| x != item),
        PlOp::Move { item, after } => {
            if list.contains(&item) && after != Some(item) {
                list.retain(|&x| x != item);
                place(list, item, after);
            }
        }
    }
}

/// A device's or the server's event set plus its materialized state.
#[derive(Clone)]
pub struct Store {
    pub rules: Rules,
    pub events: BTreeMap<u32, Event>,
    pub items: BTreeMap<u16, ItemMat>,
    playlist: Vec<(Order, PlOp)>,
    tuples: BTreeSet<(u16, u8, Hlc, u8)>,
    pub max_frontier: usize,
}

impl Store {
    pub fn new(rules: Rules) -> Self {
        Store {
            rules,
            events: BTreeMap::new(),
            items: BTreeMap::new(),
            playlist: Vec::new(),
            tuples: BTreeSet::new(),
            max_frontier: 0,
        }
    }

    fn apply(&mut self, e: &Event) {
        if let Payload::Playlist(op) = e.payload {
            self.playlist.push((e.order(), op));
            return;
        }
        let rules = self.rules;
        let it = self.items.entry(e.entity).or_default();
        it.apply(rules, e);
        self.max_frontier = self.max_frontier.max(it.frontier.len());
    }

    /// Returns true if the event changed what the store holds.
    pub fn insert(&mut self, e: &Event) -> bool {
        if self.rules.dedup == Dedup::ByTuple {
            let key = (e.entity, e.payload.kind(), e.hlc, e.device);
            if !self.tuples.insert(key) {
                return false;
            }
        }
        match self.events.get(&e.id) {
            Some(old) if old.hlc == e.hlc => false,
            Some(_) => {
                // The server gave this event a new time: rebuild from the event set.
                self.events.insert(e.id, e.clone());
                self.rebuild();
                true
            }
            None => {
                self.events.insert(e.id, e.clone());
                self.apply(e);
                true
            }
        }
    }

    pub fn rebuild(&mut self) {
        let events = std::mem::take(&mut self.events);
        self.items.clear();
        self.playlist.clear();
        for e in events.values() {
            self.apply(e);
        }
        self.events = events;
    }

    pub fn remove_and_rebuild(&mut self, ids: &BTreeSet<u32>) {
        self.events.retain(|id, _| !ids.contains(id));
        self.rebuild();
    }

    /// What a reset on this item would carry: newest progress seen per device.
    pub fn seen_for(&self, entity: u16) -> Vec<(u8, u32)> {
        let mut seen: BTreeMap<u8, u32> = BTreeMap::new();
        for e in self.events.values().filter(|e| e.entity == entity && e.payload.kind() == 0) {
            let v = seen.entry(e.device).or_insert(e.id);
            *v = (*v).max(e.id);
        }
        seen.into_iter().collect()
    }

    pub fn position(&self, entity: u16) -> u32 {
        self.items.get(&entity).map_or(0, |i| i.position(self.rules))
    }

    pub fn view(&self) -> View {
        let mut ops = self.playlist.clone();
        if self.rules.tie == TieBreak::FirstArrival {
            ops.sort_by_key(|(o, _)| o.0); // Stable: equal times stay in arrival order.
        } else {
            ops.sort_by_key(|(o, _)| *o);
        }
        let mut playlist = Vec::new();
        for (_, op) in ops {
            apply_playlist(&mut playlist, op);
        }
        View {
            items: self.items.iter().map(|(k, v)| (*k, v.view(self.rules))).collect(),
            playlist,
        }
    }
}

/// A second, naive implementation: sort the log, then walk it once. The final
/// check compares it with the incremental `Store`, so they test each other.
pub fn replay(events: &[Event], rules: Rules) -> View {
    let mut sorted: Vec<&Event> = events.iter().collect();
    sorted.sort_by_key(|e| e.order());
    let mut view = View::default();
    let mut seen: BTreeMap<(u16, u8), u32> = BTreeMap::new();
    if rules.reset == ResetRule::Observed {
        for e in &sorted {
            if let Payload::Reset { seen: list } = &e.payload {
                for &(d, id) in list {
                    let v = seen.entry((e.entity, d)).or_insert(id);
                    *v = (*v).max(id);
                }
            }
        }
    }
    for e in sorted {
        if let Payload::Playlist(op) = e.payload {
            apply_playlist(&mut view.playlist, op);
            continue;
        }
        let it = view.items.entry(e.entity).or_default();
        match &e.payload {
            Payload::Progress { pos } => {
                it.last_progress = Some(e.order());
                match rules.progress {
                    ProgressRule::Lww => it.position = *pos,
                    ProgressRule::MaxPosition => {
                        if seen.get(&(e.entity, e.device)).map_or(true, |s| e.id > *s) {
                            it.position = it.position.max(*pos);
                        }
                    }
                }
            }
            Payload::Reset { .. } => {
                if rules.reset == ResetRule::HlcOrder || rules.progress == ProgressRule::Lww {
                    it.position = 0;
                }
            }
            Payload::Watched(v) => it.watched = Some(*v),
            Payload::Rating(v) => it.rating = Some(*v),
            Payload::Track(v) => it.track = Some(*v),
            Payload::CwRemove => it.tomb = Some(e.order()),
            Payload::PlayCount => it.plays += 1,
            Payload::Playlist(_) => {}
        }
    }
    view
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Compact {
    None,
    /// core/03 §2.2: "compacted to the latest per item".
    Latest,
    /// Keep only the largest position, the obvious reading of "max position".
    Max,
    /// Candidate: keep the frontier.
    Frontier,
}

/// Shrink a device's unsent queue. Play counts and playlist ops are never merged.
pub fn compact(outbox: &mut Vec<Event>, mode: Compact) {
    let mut keep: BTreeSet<u32> = outbox.iter().map(|e| e.id).collect();
    let mut groups: BTreeMap<(u16, u8), Vec<&Event>> = BTreeMap::new();
    for e in outbox.iter() {
        groups.entry((e.entity, e.payload.kind())).or_default().push(e);
    }
    let pos_of = |e: &Event| match e.payload {
        Payload::Progress { pos } => pos,
        _ => 0,
    };
    for ((_, kind), mut g) in groups {
        if kind >= 6 {
            continue;
        }
        g.sort_by_key(|e| e.order());
        match mode {
            Compact::None => {}
            Compact::Latest => {
                for e in &g[..g.len() - 1] {
                    keep.remove(&e.id);
                }
            }
            Compact::Max => {
                if kind == 0 {
                    let best = g.iter().rev().max_by_key(|e| pos_of(e)).unwrap().id;
                    for e in &g {
                        if e.id != best {
                            keep.remove(&e.id);
                        }
                    }
                }
            }
            Compact::Frontier => {
                if kind == 0 {
                    let mut best = None;
                    for e in g.iter().rev() {
                        if best.is_some_and(|b| pos_of(e) <= b) {
                            keep.remove(&e.id);
                        } else {
                            best = Some(pos_of(e));
                        }
                    }
                }
            }
        }
    }
    outbox.retain(|e| keep.contains(&e.id));
}
