//! The rule set. `Rules::SHIPPED` is what `core/docs/sync-rules.md` describes.
//!
//! Every other value exists only with the `rule-variants` feature, which only
//! `core/sim` turns on. They are rejected or deliberately wrong rules, kept so the
//! simulator can show that its checks would catch them.

/// How a reset chooses what to clear.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ResetRule {
    /// DR-52, working call: clear per device only what the writer had seen.
    SeenPerDevice,
    /// The plain reading of the plans: clear everything with an earlier timestamp.
    /// A wrong clock then wipes progress that truly came later.
    #[cfg(feature = "rule-variants")]
    EarlierTimestamp,
}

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
        reset: ResetRule::SeenPerDevice,
        progress: ProgressRule::MaxPosition,
        tie: TieBreak::DeviceThenEvent,
        dedup: Dedup::ByEventId,
        queue: QueueCompaction::NonRedundant,
        client_clock: ClientClockGuard::On,
        server_copy: ServerCopy::Adopt,
    };
}

impl Default for Rules {
    fn default() -> Self {
        Rules::SHIPPED
    }
}
