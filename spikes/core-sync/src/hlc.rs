//! Hybrid logical clock, after Kulkarni et al. 2014. `wall` is the largest
//! physical time seen, in milliseconds. `counter` orders events within one `wall`.
//! The plans fix neither the bit widths nor any limit on how far ahead a remote
//! time may be, so this plain form has neither limit.

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct Hlc {
    pub wall: u64,
    pub counter: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Clock {
    pub last: Hlc,
}

impl Clock {
    /// Stamp a local event, given the device's physical clock.
    pub fn now(&mut self, pt: u64) -> Hlc {
        if pt > self.last.wall {
            self.last = Hlc { wall: pt, counter: 0 };
        } else {
            self.last.counter = self.last.counter.saturating_add(1);
        }
        self.last
    }

    /// Absorb a time received from elsewhere.
    pub fn observe(&mut self, m: Hlc, pt: u64) -> Hlc {
        let old = self.last;
        let wall = old.wall.max(m.wall).max(pt);
        let counter = if wall == old.wall && wall == m.wall {
            old.counter.max(m.counter).saturating_add(1)
        } else if wall == old.wall {
            old.counter.saturating_add(1)
        } else if wall == m.wall {
            m.counter.saturating_add(1)
        } else {
            0
        };
        self.last = Hlc { wall, counter };
        self.last
    }
}
