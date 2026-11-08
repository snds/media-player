//! Asserts the measured behaviour, including the failures, so a green suite means
//! "the rules document and the results still describe this code". It does not mean
//! every rule is good: the spike rows and the `n` rows assert things going wrong.

use core_sim::scenario::{self, find};
use core_sim::{attacks, world};

const RUNS: u64 = 10_000;

fn tally(name: &str, runs: u64) -> world::Tally {
    world::run_many(&find(name).expect(name), runs)
}

fn assert_merge_sound(name: &str, t: &world::Tally) {
    assert_eq!(
        t.diverged, 0,
        "{name}: first seed {:?}",
        t.first_diverged_seed
    );
    assert_eq!(t.replay_bad, 0, "{name}");
    assert_eq!(t.shuffle_bad, 0, "{name}");
    assert_eq!(
        t.truth_bad, 0,
        "{name}: state differs from a replay of every event"
    );
    assert_eq!(t.plays_bad, 0, "{name}");
}

/// The rows that ship. Each must converge and lose nothing, at the full 10,000 runs.
#[test]
fn shipped_rules_converge_and_lose_nothing_in_every_scenario() {
    let shipped: Vec<_> = scenario::matrix()
        .into_iter()
        .filter(|c| c.name.starts_with('p'))
        .collect();
    assert!(shipped.len() >= 15);
    for cfg in &shipped {
        let t = world::run_many(cfg, RUNS);
        assert_merge_sound(cfg.name, &t);
        assert_eq!(
            t.lost_runs, 0,
            "{}: first seed {:?}",
            cfg.name, t.first_lost_seed
        );
        assert_eq!(t.clock_violation_plausible_runs, 0, "{}", cfg.name);
        // The run must actually have exercised the faults it claims to.
        assert!(
            t.dups > 0 && t.late > 0 && t.restarts > 0 && t.purges > 0 && t.offline > 0,
            "{}",
            cfg.name
        );
    }
}

// CORE-036: the two named scenarios, called out on their own.
#[test]
fn ten_minute_skew_and_thirty_days_offline_pass() {
    let t = tally("p1-shipped-10min", RUNS);
    assert_merge_sound("p1", &t);
    assert_eq!(t.lost_runs, 0);
    assert_eq!(t.clock_violation_runs, 0);
    assert!(
        t.longest_offline_ms > 25 * 86_400_000,
        "{}",
        t.longest_offline_ms
    );
}

// CORE-151: healthy clocks stay within the limit, with either guard alone.
#[test]
fn a_year_ahead_device_never_moves_healthy_clocks() {
    for name in [
        "p3-shipped-future-1y",
        "p13-shipped-no-server-retiming",
        "p7-shipped-compaction-future-1y",
    ] {
        let t = tally(name, RUNS);
        assert!(t.max_lead_ms < 2 * 3_600_000, "{name}: {}", t.max_lead_ms);
    }
    // Without the guards, one event moves them a year.
    assert!(tally("x3-future-1y", 2000).max_lead_ms > 300 * 86_400_000);
}

// CORE-152: clock order holds through purges. Losing the HLC breaks it.
#[test]
fn clock_order_holds_through_purges() {
    let kept = tally("p8-shipped-heavy-purges", RUNS);
    assert_eq!(kept.clock_violation_runs, 0);
    assert!(kept.purges > 30_000);
    let lost_but_new_id = tally("p9-shipped-lost-clock-state", RUNS);
    assert_eq!(lost_but_new_id.clock_violation_runs, 0);
    assert!(tally("x7-purge-loses-hlc", 2000).clock_violation_runs > 0);
}

// The known cost of DR-52. If this number moves, the rules document must move with it.
#[test]
fn start_over_is_undone_about_a_quarter_of_the_time_in_the_harsh_workload() {
    let spike_workload = tally("p15-shipped-spike-workload", RUNS);
    assert!(
        (24.0..=28.0).contains(&spike_workload.undone_pct()),
        "{}",
        spike_workload.undone_pct()
    );
    let with_action_table = tally("p1-shipped-10min", RUNS);
    assert!(
        (29.0..=34.0).contains(&with_action_table.undone_pct()),
        "{}",
        with_action_table.undone_pct()
    );
}

