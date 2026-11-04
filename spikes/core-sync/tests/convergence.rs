//! `cargo test --release`. Asserts the measured behaviour, including the failures,
//! so a green suite means "RESULT.md still describes this code", not "all is well".
use core_sync::hlc::{Clock, Hlc};
use core_sync::merge::*;
use core_sync::rng::Rng;
use core_sync::{attacks, sim};

const RUNS: u64 = 10_000;

fn cfg(name: &str) -> sim::Config {
    sim::matrix().into_iter().find(|c| c.name == name).expect(name)
}

fn assert_merge_sound(t: &sim::Tally) {
    assert_eq!(t.diverged, 0, "first seed {:?}", t.first_diverged_seed);
    assert_eq!(t.replay_bad, 0);
    assert_eq!(t.shuffle_bad, 0);
    assert_eq!(t.truth_bad, 0, "state differs from a replay of every event");
    assert_eq!(t.plays_bad, 0);
}

#[test]
fn acceptance_no_reset_converges_and_loses_nothing() {
    let t = sim::run_many(&cfg("a1-plan-no-reset"), RUNS);
    assert_merge_sound(&t);
    assert_eq!(t.lost_runs, 0, "first seed {:?}", t.first_lost_seed);
    assert_eq!(t.clock_violation_runs, 0);
    // The run must actually have exercised the faults it claims to.
    assert!(t.dups > 0 && t.late > 0 && t.restarts > 0 && t.purges > 0 && t.offline > 0);
    assert!(t.longest_offline_ms > 20 * 86_400_000, "{}", t.longest_offline_ms);
}

#[test]
fn acceptance_with_reset_converges() {
    let t = sim::run_many(&cfg("a2-plan-with-reset"), RUNS);
    assert_merge_sound(&t);
}

#[test]
fn finding_plan_reset_rule_loses_progress_at_10_min_skew() {
    let t = sim::run_many(&cfg("a2-plan-with-reset"), RUNS);
    assert!(t.lost_runs > 0, "expected the plan's reset rule to lose progress");
    let control = sim::run_many(&cfg("c1-zero-skew-reset"), RUNS);
    assert_eq!(control.lost_runs, 0, "with perfect clocks nothing should be lost");
}

#[test]
fn candidate_observed_reset_loses_nothing_even_with_bad_clocks() {
    for name in ["f1-observed-reset", "f2-observed-skew-7d", "f3-observed-future-1y"] {
        let t = sim::run_many(&cfg(name), RUNS);
        assert_merge_sound(&t);
        assert_eq!(t.lost_runs, 0, "{name}: first seed {:?}", t.first_lost_seed);
    }
}

#[test]
fn negative_controls_are_caught_by_the_oracles() {
    assert!(sim::run_many(&cfg("n1-lww-position"), 2000).lost_runs > 0);
    let latest = sim::run_many(&cfg("n2-compact-latest"), 2000);
    assert!(latest.lost_runs > 0 && latest.diverged > 0);
    let max = sim::run_many(&cfg("n3-compact-max"), 2000);
    assert!(max.lost_runs > 0 && max.diverged > 0);
    assert!(sim::run_many(&cfg("n4-cursor-hlc"), 2000).diverged > 0);
    assert!(sim::run_many(&cfg("n5-gc-drop-markers"), 2000).diverged > 0);
}

#[test]
fn candidate_server_guard_helps_only_together_with_observed_reset() {
    let alone = sim::run_many(&cfg("f4-guard-future-1y"), RUNS);
    assert_eq!(alone.diverged, 0);
    assert!(alone.lost_runs > 0, "the guard alone does not stop the loss");
    let both = sim::run_many(&cfg("f5-guard-observed-1y"), RUNS);
    assert_eq!(both.diverged, 0);
    assert_eq!(both.lost_runs, 0);
    assert!(both.max_lead_ms < 2 * 3_600_000, "healthy devices stay unpoisoned");
    assert!(sim::run_many(&cfg("x3-future-1y"), 2000).max_lead_ms > 300 * 86_400_000);
}

#[test]
fn candidate_compactions_are_safe() {
    for name in ["f6-compact-frontier", "f8-frontier-observed", "f7-gc-keep-markers"] {
        let t = sim::run_many(&cfg(name), RUNS);
        assert_merge_sound(&t);
    }
}

#[test]
fn same_seed_same_run() {
    let c = cfg("a2-plan-with-reset");
    for seed in [0, 7, 9999] {
        let a = sim::run(&c, seed, true);
        let b = sim::run(&c, seed, true);
        assert_eq!(format!("{a:?}"), format!("{b:?}"));
    }
}

#[test]
fn attacks_reproduce() {
    for a in attacks::run_all() {
        assert!(a.reproduced, "{} {}: {}", a.id, a.title, a.observed);
    }
}

#[test]
fn hlc_stays_ordered_under_random_clocks() {
    let mut rng = Rng::new(42);
    for _ in 0..2000 {
        let mut c = Clock::default();
        let mut prev = Hlc::default();
        for _ in 0..200 {
            let pt = rng.below(1_000);
            let got = if rng.chance(50) {
                c.now(pt)
            } else {
                let m = Hlc { wall: rng.below(1_000), counter: rng.below(20) as u32 };
                let got = c.observe(m, pt);
                assert!(got > m, "must sort after what it received");
                got
            };
            assert!(got > prev, "must always increase");
            assert!(got.wall >= pt, "must not fall behind the physical clock");
            prev = got;
        }
    }
}

#[test]
fn merge_is_order_free_and_repeat_free_on_handmade_events() {
    let mut rng = Rng::new(7);
    for rules in [Rules::PLAN, Rules { reset: ResetRule::Observed, ..Rules::PLAN }] {
        for _ in 0..2000 {
            let n = rng.range(1, 40) as u32;
            let mut events: Vec<Event> = Vec::new();
            for id in 0..n {
                let entity = rng.below(2) as u16;
                let mut seen: Vec<(u8, u32)> = Vec::new();
                for d in 0..3u8 {
                    if rng.chance(50) {
                        seen.push((d, rng.below(n as u64) as u32));
                    }
                }
                let payload = match rng.below(6) {
                    0 => Payload::Reset { seen },
                    1 => Payload::Watched(rng.chance(50)),
                    2 => Payload::CwRemove,
                    3 => Payload::Rating(rng.below(5) as u8),
                    _ => Payload::Progress { pos: rng.below(100) as u32 },
                };
                events.push(Event {
                    id,
                    hlc: Hlc { wall: rng.below(6), counter: rng.below(3) as u32 },
                    device: rng.below(3) as u8,
                    entity,
                    payload,
                });
            }
            let mut a = Store::new(rules);
            events.iter().for_each(|e| { a.insert(e); });
            let mut shuffled = events.clone();
            shuffled.extend(events.iter().filter(|_| rng.chance(30)).cloned());
            rng.shuffle(&mut shuffled);
            let mut b = Store::new(rules);
            shuffled.iter().for_each(|e| { b.insert(e); });
            assert_eq!(a.view(), b.view());
            assert_eq!(replay(&events, rules), a.view());
        }
    }
}
