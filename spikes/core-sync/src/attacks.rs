//! Hand-written attacks. Each one builds the smallest story that shows a rule
//! holding, losing progress, or being undefined. `reproduced` is what the test
//! suite asserts, so a change in behaviour shows up as a failing test.
use crate::hlc::{Clock, Hlc};
use crate::merge::*;
use crate::sim::{DURATION, T0, WATCHED_POS, YEAR_MS};

const SEC: i64 = 1000;
const MIN: i64 = 60 * SEC;
const HOUR: i64 = 60 * MIN;
const DAY: i64 = 24 * HOUR;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verdict {
    /// The rule behaves correctly under this attack.
    Holds,
    /// The plain reading of the plan loses progress or user intent.
    Loses,
    /// The plans do not settle the answer, and at least one reading goes wrong.
    Ambiguous,
}

pub struct Attack {
    pub id: &'static str,
    pub title: &'static str,
    pub verdict: Verdict,
    pub observed: String,
    pub reproduced: bool,
}

struct Dev {
    id: u8,
    skew: i64,
    clock: Clock,
    store: Store,
}

struct World {
    next: u32,
    devs: Vec<Dev>,
}

impl World {
    fn new(rules: Rules, skews: [i64; 3]) -> Self {
        let devs = (0..3)
            .map(|i| Dev { id: i as u8, skew: skews[i], clock: Clock::default(), store: Store::new(rules) })
            .collect();
        World { next: 0, devs }
    }
    fn pt(&self, d: usize, at: i64) -> u64 {
        (T0 as i64 + at + self.devs[d].skew).max(0) as u64
    }
    /// Device `d` writes an event at true time T0 + `at` ms.
    fn write(&mut self, d: usize, at: i64, entity: u16, payload: Payload) -> Event {
        let pt = self.pt(d, at);
        let id = self.next;
        self.next += 1;
        let dev = &mut self.devs[d];
        let e = Event { id, hlc: dev.clock.now(pt), device: dev.id, entity, payload };
        dev.store.insert(&e);
        e
    }
    fn reset(&mut self, d: usize, at: i64, entity: u16) -> Event {
        let seen = self.devs[d].store.seen_for(entity);
        self.write(d, at, entity, Payload::Reset { seen })
    }
    fn recv(&mut self, d: usize, at: i64, e: &Event) {
        let pt = self.pt(d, at);
        let dev = &mut self.devs[d];
        dev.clock.observe(e.hlc, pt);
        dev.store.insert(e);
    }
    fn sync_all(&mut self, at: i64, events: &[Event]) {
        for d in 0..self.devs.len() {
            for e in events {
                self.recv(d, at, e);
            }
        }
    }
    fn item(&self, d: usize, entity: u16) -> ItemView {
        self.devs[d].store.view().items.get(&entity).cloned().unwrap_or_default()
    }
    fn agree(&self) -> bool {
        let v = self.devs[0].store.view();
        self.devs.iter().all(|d| d.store.view() == v)
    }
}

const P: fn(u32) -> Payload = |pos| Payload::Progress { pos };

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
    ]
}

fn future_reset() -> Attack {
    // The phone's clock is a year ahead. Someone presses Start over on it. An hour
    // later, on the offline TV with a correct clock, someone watches to 3000 s.
    let story = |rules| {
        let mut w = World::new(rules, [YEAR_MS, 0, 0]);
        let r = w.reset(0, 0, 1);
        let p = w.write(1, HOUR, 1, P(3000));
        w.sync_all(2 * HOUR, &[r, p]);
        (w.item(0, 1).position, w.agree())
    };
    let (plan, agree) = story(Rules::PLAN);
    let (obs, _) = story(Rules { reset: ResetRule::Observed, ..Rules::PLAN });
    Attack {
        id: "A1",
        title: "Start over on a device one year ahead, later progress elsewhere",
        verdict: Verdict::Loses,
        observed: format!("plan rule: devices agree={agree}, position {plan} (3000 s lost). Observed-reset candidate: {obs}"),
        reproduced: plan == 0 && agree && obs == 3000,
    }
}