// CORE-148: rule A, the option Sean has not ruled out, is one switch away. With every
// other shipped rule it still converges and agrees with a replay of every event. It loses
// progress under skew, and never with perfect clocks. Start over is undone less often.
#[test]
fn start_over_rule_a_converges_with_every_other_shipped_rule() {
    for name in [
        "r1-rule-a-10min",
        "r2-rule-a-zero-skew",
        "r3-rule-a-hard-compaction-1y",
    ] {
        let t = tally(name, RUNS);
        assert_merge_sound(name, &t);
        assert!(
            t.dups > 0 && t.late > 0 && t.restarts > 0 && t.purges > 0 && t.offline > 0,
            "{name}"
        );
    }
    let rule_a = tally("r1-rule-a-10min", RUNS);
    let rule_b = tally("p1-shipped-10min", RUNS);
    assert!(rule_a.lost_runs > 0);
    assert_eq!(rule_b.lost_runs, 0);
    assert!(rule_a.undone_pct() < rule_b.undone_pct() / 4.0);
    assert_eq!(tally("r2-rule-a-zero-skew", RUNS).lost_runs, 0);
}

/// Same rows, same seeds, same numbers as the spike's saved `matrix-10000.txt`:
/// (diverged, lost runs, undone, hidden from Continue Watching, clock-order runs).
#[test]
fn spike_rows_match_the_spike_run_for_run() {
    let expected: &[(&str, u64, u64, u64, u64, u64)] = &[
        ("a1-plan-no-reset", 0, 0, 0, 249, 0),
        ("a2-plan-with-reset", 0, 523, 513, 238, 0),
        ("c1-zero-skew-reset", 0, 0, 16, 0, 0),
        ("n1-lww-position", 0, 8362, 312, 239, 0),
        ("n2-compact-latest", 1073, 1573, 488, 211, 0),
        ("n3-compact-max", 4454, 2858, 445, 715, 0),
        ("n4-cursor-hlc", 8939, 520, 495, 241, 0),
        ("n5-gc-drop-markers", 75, 523, 512, 237, 0),
        ("s1-skew-2s", 0, 6, 18, 2, 0),
        ("s2-skew-1min", 0, 131, 168, 76, 0),
        ("x1-skew-1h", 0, 1442, 1160, 538, 0),
        ("x2-skew-7d", 0, 4719, 2924, 1341, 0),
        ("x3-future-1y", 0, 5163, 3088, 1491, 0),
        ("x4-future-1y-no-reset", 0, 0, 0, 1417, 0),
        ("x5-past-30y", 0, 3748, 1902, 860, 0),
        ("x6-clock-jumps", 0, 3313, 2382, 1091, 0),
        ("x7-purge-loses-hlc", 0, 519, 519, 241, 2168),
        ("x8-no-tie-break", 83, 0, 16, 0, 0),
        ("x9-device-tie-break", 0, 0, 16, 0, 0),
        ("x10-tuple-idempotency", 0, 2, 15, 0, 5),
        ("f1-observed-reset", 0, 0, 5900, 239, 0),
        ("f2-observed-skew-7d", 0, 0, 5900, 1335, 0),
        ("f3-observed-future-1y", 0, 0, 5905, 1488, 0),
        ("f4-guard-future-1y", 0, 3448, 2483, 1159, 0),
        ("f5-guard-observed-1y", 0, 0, 5905, 1158, 0),
        ("f6-compact-frontier", 0, 514, 470, 211, 0),
        ("f8-frontier-observed", 0, 0, 5940, 212, 0),
        ("f7-gc-keep-markers", 0, 524, 512, 238, 0),
    ];
    for (name, diverged, lost, undone, hidden, clock) in expected {
        let t = tally(name, RUNS);
        assert_eq!(
            (
                t.diverged,
                t.lost_runs,
                t.resets_undone,
                t.cw_hidden,
                t.clock_violation_runs
            ),
            (*diverged, *lost, *undone, *hidden, *clock),
            "{name}"
        );
    }
}

