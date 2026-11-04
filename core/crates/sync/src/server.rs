//! The server's side of the rules, as a library: dedupe by event id, re-time events from
//! the future, serve pulls by arrival order, and compact the log safely.
//!
//! This is the shared model from core/01 section 3. The real server (SRV-090, SRV-091)
//! keeps its log in a database. It should reuse these rules, not rewrite them.

use crate::event::{Ack, ChangeKind, Cursor, Event, EventId, Payload};
#[cfg(feature = "rule-variants")]
use crate::event::{Change, Order};
use crate::hlc::{Clock, Hlc, MAX_REMOTE_LEAD_MS};
use crate::merge::{State, View};
use crate::rules::Rules;
use std::collections::BTreeMap;
#[cfg(feature = "rule-variants")]
use std::collections::BTreeSet;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ServerConfig {
    pub rules: Rules,
    /// Events more than this far ahead of the server's clock get a new time. `None` only
    /// in the simulator's comparison rows.
    pub retime_limit_ms: Option<u64>,
}

impl Default for ServerConfig {
    fn default() -> Self {
        ServerConfig {
            rules: Rules::SHIPPED,
            retime_limit_ms: Some(MAX_REMOTE_LEAD_MS),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LogEntry {
    pub seq: u64,
    pub arrived_ms: u64,
    pub event: Event,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PushReply {
    /// Every event the server now has, retries included, with the time it stored.
    pub acknowledged: Vec<Ack>,
    pub server_now_ms: u64,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PullPage {
    pub events: Vec<Event>,
    pub next_cursor: Cursor,
    pub server_now_ms: u64,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Ingested {
    Duplicate { stored: Hlc },
    Accepted { stored: Hlc, retimed: bool },
}

impl Ingested {
    pub fn stored(&self) -> Hlc {
        match self {
            Ingested::Duplicate { stored } | Ingested::Accepted { stored, .. } => *stored,
        }
    }
}

/// How much to keep when compacting.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Compaction {
    /// What ships: everything the merge summary depends on.
    KeepNeeded,
    /// Keep only the newest reset per item. Fine for an "earlier timestamp" reset, but
    /// with DR-52 this loses cleared marks and devices diverge.
    #[cfg(feature = "rule-variants")]
    KeepNewestResetOnly,
    /// The classic way: forget old resets and tombstones. Devices diverge.
    #[cfg(feature = "rule-variants")]
    DropOldMarkers,
}

/// One profile's log. The arrival number is the pull cursor.
#[derive(Debug)]
pub struct ServerLog {
    config: ServerConfig,
    clock: Clock,
    next_seq: u64,
    log: Vec<LogEntry>,
    /// The idempotency table, with the time stored for each event. Kept forever: see
    /// "not tested" in the rules document.
    known: BTreeMap<EventId, Hlc>,
    state: State,
}

impl ServerLog {
    pub fn new(config: ServerConfig) -> ServerLog {
        ServerLog {
            config,
            clock: Clock::default(),
            next_seq: 0,
            log: Vec::new(),
            known: BTreeMap::new(),
            state: State::new(config.rules),
        }
    }

    pub fn ingest(&mut self, mut event: Event, now_ms: u64) -> Ingested {
        if let Some(stored) = self.known.get(&event.id) {
            return Ingested::Duplicate { stored: *stored };
        }
        let too_far = self
            .config
            .retime_limit_ms
            .is_some_and(|limit| event.hlc.wall_ms > now_ms.saturating_add(limit));
        if too_far {
            event.hlc = self.clock.now(now_ms);
        }
        let stored = event.hlc;
        self.known.insert(event.id, stored);
        self.state.apply(&event);
        self.log.push(LogEntry {
            seq: self.next_seq,
            arrived_ms: now_ms,
            event,
        });
        self.next_seq += 1;
        Ingested::Accepted {
            stored,
            retimed: too_far,
        }
    }

    pub fn push(&mut self, events: Vec<Event>, now_ms: u64) -> PushReply {
        let acknowledged = events
            .into_iter()
            .map(|e| {
                let id = e.id;
                Ack {
                    id,
                    hlc: self.ingest(e, now_ms).stored(),
                }
            })
            .collect();
        PushReply {
            acknowledged,
            server_now_ms: now_ms,
        }
    }

    pub fn pull(&self, cursor: Cursor, limit: usize, now_ms: u64) -> PullPage {
        let start = self.log.partition_point(|l| l.seq < cursor.0);
        let page = &self.log[start..self.log.len().min(start.saturating_add(limit))];
        PullPage {
            events: page.iter().map(|l| l.event.clone()).collect(),
            next_cursor: page.last().map_or(cursor, |l| Cursor(l.seq + 1)),
            server_now_ms: now_ms,
        }
    }

    pub fn entries(&self) -> &[LogEntry] {
        &self.log
    }

    pub fn view(&self) -> View {
        self.state.view()
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    pub fn clock_last(&self) -> Hlc {
        self.clock.last()
    }

    /// Drop log entries older than `cutoff_ms` that no longer decide anything. Devices
    /// are unaffected: what they already hold, or will pull, gives the same answer.
    ///
    /// Always kept: the newest reset and the newest tombstone per item, every reset that
    /// still holds a cleared mark, the winning write per field, the progress events that
    /// can still decide the position, and all play counts and playlist operations.
    pub fn compact(&mut self, cutoff_ms: u64, mode: Compaction) {
        match mode {
            Compaction::KeepNeeded => self.keep_needed(cutoff_ms, true),
            #[cfg(feature = "rule-variants")]
            Compaction::KeepNewestResetOnly => self.keep_needed(cutoff_ms, false),
            #[cfg(feature = "rule-variants")]
            Compaction::DropOldMarkers => self.drop_old_markers(cutoff_ms),
        }
    }

    fn keep_needed(&mut self, cutoff_ms: u64, keep_mark_holders: bool) {
        let keep = self.state.needed_events(keep_mark_holders);
        self.log.retain(|l| {
            l.arrived_ms >= cutoff_ms || always_kept(&l.event) || keep.contains(&l.event.id)
        });
    }

    #[cfg(feature = "rule-variants")]
    fn drop_old_markers(&mut self, cutoff_ms: u64) {
        let mut gone: BTreeSet<EventId> = BTreeSet::new();
        for l in self.log.iter().filter(|l| l.arrived_ms < cutoff_ms) {
            match l.event.change() {
                Some(Change::ContinueWatchingRemoved) => {
                    gone.insert(l.event.id);
                }
                Some(Change::Reset { .. }) => {
                    gone.insert(l.event.id);
                    let reset: Order = l.event.order();
                    for p in &self.log {
                        let same_item = p.event.target() == l.event.target();
                        let is_progress = p
                            .event
                            .change()
                            .is_some_and(|c| c.kind() == ChangeKind::Progress);
                        if same_item && is_progress && p.event.order() < reset {
                            gone.insert(p.event.id);
                        }
                    }
                }
                _ => {}
            }
        }
        if !gone.is_empty() {
            self.log.retain(|l| !gone.contains(&l.event.id));
            self.state = State::new(self.config.rules);
            let mut by_id: Vec<&Event> = self.log.iter().map(|l| &l.event).collect();
            by_id.sort_by_key(|e| e.id);
            for e in by_id {
                self.state.apply(e);
            }
        }
    }
}

fn always_kept(e: &Event) -> bool {
    match &e.payload {
        Payload::Playlist { .. } => true,
        Payload::Item { change, .. } => change.kind() == ChangeKind::PlayCounted,
    }
}
