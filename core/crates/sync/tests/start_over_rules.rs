//! CORE-148: both Start over rules from DR-52, side by side.
//!
//! Rule B (`SeenPerDevice`) ships as Claude's working call. Rule A (`EarlierTimestamp`)
//! stays one line away in `rules::START_OVER_RULE` until Sean chooses. These tests hold
//! both rules to their own definitions, show both converge under reordering, repeats and
//! any clock skew, and show the one way they differ: rule A can lose truly later progress,
//! rule B never does.

use core_sync::rules::ResetRule;
use core_sync::{
    Change, DeviceId, EngineConfig, Event, EventId, Hlc, ItemId, MemoryStore, Order, Payload,
    ProfileId, Replica, Rules, START_OVER_RULE, ServerConfig, ServerLog, SyncEngine, SyncStore,
    UserAction,
};

const PROFILE: ProfileId = ProfileId(1);
const T0: u64 = 1_800_000_000_000;
const SEC: u64 = 1000;
const MIN: u64 = 60 * SEC;
const HOUR: u64 = 60 * MIN;
const DAY: u64 = 24 * HOUR;
const YEAR: u64 = 365 * DAY;
const TRIES: usize = 3000;
const RULE_A: Rules = Rules::with_start_over(ResetRule::EarlierTimestamp);
const RULE_B: Rules = Rules::with_start_over(ResetRule::SeenPerDevice);

/// SplitMix64, so a seed gives the same run on any machine.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: u64) -> u64 {
        if n == 0 { 0 } else { self.next() % n }
    }
    fn chance(&mut self, pct: u64) -> bool {
        self.below(100) < pct
    }
    fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            let j = self.below(i as u64 + 1) as usize;
            v.swap(i, j);
        }
    }
}

fn film() -> ItemId {
    ItemId::from("film")
}

// ---------------------------------------------------------------------------------------
// Merge level: random logs, with times spread as widely as a year.

/// Up to 40 events on one item from 3 devices. Ids are unique, as real ids are. Each
/// device's times rise with its sequence number, then a per-device skew is added.
fn random_log(rng: &mut Rng) -> Vec<Event> {
    let spread = [10, 10 * MIN, 7 * DAY, YEAR][rng.below(4) as usize];
    let skew: Vec<u64> = (0..3).map(|_| rng.below(spread)).collect();
    let n = 1 + rng.below(40);
    let mut next_seq = [0u64; 3];
    let mut true_time = 0u64;
    (0..n)
        .map(|_| {
            let d = rng.below(3) as usize;
            true_time += rng.below(5 * MIN);
            let seq = next_seq[d];
            next_seq[d] += 1;
            let change = if rng.chance(25) {
                let mut seen = Vec::new();
                for x in 0..3u64 {
                    if rng.chance(60) {
                        seen.push((DeviceId(x), rng.below(n)));
                    }
                }
                Change::Reset { seen }
            } else {
                Change::Progress {
                    position_secs: rng.below(7200) as u32,
                }
            };
            Event {
                id: EventId {
                    device: DeviceId(d as u64),
                    seq,
                },
                hlc: Hlc {
                    wall_ms: T0 + true_time + skew[d],
                    counter: rng.below(2) as u32,
                },
                profile: PROFILE,
                payload: Payload::Item {
                    item: film(),
                    change,
                },
            }
        })
        .collect()
}

fn progress_of(e: &Event) -> Option<u32> {
    match e.change() {
        Some(Change::Progress { position_secs }) => Some(*position_secs),
        _ => None,
    }
}

/// Rule A by its definition: the largest progress newer than the newest reset.
fn rule_a_by_definition(log: &[Event]) -> u32 {
    let newest_reset: Option<Order> = log
        .iter()
        .filter(|e| matches!(e.change(), Some(Change::Reset { .. })))
        .map(Event::order)
        .max();
    log.iter()
        .filter(|e| newest_reset.is_none_or(|r| e.order() > r))
        .filter_map(progress_of)
        .max()
        .unwrap_or(0)
}

