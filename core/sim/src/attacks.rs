//! Hand-written attacks, ported from the spike. Each one builds the smallest story that
//! shows a rule holding or failing. Where the spike found a failure, the story runs the
//! old rule, to show it still fails, and the shipped rule, to show it now holds.

use crate::scenario::{DAY, HOUR, MIN, SPIKE_PLAN, YEAR_MS};
use crate::world::{DURATION, T0, WATCHED_POS};
use core_sync::queue::droppable;
use core_sync::rules::{ClientClockGuard, Dedup, ProgressRule, QueueCompaction, Rules, TieBreak};
use core_sync::server::Compaction;
use core_sync::{
    Change, Clock, DeviceId, Event, EventId, Hlc, ItemId, ItemView, MemoryStore, Order, Payload,
    ProfileId, Replica, ServerConfig, ServerLog,
};

const PROFILE: ProfileId = ProfileId(1);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verdict {
    /// The shipped rules behave correctly under this attack.
    Holds,
    /// A known cost of the shipped rules. Written down in core/docs/sync-rules.md.
    KnownLimit,
}

#[derive(Debug)]
pub struct Attack {
    pub id: &'static str,
    pub title: &'static str,
    pub verdict: Verdict,
    pub observed: String,
    pub reproduced: bool,
}

struct Dev {
    device: DeviceId,
    skew: i64,
    clock: Clock,
    seq: u64,
    replica: Replica<MemoryStore>,
}

struct World {
    rules: Rules,
    devs: Vec<Dev>,
}

impl World {
    fn new(rules: Rules, skews: [i64; 3]) -> Self {
        let devs = (0..3)
            .map(|i| Dev {
                device: DeviceId(i as u64),
                skew: skews[i],
                clock: Clock::default(),
                seq: 0,
                replica: Replica::new(MemoryStore::new(), rules),
            })
            .collect();
        World { rules, devs }
    }

    fn physical(&self, d: usize, at: i64) -> u64 {
        (T0 as i64 + at + self.devs[d].skew).max(0) as u64
    }

    /// Device `d` writes an event at true time T0 + `at` ms.
    fn write(&mut self, d: usize, at: i64, change: Change) -> Event {
        let pt = self.physical(d, at);
        let dev = &mut self.devs[d];
        let e = Event {
            id: EventId {
                device: dev.device,
                seq: dev.seq,
            },
            hlc: dev.clock.now(pt),
            profile: PROFILE,
            payload: Payload::Item {
                item: item(),
                change,
            },
        };
        dev.seq += 1;
        dev.replica.insert(&e).expect("memory store");
        e
    }

    fn reset(&mut self, d: usize, at: i64) -> Event {
        let seen = self.devs[d].replica.state().seen_for(&item());
        self.write(d, at, Change::Reset { seen })
    }

    fn recv(&mut self, d: usize, at: i64, e: &Event) {
        let pt = self.physical(d, at);
        let server_now = (T0 as i64 + at) as u64;
        let guarded = self.rules.client_clock == ClientClockGuard::On;
        let dev = &mut self.devs[d];
        if guarded {
            dev.clock.observe_checked(e.hlc, pt, server_now);
        } else {
            dev.clock.observe(e.hlc, pt);
        }
        dev.replica.insert(e).expect("memory store");
    }

    fn sync_all(&mut self, at: i64, events: &[Event]) {
        for d in 0..self.devs.len() {
            for e in events {
                self.recv(d, at, e);
            }
        }
    }

    fn item(&self, d: usize) -> ItemView {
        self.devs[d].replica.state().item_view(&item())
    }

    fn agree(&self) -> bool {
        let v = self.devs[0].replica.state().view();
        self.devs.iter().all(|d| d.replica.state().view() == v)
    }
}

fn item() -> ItemId {
    ItemId::from("film")
}

fn p(position_secs: u32) -> Change {
    Change::Progress { position_secs }
}

