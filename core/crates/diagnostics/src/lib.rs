//! The local log ring buffer (CORE-082).
//!
//! The core keeps its recent logs on the device, so a diagnostics bundle (CORE-083) can be
//! built from them later, and only if the person chooses to send one. Nothing here sends
//! anything anywhere (A12, D17).
//!
//! - [`LogRing`] holds the last 24 hours, in at most 10 MB, dropping the oldest first.
//! - Each message is capped, so one huge line can't push everything else out.
//! - Access, refresh and pairing tokens are blanked out before a line is kept.
//! - [`LogRing::to_json_lines`] and [`LogRing::from_json_lines`] let a host keep the buffer
//!   across restarts in its own storage.
//!
//! - [`session`] writes the structured playback-session log (CORE-061) into the ring.
//!
//! The ring takes the time from the caller, because WebAssembly has no clock of its own.

pub mod session;

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// How much the ring keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LogLimits {
    /// Entries older than this, counted back from the newest, are dropped.
    pub max_age_ms: u64,
    /// The ring's total size, by [`LogEntry::size`].
    pub max_bytes: usize,
    /// A longer message is cut to this many bytes.
    pub max_message_bytes: usize,
}

impl LogLimits {
    /// 24 hours.
    pub const DAY_MS: u64 = 24 * 60 * 60 * 1000;
    /// 10 MB.
    pub const TEN_MB: usize = 10 * 1000 * 1000;
}

impl Default for LogLimits {
    /// CORE-082: the last 24 hours, within 10 MB. A message is cut at 8 KiB.
    fn default() -> LogLimits {
        LogLimits {
            max_age_ms: LogLimits::DAY_MS,
            max_bytes: LogLimits::TEN_MB,
            max_message_bytes: 8 * 1024,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Error,
    Warn,
    Info,
    Debug,
}

/// One line of the log.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogEntry {
    /// Milliseconds since the Unix epoch, from the host's clock.
    pub at_ms: u64,
    pub level: Level,
    /// Which part of the core wrote it, such as `api-client`.
    pub target: String,
    pub message: String,
    /// The error catalogue code, when the line is about one (CORE-080).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// Links this line to the server's log and the session timeline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub correlation_id: Option<String>,
}

/// What an entry costs beyond its text: the time, the level and the bookkeeping.
const ENTRY_OVERHEAD: usize = 32;

impl LogEntry {
    pub fn new(at_ms: u64, level: Level, target: &str, message: &str) -> LogEntry {
        LogEntry {
            at_ms,
            level,
            target: target.to_owned(),
            message: message.to_owned(),
            code: None,
            correlation_id: None,
        }
    }

    pub fn with_code(mut self, code: &str) -> LogEntry {
        self.code = Some(code.to_owned());
        self
    }

    pub fn with_correlation_id(mut self, id: &str) -> LogEntry {
        self.correlation_id = Some(id.to_owned());
        self
    }

    /// What this entry counts against [`LogLimits::max_bytes`].
    pub fn size(&self) -> usize {
        ENTRY_OVERHEAD
            + self.target.len()
            + self.message.len()
            + self.code.as_ref().map_or(0, String::len)
            + self.correlation_id.as_ref().map_or(0, String::len)
    }
}

/// The server's token prefixes: access, refresh and device pairing codes.
const TOKEN_PREFIXES: &[&str] = &["mpa_", "mpr_", "mpd_"];
const REDACTED: &str = "[redacted]";

fn is_token_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '~' | '+' | '/' | '=')
}

/// Blanks out anything that looks like a secret: the word after `Bearer `, and any word that
/// starts with one of the server's token prefixes.
pub fn redact(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    loop {
        let bearer = ["Bearer ", "bearer "]
            .iter()
            .filter_map(|m| rest.find(m).map(|at| (at, m.len())))
            .min();
        let token = TOKEN_PREFIXES
            .iter()
            .filter_map(|p| {
                rest.match_indices(p)
                    .find(|(at, _)| {
                        // A word start, so `xmpa_` in the middle of a word is left alone.
                        rest[..*at]
                            .chars()
                            .next_back()
                            .is_none_or(|c| !is_token_char(c))
                    })
                    .map(|(at, p)| (at, p.len()))
            })
            .min();
        let Some((at, keep)) = [bearer, token].into_iter().flatten().min() else {
            out.push_str(rest);
            return out;
        };
        out.push_str(&rest[..at + keep]);
        let after = &rest[at + keep..];
        let secret = after.find(|c| !is_token_char(c)).unwrap_or(after.len());
        if secret > 0 {
            out.push_str(REDACTED);
        }
        rest = &after[secret..];
    }
}