/// Rule B by its definition: the largest progress no reset names.
fn rule_b_by_definition(log: &[Event]) -> u32 {
    let named = |p: &Event| {
        log.iter().any(|r| match r.change() {
            Some(Change::Reset { seen }) => seen
                .iter()
                .any(|(d, s)| *d == p.id.device && p.id.seq <= *s),
            _ => false,
        })
    };
    log.iter()
        .filter(|e| !named(e))
        .filter_map(progress_of)
        .max()
        .unwrap_or(0)
}

fn merged(rules: Rules, events: &[Event]) -> Replica<MemoryStore> {
    let mut r = Replica::new(MemoryStore::new(), rules);
    for e in events {
        r.insert(e).unwrap();
    }
    r
}

#[test]
fn both_rules_match_their_definition_in_any_order_with_repeats_at_any_skew() {
    let mut rng = Rng(148);
    for (rules, definition) in [
        (RULE_A, rule_a_by_definition as fn(&[Event]) -> u32),
        (RULE_B, rule_b_by_definition),
    ] {
        for _ in 0..TRIES {
            let log = random_log(&mut rng);
            let mut delivered = log.clone();
            delivered.extend(log.iter().filter(|_| rng.chance(30)).cloned());
            rng.shuffle(&mut delivered);
            let a = merged(rules, &log);
            let b = merged(rules, &delivered);
            assert_eq!(a.state().view(), b.state().view(), "{:?}", rules.reset);
            assert_eq!(
                a.state().position(&film()),
                definition(&log),
                "{:?}",
                rules.reset
            );
        }
    }
}

/// Server compaction keeps only what the summary needs. A device that starts from the
/// compacted log must reach the same answer, under either rule.
#[test]
fn both_rules_survive_server_compaction() {
    let mut rng = Rng(152);
    for rules in [RULE_A, RULE_B] {
        for _ in 0..TRIES {
            let log = random_log(&mut rng);
            let full = merged(rules, &log);
            let keep = full.state().needed_events(true);
            let compacted: Vec<Event> = log
                .iter()
                .filter(|e| keep.contains(&e.id))
                .cloned()
                .collect();
            let from_compacted = merged(rules, &compacted);
            assert_eq!(
                full.state().position(&film()),
                from_compacted.state().position(&film()),
                "{:?}",
                rules.reset
            );
        }
    }
}

/// Rule A's summary only keeps progress that can still decide the answer, so it stays
/// small however long the log grows.
#[test]
fn rule_a_keeps_a_bounded_summary() {
    let mut r = Replica::new(MemoryStore::new(), RULE_A);
    for seq in 0..10_000u64 {
        let e = Event {
            id: EventId {
                device: DeviceId(seq % 3),
                seq,
            },
            hlc: Hlc {
                wall_ms: T0 + seq * SEC,
                counter: 0,
            },
            profile: PROFILE,
            payload: Payload::Item {
                item: film(),
                change: Change::Progress {
                    position_secs: (seq % 7200) as u32,
                },
            },
        };
        r.insert(&e).unwrap();
    }
    assert!(r.state().needed_events(true).len() <= 2);
}

// ---------------------------------------------------------------------------------------
// Device level: real engines and a real server, with one device's clock wrong.

fn device(id: u64, rules: Rules) -> SyncEngine<MemoryStore> {
    let config = EngineConfig {
        rules,
        ..EngineConfig::new(PROFILE)
    };
    SyncEngine::open(MemoryStore::new(), config, || DeviceId(id)).unwrap()
}

fn server(rules: Rules) -> ServerLog {
    ServerLog::new(ServerConfig {
        rules,
        ..ServerConfig::default()
    })
}