fn hand_event(device: u64, seq: u64, hlc: Hlc, change: Change) -> Event {
    Event {
        id: EventId {
            device: DeviceId(device),
            seq,
        },
        hlc,
        profile: PROFILE,
        payload: Payload::Item {
            item: item(),
            change,
        },
    }
}

pub fn run_all() -> Vec<Attack> {
    vec![
        future_reset(),
        past_reset(),
        concurrent_reset(),
        future_unwatched(),
        future_tombstone(),
        unwatched_vs_later_finish(),
        unwatched_keeps_position(),
        rewind_and_play_again(),
        tie_break(),
        idempotency_collision(),
        counter_overflow(),
        poison_spreads(),
        wall_at_max(),
        compaction_latest(),
        compaction_max(),
        tombstone_gc(),
        cursor_as_time(),
        doc_conflict_lww(),
        long_offline(),
        newest_reset_only_is_not_enough(),
    ]
}

fn future_reset() -> Attack {
    // The phone's clock is a year ahead. Someone presses Start over on it. An hour
    // later, on the offline TV with a correct clock, someone watches to 3000 s.
    let story = |rules| {
        let mut w = World::new(rules, [YEAR_MS, 0, 0]);
        let r = w.reset(0, 0);
        let q = w.write(1, HOUR as i64, p(3000));
        w.sync_all(2 * HOUR as i64, &[r, q]);
        (w.item(0).position_secs, w.agree())
    };
    let (plan, agree) = story(SPIKE_PLAN);
    let (shipped, shipped_agree) = story(Rules::SHIPPED);
    Attack {
        id: "A1",
        title: "Start over on a device one year ahead, later progress elsewhere",
        verdict: Verdict::Holds,
        observed: format!(
            "old rule: agree={agree}, position {plan} (3000 s lost). Shipped: agree={shipped_agree}, position {shipped}"
        ),
        reproduced: plan == 0 && agree && shipped == 3000 && shipped_agree,
    }
}

fn past_reset() -> Attack {
    // A TV with no battery clock boots 30 years in the past and has not synced.
    let story = |rules| {
        let mut w = World::new(rules, [0, -30 * YEAR_MS, 0]);
        let q = w.write(0, 0, p(3000));
        let r = w.reset(1, MIN as i64);
        w.sync_all(HOUR as i64, &[q.clone(), r]);
        let unseen = w.item(0).position_secs;
        let mut w2 = World::new(rules, [0, -30 * YEAR_MS, 0]);
        let q2 = w2.write(0, 0, p(3000));
        w2.recv(1, MIN as i64, &q2);
        let r2 = w2.reset(1, MIN as i64);
        w2.sync_all(HOUR as i64, &[q2, r2]);
        (unseen, w2.item(0).position_secs)
    };
    let (unseen, honoured) = story(Rules::SHIPPED);
    Attack {
        id: "A2",
        title: "Start over on a device 30 years behind",
        verdict: Verdict::Holds,
        observed: format!(
            "not yet seen: the progress stays, position {unseen}. After seeing it: the reset clears it, position {honoured}. The wrong clock changes neither"
        ),
        reproduced: unseen == 3000 && honoured == 0,
    }
}

fn concurrent_reset() -> Attack {
    // Perfect clocks. TV (offline) watches to 3000, then one minute later the phone
    // presses Start over without having seen that. DR-52 keeps the progress.
    let story = |rules| {
        let mut w = World::new(rules, [0, 0, 0]);
        let q = w.write(1, 0, p(3000));
        let r = w.reset(0, MIN as i64);
        w.sync_all(HOUR as i64, &[q, r]);
        w.item(0).position_secs
    };
    let plan = story(SPIKE_PLAN);
    let shipped = story(Rules::SHIPPED);
    Attack {
        id: "A3",
        title: "Start over racing unseen earlier progress, perfect clocks",
        verdict: Verdict::KnownLimit,
        observed: format!(
            "old rule wipes it: position {plan}. Shipped keeps it: position {shipped}. This is the cost of DR-52: Start over can be undone by progress it never saw"
        ),
        reproduced: plan == 0 && shipped == 3000,
    }
}

