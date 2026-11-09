//! A fake API server for core tests and UI teams (CORE-090).
//!
//! It runs on the loopback address and answers the calls `core-api-client` covers, with
//! answers built from the examples in the server's committed OpenAPI document. Each answer
//! is checked against that document before it's sent, so the fake can't drift from the spec.
//!
//! - [`scenario`]: scripted server states, such as signed in, token expired or server busy.
//! - [`net`]: bad network conditions on top: latency, jitter, drops, stalls, cut-off bodies
//!   and a server that hangs. Seeded, so a run replays exactly.
//! - [`http`]: the loopback server itself. Tests can also give it their own script.
//! - [`spec`]: the embedded spec and the checker.
//!
//! The full write-up is `core/docs/sim-server.md`.

pub mod events;
pub mod http;
pub mod net;
pub mod scenario;
pub mod spec;

pub use events::{Authed, EventHub};
pub use http::{FakeServer, Reply, Seen, Upgrade, closed_address};
pub use net::{Conditions, Fault};
pub use scenario::{
    CHILD_PIN, CHILD_PROFILE_ID, COVERED, FakeApi, HeldRequest, PairingTiming, Scenario,
    SimProgress, adult_profile_id, catalogue_key, kept_tokens,
};
pub use spec::Spec;

use std::sync::Arc;

/// A fake server playing one scenario over one set of network conditions.
#[derive(Debug)]
pub struct SimServer {
    pub server: FakeServer,
    pub api: Arc<FakeApi>,
}

impl SimServer {
    /// Starts on a free loopback port.
    pub fn start(scenario: Scenario, conditions: Conditions) -> SimServer {
        SimServer::bind("127.0.0.1:0", scenario, conditions).expect("loopback is free")
    }

    /// Starts on a chosen address, such as `127.0.0.1:8096`.
    pub fn bind(
        addr: &str,
        scenario: Scenario,
        conditions: Conditions,
    ) -> std::io::Result<SimServer> {
        let api = Arc::new(FakeApi::new(scenario));
        let answering = Arc::clone(&api);
        let server = FakeServer::bind(addr, conditions, move |_, seen| {
            answering.answer(seen).into_reply()
        })?;
        Ok(SimServer { server, api })
    }

    /// The address to give the client, such as `http://127.0.0.1:50123`.
    pub fn url(&self) -> &str {
        &self.server.url
    }

    pub fn seen(&self) -> Vec<Seen> {
        self.server.seen()
    }

    /// Answers so far that the spec doesn't allow. Tests expect none.
    pub fn violations(&self) -> Vec<String> {
        self.api.violations()
    }
}

/// Reads the command line: `--scenario NAME --port N` and the network flags.
pub fn parse_args(args: &[String]) -> Result<(Scenario, Conditions, u16), String> {
    use std::time::Duration;
    let mut scenario = Scenario::SignedIn;
    let mut conditions = Conditions::none();
    let mut port = 8096;
    let mut busy = (2u32, 2u32);
    let mut i = 0;
    let value = |i: usize| -> Result<&str, String> {
        args.get(i + 1)
            .map(String::as_str)
            .ok_or_else(|| format!("{} needs a value", args[i]))
    };
    let number = |i: usize| -> Result<u64, String> {
        value(i)?
            .parse()
            .map_err(|_| format!("{} needs a number", args[i]))
    };
    let per_mille = |i: usize| -> Result<u16, String> {
        u16::try_from(number(i)?.min(1000)).map_err(|e| e.to_string())
    };
    while i < args.len() {
        match args[i].as_str() {
            "--scenario" => {
                scenario = Scenario::from_name(value(i)?).ok_or_else(|| {
                    let names: Vec<&str> = Scenario::ALL.iter().map(|s| s.name()).collect();
                    format!("unknown scenario; pick one of {}", names.join(", "))
                })?;
            }
            "--port" => port = u16::try_from(number(i)?).map_err(|e| e.to_string())?,
            "--latency-ms" => conditions.latency = Duration::from_millis(number(i)?),
            "--jitter-ms" => conditions.jitter = Duration::from_millis(number(i)?),
            "--seed" => conditions.seed = number(i)?,
            "--drop" => conditions.faults.push((Fault::Drop, per_mille(i)?)),
            "--partial" => conditions.faults.push((Fault::PartialBody, per_mille(i)?)),
            "--hang" => conditions.faults.push((Fault::Hang, per_mille(i)?)),
            "--stall-ms" => {
                let ms = number(i)?;
                conditions
                    .faults
                    .push((Fault::Stall(Duration::from_millis(ms)), 1000));
            }
            "--busy-retry-after" => {
                busy.0 = u32::try_from(number(i)?).map_err(|e| e.to_string())?
            }
            "--busy-times" => busy.1 = u32::try_from(number(i)?).map_err(|e| e.to_string())?,
            other => return Err(format!("unknown flag {other}")),
        }
        i += 2;
    }
    if let Scenario::ServerBusy { .. } = scenario {
        scenario = Scenario::ServerBusy {
            retry_after_secs: busy.0,
            times: busy.1,
        };
    }
    Ok((scenario, conditions, port))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn args(text: &str) -> Vec<String> {
        text.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn the_command_line_reads() {
        let (s, c, p) = parse_args(&args(
            "--scenario server-busy --busy-times 3 --port 9000 --latency-ms 200 --jitter-ms 50 --drop 100 --seed 4",
        ))
        .unwrap();
        assert_eq!(
            s,
            Scenario::ServerBusy {
                retry_after_secs: 2,
                times: 3
            }
        );
        assert_eq!(p, 9000);
        assert_eq!(c.latency, Duration::from_millis(200));
        assert_eq!(c.jitter, Duration::from_millis(50));
        assert_eq!(c.faults, [(Fault::Drop, 100)]);
        assert_eq!(c.seed, 4);
        assert_eq!(parse_args(&[]).unwrap().0, Scenario::SignedIn);
        assert!(parse_args(&args("--scenario nope")).is_err());
        assert!(parse_args(&args("--port")).is_err());
        assert!(parse_args(&args("--what 1")).is_err());
    }
}