/// Push, then pull everything: the order on reconnect.
fn sync<S: SyncStore>(d: &mut SyncEngine<S>, server: &mut ServerLog, true_now: u64, clock: u64) {
    let batch = d.next_push().unwrap();
    let reply = server.push(batch, true_now);
    d.acknowledge(&reply.acknowledged).unwrap();
    loop {
        let page = server.pull(d.cursor().unwrap(), 100, true_now);
        let done = page.events.is_empty();
        d.apply_pull(&page, clock).unwrap();
        if done {
            break;
        }
    }
}

fn skewed(true_ms: u64, skew_ms: i64) -> u64 {
    true_ms.saturating_add_signed(skew_ms)
}

struct Outcome {
    tv: u32,
    phone: u32,
    server: u32,
}

/// The TV (right clock) and the phone (clock off by `skew_ms`) both reach 1:10:00 and
/// sync. The TV presses Start over and syncs. `gap_ms` later in true time, the phone,
/// which has not pulled the reset, plays on to 1:30:00. Then everyone syncs.
/// The phone's 1:30:00 truly came after the Start over.
fn start_over_then_truly_later_progress(rules: Rules, skew_ms: i64, gap_ms: u64) -> Outcome {
    let mut srv = server(rules);
    let mut tv = device(1, rules);
    let mut phone = device(2, rules);
    let t = T0;
    tv.act(
        &film(),
        UserAction::ReportProgress {
            position_secs: 4200,
        },
        t,
    )
    .unwrap();
    sync(&mut tv, &mut srv, t, t);
    phone
        .act(
            &film(),
            UserAction::ReportProgress {
                position_secs: 4200,
            },
            skewed(t + SEC, skew_ms),
        )
        .unwrap();
    sync(&mut phone, &mut srv, t + SEC, skewed(t + SEC, skew_ms));
    sync(&mut tv, &mut srv, t + 2 * SEC, t + 2 * SEC);

    let reset_at = t + 10 * MIN;
    tv.act(&film(), UserAction::StartOver, reset_at).unwrap();
    sync(&mut tv, &mut srv, reset_at, reset_at);

    let later = reset_at + gap_ms;
    phone
        .act(
            &film(),
            UserAction::ReportProgress {
                position_secs: 5400,
            },
            skewed(later, skew_ms),
        )
        .unwrap();
    let end = later + MIN;
    sync(&mut phone, &mut srv, end, skewed(end, skew_ms));
    sync(&mut tv, &mut srv, end, end);
    sync(&mut phone, &mut srv, end, skewed(end, skew_ms));
    Outcome {
        tv: tv.position(&film()),
        phone: phone.position(&film()),
        server: srv.state().position(&film()),
    }
}

fn skews(rng: &mut Rng) -> Vec<i64> {
    let mut v: Vec<i64> = vec![
        0,
        2_000,
        -2_000,
        10 * MIN as i64,
        -(10 * MIN as i64),
        HOUR as i64,
        -(HOUR as i64),
        7 * DAY as i64,
        -(7 * DAY as i64),
        YEAR as i64,
        -(30 * YEAR as i64),
    ];
    for _ in 0..500 {
        let span = [MIN, HOUR, DAY, YEAR][rng.below(4) as usize];
        let magnitude = rng.below(span) as i64;
        v.push(if rng.chance(50) {
            magnitude
        } else {
            -magnitude
        });
    }
    v
}

// The acceptance line of CORE-148, for the rule that ships today.
#[test]
fn rule_b_never_loses_truly_later_progress_at_any_skew() {
    let mut rng = Rng(52);
    for skew in skews(&mut rng) {
        let gap = SEC + rng.below(HOUR);
        let o = start_over_then_truly_later_progress(RULE_B, skew, gap);
        assert_eq!(
            (o.tv, o.phone, o.server),
            (5400, 5400, 5400),
            "skew {skew} ms, gap {gap} ms"
        );
    }
}