fn future_unwatched() -> Attack {
    let mut w = World::new(Rules::SHIPPED, [YEAR_MS, 0, 0]);
    let a = w.write(0, 0, Change::Watched(false));
    let b = w.write(1, DAY as i64, Change::Watched(true));
    // Without a server to re-time it, the future stamp still wins.
    let mut direct = World::new(Rules::SHIPPED, [YEAR_MS, 0, 0]);
    let a2 = direct.write(0, 0, Change::Watched(false));
    let b2 = direct.write(1, DAY as i64, Change::Watched(true));
    direct.sync_all(2 * DAY as i64, &[a2, b2]);
    let unguarded = direct.item(2).watched;
    // Through the server, the bad stamp is replaced, in arrival order.
    let mut server = ServerLog::new(ServerConfig::default());
    server.ingest(a, T0);
    server.ingest(b, T0 + DAY);
    let through = server.state().item_view(&item()).watched;
    Attack {
        id: "A4",
        title: "Mark unwatched from a future clock against a later mark watched",
        verdict: Verdict::Holds,
        observed: format!(
            "with no server: {unguarded:?}, the truly later write lost. Through the server, which re-times the bad event: {through:?}"
        ),
        reproduced: unguarded == Some(false) && through == Some(true),
    }
}

fn future_tombstone() -> Attack {
    let run_through_server = |retime_limit_ms| {
        let mut w = World::new(Rules::SHIPPED, [YEAR_MS, 0, 0]);
        let t = w.write(0, 0, Change::ContinueWatchingRemoved);
        let q = w.write(1, DAY as i64, p(3000));
        let mut server = ServerLog::new(ServerConfig {
            rules: Rules::SHIPPED,
            retime_limit_ms,
        });
        server.ingest(t, T0);
        server.ingest(q, T0 + DAY);
        server.state().item_view(&item()).in_continue_watching()
    };
    let without = run_through_server(None);
    let with = run_through_server(Some(HOUR));
    Attack {
        id: "A5",
        title: "Continue Watching removal from a future clock against later progress",
        verdict: Verdict::Holds,
        observed: format!(
            "item shows in Continue Watching: {without} with no re-timing, {with} with it"
        ),
        reproduced: !without && with,
    }
}

fn unwatched_vs_later_finish() -> Attack {
    // Inside the ±10 min skew: the TV truly finishes the film 5 min after the phone's
    // Mark unwatched, but its clock is 10 min slow. One hour of tolerance cannot fix this.
    let mut w = World::new(Rules::SHIPPED, [0, -10 * MIN as i64, 0]);
    let a = w.write(0, 0, Change::Watched(false));
    let b = w.write(1, 5 * MIN as i64, p(WATCHED_POS + 300));
    let c = w.write(1, 5 * MIN as i64, Change::Watched(true));
    w.sync_all(HOUR as i64, &[a, b, c]);
    let it = w.item(0);
    Attack {
        id: "A6",
        title: "Mark unwatched against a later finish, within ±10 min skew",
        verdict: Verdict::KnownLimit,
        observed: format!(
            "watched={:?} with position {} of {DURATION}. Last writer wins goes by clock, so small skew can still pick the wrong writer. Nothing is lost for good: position stays, and the next write corrects it",
            it.watched, it.position_secs
        ),
        reproduced: it.watched == Some(false) && it.position_secs > WATCHED_POS,
    }
}