/// Deliberately wrong rules. Each must be caught, or the checks cannot see anything.
#[test]
fn negative_controls_fail_as_they_should() {
    assert!(tally("n1-lww-position", 2000).lost_runs > 0);
    let latest = tally("n2-compact-latest", 2000);
    assert!(latest.lost_runs > 0 && latest.diverged > 0);
    let largest = tally("n3-compact-max", 2000);
    assert!(largest.lost_runs > 0 && largest.diverged > 0);
    assert!(tally("n4-cursor-hlc", 2000).diverged > 0);
    assert!(tally("n5-gc-drop-markers", 2000).diverged > 0);
    let forgot = tally("n6-gc-newest-reset-only", RUNS);
    assert!(forgot.diverged > 0 && forgot.replay_bad > 0);
    let repeated_ids = tally("n7-purge-reuses-ids", 2000);
    assert!(repeated_ids.diverged > 0 && repeated_ids.lost_runs > 0);
    assert!(tally("x8-no-tie-break", 2000).diverged > 0);
    // The old reset rule: loses progress at ±10 min, and not with perfect clocks.
    assert!(tally("a2-plan-with-reset", 2000).lost_runs > 0);
    assert_eq!(tally("c1-zero-skew-reset", 2000).lost_runs, 0);
}

#[test]
fn same_seed_same_run() {
    for name in [
        "a2-plan-with-reset",
        "p1-shipped-10min",
        "p3-shipped-future-1y",
    ] {
        let c = find(name).expect(name);
        for seed in [0, 7, 9999] {
            let a = world::run(&c, seed, true);
            let b = world::run(&c, seed, true);
            assert_eq!(format!("{a:?}"), format!("{b:?}"));
        }
    }
}

#[test]
fn attacks_reproduce() {
    let all = attacks::run_all();
    assert_eq!(all.len(), 20);
    for a in all {
        assert!(a.reproduced, "{} {}: {}", a.id, a.title, a.observed);
    }
}

mod on_sqlite {
    use super::*;
    use core_store::SqliteStore;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn without_trace(mut o: world::Outcome) -> String {
        o.trace.clear();
        format!("{o:?}")
    }

    /// The store must make no difference at all: not one count, for any seed, in any row that
    /// ships. Each outcome carries the convergence, loss and replay checks, so this also says
    /// they hold on SQLite. The full 10,000 runs are in sim/results/matrix-sqlite-10000.txt.
    #[test]
    fn sqlite_gives_the_same_outcome_as_memory_seed_for_seed() {
        for cfg in scenario::matrix()
            .iter()
            .filter(|c| c.name.starts_with('p'))
        {
            for seed in 0..100 {
                let memory = world::run(cfg, seed, false);
                let sqlite =
                    world::run_on(cfg, seed, false, &|| SqliteStore::open_in_memory().unwrap());
                assert_eq!(
                    without_trace(memory),
                    without_trace(sqlite),
                    "{} seed {seed}",
                    cfg.name
                );
            }
        }
    }

    /// The same on real files, where every restart closes and reopens the database.
    #[test]
    fn sqlite_files_give_the_same_outcome_and_really_reopen() {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!("core-sim-disk-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let make = || {
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            SqliteStore::open(dir.join(format!("{n}.db"))).unwrap()
        };
        let cfg = find("p1-shipped-10min").unwrap();
        for seed in 0..10 {
            let memory = world::run(&cfg, seed, false);
            let disk = world::run_on(&cfg, seed, false, &make);
            assert_eq!(without_trace(memory), without_trace(disk), "seed {seed}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