// Rule A converges too, but a slow phone clock makes its later viewing look older than
// the reset, and the reset wipes it. This is the 523-in-10,000 failure from the spike.
#[test]
fn rule_a_converges_but_loses_truly_later_progress_when_a_clock_runs_slow() {
    let mut rng = Rng(53);
    let mut lost = 0;
    let mut kept = 0;
    for skew in skews(&mut rng) {
        let gap = SEC + rng.below(HOUR);
        let o = start_over_then_truly_later_progress(RULE_A, skew, gap);
        assert_eq!(o.tv, o.phone, "skew {skew} ms, gap {gap} ms");
        assert_eq!(o.tv, o.server, "skew {skew} ms, gap {gap} ms");
        assert!(o.tv == 0 || o.tv == 5400);
        // A clock that is right, or fast, never makes later look earlier.
        if skew >= 0 {
            assert_eq!(o.tv, 5400, "skew {skew} ms, gap {gap} ms");
        }
        if o.tv == 0 { lost += 1 } else { kept += 1 }
    }
    assert!(lost > 100 && kept > 100, "lost {lost}, kept {kept}");
    // The spike's seed 24, by hand: a phone 10 minutes slow, playing 9 minutes later.
    let o = start_over_then_truly_later_progress(RULE_A, -(10 * MIN as i64), 9 * MIN);
    assert_eq!((o.tv, o.phone, o.server), (0, 0, 0));
}

/// DR-52's own example: the phone reached 1:30:00 on a flight, before the Start over,
/// and the TV had not heard. Rule A wipes it, so Start over sticks. Rule B keeps it, so
/// Start over looks undone until it is pressed again.
fn unseen_earlier_progress(rules: Rules, press_again: bool) -> u32 {
    let mut srv = server(rules);
    let mut tv = device(1, rules);
    let mut phone = device(2, rules);
    tv.act(
        &film(),
        UserAction::ReportProgress {
            position_secs: 4200,
        },
        T0,
    )
    .unwrap();
    sync(&mut tv, &mut srv, T0, T0);
    phone
        .act(
            &film(),
            UserAction::ReportProgress {
                position_secs: 5400,
            },
            T0 + 5 * MIN,
        )
        .unwrap();
    tv.act(&film(), UserAction::StartOver, T0 + 10 * MIN)
        .unwrap();
    sync(&mut tv, &mut srv, T0 + 10 * MIN, T0 + 10 * MIN);
    let landed = T0 + 3 * HOUR;
    sync(&mut phone, &mut srv, landed, landed);
    sync(&mut tv, &mut srv, landed, landed);
    if press_again {
        tv.act(&film(), UserAction::StartOver, landed + MIN)
            .unwrap();
        sync(&mut tv, &mut srv, landed + MIN, landed + MIN);
        sync(&mut phone, &mut srv, landed + MIN, landed + MIN);
    }
    assert_eq!(tv.position(&film()), phone.position(&film()));
    tv.position(&film())
}

#[test]
fn the_cost_of_each_rule_on_dr_52s_example() {
    assert_eq!(unseen_earlier_progress(RULE_A, false), 0);
    assert_eq!(unseen_earlier_progress(RULE_B, false), 5400);
    // Under rule B the fix is to press Start over again: it has now seen the phone.
    assert_eq!(unseen_earlier_progress(RULE_B, true), 0);
}

// ---------------------------------------------------------------------------------------
// The switch itself.

#[test]
fn one_setting_picks_the_rule_everywhere() {
    assert_eq!(Rules::SHIPPED.reset, START_OVER_RULE);
    assert_eq!(EngineConfig::new(PROFILE).rules.reset, START_OVER_RULE);
    assert_eq!(ServerConfig::default().rules.reset, START_OVER_RULE);
    assert_eq!(
        Rules::with_start_over(START_OVER_RULE),
        Rules::SHIPPED,
        "only the reset rule may differ between the two options"
    );
    // CORE-148 is still open. If Sean chooses rule A, change START_OVER_RULE, section 3 of
    // core/docs/sync-rules.md, the expected numbers in core/sim, and this line together.
    assert_eq!(START_OVER_RULE, ResetRule::SeenPerDevice);
}