fn unwatched_keeps_position() -> Attack {
    // Spike A7 asked whether Mark unwatched resets progress. Action table: yes.
    let mut w = World::new(Rules::SHIPPED, [0, 0, 0]);
    let a = w.write(1, 0, p(7000));
    let b = w.write(1, 0, Change::Watched(true));
    w.sync_all(MIN as i64, &[a, b]);
    let r = w.reset(0, HOUR as i64);
    let c = w.write(0, HOUR as i64, Change::Watched(false));
    w.sync_all(2 * HOUR as i64, &[r, c]);
    let it = w.item(1);
    Attack {
        id: "A7",
        title: "Mark unwatched also resets progress",
        verdict: Verdict::Holds,
        observed: format!(
            "watched={:?}, position {}: the film starts from the top everywhere",
            it.watched, it.position_secs
        ),
        reproduced: it.watched == Some(false) && it.position_secs == 0,
    }
}

fn rewind_and_play_again() -> Attack {
    let mut w = World::new(Rules::SHIPPED, [0, 0, 0]);
    let a = w.write(0, 0, p(3000));
    let b = w.write(0, MIN as i64, p(1200));
    w.sync_all(HOUR as i64, &[a, b]);
    let rewound = w.item(2).position_secs;
    let mut v = World::new(Rules::SHIPPED, [0, 0, 0]);
    let c = v.write(0, 0, p(7000));
    let r = v.reset(0, DAY as i64);
    let d = v.write(0, DAY as i64, p(120));
    v.sync_all(2 * DAY as i64, &[c, r, d]);
    let again = v.item(2).position_secs;
    Attack {
        id: "A8",
        title: "A rewind sends no reset; Play again does",
        verdict: Verdict::Holds,
        observed: format!(
            "rewind 3000 to 1200: other devices resume at {rewound}. Play again to 120 s: other devices resume at {again}"
        ),
        reproduced: rewound == 3000 && again == 120,
    }
}

fn tie_break() -> Attack {
    let run = |tie, first: usize| {
        let rules = Rules {
            tie,
            ..Rules::SHIPPED
        };
        let hlc = Hlc {
            wall_ms: T0,
            counter: 0,
        };
        let a = hand_event(0, 1, hlc, Change::Rating(1));
        let b = hand_event(1, 2, hlc, Change::Rating(5));
        let mut s = Replica::new(MemoryStore::new(), rules);
        let order = if first == 0 { [&a, &b] } else { [&b, &a] };
        for e in order {
            s.insert(e).expect("memory store");
        }
        s.state().item_view(&item()).rating
    };
    let none = (
        run(TieBreak::FirstArrival, 0),
        run(TieBreak::FirstArrival, 1),
    );
    let shipped = (
        run(TieBreak::DeviceThenEvent, 0),
        run(TieBreak::DeviceThenEvent, 1),
    );
    Attack {
        id: "A9",
        title: "Two writes with the same HLC",
        verdict: Verdict::Holds,
        observed: format!(
            "no tie-break, arrival decides: {none:?} (diverged). Device then event: {shipped:?} (agree)"
        ),
        reproduced: none.0 != none.1 && shipped.0 == shipped.1,
    }
}

fn idempotency_collision() -> Attack {
    // Saved clock lost, and a clock with no battery reboots to the same time.
    let run = |dedup, order: [usize; 2]| {
        let hlc = Hlc {
            wall_ms: T0,
            counter: 0,
        };
        let evs = [
            hand_event(0, 1, hlc, p(1000)),
            hand_event(0, 2, hlc, p(2000)),
        ];
        let mut s = Replica::new(
            MemoryStore::new(),
            Rules {
                dedup,
                ..Rules::SHIPPED
            },
        );
        for i in order {
            s.insert(&evs[i]).expect("memory store");
        }
        s.state().position(&item())
    };
    let a = run(Dedup::ByFields, [0, 1]);
    let b = run(Dedup::ByFields, [1, 0]);
    let c = run(Dedup::ByEventId, [0, 1]);
    Attack {
        id: "A10",
        title: "Idempotency key built from the event's fields, after a lost HLC",
        verdict: Verdict::Holds,
        observed: format!(
            "fields as key: the second event is dropped as a retry, positions {a} or {b} by arrival. Unique event id keeps both: {c}"
        ),
        reproduced: a == 1000 && b == 2000 && c == 2000,
    }
}

