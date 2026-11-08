//! The rule set. `Rules::SHIPPED` is what `core/docs/sync-rules.md` describes.
//!
//! Both Start over rules from DR-52 are always built, because Sean has not chosen
//! between them yet (CORE-148). [`START_OVER_RULE`] is the one line that picks.
//!
//! Every other non-shipped value exists only with the `rule-variants` feature, which
//! only `core/sim` turns on. They are rejected or deliberately wrong rules, kept so the
//! simulator can show that its checks would catch them.

/// How a Start over (a reset event) chooses what to clear. These are the two options
/// in DR-52. Every device and the server must use the same one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ResetRule {
    /// DR-52 rule B, Claude's working call: clear, per device, only the progress the
    /// resetting device had seen. A wrong clock can't wipe progress. The cost: progress
    /// the reset never saw comes back, so Start over can look undone.
    SeenPerDevice,
    /// DR-52 rule A: clear every progress event with an earlier timestamp. Start over
    /// always sticks, but a slow clock makes truly later progress look earlier, and the
    /// reset then wipes it silently.
    EarlierTimestamp,
}

/// **CORE-148: the Start over rule that ships.** Sean's choice is still open.
///
/// This is rule B, Claude's working call. To ship rule A, change this one line to
/// [`ResetRule::EarlierTimestamp`], then update section 3 of `core/docs/sync-rules.md`
/// and the expected numbers in `core/sim`. The reset event carries the same data under
/// both rules, so nothing in the stored format changes.
pub const START_OVER_RULE: ResetRule = ResetRule::SeenPerDevice;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ProgressRule {
    MaxPosition,
    /// docs/tech-stack-evaluation section 4.12. Wrong: loses progress.
    #[cfg(feature = "rule-variants")]
    LastWriterWins,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TieBreak {
    /// HLC, then device id, then event id.
    DeviceThenEvent,
    /// No tie-break, as the plans literally say. Arrival order then decides.
    #[cfg(feature = "rule-variants")]
    FirstArrival,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dedup {
    /// The unique event id is the idempotency key.
    ByEventId,
    /// A key built from the event's fields. Drops real events as retries.
    #[cfg(feature = "rule-variants")]
    ByFields,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum QueueCompaction {
    /// Drop only redundant progress: a later event from the same device has an equal
    /// or larger position.
    NonRedundant,
    #[cfg(feature = "rule-variants")]
    Off,
    /// core/03 section 2.2 as written: keep the latest per item. Loses progress.
    #[cfg(feature = "rule-variants")]
    LatestPerItem,
    /// Keep only the largest position. Loses progress made after a reset.
    #[cfg(feature = "rule-variants")]
    LargestOnly,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ClientClockGuard {
    /// Ignore implausible remote times, and recover if the saved time is far ahead.
    On,
    #[cfg(feature = "rule-variants")]
    Off,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ServerCopy {
    /// The server's reply carries the time it stored, and the device adopts it. Pulling
    /// back an event still in the queue also proves the server has it, so it leaves the
    /// queue. Together these mean a device never keeps a time the server has replaced,
    /// even if server compaction drops that event before the device could pull it.
    Adopt,
    /// The spike's behaviour: only a pull can change a time, and only an explicit
    /// acknowledgement empties the queue.
    #[cfg(feature = "rule-variants")]
    PullOnly,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rules {
    pub reset: ResetRule,
    pub progress: ProgressRule,
    pub tie: TieBreak,
    pub dedup: Dedup,
    pub queue: QueueCompaction,
    pub client_clock: ClientClockGuard,
    pub server_copy: ServerCopy,
}

impl Rules {
    pub const SHIPPED: Rules = Rules {
        reset: START_OVER_RULE,
        progress: ProgressRule::MaxPosition,
        tie: TieBreak::DeviceThenEvent,
        dedup: Dedup::ByEventId,
        queue: QueueCompaction::NonRedundant,
        client_clock: ClientClockGuard::On,
        server_copy: ServerCopy::Adopt,
    };
}

impl Rules {
    /// The shipped rules with a different Start over rule. Everything else is unchanged.
    pub const fn with_start_over(reset: ResetRule) -> Rules {
        Rules {
            reset,
            ..Rules::SHIPPED
        }
    }
}

impl Default for Rules {
    fn default() -> Self {
        Rules::SHIPPED
    }
}
