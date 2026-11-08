//! The matrix. Rows named like the spike's run the spike's rules and workload, for a
//! like-for-like comparison. The `p` rows run what ships. The `n` rows must fail.

use core_sync::rules::{
    ClientClockGuard, Dedup, ProgressRule, QueueCompaction, ResetRule, Rules, ServerCopy, TieBreak,
};

pub const SEC: u64 = 1000;
pub const MIN: u64 = 60 * SEC;
pub const HOUR: u64 = 60 * MIN;
pub const DAY: u64 = 24 * HOUR;
pub const YEAR_MS: i64 = 365 * 24 * 3600 * 1000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CursorKind {
    /// Position in the server's arrival order. What ships.
    Arrival,
    /// Largest event time seen. "Pull since cursor" does not rule this out.
    EventTime,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ServerCompaction {
    Off,
    KeepNeeded,
    KeepNewestResetOnly,
    DropOldMarkers,
}

/// What a purge takes with it, beyond the cache.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PurgeLoss {
    /// CORE-152: clock state survives. What ships.
    Nothing,
    /// The HLC goes, but ids carry on. The spike's x7 and x10.
    Hlc,
    /// All clock state goes. The device must take a new id. What ships if it happens.
    ClockStateNewDevice,
    /// All clock state goes and the device keeps its id, so ids repeat. Wrong.
    ClockStateSameDevice,
}

/// Which workload a row uses for "marked watched or unwatched".
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Workload {
    /// A bare `watched = false`, as the spike wrote it.
    SpikeRawWatched,
    /// The action table: Mark unwatched sends a reset too.
    ActionTable,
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
    pub purge_loss: PurgeLoss,
    pub restart_new_skew: bool,
    pub clock_gran_ms: u64,
    pub cursor: CursorKind,
    pub compaction: ServerCompaction,
    /// Server compaction only touches events older than this.
    pub compaction_horizon_ms: u64,
    /// Also compact after every push, not only at random steps.
    pub compact_every_push: bool,
    /// Server re-times events more than this far ahead of its clock.
    pub retime_ms: Option<u64>,
    pub rules: Rules,
    pub workload: Workload,
    /// Of restarts while online, how many are a sign-out and a new sign-in instead (CORE-119).
    pub sign_out_pct: u64,
}

/// The rules the spike called "plan rules": no compaction, no client guard, and a reset
/// that clears everything with an earlier timestamp.
pub const SPIKE_PLAN: Rules = Rules {
    reset: ResetRule::EarlierTimestamp,
    progress: ProgressRule::MaxPosition,
    tie: TieBreak::DeviceThenEvent,
    dedup: Dedup::ByEventId,
    queue: QueueCompaction::Off,
    client_clock: ClientClockGuard::Off,
    server_copy: ServerCopy::PullOnly,
};

/// DR-52 rule A, Sean's other option for CORE-148, with every other shipped rule.
pub const RULE_A_OTHERWISE_SHIPPED: Rules = Rules::with_start_over(ResetRule::EarlierTimestamp);

/// The spike's candidate reset rule, with nothing else changed.
pub const SPIKE_OBSERVED: Rules = Rules {
    reset: ResetRule::SeenPerDevice,
    ..SPIKE_PLAN
};

impl Config {
    /// A spike row: the spike's rules and workload.
    pub fn spike(name: &'static str, note: &'static str) -> Self {
        Config {
            name,
            note,
            skew_ms: 10 * MIN,
            bad_clock: None,
            resets: true,
            max_offline_ms: 30 * DAY,
            purge_pct: 20,
            purge_loss: PurgeLoss::Nothing,
            restart_new_skew: false,
            clock_gran_ms: 1,
            cursor: CursorKind::Arrival,
            compaction: ServerCompaction::Off,
            compaction_horizon_ms: 7 * DAY,
            compact_every_push: false,
            retime_ms: None,
            rules: SPIKE_PLAN,
            workload: Workload::SpikeRawWatched,
            sign_out_pct: 0,
        }
    }