fn counter_overflow() -> Attack {
    // While the time is stuck ahead, only the counter moves. A 16-bit counter would wrap.
    let mut clock = Clock::default();
    clock.observe(
        Hlc {
            wall_ms: T0 + YEAR_MS as u64,
            counter: 0,
        },
        T0,
    );
    let mut prev16 = clock.last().counter as u16;
    let mut reports = 0u64;
    let mut t = T0;
    let mut stamps_rise = true;
    let mut last = clock.last();
    loop {
        t += 10_000;
        let now = clock.now(t);
        stamps_rise &= now > last;
        last = now;
        reports += 1;
        let c16 = now.counter as u16;
        if c16 <= prev16 {
            break;
        }
        prev16 = c16;
    }
    let days = reports as f64 * 10.0 / 86_400.0;
    Attack {
        id: "A11",
        title: "The counter while the time is stuck ahead",
        verdict: Verdict::Holds,
        observed: format!(
            "a 16-bit counter would wrap after {reports} reports, about {days:.1} days of playback. This 32-bit counter kept rising: {stamps_rise}"
        ),
        reproduced: stamps_rise && (reports == 65_535 || reports == 65_536),
    }
}

fn poison_spreads() -> Attack {
    let lead = |rules| {
        let mut w = World::new(rules, [YEAR_MS, 0, 0]);
        let bad = w.write(0, 0, Change::Rating(1));
        w.recv(1, MIN as i64, &bad);
        w.devs[1].clock.last().wall_ms as i64 - w.physical(1, MIN as i64) as i64
    };
    let old = lead(SPIKE_PLAN);
    let shipped = lead(Rules::SHIPPED);
    Attack {
        id: "A12",
        title: "One event from a bad clock reaching a healthy device",
        verdict: Verdict::Holds,
        observed: format!(
            "old rule: the healthy clock jumps {} days ahead after one event. Shipped: it stays {} ms from its own time",
            old / DAY as i64,
            shipped
        ),
        reproduced: old >= 364 * DAY as i64 && shipped <= 0,
    }
}

fn wall_at_max() -> Attack {
    let mut unguarded = Clock::default();
    unguarded.observe(
        Hlc {
            wall_ms: u64::MAX,
            counter: u32::MAX - 2,
        },
        T0,
    );
    let times: Vec<Hlc> = (0..4).map(|i| unguarded.now(T0 + i)).collect();
    let stuck = times.windows(2).any(|w| w[0] >= w[1]);
    let mut guarded = Clock::default();
    guarded.observe_checked(
        Hlc {
            wall_ms: u64::MAX,
            counter: u32::MAX - 2,
        },
        T0,
        T0,
    );
    let fine = guarded.now(T0 + 1).wall_ms == T0 + 1;
    Attack {
        id: "A13",
        title: "A corrupt event with the largest possible time",
        verdict: Verdict::Holds,
        observed: format!(
            "with no check, times stop rising: {stuck}. With the sanity limit, the clock is unharmed: {fine}"
        ),
        reproduced: stuck && fine,
    }
}

fn compaction_latest() -> Attack {
    // "Compacted to the latest per item". The user rewinds, offline.
    let story = |mode| {
        let mut w = World::new(Rules::SHIPPED, [0, 0, 0]);
        let a = w.write(0, 0, p(3000));
        let b = w.write(0, MIN as i64, p(1200));
        let queue = vec![a, b];
        let drop = droppable(&queue, mode);
        let sent: Vec<Event> = queue
            .into_iter()
            .filter(|e| !drop.contains(&e.id))
            .collect();
        let n = sent.len();
        w.sync_all(HOUR as i64, &sent);
        (
            n,
            w.item(1).position_secs,
            w.item(0).position_secs,
            w.agree(),
        )
    };
    let (n, others, own, agree) = story(QueueCompaction::LatestPerItem);
    let (n2, others2, _, agree2) = story(QueueCompaction::NonRedundant);
    Attack {
        id: "A14",
        title: "Queue compaction to the latest, after a rewind",
        verdict: Verdict::Holds,
        observed: format!(
            "latest per item sends {n}; others get {others}, this device keeps {own}, agree={agree}. Shipped sends {n2}; all get {others2}, agree={agree2}"
        ),
        reproduced: n == 1
            && others == 1200
            && own == 3000
            && !agree
            && n2 == 2
            && others2 == 3000
            && agree2,
    }
}

