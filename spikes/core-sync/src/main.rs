//! core-sync matrix [--runs N] [--only NAME] | attacks | replay --config NAME --seed N
use core_sync::{attacks, sim};
use std::time::Instant;

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("matrix") => matrix(arg(&args, "--runs").map_or(10_000, |r| r.parse().unwrap()), arg(&args, "--only")),
        Some("attacks") => print_attacks(),
        Some("replay") => {
            let name = arg(&args, "--config").expect("--config");
            let seed: u64 = arg(&args, "--seed").expect("--seed").parse().unwrap();
            let all = sim::matrix();
            let cfg = all.iter().find(|c| c.name == name).expect("unknown config");
            let o = sim::run(cfg, seed, true);
            for l in &o.trace {
                println!("{l}");
            }
            let mut o = o;
            o.trace.clear();
            println!("{o:#?}");
        }
        _ => eprintln!("usage: core-sync matrix [--runs N] [--only A,B] | attacks | replay --config NAME --seed N"),
    }
}

fn matrix(runs: u64, only: Option<String>) {
    let mut configs = sim::matrix();
    if let Some(only) = only {
        configs.retain(|c| only.split(',').any(|n| n == c.name));
    }
    let start = Instant::now();
    let tallies: Vec<sim::Tally> = std::thread::scope(|s| {
        let handles: Vec<_> = configs.iter().map(|c| s.spawn(move || sim::run_many(c, runs))).collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    println!("runs per config: {runs}. Seeds 0..{runs}. 3 devices plus server.");
    println!("{:<24} {:>8} {:>8} {:>8} {:>8} {:>9} {:>8} {:>8} {:>8} {:>10} {:>9}", "config", "diverged", "replay!", "shuffle!", "truth!", "lost-runs", "max-lost", "undone", "cw-hid", "lww-wrong", "causal!");
    for (c, t) in configs.iter().zip(&tallies) {
        println!(
            "{:<24} {:>8} {:>8} {:>8} {:>8} {:>9} {:>8} {:>8} {:>8} {:>10} {:>9}",
            c.name, t.diverged, t.replay_bad, t.shuffle_bad, t.truth_bad, t.lost_runs, t.lost_secs_max, t.resets_undone, t.cw_hidden,
            format!("{:.2}%", 100.0 * t.lww_inversions as f64 / t.lww_checked.max(1) as f64), t.clock_violation_runs
        );
    }
    println!();
    println!("Columns: diverged = runs where a device differs from the server. replay! = naive replay differs. shuffle! = another arrival order differs. truth! = differs from a replay of every event ever written (shows what compaction dropped). lost-runs = runs with an item below progress truly made after every reset. max-lost = largest loss in seconds of video. undone = items showing pre-reset position. cw-hid = items hidden from Continue Watching despite later progress. lww-wrong = last-writer fields not holding the truly last write. causal! = runs breaking the HLC guarantee.");
    println!();
    println!("Coverage and first failing seeds:");
    for (c, t) in configs.iter().zip(&tallies) {
        println!(
            "{} events={} dup_deliveries={} late_arrivals={} restarts={} purges={} offline_periods={} longest_offline_days={:.1} cross_device_ties={} max_frontier={} healthy_hlc_lead_days={:.1} unwatched_past_90pct={} lost_items={} reset_items={} cw_items_with_later_progress={} lww_checked={} plays_bad={} first_diverged={:?} first_lost={:?} secs={:.2} | {}",
            c.name, t.events, t.dups, t.late, t.restarts, t.purges, t.offline, t.longest_offline_ms as f64 / 86_400_000.0, t.ties, t.max_frontier,
            t.max_lead_ms as f64 / 86_400_000.0, t.unwatched_past_point, t.lost_items, t.reset_items, t.cw_later_progress, t.lww_checked, t.plays_bad, t.first_diverged_seed, t.first_lost_seed, t.secs, c.note
        );
    }
    println!();
    println!("total wall time {:.1} s", start.elapsed().as_secs_f64());
}

fn print_attacks() {
    let all = attacks::run_all();
    for a in &all {
        println!("{} [{:?}] reproduced={} {}\n    {}", a.id, a.verdict, a.reproduced, a.title, a.observed);
    }
    let bad = all.iter().filter(|a| !a.reproduced).count();
    println!("\n{} attacks, {} not reproduced", all.len(), bad);
}
