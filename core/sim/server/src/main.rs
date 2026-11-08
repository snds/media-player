//! core-sim-server [--scenario NAME] [--port N] [--latency-ms N] [--jitter-ms N]
//!                 [--drop PER_MILLE] [--partial PER_MILLE] [--hang PER_MILLE] [--stall-ms N]
//!                 [--seed N] [--busy-retry-after SECS] [--busy-times N]
//!
//! Runs the fake server on 127.0.0.1 until stopped, for building screens without a real
//! server. It only listens on the loopback address.

use core_sim_server::{SimServer, parse_args};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (scenario, conditions, port) = match parse_args(&args) {
        Ok(parsed) => parsed,
        Err(why) => {
            eprintln!("{why}");
            std::process::exit(2);
        }
    };
    let sim = match SimServer::bind(&format!("127.0.0.1:{port}"), scenario, conditions) {
        Ok(sim) => sim,
        Err(e) => {
            eprintln!("can't listen on port {port}: {e}");
            std::process::exit(1);
        }
    };
    let (access, refresh) = core_sim_server::kept_tokens();
    println!("fake server at {} playing {}", sim.url(), scenario.name());
    println!("kept access token: {access}");
    println!("kept refresh token: {refresh}");
    loop {
        std::thread::park();
    }
}