fn compaction_max() -> Attack {
    // Offline: watch to 3000, Start over, watch to 100. Keep-the-largest keeps 3000.
    let story = |mode| {
        let mut w = World::new(Rules::SHIPPED, [0, 0, 0]);
        let a = w.write(0, 0, p(3000));
        let r = w.reset(0, MIN as i64);
        let b = w.write(0, 2 * MIN as i64, p(100));
        let queue = vec![a, r, b];
        let drop = droppable(&queue, mode);
        let sent: Vec<Event> = queue
            .into_iter()
            .filter(|e| !drop.contains(&e.id))
            .collect();
        w.sync_all(HOUR as i64, &sent);
        (w.item(1).position_secs, w.item(0).position_secs)
    };
    let bad = story(QueueCompaction::LargestOnly);
    let good = story(QueueCompaction::NonRedundant);
    Attack {
        id: "A15",
        title: "Queue compaction to the largest position, across a reset",
        verdict: Verdict::Holds,
        observed: format!(
            "largest only: others {}, this device {}. Shipped: others {}, this device {}",
            bad.0, bad.1, good.0, good.1
        ),
        reproduced: bad.0 == 0 && bad.1 == 100 && good == (100, 100),
    }
}

fn tombstone_gc() -> Attack {
    // A device is offline holding old progress. The server's compaction runs meanwhile.
    let story = |mode| {
        let mut w = World::new(Rules::SHIPPED, [0, 0, 0]);
        let old = w.write(2, 0, p(3000));
        // The reset's device had seen this progress already, by an earlier sync.
        w.recv(0, 0, &old);
        let r = w.reset(0, HOUR as i64);
        w.recv(1, 2 * HOUR as i64, &r);
        let mut server = ServerLog::new(ServerConfig::default());
        server.ingest(r, T0 + HOUR);
        server.compact(T0 + 9 * DAY, mode);
        server.ingest(old.clone(), T0 + 30 * DAY); // Arrives on day 30.
        w.recv(1, 30 * DAY as i64, &old);
        (
            server.state().position(&item()),
            w.devs[1].replica.state().position(&item()),
        )
    };
    let dropped = story(Compaction::DropOldMarkers);
    let kept = story(Compaction::KeepNeeded);
    Attack {
        id: "A16",
        title: "Server compacts, then a long-offline device returns with old progress",
        verdict: Verdict::Holds,
        observed: format!(
            "forgetting the reset: server {}, device {}, they never agree. Shipped: server {}, device {}",
            dropped.0, dropped.1, kept.0, kept.1
        ),
        reproduced: dropped == (3000, 0) && kept == (0, 0),
    }
}

fn cursor_as_time() -> Attack {
    let mut w = World::new(Rules::SHIPPED, [0, 0, 0]);
    let late = w.write(1, 0, p(3000)); // Written offline, sent later.
    let fresh = w.write(0, HOUR as i64, p(10));
    let cursor: Order = fresh.order();
    let time_cursor_finds_it = late.order() > cursor;
    let mut server = ServerLog::new(ServerConfig::default());
    server.ingest(fresh, T0 + HOUR);
    let c = server.pull(Default::default(), 10, T0 + HOUR).next_cursor;
    server.ingest(late.clone(), T0 + 2 * HOUR);
    let page = server.pull(c, 10, T0 + 2 * HOUR);
    Attack {
        id: "A17",
        title: "Pull cursor as a time, against the arrival cursor",
        verdict: Verdict::Holds,
        observed: format!(
            "a time cursor finds the late event: {time_cursor_finds_it}. The arrival cursor finds it: {}",
            page.events.contains(&late)
        ),
        reproduced: !time_cursor_finds_it && page.events.contains(&late),
    }
}

