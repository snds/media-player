//! The playback decision (CORE-042, CORE-043, CORE-045; E5, E7). One question: what is the best
//! this device can show and play, with the least conversion?
//!
//! It walks the ladder in core/02 section 3.2 for each stream, on each engine: direct play, then
//! remux, then audio-only conversion, and re-encoding the picture last. The same crate runs on
//! the device for instant answers and on the server for the final word. Pure data in and out.
//!
//! Not here yet: the rules table per surface family (CORE-109, today it's preference order plus
//! the outcome), model tables (CORE-108) and final copy for reason codes (CORE-047).

mod engine;
mod plan;
mod reason;
mod rules;
mod subtitles;

pub use core_mediainfo::{Enhancement, VideoCodec};
pub use engine::holds_audio;
pub use plan::*;
pub use reason::{Reason, ReasonCode, Severity};
pub use rules::Mutant;
pub use subtitles::*;

/// Sent by client and server, so a mismatch is seen (core/02 section 3.5). Bump it when the same
/// inputs would give a different plan.
pub const DECISION_RULES_VERSION: u32 = 5;

/// Decide with the rules that ship.
pub fn decide(request: &Request) -> PlaybackPlan {
    engine::decide(request, rules::Rules::SHIPPED, true)
}

/// Decide with one deliberately wrong rule, so tests can show they would catch it.
#[cfg(feature = "rule-variants")]
pub fn decide_with_mutant(request: &Request, mutant: Mutant) -> PlaybackPlan {
    engine::decide(request, rules::Rules::mutant(mutant), true)
}