fn past_reset() -> Attack {
    // A TV with no battery clock boots 30 years in the past and has not synced.
    let mut w = World::new(Rules::PLAN, [0, -30 * YEAR_MS, 0]);
    let p = w.write(0, 0, 1, P(3000));
    let r = w.reset(1, MIN, 1);
    w.sync_all(HOUR, &[p.clone(), r]);
    let ignored = w.item(0, 1).position;
    // The same TV, once it has seen the progress, is ordered correctly.
    let mut w2 = World::new(Rules::PLAN, [0, -30 * YEAR_MS, 0]);
    let p2 = w2.write(0, 0, 1, P(3000));
    w2.recv(1, MIN, &p2);
    let r2 = w2.reset(1, MIN, 1);
    w2.sync_all(HOUR, &[p2, r2]);
    let honoured = w2.item(0, 1).position;
    Attack {
        id: "A2",
        title: "Start over on a device 30 years behind",
        verdict: Verdict::Loses,
        observed: format!("unsynced: reset silently ignored, position {ignored}. After seeing the progress: reset honoured, position {honoured}"),
        reproduced: ignored == 3000 && honoured == 0,
    }
}

fn concurrent_reset() -> Attack {
    // Perfect clocks. TV (offline) watches to 3000, then one minute later the phone
    // presses Start over without having seen that. Which should win?
    let story = |rules| {
        let mut w = World::new(rules, [0, 0, 0]);
        let p = w.write(1, 0, 1, P(3000));
        let r = w.reset(0, MIN, 1);
        w.sync_all(HOUR, &[p, r]);
        w.item(0, 1).position
    };
    let plan = story(Rules::PLAN);
    let obs = story(Rules { reset: ResetRule::Observed, ..Rules::PLAN });
    Attack {
        id: "A3",
        title: "Start over racing unseen earlier progress, perfect clocks",
        verdict: Verdict::Ambiguous,
        observed: format!("plan rule wipes it: position {plan}. Observed-reset keeps it: position {obs}. The plans do not say which is meant"),
        reproduced: plan == 0 && obs == 3000,
    }
}

fn future_unwatched() -> Attack {
    let mut w = World::new(Rules::PLAN, [YEAR_MS, 0, 0]);
    let a = w.write(0, 0, 1, Payload::Watched(false));
    let b = w.write(1, DAY, 1, Payload::Watched(true));
    w.sync_all(2 * DAY, &[a, b]);
    let v = w.item(2, 1).watched;
    // Once the device has seen the bad time, its next write wins again.
    let c = w.write(1, 3 * DAY, 1, Payload::Watched(true));
    w.sync_all(3 * DAY, &[c]);
    Attack {
        id: "A4",
        title: "Mark unwatched from a future clock against a later mark watched",
        verdict: Verdict::Loses,
        observed: format!("after sync watched={v:?}: the truly later write lost. A new write after syncing wins: {:?}", w.item(2, 1).watched),
        reproduced: v == Some(false) && w.item(2, 1).watched == Some(true),
    }
}

fn future_tombstone() -> Attack {
    let mut w = World::new(Rules::PLAN, [YEAR_MS, 0, 0]);
    let t = w.write(0, 0, 1, Payload::CwRemove);
    let p = w.write(1, DAY, 1, P(3000));
    w.sync_all(2 * DAY, &[t, p]);
    let it = w.item(1, 1);
    let hidden = !it.in_continue_watching();
    let p2 = w.write(1, 3 * DAY, 1, P(3010));
    w.sync_all(3 * DAY, &[p2]);
    Attack {
        id: "A5",
        title: "Continue Watching removal from a future clock against later progress",
        verdict: Verdict::Loses,
        observed: format!(
            "position kept ({}) but item hidden from Continue Watching={hidden}. Next report after syncing brings it back={}",
            it.position,
            w.item(1, 1).in_continue_watching()
        ),
        reproduced: hidden && it.position == 3000 && w.item(1, 1).in_continue_watching(),
    }
}

fn unwatched_vs_later_finish() -> Attack {
    // Inside the ±10 min skew the plans accept: the TV truly finishes the film 5 min
    // after the phone's Mark unwatched, but its clock is 10 min slow.
    let mut w = World::new(Rules::PLAN, [0, -10 * MIN, 0]);
    let a = w.write(0, 0, 1, Payload::Watched(false));
    let b = w.write(1, 5 * MIN, 1, P(WATCHED_POS + 300));
    let c = w.write(1, 5 * MIN, 1, Payload::Watched(true));
    w.sync_all(HOUR, &[a, b, c]);
    let it = w.item(0, 1);
    Attack {
        id: "A6",
        title: "Mark unwatched against a later finish, within ±10 min skew",
        verdict: Verdict::Ambiguous,
        observed: format!(
            "watched={:?} with position {} of {DURATION}. LWW says unwatched. Tech-stack §4.12 says \"played beats a stale in progress\". The film also stays past the 90% point yet unwatched",
            it.watched, it.position
        ),
        reproduced: it.watched == Some(false) && it.position > WATCHED_POS,
    }
}

