//! Hybrid logical clock (HLC): a timestamp that mixes wall-clock time with a counter,
//! so events stay in a sensible order even when device clocks disagree.
//!
//! Layout: 64-bit milliseconds, then a 32-bit counter. Compare `wall_ms` first, then
//! `counter`. A 16-bit counter wraps after about 7.6 days of playback while the time
//! is stuck ahead (spike attack A11), so this one is 32 bits.

use serde::{Deserialize, Serialize};

/// A remote time more than this far ahead of the device's best idea of "now" is not
/// believed. One hour, so an ordinary wrong time zone setting does not trip it often.
pub const MAX_REMOTE_LEAD_MS: u64 = 3_600_000;

#[derive(
    Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default, Serialize, Deserialize,
)]
pub struct Hlc {
    pub wall_ms: u64,
    pub counter: u32,
}

impl Hlc {
    /// The next value after this one. Overflowing the counter moves to the next
    /// millisecond, so the result is always strictly larger unless `wall_ms` is at
    /// its limit, which the sanity checks stop an event from ever reaching.
    fn successor(self) -> Hlc {
        match self.counter.checked_add(1) {
            Some(counter) => Hlc { counter, ..self },
            None => Hlc {
                wall_ms: self.wall_ms.saturating_add(1),
                counter: 0,
            },
        }
    }
}

/// Whether a remote time was believed. See [`Clock::observe_checked`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RemoteTime {
    Accepted,
    /// Too far ahead to be true. The clock did not move.
    Ignored,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Clock {
    last: Hlc,
}

impl Clock {
    /// Carry on from a saved value. The saved value must survive purges (CORE-152).
    pub fn restored(last: Hlc) -> Clock {
        Clock { last }
    }

    pub fn last(&self) -> Hlc {
        self.last
    }

    /// Stamp a local event, given this device's physical clock.
    pub fn now(&mut self, physical_ms: u64) -> Hlc {
        self.last = if physical_ms > self.last.wall_ms {
            Hlc {
                wall_ms: physical_ms,
                counter: 0,
            }
        } else {
            self.last.successor()
        };
        self.last
    }

    /// Absorb a remote time, with no sanity check. The result sorts after `remote`.
    pub fn observe(&mut self, remote: Hlc, physical_ms: u64) -> Hlc {
        let old = self.last;
        let wall_ms = old.wall_ms.max(remote.wall_ms).max(physical_ms);
        let base = if wall_ms == old.wall_ms && wall_ms == remote.wall_ms {
            old.counter.max(remote.counter)
        } else if wall_ms == old.wall_ms {
            old.counter
        } else if wall_ms == remote.wall_ms {
            remote.counter
        } else {
            self.last = Hlc {
                wall_ms,
                counter: 0,
            };
            return self.last;
        };
        self.last = Hlc {
            wall_ms,
            counter: base,
        }
        .successor();
        self.last
    }

    /// Absorb a remote time only if it is plausible (CORE-151).
    ///
    /// "Plausible" is judged against the later of this device's clock and the server's
    /// clock. Using the server's clock too matters for a device that has the wrong
    /// time in the past: without it, every honest event would look "from the future"
    /// and that device could never catch up.
    pub fn observe_checked(
        &mut self,
        remote: Hlc,
        physical_ms: u64,
        server_now_ms: u64,
    ) -> RemoteTime {
        let reference = physical_ms.max(server_now_ms);
        if remote.wall_ms > reference.saturating_add(MAX_REMOTE_LEAD_MS) {
            return RemoteTime::Ignored;
        }
        self.observe(remote, physical_ms);
        RemoteTime::Accepted
    }

    /// Recovery from a saved time that is too far ahead (CORE-151). Returns true if
    /// the clock moved.
    ///
    /// The clock drops to the latest time an honest event can carry, which is the
    /// server's time plus the limit. That keeps it after everything it has believed.
    pub fn recover_if_ahead(&mut self, server_now_ms: u64) -> bool {
        let ceiling = server_now_ms.saturating_add(MAX_REMOTE_LEAD_MS);
        if self.last.wall_ms <= ceiling {
            return false;
        }
        self.last = Hlc {
            wall_ms: ceiling,
            counter: 0,
        };
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: u64 = 1_800_000_000_000;
    const YEAR: u64 = 365 * 86_400_000;

    #[test]
    fn stamps_always_rise_even_when_the_physical_clock_goes_back() {
        let mut c = Clock::default();
        let a = c.now(T0);
        let b = c.now(T0 - 5_000);
        let d = c.now(T0 + 1);
        assert!(a < b && b < d);
    }

    #[test]
    fn observed_time_sorts_before_the_next_stamp() {
        let mut c = Clock::default();
        let remote = Hlc {
            wall_ms: T0 + 500,
            counter: 7,
        };
        let seen = c.observe(remote, T0);
        assert!(seen > remote);
        assert!(c.now(T0) > remote);
    }

    #[test]
    fn counter_overflow_moves_to_the_next_millisecond() {
        let mut c = Clock::restored(Hlc {
            wall_ms: T0,
            counter: u32::MAX,
        });
        let next = c.now(T0 - 1);
        assert_eq!(
            next,
            Hlc {
                wall_ms: T0 + 1,
                counter: 0
            }
        );
    }

    #[test]
    fn a_year_ahead_cannot_move_a_healthy_clock() {
        let mut c = Clock::default();
        c.now(T0);
        let before = c.last();
        let bad = Hlc {
            wall_ms: T0 + YEAR,
            counter: 0,
        };
        assert_eq!(c.observe_checked(bad, T0, T0), RemoteTime::Ignored);
        assert_eq!(c.last(), before);
    }

    #[test]
    fn a_corrupt_largest_time_is_ignored() {
        let mut c = Clock::default();
        let bad = Hlc {
            wall_ms: u64::MAX,
            counter: u32::MAX,
        };
        assert_eq!(c.observe_checked(bad, T0, T0), RemoteTime::Ignored);
        assert!(c.now(T0 + 1).wall_ms == T0 + 1);
    }

    #[test]
    fn a_device_stuck_in_the_past_still_catches_up_through_the_server() {
        let mut c = Clock::default();
        let behind = T0 - 30 * YEAR;
        c.now(behind);
        let honest = Hlc {
            wall_ms: T0,
            counter: 0,
        };
        assert_eq!(c.observe_checked(honest, behind, T0), RemoteTime::Accepted);
        assert!(c.now(behind) > honest);
    }

    #[test]
    fn recovery_lowers_a_poisoned_clock_and_keeps_it_after_honest_events() {
        let mut c = Clock::default();
        c.now(T0 + YEAR);
        let honest_latest = Hlc {
            wall_ms: T0 + MAX_REMOTE_LEAD_MS,
            counter: 0,
        };
        assert!(c.recover_if_ahead(T0));
        assert!(!c.recover_if_ahead(T0), "second call has nothing to do");
        assert!(c.now(T0) > honest_latest);
        assert!(c.last().wall_ms < T0 + YEAR);
    }
}
