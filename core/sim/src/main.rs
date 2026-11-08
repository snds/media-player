//! core-sim matrix [--runs N] [--only A,B] [--store memory|sqlite|kv] | attacks | replay --config NAME --seed N
use core_sim::{attacks, scenario, world};
use std::time::Instant;

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1).cloned())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("matrix") => matrix(
            arg(&args, "--runs").map_or(10_000, |r| r.parse().expect("--runs")),
            arg(&args, "--only"),
            arg(&args, "--store").unwrap_or_else(|| "memory".to_owned()),
        ),
        Some("attacks") => print_attacks(),
        Some("replay") => {
            let name = arg(&args, "--config").expect("--config");
            let seed: u64 = arg(&args, "--seed")
                .expect("--seed")
                .parse()
                .expect("--seed");
            let cfg = scenario::find(&name).expect("unknown config");
            let mut o = world::run(&cfg, seed, true);
            for l in &o.trace {
                println!("{l}");
            }
            o.trace.clear();
            println!("{o:#?}");
        }
        _ => eprintln!(
            "usage: core-sim matrix [--runs N] [--only A,B] [--store memory|sqlite|kv] | attacks | replay --config NAME --seed N"
        ),
    }
}

fn matrix(runs: u64, only: Option<String>, store: String) {
    let mut configs = scenario::matrix();
    if let Some(only) = only {
        configs.retain(|c| only.split(',').any(|n| n == c.name));
    }
    let start = Instant::now();
    let tallies: Vec<world::Tally> = std::thread::scope(|s| {
        let handles: Vec<_> = configs
            .iter()
            .map(|c| {
                let store = store.as_str();
                s.spawn(move || match store {
                    "sqlite" => world::run_many_on(c, runs, &|| {
                        core_store::SqliteStore::open_in_memory().expect("sqlite")
                    }),
                    "kv" => world::run_many_on(c, runs, &world::KvHost::new),
                    "memory" => world::run_many(c, runs),
                    other => panic!("--store {other}: memory, sqlite or kv"),
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("run"))
            .collect()
    });
    let store = match store.as_str() {
        "sqlite" => "SQLite (in memory)",
        "kv" => "the browser's key-value store, reloaded from its written entries at each restart",
        _ => "memory",
    };
    println!("runs per config: {runs}. Seeds 0..{runs}. 3 devices plus server. Store: {store}.");
    println!(
        "{:<32} {:>8} {:>8} {:>8} {:>8} {:>9} {:>8} {:>8} {:>7} {:>8} {:>10} {:>9}",
        "config",
        "diverged",
        "replay!",
        "shuffle!",
        "truth!",
        "lost-runs",
        "max-lost",
        "undone",
        "undone%",
        "cw-hid",
        "lww-wrong",
        "causal!"
    );
    for (c, t) in configs.iter().zip(&tallies) {
        println!(
            "{:<32} {:>8} {:>8} {:>8} {:>8} {:>9} {:>8} {:>8} {:>7} {:>8} {:>10} {:>9}",
            c.name,
            t.diverged,
            t.replay_bad,
            t.shuffle_bad,
            t.truth_bad,
            t.lost_runs,
            t.lost_secs_max,
            t.resets_undone,
            format!("{:.1}%", t.undone_pct()),
            t.cw_hidden,
            format!(
                "{:.2}%",
                100.0 * t.lww_inversions as f64 / t.lww_checked.max(1) as f64
            ),
            t.clock_violation_runs
        );
    }
    println!();
    println!(
        "Columns: diverged = runs where a device differs from the server. replay! = naive replay differs. shuffle! = another arrival order differs. truth! = differs from a replay of every event ever written (shows what compaction dropped; skipped when the server re-times). lost-runs = runs with an item below progress truly made after every reset. max-lost = largest loss in seconds of video. undone = items showing pre-reset position. undone% = that, out of items with a reset. cw-hid = items hidden from Continue Watching despite later progress. lww-wrong = last-writer fields not holding the truly last write. causal! = runs breaking the HLC guarantee, leaving out re-timed events."
    );
    println!();
    println!("Coverage and first failing seeds:");
    for (c, t) in configs.iter().zip(&tallies) {
        println!(
            "{} causal_plausible_runs={} events={} pushed={} dup_deliveries={} late_arrivals={} restarts={} purges={} offline_periods={} longest_offline_days={:.1} cross_device_ties={} max_marks={} healthy_hlc_lead_days={:.3} retimed={} clock_recoveries={} ignored_remote_times={} sign_outs={} unwatched_past_90pct={} lost_items={} reset_items={} cw_items_with_later_progress={} lww_checked={} plays_bad={} first_diverged={:?} first_lost={:?} secs={:.2} | {}",
            c.name,
            t.clock_violation_plausible_runs,
            t.events,
            t.pushed,
            t.dups,
            t.late,
            t.restarts,
            t.purges,
            t.offline,
            t.longest_offline_ms as f64 / 86_400_000.0,
            t.ties,
            t.max_marks,
            t.max_lead_ms as f64 / 86_400_000.0,
            t.retimed,
            t.clock_recoveries,
            t.ignored_remote_times,
            t.sign_outs,
            t.unwatched_past_point,
            t.lost_items,
            t.reset_items,
            t.cw_later_progress,
            t.lww_checked,
            t.plays_bad,
            t.first_diverged_seed,
            t.first_lost_seed,
            t.secs,
            c.note
        );
    }
    println!();
    println!("total wall time {:.1} s", start.elapsed().as_secs_f64());
}

fn print_attacks() {
    let all = attacks::run_all();
    for a in &all {
        println!(
            "{} [{:?}] reproduced={} {}\n    {}",
            a.id, a.verdict, a.reproduced, a.title, a.observed
        );
    }
    let bad = all.iter().filter(|a| !a.reproduced).count();
    println!("\n{} attacks, {} not reproduced", all.len(), bad);
}
