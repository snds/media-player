//! CORE-119: the same seeded runs on every store the core has. Memory, SQLite and the browser's
//! key-value store must give the same run, step for step: the same screens (each device's
//! view), the same clocks, cursors and unsent queues, the same batches offered to the server,
//! and the same event logs after every restart and sign-out. The key-value store is reloaded
//! from what it wrote at every restart, as a browser page reload does; SQLite files are closed
//! and opened again.
//!
//! The runs are seeded and random: offline spells, edits on three devices that conflict,
//! restarts, purges, lost replies and, in `p16`, sign-outs. CI runs a few seeds of each
//! shipped row. For more, set `CORE_SIM_STORE_RUNS` (seeds per row) and, to start somewhere
//! else, `CORE_SIM_STORE_FIRST_SEED`:
//!
//! ```text
//! CORE_SIM_STORE_RUNS=2000 cargo test -p core-sim --test stores
//! ```
//!
//! A failure names the row and the seed. `cargo run -p core-sim -- replay --config <row>
//! --seed <seed>` prints that run step by step.

use core_sim::scenario::{self, Config, find};
use core_sim::world::{self, KvHost, Outcome, SimStore};
use core_store::SqliteStore;
use core_sync::MemoryStore;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

fn env_or(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .map(|v| {
            v.parse()
                .unwrap_or_else(|_| panic!("{name}={v} is not a number"))
        })
        .unwrap_or(default)
}

fn seeds(ci_default: u64) -> std::ops::Range<u64> {
    let first = env_or("CORE_SIM_STORE_FIRST_SEED", 0);
    first..first + env_or("CORE_SIM_STORE_RUNS", ci_default)
}

/// Every row that ships, and the rule-A rows that are one switch away.
fn rows() -> Vec<Config> {
    let rows: Vec<Config> = scenario::matrix()
        .into_iter()
        .filter(|c| c.name.starts_with('p') || c.name.starts_with('r'))
        .collect();
    assert!(rows.iter().any(|c| c.sign_out_pct > 0), "a row signs out");
    rows
}

fn summary(mut o: Outcome) -> String {
    o.trace.clear();
    o.checkpoints.clear();
    format!("{o:?}")
}

/// Where `other` first differs from `reference`, in words, or `None` if it doesn't.
fn difference(reference: &Outcome, other: &Outcome) -> Option<String> {
    let first = reference
        .checkpoints
        .iter()
        .zip(&other.checkpoints)
        .position(|(a, b)| a != b);
    if let Some(i) = first {
        let c = reference.checkpoints[i];
        return Some(format!(
            "first differs at checkpoint {i}: step {}, device {}, {:?}",
            c.step, c.device, c.what
        ));
    }
    if reference.checkpoints.len() != other.checkpoints.len() {
        return Some(format!(
            "{} checkpoints, against {}",
            other.checkpoints.len(),
            reference.checkpoints.len()
        ));
    }
    let (a, b) = (summary(reference.clone()), summary(other.clone()));
    (a != b).then(|| format!("the outcomes differ:\n  memory: {a}\n  this:   {b}"))
}

fn compare_on<S: SimStore>(
    cfg: &Config,
    seed: u64,
    reference: &Outcome,
    store: &str,
    make: &dyn Fn() -> S,
    failures: &mut Vec<String>,
) {
    let other = world::run_audited(cfg, seed, make);
    if let Some(why) = difference(reference, &other) {
        failures.push(format!("{} seed {seed} on {store}: {why}", cfg.name));
    }
}

fn check(failures: Vec<String>) {
    assert!(
        failures.is_empty(),
        "{} runs differ between stores. Replay one with `cargo run -p core-sim -- replay \
         --config <row> --seed <seed>`.\n{}",
        failures.len(),
        failures.join("\n")
    );
}

static NEXT: AtomicU64 = AtomicU64::new(0);

/// A folder of its own for each test, removed when the test ends.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> TempDir {
        let dir = std::env::temp_dir().join(format!(
            "core-sim-stores-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn every_store_gives_the_same_run_step_for_step() {
    let mut failures = Vec::new();
    for cfg in &rows() {
        for seed in seeds(12) {
            let memory = world::run_audited(cfg, seed, &MemoryStore::new);
            assert!(memory.checkpoints.len() > 60, "{} seed {seed}", cfg.name);
            if memory.reopen_changed_view {
                failures.push(format!(
                    "{} seed {seed}: a device shows something else after a restart",
                    cfg.name
                ));
            }
            compare_on(
                cfg,
                seed,
                &memory,
                "SQLite",
                &|| SqliteStore::open_in_memory().unwrap(),
                &mut failures,
            );
            compare_on(
                cfg,
                seed,
                &memory,
                "the key-value store",
                &KvHost::new,
                &mut failures,
            );
        }
    }
    check(failures);
}

/// SQLite on real files, where each restart closes the file and opens it again, on the rows
/// with the most restarts, purges, lost clocks and sign-outs.
#[test]
fn sqlite_files_give_the_same_run_after_really_reopening() {
    let dir = TempDir::new();
    let make = || {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        SqliteStore::open(dir.0.join(format!("{n}.db"))).unwrap()
    };
    let mut failures = Vec::new();
    for name in [
        "p1-shipped-10min",
        "p8-shipped-heavy-purges",
        "p9-shipped-lost-clock-state",
        "p16-shipped-sign-outs",
    ] {
        let cfg = find(name).unwrap();
        for seed in seeds(3) {
            let memory = world::run_audited(&cfg, seed, &MemoryStore::new);
            compare_on(&cfg, seed, &memory, "SQLite files", &make, &mut failures);
        }
    }
    check(failures);
}

/// The sign-out row really signs out, a lot, and still converges and loses nothing.
#[test]
fn sign_outs_happen_and_lose_nothing() {
    let cfg = find("p16-shipped-sign-outs").unwrap();
    let t = world::run_many(&cfg, 500);
    assert!(t.sign_outs > 300, "{}", t.sign_outs);
    assert_eq!(t.diverged, 0, "first seed {:?}", t.first_diverged_seed);
    assert_eq!(t.lost_runs, 0, "first seed {:?}", t.first_lost_seed);
    assert_eq!((t.truth_bad, t.plays_bad), (0, 0));
    // On the key-value store too, where each sign-out clears every entry.
    let kv = world::run_many_on(&cfg, 100, &KvHost::new);
    assert!(kv.sign_outs > 50);
    assert_eq!((kv.diverged, kv.lost_runs, kv.truth_bad), (0, 0, 0));
}

/// A browser host that loses some of its writes must be caught, or the checks above see
/// nothing. Losing the cursor changes no screen: only the checkpoints can see it.
#[test]
fn a_host_that_loses_writes_is_caught() {
    let cfg = find("p1-shipped-10min").unwrap();
    for (prefix, sees_it_in_the_outcome) in [("cursor", false), ("queue/", true)] {
        let mut caught = 0;
        let mut in_outcome = 0;
        for seed in 0..5 {
            let memory = world::run_audited(&cfg, seed, &MemoryStore::new);
            let broken = world::run_audited(&cfg, seed, &|| KvHost::losing(prefix));
            caught += u32::from(difference(&memory, &broken).is_some());
            in_outcome += u32::from(summary(memory) != summary(broken));
        }
        assert_eq!(caught, 5, "{prefix}");
        assert_eq!(in_outcome > 0, sees_it_in_the_outcome, "{prefix}");
    }
}