fn cut(text: &mut String, max_bytes: usize) {
    const MARK: &str = " [cut]";
    if text.len() <= max_bytes {
        return;
    }
    let mut end = max_bytes.saturating_sub(MARK.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    text.push_str(MARK);
}

/// The last day of logs, oldest first.
#[derive(Clone, Debug)]
pub struct LogRing {
    limits: LogLimits,
    entries: VecDeque<LogEntry>,
    bytes: usize,
    newest_ms: u64,
    dropped: u64,
}

impl Default for LogRing {
    fn default() -> LogRing {
        LogRing::new(LogLimits::default())
    }
}

impl LogRing {
    pub fn new(limits: LogLimits) -> LogRing {
        LogRing {
            limits,
            entries: VecDeque::new(),
            bytes: 0,
            newest_ms: 0,
            dropped: 0,
        }
    }

    pub fn limits(&self) -> LogLimits {
        self.limits
    }

    /// Keeps one line, after blanking secrets and cutting a long message. Drops the oldest
    /// lines to stay inside the limits.
    pub fn push(&mut self, mut entry: LogEntry) {
        entry.message = redact(&entry.message);
        cut(&mut entry.message, self.limits.max_message_bytes);
        entry.target = redact(&entry.target);
        cut(&mut entry.target, 64);
        if let Some(id) = &mut entry.correlation_id {
            cut(id, 64);
        }
        if let Some(code) = &mut entry.code {
            cut(code, 64);
        }
        self.newest_ms = self.newest_ms.max(entry.at_ms);
        if self.too_old(&entry) || entry.size() > self.limits.max_bytes {
            self.dropped += 1;
            return;
        }
        self.bytes += entry.size();
        self.entries.push_back(entry);
        self.trim();
    }

    /// Drops lines older than the age limit at `now_ms`, such as after the app slept.
    /// Also drops any line that arrived out of order and has since grown too old.
    pub fn prune(&mut self, now_ms: u64) {
        self.newest_ms = self.newest_ms.max(now_ms);
        let before = self.entries.len();
        let cutoff = self.newest_ms.saturating_sub(self.limits.max_age_ms);
        self.entries.retain(|e| e.at_ms >= cutoff);
        self.dropped += (before - self.entries.len()) as u64;
        self.bytes = self.entries.iter().map(LogEntry::size).sum();
    }

    fn too_old(&self, entry: &LogEntry) -> bool {
        entry.at_ms < self.newest_ms.saturating_sub(self.limits.max_age_ms)
    }

    fn trim(&mut self) {
        while let Some(front) = self.entries.front() {
            if self.bytes <= self.limits.max_bytes && !self.too_old(front) {
                break;
            }
            self.bytes -= front.size();
            self.entries.pop_front();
            self.dropped += 1;
        }
    }

    /// Oldest first.
    pub fn entries(&self) -> impl Iterator<Item = &LogEntry> {
        self.entries.iter()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The total size of what's kept, by [`LogEntry::size`].
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    /// How many lines have been dropped since this ring was made.
    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    /// One JSON object per line, oldest first. For the host to keep across restarts.
    pub fn to_json_lines(&self) -> String {
        let mut out = String::new();
        for e in &self.entries {
            out.push_str(&serde_json::to_string(e).expect("a log entry always serialises"));
            out.push('\n');
        }
        out
    }

    /// Reads what [`LogRing::to_json_lines`] wrote. The limits apply again, and a line that
    /// doesn't read is skipped and counted as dropped, so a damaged file can't stop the app.
    pub fn from_json_lines(text: &str, limits: LogLimits) -> LogRing {
        let mut ring = LogRing::new(limits);
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            match serde_json::from_str::<LogEntry>(line) {
                Ok(entry) => ring.push(entry),
                Err(_) => ring.dropped += 1,
            }
        }
        ring
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: u64 = 60 * 60 * 1000;

    fn line(at_ms: u64, message: &str) -> LogEntry {
        LogEntry::new(at_ms, Level::Info, "test", message)
    }

    fn small() -> LogLimits {
        LogLimits {
            max_age_ms: 10 * HOUR,
            max_bytes: 1000,
            max_message_bytes: 200,
        }
    }

    fn check_bytes(ring: &LogRing) {
        let sum: usize = ring.entries().map(LogEntry::size).sum();
        assert_eq!(ring.bytes(), sum);
        assert!(ring.bytes() <= ring.limits().max_bytes);
    }

    #[test]
    fn the_defaults_are_a_day_within_ten_megabytes() {
        let limits = LogLimits::default();
        assert_eq!(limits.max_age_ms, 86_400_000);
        assert_eq!(limits.max_bytes, 10_000_000);
    }

    #[test]
    fn it_never_holds_more_than_ten_megabytes() {
        // About 12 MB of one-kilobyte lines, all inside the day.
        let mut ring = LogRing::default();
        let text = "x".repeat(1000);
        for i in 0..12_000u64 {
            ring.push(line(1_000_000 + i, &text));
            assert!(ring.bytes() <= LogLimits::TEN_MB);
        }
        check_bytes(&ring);
        assert!(ring.dropped() > 0);
        // The newest is kept and the oldest went first.
        assert_eq!(ring.entries().last().unwrap().at_ms, 1_000_000 + 11_999);
        let first = ring.entries().next().unwrap().at_ms;
        assert_eq!(first - 1_000_000, ring.dropped());
    }

    #[test]
    fn lines_older_than_the_limit_are_dropped() {
        let mut ring = LogRing::new(small());
        ring.push(line(0, "old"));
        ring.push(line(5 * HOUR, "middle"));
        ring.push(line(11 * HOUR, "new"));
        let kept: Vec<_> = ring.entries().map(|e| e.message.as_str()).collect();
        assert_eq!(kept, ["middle", "new"]);
        // A line from before the window is refused at once.
        ring.push(line(HOUR / 2, "late"));
        assert_eq!(ring.len(), 2);
        // After a long sleep, prune empties what's gone stale.
        ring.prune(16 * HOUR);
        assert_eq!(ring.len(), 1);
        ring.prune(30 * HOUR);
        assert!(ring.is_empty());
        assert_eq!(ring.dropped(), 4);
        check_bytes(&ring);
    }

    #[test]
    fn a_line_exactly_at_the_limit_stays() {
        let mut ring = LogRing::new(small());
        ring.push(line(0, "edge"));
        ring.push(line(10 * HOUR, "now"));
        assert_eq!(ring.len(), 2);
    }

    #[test]
    fn a_long_message_is_cut_so_it_cant_push_everything_out() {
        let mut ring = LogRing::new(small());
        ring.push(line(0, "first"));
        ring.push(line(1, &"é".repeat(5000)));
        let long = &ring.entries().last().unwrap().message;
        assert!(long.len() <= 200, "{}", long.len());
        assert!(long.ends_with(" [cut]"));
        assert_eq!(ring.len(), 2, "the first line survives");
        check_bytes(&ring);
    }

    #[test]
    fn tokens_are_blanked_before_a_line_is_kept() {
        let cases = [
            (
                "GET /api/v1/libraries Authorization: Bearer abc.def-123",
                "GET /api/v1/libraries Authorization: Bearer [redacted]",
            ),
            (
                "refresh with mpr_9xYz_ab, then mpa_Q1w2 worked",
                "refresh with mpr_[redacted], then mpa_[redacted] worked",
            ),
            (
                "pairing code mpd_ABC, ok",
                "pairing code mpd_[redacted], ok",
            ),
            ("bearer token", "bearer [redacted]"),
            // Not a secret: a prefix in the middle of a word, or nothing after it.
            ("xmpa_abc and Bearer ", "xmpa_abc and Bearer "),
            ("nothing here", "nothing here"),
        ];
        for (input, expected) in cases {
            assert_eq!(redact(input), expected, "{input}");
        }
        let mut ring = LogRing::default();
        ring.push(line(0, "sent Bearer mpa_secret"));
        let kept = &ring.entries().next().unwrap().message;
        assert!(!kept.contains("secret"), "{kept}");
    }

    #[test]
    fn the_buffer_survives_a_restart_through_json_lines() {
        let mut ring = LogRing::new(small());
        ring.push(
            LogEntry::new(5, Level::Error, "api-client", "no answer")
                .with_code("NET.SERVER_UNREACHABLE")
                .with_correlation_id("req_1"),
        );
        ring.push(line(6, "fine"));
        let text = ring.to_json_lines();
        assert_eq!(text.lines().count(), 2);
        let back = LogRing::from_json_lines(&text, small());
        assert_eq!(
            back.entries().collect::<Vec<_>>(),
            ring.entries().collect::<Vec<_>>()
        );
        // A damaged line is skipped, not fatal.
        let damaged = format!("{text}{{not json\n");
        let back = LogRing::from_json_lines(&damaged, small());
        assert_eq!(back.len(), 2);
        assert_eq!(back.dropped(), 1);
    }

    #[test]
    fn an_entry_bigger_than_the_whole_ring_is_refused() {
        let limits = LogLimits {
            max_bytes: 50,
            ..small()
        };
        let mut ring = LogRing::new(limits);
        ring.push(line(0, "short"));
        ring.push(line(1, &"y".repeat(100)));
        assert_eq!(ring.len(), 1);
        assert_eq!(ring.dropped(), 1);
        check_bytes(&ring);
    }
}