fn unwatched_keeps_position() -> Attack {
    let mut w = World::new(Rules::PLAN, [0, 0, 0]);
    let a = w.write(1, 0, 1, P(7000));
    let b = w.write(1, 0, 1, Payload::Watched(true));
    w.sync_all(MIN, &[a, b]);
    let c = w.write(0, HOUR, 1, Payload::Watched(false));
    w.sync_all(2 * HOUR, &[c]);
    let it = w.item(1, 1);
    Attack {
        id: "A7",
        title: "Does Mark unwatched also reset progress?",
        verdict: Verdict::Ambiguous,
        observed: format!(
            "the plans are silent. Field rules alone give watched={:?}, position {}: Play resumes 200 s from the end. If the server derives watched from the 90% rule, the flag flips back",
            it.watched, it.position
        ),
        reproduced: it.watched == Some(false) && it.position == 7000,
    }
}

fn rewind_and_play_again() -> Attack {
    let mut w = World::new(Rules::PLAN, [0, 0, 0]);
    let a = w.write(0, 0, 1, P(3000));
    let b = w.write(0, MIN, 1, P(1200));
    w.sync_all(HOUR, &[a, b]);
    let rewound = w.item(2, 1).position;
    let mut v = World::new(Rules::PLAN, [0, 0, 0]);
    let c = v.write(0, 0, 1, P(7000));
    let d = v.write(0, DAY, 1, P(120));
    v.sync_all(2 * DAY, &[c, d]);
    let again = v.item(2, 1).position;
    Attack {
        id: "A8",
        title: "Rewind, or Play again, with no explicit reset",
        verdict: Verdict::Ambiguous,
        observed: format!("rewind 3000 to 1200 and stop: other devices resume at {rewound}. Play again to 120 s: other devices resume at {again}. Only an explicit reset can move position back, and the plans do not list which actions send one"),
        reproduced: rewound == 3000 && again == 7000,
    }
}

fn tie_break() -> Attack {
    let run = |tie, first: usize| {
        let rules = Rules { tie, ..Rules::PLAN };
        let hlc = Hlc { wall: T0, counter: 0 };
        let a = Event { id: 1, hlc, device: 0, entity: 1, payload: Payload::Rating(1) };
        let b = Event { id: 2, hlc, device: 1, entity: 1, payload: Payload::Rating(5) };
        let mut s = Store::new(rules);
        if first == 0 {
            s.insert(&a);
            s.insert(&b);
        } else {
            s.insert(&b);
            s.insert(&a);
        }
        s.view().items[&1].rating
    };
    let none = (run(TieBreak::FirstArrival, 0), run(TieBreak::FirstArrival, 1));
    let dev = (run(TieBreak::DeviceThenId, 0), run(TieBreak::DeviceThenId, 1));
    Attack {
        id: "A9",
        title: "Two writes with the same HLC",
        verdict: Verdict::Ambiguous,
        observed: format!("no tie-break rule is written down. Without one, arrival order decides: {none:?} (diverged). With device then id: {dev:?} (agree)"),
        reproduced: none.0 != none.1 && dev.0 == dev.1,
    }
}

fn idempotency_collision() -> Attack {
    // Cache purge loses the HLC, and a clock with no battery reboots to the same time.
    let run = |dedup, order: [usize; 2]| {
        let hlc = Hlc { wall: T0, counter: 0 };
        let evs = [
            Event { id: 1, hlc, device: 0, entity: 1, payload: P(1000) },
            Event { id: 2, hlc, device: 0, entity: 1, payload: P(2000) },
        ];
        let mut s = Store::new(Rules { dedup, ..Rules::PLAN });
        for i in order {
            s.insert(&evs[i]);
        }
        s.position(1)
    };
    let a = run(Dedup::ByTuple, [0, 1]);
    let b = run(Dedup::ByTuple, [1, 0]);
    let c = run(Dedup::ById, [0, 1]);
    Attack {
        id: "A10",
        title: "Idempotency key built from the event tuple, after a lost HLC",
        verdict: Verdict::Ambiguous,
        observed: format!("key (entity, field, HLC, device): the second event is dropped as a retry, positions {a} or {b} by arrival. A unique event id keeps both: {c}. core/03 §4.2 does not say how keys are made"),
        reproduced: a == 1000 && b == 2000 && c == 2000,
    }
}

