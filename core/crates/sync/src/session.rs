//! Playback session tracking (CORE-060): what a player reports in, progress saves out.
//!
//! A player tells the session what happens: playing, a regular tick, a seek, a pause, a
//! stop. The session answers with the progress to save, if any. The caller passes that to
//! [`crate::SyncEngine::act`], which saves it and queues it for the server.
//!
//! - **While playing, progress saves at least every [`SAVE_EVERY_MS`].** The first tick
//!   at or after the deadline saves. [`PlaybackSession::next_save_due_ms`] says when that
//!   is, so a host can set a timer instead of ticking.
//! - **Pause and stop always save** the position they report, unless it is already saved.
//! - **Nothing saves after a stop.** A late tick from a player that is shutting down is
//!   ignored.
//! - **Nothing saves twice.** An unchanged position is not sent again. The deadline still
//!   moves on, so a frozen picture doesn't send an event every tick.
//! - **A clock that goes backwards** restarts the 10-second window from the new time.
//!   It never stops saves until the clock catches up.
//!
//! Like the rest of this crate it does no I/O and has no clock: the caller passes the time.

use crate::engine::UserAction;

/// While playing, progress saves at least this often.
pub const SAVE_EVERY_MS: u64 = 10_000;

/// What a player reports. Positions are in whole seconds, as the sync events are.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PlayerReport {
    /// Playback started or resumed.
    Playing {
        position_secs: u32,
    },
    /// A regular update while playing. Every second is a good rate.
    Tick {
        position_secs: u32,
    },
    /// The person jumped. The next save sends the new position.
    Seeked {
        position_secs: u32,
    },
    Paused {
        position_secs: u32,
    },
    /// Playback ended, or the person left the player.
    Stopped {
        position_secs: u32,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SessionState {
    Playing,
    Paused,
    Stopped,
}

#[derive(Clone, Debug)]
pub struct PlaybackSession {
    state: SessionState,
    position_secs: u32,
    saved_secs: u32,
    /// When the 10-second window last started: at the start, or at a save.
    window_start_ms: u64,
}

impl PlaybackSession {
    /// A session that starts playing at `position_secs`. That position is where the
    /// player opened, so it counts as already saved.
    pub fn start(position_secs: u32, now_ms: u64) -> PlaybackSession {
        PlaybackSession {
            state: SessionState::Playing,
            position_secs,
            saved_secs: position_secs,
            window_start_ms: now_ms,
        }
    }

    pub fn state(&self) -> SessionState {
        self.state
    }

    /// The latest position the player reported.
    pub fn position_secs(&self) -> u32 {
        self.position_secs
    }

    /// The latest position handed out to save.
    pub fn saved_secs(&self) -> u32 {
        self.saved_secs
    }

    /// When the next timed save is due. `None` unless playing.
    pub fn next_save_due_ms(&self) -> Option<u64> {
        (self.state == SessionState::Playing)
            .then(|| self.window_start_ms.saturating_add(SAVE_EVERY_MS))
    }

    /// Fold one report in. Returns the progress to save now, if any.
    pub fn report(&mut self, report: PlayerReport, now_ms: u64) -> Option<UserAction> {
        if self.state == SessionState::Stopped {
            return None;
        }
        if now_ms < self.window_start_ms {
            self.window_start_ms = now_ms;
        }
        match report {
            PlayerReport::Playing { position_secs } => {
                self.position_secs = position_secs;
                self.state = SessionState::Playing;
                // The pause already saved and started a window. If that was 10 s or more
                // ago, this save restarts it; otherwise it keeps running.
                self.save_if_due(now_ms)
            }
            PlayerReport::Tick { position_secs } | PlayerReport::Seeked { position_secs } => {
                self.position_secs = position_secs;
                if self.state == SessionState::Playing {
                    self.save_if_due(now_ms)
                } else {
                    None
                }
            }
            PlayerReport::Paused { position_secs } => {
                self.position_secs = position_secs;
                self.state = SessionState::Paused;
                self.save(now_ms)
            }
            PlayerReport::Stopped { position_secs } => {
                self.position_secs = position_secs;
                self.state = SessionState::Stopped;
                self.save(now_ms)
            }
        }
    }

    fn save_if_due(&mut self, now_ms: u64) -> Option<UserAction> {
        if now_ms >= self.window_start_ms.saturating_add(SAVE_EVERY_MS) {
            self.save(now_ms)
        } else {
            None
        }
    }

    fn save(&mut self, now_ms: u64) -> Option<UserAction> {
        self.window_start_ms = now_ms;
        if self.position_secs == self.saved_secs {
            return None;
        }
        self.saved_secs = self.position_secs;
        Some(UserAction::ReportProgress {
            position_secs: self.position_secs,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: u64 = 1_800_000_000_000;

    fn saved(a: Option<UserAction>) -> Option<u32> {
        match a {
            Some(UserAction::ReportProgress { position_secs }) => Some(position_secs),
            None => None,
            Some(other) => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn saves_every_ten_seconds_while_playing() {
        let mut s = PlaybackSession::start(0, T);
        let mut saves = Vec::new();
        for i in 1..=30u32 {
            let got = s.report(
                PlayerReport::Tick { position_secs: i },
                T + u64::from(i) * 1000,
            );
            saves.extend(saved(got).map(|p| (i, p)));
        }
        assert_eq!(saves, vec![(10, 10), (20, 20), (30, 30)]);
        assert_eq!(s.next_save_due_ms(), Some(T + 40_000));
    }

    #[test]
    fn pause_and_stop_save_at_once() {
        let mut s = PlaybackSession::start(100, T);
        assert_eq!(
            saved(s.report(PlayerReport::Paused { position_secs: 103 }, T + 3000)),
            Some(103)
        );
        assert_eq!(s.next_save_due_ms(), None);
        assert_eq!(
            saved(s.report(PlayerReport::Playing { position_secs: 103 }, T + 60_000)),
            None
        );
        // Resuming after a long pause restarts the window, so a tick 9 s later is not yet due.
        assert_eq!(
            saved(s.report(PlayerReport::Tick { position_secs: 112 }, T + 69_000)),
            None
        );
        assert_eq!(
            saved(s.report(PlayerReport::Stopped { position_secs: 114 }, T + 71_000)),
            Some(114)
        );
        assert_eq!(
            saved(s.report(PlayerReport::Tick { position_secs: 115 }, T + 99_000)),
            None,
            "nothing saves after a stop"
        );
        assert_eq!(s.state(), SessionState::Stopped);
    }

    #[test]
    fn an_unchanged_position_is_not_sent_twice() {
        let mut s = PlaybackSession::start(500, T);
        assert_eq!(
            saved(s.report(PlayerReport::Tick { position_secs: 500 }, T + 10_000)),
            None
        );
        assert_eq!(
            saved(s.report(PlayerReport::Paused { position_secs: 500 }, T + 11_000)),
            None
        );
    }

    #[test]
    fn a_rewind_is_saved_too() {
        let mut s = PlaybackSession::start(3000, T);
        s.report(
            PlayerReport::Seeked {
                position_secs: 1200,
            },
            T + 1000,
        );
        assert_eq!(
            saved(s.report(
                PlayerReport::Stopped {
                    position_secs: 1201
                },
                T + 2000
            )),
            Some(1201)
        );
    }

    #[test]
    fn a_clock_going_back_restarts_the_window_instead_of_stopping_saves() {
        let mut s = PlaybackSession::start(0, T);
        // The host clock jumps back an hour.
        let back = T - 3_600_000;
        assert_eq!(
            saved(s.report(PlayerReport::Tick { position_secs: 1 }, back)),
            None
        );
        assert_eq!(
            saved(s.report(PlayerReport::Tick { position_secs: 11 }, back + 10_000)),
            Some(11)
        );
    }
}