fn doc_conflict_lww() -> Attack {
    let story = |progress| {
        let mut w = World::new(
            Rules {
                progress,
                ..Rules::SHIPPED
            },
            [0, 0, 0],
        );
        let a = w.write(0, 0, p(3000));
        let b = w.write(1, MIN as i64, p(300));
        w.sync_all(HOUR as i64, &[a, b]);
        w.item(2).position_secs
    };
    let shipped = story(ProgressRule::MaxPosition);
    let tech = story(ProgressRule::LastWriterWins);
    Attack {
        id: "A18",
        title: "Tech-stack §4.12 says last writer wins for position",
        verdict: Verdict::Holds,
        observed: format!(
            "max position gives {shipped}. Last writer wins gives {tech}, losing 2700 s, so §4.12 is wrong"
        ),
        reproduced: shipped == 3000 && tech == 300,
    }
}

fn long_offline() -> Attack {
    let mut w = World::new(Rules::SHIPPED, [10 * MIN as i64, -10 * MIN as i64, 0]);
    let a = w.write(1, 0, p(5000));
    let b = w.write(0, 30 * DAY as i64, p(200));
    let c = w.write(0, 30 * DAY as i64, Change::Rating(4));
    let d = w.write(1, MIN as i64, Change::Rating(2));
    w.sync_all(30 * DAY as i64 + MIN as i64, &[a, b, c, d]);
    let it = w.item(2);
    Attack {
        id: "A19",
        title: "30 days offline with ±10 min skew",
        verdict: Verdict::Holds,
        observed: format!(
            "old progress survives ({}) and the newer rating wins ({:?}). Agree={}",
            it.position_secs,
            it.rating,
            w.agree()
        ),
        reproduced: it.position_secs == 5000 && it.rating == Some(4) && w.agree(),
    }
}

fn newest_reset_only_is_not_enough() -> Attack {
    // New since the spike. A saw progress up to seq 9. B, later by the clock, saw only up
    // to seq 4. With DR-52, the older reset is the one clearing seqs 5 to 9.
    let story = |mode| {
        let t = |ms: u64| Hlc {
            wall_ms: T0 + ms,
            counter: 0,
        };
        let progress = hand_event(3, 9, t(0), p(3000));
        let older = hand_event(
            1,
            1,
            t(10),
            Change::Reset {
                seen: vec![(DeviceId(3), 9)],
            },
        );
        let newer = hand_event(
            2,
            1,
            t(20),
            Change::Reset {
                seen: vec![(DeviceId(3), 4)],
            },
        );
        let mut server = ServerLog::new(ServerConfig::default());
        for e in [progress, older, newer] {
            server.ingest(e, T0);
        }
        server.compact(T0 + 1, mode);
        let page = server.pull(Default::default(), 100, T0 + 1);
        let mut fresh = Replica::new(MemoryStore::new(), Rules::SHIPPED);
        for e in &page.events {
            fresh.insert(e).expect("memory store");
        }
        (
            server.state().position(&item()),
            fresh.state().position(&item()),
        )
    };
    let only_newest = story(Compaction::KeepNewestResetOnly);
    let shipped = story(Compaction::KeepNeeded);
    Attack {
        id: "A20",
        title: "Keeping only the newest reset is not enough with DR-52",
        verdict: Verdict::Holds,
        observed: format!(
            "newest only: server {}, a fresh device {}, they disagree. Shipped keeps every reset that holds a mark: server {}, fresh device {}",
            only_newest.0, only_newest.1, shipped.0, shipped.1
        ),
        reproduced: only_newest == (0, 3000) && shipped == (0, 0),
    }
}