fn counter_overflow() -> Attack {
    // A common layout packs the HLC as 48 + 16 bits. The plans give no layout.
    // While wall is stuck in the future, only the counter moves.
    let mut clock = Clock::default();
    let mut rx = Clock::default();
    let bad = rx.now(T0 + YEAR_MS as u64);
    clock.observe(bad, T0);
    let mut prev = clock.last.counter as u16;
    let mut reports = 0u64;
    let mut t = T0;
    loop {
        t += 10_000;
        let c = clock.now(t).counter as u16;
        reports += 1;
        if c <= prev {
            break;
        }
        prev = c;
    }
    let days = reports as f64 * 10.0 / 86_400.0;
    Attack {
        id: "A11",
        title: "16-bit counter while the wall time is stuck ahead",
        verdict: Verdict::Ambiguous,
        observed: format!("one report every 10 s wraps a 16-bit counter after {reports} reports, about {days:.1} days of playback, and newer events then sort as older. The plans give no bit layout; this spike uses 32 bits"),
        reproduced: reports == 65_535 || reports == 65_536,
    }
}

fn poison_spreads() -> Attack {
    let mut w = World::new(Rules::PLAN, [YEAR_MS, 0, 0]);
    let bad = w.write(0, 0, 1, Payload::Rating(1));
    w.recv(1, MIN, &bad);
    w.devs[0].skew = 0; // Device 0's clock is now fixed, but its HLC has saved the bad time.
    let lead_good = w.devs[1].clock.last.wall as i64 - w.pt(1, MIN) as i64;
    let pt0 = w.pt(0, MIN);
    let lead_fixed = w.devs[0].clock.now(pt0).wall as i64 - pt0 as i64;
    let d2 = w.write(2, DAY, 1, Payload::Rating(5)); // Truly later, has not synced.
    let d1 = w.write(1, 2 * MIN, 1, Payload::Rating(3));
    w.sync_all(2 * DAY, &[bad, d2, d1]);
    let rating = w.item(2, 1).rating;
    Attack {
        id: "A12",
        title: "One event from a bad clock spreads to healthy devices",
        verdict: Verdict::Loses,
        observed: format!(
            "healthy device's HLC is {} days ahead after one pull; the bad device stays {} days ahead after its clock is fixed. A truly later rating from an unsynced device lost (final {rating:?}). Nothing in the plans bounds or recovers this",
            lead_good / DAY, lead_fixed / DAY
        ),
        reproduced: lead_good >= 364 * DAY && lead_fixed >= 364 * DAY && rating == Some(3),
    }
}

fn wall_at_max() -> Attack {
    let mut c = Clock::default();
    c.observe(Hlc { wall: u64::MAX, counter: u32::MAX - 2 }, T0);
    let times: Vec<Hlc> = (0..4).map(|i| c.now(T0 + i)).collect();
    let stuck = times.windows(2).any(|w| w[0] >= w[1]);
    Attack {
        id: "A13",
        title: "A corrupt event with the largest possible time",
        verdict: Verdict::Loses,
        observed: format!("no panic, but the HLC can never advance again. Times stop increasing: {stuck}. Order falls back to device id for every later write"),
        reproduced: stuck && c.last.wall == u64::MAX,
    }
}

fn compaction_latest() -> Attack {
    // core/03 §2.2: "compacted to the latest per item". The user rewinds, offline.
    let mut w = World::new(Rules::PLAN, [0, 0, 0]);
    let a = w.write(0, 0, 1, P(3000));
    let b = w.write(0, MIN, 1, P(1200));
    let mut out = vec![a, b];
    compact(&mut out, Compact::Latest);
    let sent = out.len();
    w.sync_all(HOUR, &out);
    let mut f = World::new(Rules::PLAN, [0, 0, 0]);
    let c = f.write(0, 0, 1, P(3000));
    let d = f.write(0, MIN, 1, P(1200));
    let mut out2 = vec![c, d];
    compact(&mut out2, Compact::Frontier);
    let sent2 = out2.len();
    f.sync_all(HOUR, &out2);
    Attack {
        id: "A14",
        title: "Queue compaction to the latest, after a rewind",
        verdict: Verdict::Loses,
        observed: format!("sends {sent} event; others get {}, this device keeps {}: devices disagree and 1800 s is lost. Frontier compaction sends {sent2} and all get {}. CORE-120's \"10 updates push as one\" holds only with no rewind or reset", w.item(1, 1).position, w.item(0, 1).position, f.item(1, 1).position),
        reproduced: sent == 1 && w.item(1, 1).position == 1200 && w.item(0, 1).position == 3000 && !w.agree() && f.item(1, 1).position == 3000,
    }
}