    /// A shipped row: every rule in core/docs/sync-rules.md, the action table included.
    pub fn shipped(name: &'static str, note: &'static str) -> Self {
        Config {
            retime_ms: Some(core_sync::MAX_REMOTE_LEAD_MS),
            rules: Rules::SHIPPED,
            workload: Workload::ActionTable,
            ..Config::spike(name, note)
        }
    }
}

pub fn matrix() -> Vec<Config> {
    let b = Config::spike;
    let s = Config::shipped;
    let observed = SPIKE_OBSERVED;
    vec![
        // The same rows as the spike, in its order.
        Config {
            resets: false,
            ..b("a1-plan-no-reset", "Spike rules, nobody presses Start over")
        },
        b(
            "a2-plan-with-reset",
            "Spike rules, Start over used, ±10 min skew",
        ),
        Config {
            skew_ms: 0,
            ..b(
                "c1-zero-skew-reset",
                "Control: same as a2 with perfect clocks",
            )
        },
        Config {
            rules: Rules {
                progress: ProgressRule::LastWriterWins,
                ..SPIKE_PLAN
            },
            ..b(
                "n1-lww-position",
                "MUST FAIL. Tech-stack §4.12 rule: resume position is last writer wins",
            )
        },
        Config {
            rules: Rules {
                queue: QueueCompaction::LatestPerItem,
                ..SPIKE_PLAN
            },
            ..b(
                "n2-compact-latest",
                "MUST FAIL. core/03 §2.2 queue compaction: latest per item",
            )
        },
        Config {
            rules: Rules {
                queue: QueueCompaction::LargestOnly,
                ..SPIKE_PLAN
            },
            ..b(
                "n3-compact-max",
                "MUST FAIL. Queue compaction that keeps only the largest position",
            )
        },
        Config {
            cursor: CursorKind::EventTime,
            ..b(
                "n4-cursor-hlc",
                "MUST FAIL. Pull cursor is an HLC time, not an arrival number",
            )
        },
        Config {
            compaction: ServerCompaction::DropOldMarkers,
            ..b(
                "n5-gc-drop-markers",
                "MUST FAIL. Server forgets resets and tombstones after 7 days",
            )
        },
        Config {
            skew_ms: 2 * SEC,
            ..b("s1-skew-2s", "±2 seconds skew, a healthy synced device")
        },
        Config {
            skew_ms: MIN,
            ..b("s2-skew-1min", "±1 minute skew")
        },
        Config {
            skew_ms: HOUR,
            ..b("x1-skew-1h", "±1 hour skew")
        },
        Config {
            skew_ms: 7 * DAY,
            ..b("x2-skew-7d", "±7 days skew")
        },
        Config {
            bad_clock: Some(YEAR_MS),
            ..b("x3-future-1y", "Device 0 clock one year ahead")
        },
        Config {
            bad_clock: Some(YEAR_MS),
            resets: false,
            ..b(
                "x4-future-1y-no-reset",
                "Device 0 one year ahead, no Start over",
            )
        },
        Config {
            bad_clock: Some(-30 * YEAR_MS),
            ..b(
                "x5-past-30y",
                "Device 0 clock 30 years behind (no battery clock)",
            )
        },
        Config {
            restart_new_skew: true,
            skew_ms: DAY,
            ..b(
                "x6-clock-jumps",
                "Clock jumps within ±1 day at each restart",
            )
        },
        Config {
            purge_loss: PurgeLoss::Hlc,
            purge_pct: 60,
            restart_new_skew: true,
            ..b(
                "x7-purge-loses-hlc",
                "MUST FAIL the clock-order check. Purge also loses the saved HLC, clock jumps",
            )
        },
        Config {
            clock_gran_ms: 1000,
            skew_ms: 0,
            rules: Rules {
                tie: TieBreak::FirstArrival,
                ..SPIKE_PLAN
            },
            ..b(
                "x8-no-tie-break",
                "MUST FAIL. Whole-second clocks, no tie-break rule",
            )
        },
        Config {
            clock_gran_ms: 1000,
            skew_ms: 0,
            ..b(
                "x9-device-tie-break",
                "Whole-second clocks, device-then-event tie-break",
            )
        },
        Config {
            clock_gran_ms: 1000,
            skew_ms: 2 * SEC,
            purge_loss: PurgeLoss::Hlc,
            purge_pct: 80,
            restart_new_skew: true,
            rules: Rules {
                dedup: Dedup::ByFields,
                ..SPIKE_PLAN
            },
            ..b(
                "x10-tuple-idempotency",
                "MUST FAIL. Idempotency key from (entity, field, HLC, device)",
            )
        },
        Config {
            rules: observed,
            ..b(
                "f1-observed-reset",
                "Spike candidate: reset clears only what its device had seen",
            )
        },
        Config {
            rules: observed,
            skew_ms: 7 * DAY,
            ..b("f2-observed-skew-7d", "f1 under ±7 days skew")
        },
        Config {
            rules: observed,
            bad_clock: Some(YEAR_MS),
            ..b("f3-observed-future-1y", "f1 with device 0 one year ahead")
        },
        Config {
            retime_ms: Some(HOUR),
            bad_clock: Some(YEAR_MS),
            ..b(
                "f4-guard-future-1y",
                "Server re-times events over 1 h ahead, plan reset rule",
            )
        },
        Config {
            retime_ms: Some(HOUR),
            rules: observed,
            bad_clock: Some(YEAR_MS),
            ..b(
                "f5-guard-observed-1y",
                "f1 and f4 together, device 0 one year ahead",
            )
        },
        Config {
            rules: Rules {
                queue: QueueCompaction::NonRedundant,
                ..SPIKE_PLAN
            },
            ..b(
                "f6-compact-frontier",
                "Queue keeps only non-redundant events, plan reset rule",
            )
        },
        Config {
            rules: Rules {
                queue: QueueCompaction::NonRedundant,
                ..observed
            },
            ..b("f8-frontier-observed", "f6 and f1 together")
        },
        Config {
            compaction: ServerCompaction::KeepNeeded,
            ..b(
                "f7-gc-keep-markers",
                "Server compaction keeps newest reset and tombstone forever, plan reset rule",
            )
        },
        // New negative controls, found while writing the real code.
        Config {
            rules: observed,
            compaction: ServerCompaction::KeepNewestResetOnly,
            compaction_horizon_ms: MIN,
            compact_every_push: true,
            ..b(
                "n6-gc-newest-reset-only",
                "MUST FAIL. DR-52 reset, server compacts hard and keeps only the newest reset per item",
            )
        },
        Config {
            purge_loss: PurgeLoss::ClockStateSameDevice,
            purge_pct: 60,
            rules: Rules::SHIPPED,
            retime_ms: Some(HOUR),
            workload: Workload::ActionTable,
            ..b(
                "n7-purge-reuses-ids",
                "MUST FAIL. Purge loses clock state and the device keeps its id, so event ids repeat",
            )
        },
        // What ships: every rule on, with the user-action table.
        s(
            "p1-shipped-10min",
            "Shipped rules, ±10 min skew, 30-day offline",
        ),
        Config {
            skew_ms: 7 * DAY,
            ..s("p2-shipped-7d", "Shipped rules, ±7 days skew")
        },
        Config {
            bad_clock: Some(YEAR_MS),
            ..s(
                "p3-shipped-future-1y",
                "Shipped rules, device 0 one year ahead",
            )
        },
        Config {
            bad_clock: Some(-30 * YEAR_MS),
            ..s(
                "p4-shipped-past-30y",
                "Shipped rules, device 0 thirty years behind",
            )
        },
        Config {
            restart_new_skew: true,
            skew_ms: DAY,
            ..s(
                "p5-shipped-clock-jumps",
                "Shipped rules, clock jumps within ±1 day at each restart",
            )
        },
        Config {
            compaction: ServerCompaction::KeepNeeded,
            ..s(
                "p6-shipped-server-compaction",
                "Shipped rules plus server compaction",
            )
        },
        Config {
            compaction: ServerCompaction::KeepNeeded,
            compaction_horizon_ms: MIN,
            compact_every_push: true,
            ..s(
                "p12-shipped-hard-compaction",
                "Shipped rules, server compacts after every push with a 1-minute horizon",
            )
        },
        Config {
            compaction: ServerCompaction::KeepNeeded,
            compaction_horizon_ms: MIN,
            compact_every_push: true,
            bad_clock: Some(YEAR_MS),
            ..s(
                "p14-shipped-hard-compaction-1y",
                "p12 with device 0 one year ahead",
            )
        },
        Config {
            compaction: ServerCompaction::KeepNeeded,
            bad_clock: Some(YEAR_MS),
            ..s(
                "p7-shipped-compaction-future-1y",
                "Shipped rules, server compaction, device 0 one year ahead",
            )
        },
        Config {
            purge_pct: 60,
            ..s(
                "p8-shipped-heavy-purges",
                "Shipped rules, 60% of restarts purge the cache, HLC kept (CORE-152)",
            )
        },
        Config {
            purge_loss: PurgeLoss::ClockStateNewDevice,
            purge_pct: 60,
            restart_new_skew: true,
            ..s(
                "p9-shipped-lost-clock-state",
                "Shipped rules, purges also lose clock state, so the device takes a new id",
            )
        },
        Config {
            clock_gran_ms: 1000,
            skew_ms: 0,
            ..s(
                "p10-shipped-whole-second-clocks",
                "Shipped rules, whole-second clocks, so ties are common",
            )
        },
        Config {
            bad_clock: Some(YEAR_MS),
            retime_ms: None,
            ..s(
                "p13-shipped-no-server-retiming",
                "Client guard alone: server re-timing off, device 0 one year ahead",
            )
        },
        Config {
            workload: Workload::SpikeRawWatched,
            ..s(
                "p15-shipped-spike-workload",
                "Shipped rules, but Mark unwatched sends no reset, as the spike's workload wrote it",
            )
        },
        Config {
            resets: false,
            ..s(
                "p11-shipped-no-reset",
                "Shipped rules, nobody presses Start over or Mark unwatched",
            )
        },
        Config {
            sign_out_pct: 40,
            ..s(
                "p16-shipped-sign-outs",
                "Shipped rules, 40% of restarts while online are a sign-out and a new sign-in",
            )
        },
        // CORE-148 is open, so DR-52 rule A stays one switch away. These rows run it with
        // every other shipped rule. They must converge. Losing progress is rule A's known
        // cost, so it is counted, not failed.
        Config {
            rules: RULE_A_OTHERWISE_SHIPPED,
            ..s(
                "r1-rule-a-10min",
                "DR-52 rule A, everything else shipped, ±10 min skew",
            )
        },
        Config {
            rules: RULE_A_OTHERWISE_SHIPPED,
            skew_ms: 0,
            ..s("r2-rule-a-zero-skew", "Control: r1 with perfect clocks")
        },
        Config {
            rules: RULE_A_OTHERWISE_SHIPPED,
            compaction: ServerCompaction::KeepNeeded,
            compaction_horizon_ms: MIN,
            compact_every_push: true,
            bad_clock: Some(YEAR_MS),
            ..s(
                "r3-rule-a-hard-compaction-1y",
                "r1 with hard server compaction and device 0 one year ahead",
            )
        },
    ]
}

pub fn find(name: &str) -> Option<Config> {
    matrix().into_iter().find(|c| c.name == name)
}
