//! The structured playback-session log (CORE-061).
//!
//! Each playback session writes typed lines to the [`LogRing`](crate::LogRing): when it
//! started, which plan was chosen and why, each switch to another plan, seeks, pauses,
//! stalls, errors and the stop. Every line of one session carries the same
//! `correlation_id`, so a diagnostics bundle (CORE-083) can show one session as a timeline.
//!
//! - **One line is one JSON object** in the entry's `message`, with an `event` field, such
//!   as `{"event":"stall_end","position_secs":61,"took_ms":2500}`.
//! - **Errors carry their catalogue code** in the entry's `code` (CORE-080), never free text.
//! - **No titles and no tokens.** A line holds positions, timings, plan labels and reason
//!   codes only. There is no field for an item, a title, a file path or an address, so
//!   there is nothing that could hold one. The ring also blanks tokens on every line.
//! - **Regular position ticks write nothing.** A film would otherwise fill the ring.
//!
//! The caller passes the time, as everywhere in the core.

use crate::{Level, LogEntry};
use serde::{Deserialize, Serialize};

/// The `target` of every playback-session line.
pub const TARGET: &str = "playback";

/// What a plan said, for the log. Labels and reason codes only, never a reason's details,
/// the version's name or anything else that could name the film.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanNote {
    /// `ready` or `unplayable`.
    pub status: String,
    /// `direct-play`, `remux`, `transcode` or `none`.
    pub delivery: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub container: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<String>,
    pub video: String,
    pub audio: String,
    pub subtitles: String,
    pub picture: String,
    pub ladder_step: u8,
    pub rules_version: u32,
    /// Reason codes in the plan's order, such as `CONTAINER.UNSUPPORTED`.
    pub reasons: Vec<String>,
}

/// One thing that happened in a playback session.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
// An event lives only until it is written as one line, so its size doesn't matter.
#[allow(clippy::large_enum_variant)]
pub enum SessionEvent {
    /// Playback began at this position.
    Start {
        position_secs: u32,
    },
    /// The plan the session plays with.
    Decision {
        plan: PlanNote,
    },
    /// A new plan while playing, such as after a track change or a fallback.
    Switch {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<PlanNote>,
        to: PlanNote,
    },
    Seek {
        position_secs: u32,
    },
    Pause {
        position_secs: u32,
    },
    Resume {
        position_secs: u32,
    },
    /// The player stopped to buffer.
    Stall {
        position_secs: u32,
    },
    /// Buffering ended. `took_ms` is 0 if the start of the stall wasn't seen.
    StallEnd {
        position_secs: u32,
        took_ms: u64,
    },
    /// Playback failed. The catalogue code is in the entry's `code`.
    Error {
        position_secs: u32,
    },
    Stop {
        position_secs: u32,
    },
}

impl SessionEvent {
    fn level(&self) -> Level {
        match self {
            SessionEvent::Stall { .. } => Level::Warn,
            _ => Level::Info,
        }
    }

    /// The log line for this event in session `session_id`.
    pub fn entry(&self, at_ms: u64, session_id: &str) -> LogEntry {
        let message = serde_json::to_string(self).expect("a session event always serialises");
        LogEntry::new(at_ms, self.level(), TARGET, &message).with_correlation_id(session_id)
    }

    /// The log line for a failure, at the catalogue's level, with its catalogue code.
    /// `session_id` is `None` when playback failed before a session started.
    pub fn error_entry(
        at_ms: u64,
        session_id: Option<&str>,
        position_secs: u32,
        code: &str,
        level: Level,
    ) -> LogEntry {
        let mut entry = SessionEvent::Error { position_secs }.entry(at_ms, "");
        entry.correlation_id = session_id.map(str::to_owned);
        entry.level = level;
        entry.with_code(code)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note() -> PlanNote {
        PlanNote {
            status: "ready".to_owned(),
            delivery: "remux".to_owned(),
            container: Some("FragmentedMp4Hls".to_owned()),
            engine: Some("mse".to_owned()),
            video: "copy".to_owned(),
            audio: "copy".to_owned(),
            subtitles: "off".to_owned(),
            picture: "Sdr".to_owned(),
            ladder_step: 3,
            rules_version: 7,
            reasons: vec!["CONTAINER.UNSUPPORTED".to_owned()],
        }
    }

    #[test]
    fn each_line_is_one_json_object_with_its_session() {
        let entry = SessionEvent::StallEnd {
            position_secs: 61,
            took_ms: 2500,
        }
        .entry(1000, "ps-1");
        assert_eq!(
            entry.message,
            r#"{"event":"stall_end","position_secs":61,"took_ms":2500}"#
        );
        assert_eq!(entry.target, TARGET);
        assert_eq!(entry.correlation_id.as_deref(), Some("ps-1"));
        assert_eq!(entry.code, None);
        assert_eq!(entry.level, Level::Info);
        assert_eq!(entry.at_ms, 1000);
    }

    #[test]
    fn a_stall_is_a_warning() {
        let entry = SessionEvent::Stall { position_secs: 5 }.entry(0, "ps-1");
        assert_eq!(entry.level, Level::Warn);
    }

    #[test]
    fn a_decision_reads_back_as_the_same_plan() {
        let entry = SessionEvent::Decision { plan: note() }.entry(0, "ps-1");
        let back: SessionEvent = serde_json::from_str(&entry.message).unwrap();
        assert_eq!(back, SessionEvent::Decision { plan: note() });
        let switch = SessionEvent::Switch {
            from: None,
            to: note(),
        }
        .entry(0, "ps-1");
        assert!(!switch.message.contains("\"from\""), "{}", switch.message);
    }

    #[test]
    fn an_error_carries_its_code_and_level() {
        let entry =
            SessionEvent::error_entry(0, Some("ps-1"), 42, "CORE.STORE_FAILED", Level::Error);
        assert_eq!(entry.message, r#"{"event":"error","position_secs":42}"#);
        assert_eq!(entry.code.as_deref(), Some("CORE.STORE_FAILED"));
        assert_eq!(entry.level, Level::Error);
        assert_eq!(entry.correlation_id.as_deref(), Some("ps-1"));
        let early = SessionEvent::error_entry(0, None, 0, "CORE.STORE_FAILED", Level::Warn);
        assert_eq!(early.correlation_id, None);
        assert_eq!(early.level, Level::Warn);
    }
}