fn compaction_max() -> Attack {
    // Offline: watch to 3000, Start over, watch to 100. Keep-the-largest keeps 3000.
    let mut w = World::new(Rules::PLAN, [0, 0, 0]);
    let a = w.write(0, 0, 1, P(3000));
    let r = w.reset(0, MIN, 1);
    let b = w.write(0, 2 * MIN, 1, P(100));
    let mut out = vec![a, r, b];
    compact(&mut out, Compact::Max);
    w.sync_all(HOUR, &out);
    Attack {
        id: "A15",
        title: "Queue compaction to the largest position, across a reset",
        verdict: Verdict::Ambiguous,
        observed: format!("others get position {}, this device keeps {}: the 100 s made after the reset is lost", w.item(1, 1).position, w.item(0, 1).position),
        reproduced: w.item(1, 1).position == 0 && w.item(0, 1).position == 100,
    }
}

fn tombstone_gc() -> Attack {
    // Device 2 is offline for 30 days holding old progress. Meanwhile the server's
    // compaction removes the 8-day-old reset. A device that already applied it keeps it.
    let mut w = World::new(Rules::PLAN, [0, 0, 0]);
    let old = w.write(2, 0, 1, P(3000));
    let r = w.reset(0, HOUR, 1);
    w.recv(1, 2 * HOUR, &r);
    let mut server = Store::new(Rules::PLAN);
    server.insert(&r);
    server.remove_and_rebuild(&[r.id].into_iter().collect());
    server.insert(&old); // Arrives on day 30.
    w.recv(1, 30 * DAY, &old);
    Attack {
        id: "A16",
        title: "Server forgets a reset, then a long-offline device returns",
        verdict: Verdict::Ambiguous,
        observed: format!("server resurrects position {}; a device that kept the reset shows {}: they never agree again. The plans give compaction no horizon or rule for keeping resets and tombstones", server.position(1), w.devs[1].store.position(1)),
        reproduced: server.position(1) == 3000 && w.devs[1].store.position(1) == 0,
    }
}

fn cursor_as_time() -> Attack {
    let mut w = World::new(Rules::PLAN, [0, 0, 0]);
    let late = w.write(1, 0, 1, P(3000)); // Written offline, sent later.
    let fresh = w.write(0, HOUR, 2, P(10));
    w.recv(2, 2 * HOUR, &fresh);
    let cursor = fresh.order();
    let would_pull = late.order() > cursor;
    Attack {
        id: "A17",
        title: "Pull cursor kept as an HLC time",
        verdict: Verdict::Ambiguous,
        observed: format!("an offline event older than the cursor is never pulled ({would_pull}), so that device misses it forever. The cursor must be the server's arrival order; the plans say only \"cursor\""),
        reproduced: !would_pull,
    }
}

fn doc_conflict_lww() -> Attack {
    let story = |progress| {
        let mut w = World::new(Rules { progress, ..Rules::PLAN }, [0, 0, 0]);
        let a = w.write(0, 0, 1, P(3000));
        let b = w.write(1, MIN, 1, P(300));
        w.sync_all(HOUR, &[a, b]);
        w.item(2, 1).position
    };
    let plan = story(ProgressRule::MaxPosition);
    let tech = story(ProgressRule::Lww);
    Attack {
        id: "A18",
        title: "The documents disagree: max position or last writer wins",
        verdict: Verdict::Ambiguous,
        observed: format!("plans/02 and core/03 (max position) give {plan}. docs/tech-stack-evaluation §4.12 (last writer wins) gives {tech}, losing 2700 s"),
        reproduced: plan == 3000 && tech == 300,
    }
}

fn long_offline() -> Attack {
    let mut w = World::new(Rules::PLAN, [10 * MIN, -10 * MIN, 0]);
    let a = w.write(1, 0, 1, P(5000));
    let b = w.write(0, 30 * DAY, 1, P(200));
    let c = w.write(0, 30 * DAY, 1, Payload::Rating(4));
    let d = w.write(1, MIN, 1, Payload::Rating(2));
    w.sync_all(30 * DAY + MIN, &[a, b, c, d]);
    let it = w.item(2, 1);
    Attack {
        id: "A19",
        title: "30 days offline with ±10 min skew",
        verdict: Verdict::Holds,
        observed: format!("old progress survives ({}) and the newer rating wins ({:?}). Devices agree={}", it.position, it.rating, w.agree()),
        reproduced: it.position == 5000 && it.rating == Some(4) && w.agree(),
    }
}
