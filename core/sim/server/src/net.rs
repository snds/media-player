//! Bad network conditions: latency, jitter, drops, stalls, cut-off bodies and a server that
//! hangs.
//!
//! What happens to each request depends only on the seed and the request's number, so a run
//! replays exactly, however the threads interleave.

use std::time::Duration;

/// One thing that can go wrong with a request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// Read the request, then hang up without a word. The client sees a broken connection.
    Drop,
    /// Say nothing for this long, then hang up. Longer than the client's timeout is a timeout.
    Stall(Duration),
    /// Send the head and half the body, then hang up.
    PartialBody,
    /// Read the request and never answer, until the server stops.
    Hang,
}

/// The network between the client and the fake.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Conditions {
    /// Added before every answer.
    pub latency: Duration,
    /// Up to this much more, picked per request from the seed.
    pub jitter: Duration,
    /// Each fault, with its chance per request in thousandths. Checked in order; the first
    /// that hits wins.
    pub faults: Vec<(Fault, u16)>,
    /// Faults for chosen request numbers, counted from 0. These win over `faults`.
    pub scripted: Vec<(usize, Fault)>,
    pub seed: u64,
}

/// What happens to one request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    pub delay: Duration,
    pub fault: Option<Fault>,
}

/// SplitMix64: small, fast and the same everywhere.
fn mix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

impl Conditions {
    /// A perfect network.
    pub fn none() -> Conditions {
        Conditions::default()
    }

    pub fn with_latency(mut self, latency: Duration, jitter: Duration) -> Conditions {
        self.latency = latency;
        self.jitter = jitter;
        self
    }

    /// Adds a fault that hits `per_mille` requests in a thousand.
    pub fn with_fault(mut self, fault: Fault, per_mille: u16) -> Conditions {
        self.faults.push((fault, per_mille.min(1000)));
        self
    }

    /// Makes request `n` (from 0) meet `fault`.
    pub fn with_scripted(mut self, n: usize, fault: Fault) -> Conditions {
        self.scripted.push((n, fault));
        self
    }

    pub fn with_seed(mut self, seed: u64) -> Conditions {
        self.seed = seed;
        self
    }

    /// What happens to request `n`.
    pub fn plan(&self, n: usize) -> Plan {
        let mut draw = {
            let mut state = mix(self.seed ^ mix(n as u64));
            move || {
                state = mix(state);
                state
            }
        };
        let jitter_ms = u64::try_from(self.jitter.as_millis()).unwrap_or(u64::MAX);
        let extra = if jitter_ms == 0 {
            0
        } else {
            draw() % (jitter_ms + 1)
        };
        let delay = self.latency + Duration::from_millis(extra);
        let scripted = self
            .scripted
            .iter()
            .find(|(at, _)| *at == n)
            .map(|(_, f)| *f);
        let fault = scripted.or_else(|| {
            self.faults
                .iter()
                .find(|(_, per_mille)| draw() % 1000 < u64::from(*per_mille))
                .map(|(f, _)| *f)
        });
        Plan { delay, fault }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_seed_gives_the_same_plan() {
        let c = Conditions::none()
            .with_latency(Duration::from_millis(5), Duration::from_millis(40))
            .with_fault(Fault::Drop, 300)
            .with_seed(7);
        let a: Vec<Plan> = (0..50).map(|n| c.plan(n)).collect();
        let b: Vec<Plan> = (0..50).map(|n| c.plan(n)).collect();
        assert_eq!(a, b);
        let other: Vec<Plan> = (0..50).map(|n| c.clone().with_seed(8).plan(n)).collect();
        assert_ne!(a, other, "a different seed changes the run");
    }

    #[test]
    fn jitter_stays_in_range_and_varies() {
        let c = Conditions::none()
            .with_latency(Duration::from_millis(10), Duration::from_millis(20))
            .with_seed(1);
        let delays: Vec<Duration> = (0..200).map(|n| c.plan(n).delay).collect();
        assert!(
            delays
                .iter()
                .all(|d| *d >= Duration::from_millis(10) && *d <= Duration::from_millis(30))
        );
        let distinct: std::collections::BTreeSet<_> = delays.iter().collect();
        assert!(distinct.len() > 5, "jitter must vary: {distinct:?}");
    }

    #[test]
    fn fault_rates_are_roughly_what_was_asked() {
        let c = Conditions::none().with_fault(Fault::Drop, 250).with_seed(3);
        let drops = (0..4000)
            .filter(|n| c.plan(*n).fault == Some(Fault::Drop))
            .count();
        assert!((800..1200).contains(&drops), "{drops} of 4000");
        let never = Conditions::none().with_fault(Fault::Drop, 0);
        assert!((0..1000).all(|n| never.plan(n).fault.is_none()));
        let always = Conditions::none().with_fault(Fault::Hang, 1000);
        assert!((0..1000).all(|n| always.plan(n).fault == Some(Fault::Hang)));
    }

    #[test]
    fn scripted_faults_win() {
        let c = Conditions::none()
            .with_fault(Fault::Drop, 1000)
            .with_scripted(2, Fault::PartialBody);
        assert_eq!(c.plan(2).fault, Some(Fault::PartialBody));
        assert_eq!(c.plan(1).fault, Some(Fault::Drop));
        let only = Conditions::none().with_scripted(0, Fault::Hang);
        assert_eq!(only.plan(0).fault, Some(Fault::Hang));
        assert_eq!(only.plan(1).fault, None);
    }
}
