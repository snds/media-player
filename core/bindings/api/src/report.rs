//! Live progress for the admin view (SRV-292): where the player is in a server playback session,
//! sent with `PUT /api/v1/playback/sessions/{id}/progress`.
//!
//! This is only for the admin's live list of sessions. Resume points never come from it: they
//! are the watch history the sync engine keeps and `SyncNow` pushes (CORE-159). So a report that
//! is late, dropped or never sent loses nothing a person would miss.
//!
//! Rules (also in `core/docs/sync-rules.md`, section 13):
//!
//! - **Only with a server session and a server.** The host names the session with
//!   `Action::ServerSession`. With no session, or no server (`UseServer`), nothing is sent.
//! - **A change of state goes at once:** playing, paused or buffering. **A new position on its
//!   own goes at most every [`REPORT_EVERY_MS`]**, counted from the last report queued. The end
//!   of the session sends its last position once, as `paused`, since the server has no stopped
//!   state; ending the server session is the host's `DELETE`.
//! - **One request at a time.** A report made while another is on its way waits, and a newer one
//!   replaces it: only the latest is ever sent.
//! - **A failure waits before the next try:** [`FIRST_BACKOFF_MS`], doubling to
//!   [`MAX_BACKOFF_MS`], and a success starts again from nothing. The next try sends the latest
//!   report. A `404` means the session has ended, or isn't this profile's: nothing more goes to
//!   it.
//! - **Playback never waits on it.** Reports go from their own thread, and nothing about them
//!   shows on a screen. The WebAssembly build has no threads, so it sends none yet.
//! - **Sign-out drops everything** (CORE-169): reports waiting or waiting to retry are
//!   forgotten, with the server's client, and a request already on its way is not retried.

use core_api_client::generated::{PlaybackProgress, ReportedPlayState};
use core_api_client::{ApiClient, ApiError, PlainHttp};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

/// A new position on its own is reported at most this often. Watch history saves on the same
/// cadence (CORE-060). It is a constant, not a `CoreConfig` field, because a new record field
/// would break the ABI.
pub const REPORT_EVERY_MS: u64 = 10_000;

/// The wait after the first failure in a row. Each failure after it doubles the wait.
pub const FIRST_BACKOFF_MS: u64 = 5_000;

/// The longest wait between tries.
pub const MAX_BACKOFF_MS: u64 = 300_000;

/// What the player is doing, as the server takes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PlayState {
    Playing,
    Paused,
    Buffering,
}

impl PlayState {
    fn wire(self) -> ReportedPlayState {
        match self {
            PlayState::Playing => ReportedPlayState::Playing,
            PlayState::Paused => ReportedPlayState::Paused,
            PlayState::Buffering => ReportedPlayState::Buffering,
        }
    }
}

/// What the facade asks for, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Report {
    /// The host named this server session. Reporting to it starts afresh.
    Attach { session_id: String },
    /// Where the player is now. `last` for the end of the session, which always goes.
    At {
        session_id: String,
        position_ms: u64,
        state: PlayState,
        last: bool,
    },
}

/// One request's worth.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Update {
    pub session_id: String,
    pub position_ms: u64,
    pub state: PlayState,
}

/// How a request went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Taken,
    /// `404`: the session has ended, or isn't this profile's.
    Gone,
    Failed,
}

/// The last report queued, for deciding whether the next one is due.
#[derive(Clone, Debug)]
struct Queued {
    session_id: String,
    position_ms: u64,
    state: PlayState,
    at_ms: u64,
}

/// The rules, with no threads or network, so they can be tested on their own.
#[derive(Debug, Default)]
pub(crate) struct Plan {
    last: Option<Queued>,
    /// A session that answered `404`. Nothing more goes to it.
    gone: Option<String>,
    /// The next request, if one is due. A newer report replaces it.
    pending: Option<Update>,
    in_flight: bool,
    /// Failures in a row.
    failures: u32,
    /// No request before this time, after a failure.
    wait_until_ms: u64,
    /// Reports replaced before they were sent.
    pub superseded: u32,
}

/// What the sender should do next.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Next {
    Send(Update),
    /// Nothing to send, or one is already on its way: wait to be woken.
    Idle,
    /// Something to send after this many milliseconds.
    WaitMs(u64),
}

/// The wait after `failures` failures in a row.
pub(crate) fn backoff_ms(failures: u32) -> u64 {
    let doublings = failures.saturating_sub(1).min(16);
    FIRST_BACKOFF_MS
        .saturating_mul(1 << doublings)
        .min(MAX_BACKOFF_MS)
}

impl Plan {
    pub fn report(&mut self, report: Report, now_ms: u64) {
        match report {
            Report::Attach { session_id } => {
                if self.gone.as_deref() == Some(session_id.as_str()) {
                    self.gone = None;
                }
                // A fresh session: whatever comes next is due.
                self.last = None;
            }
            Report::At {
                session_id,
                position_ms,
                state,
                last,
            } => self.at(session_id, position_ms, state, last, now_ms),
        }
    }

    fn at(&mut self, session_id: String, position_ms: u64, state: PlayState, last: bool, now: u64) {
        if self.gone.as_deref() == Some(session_id.as_str()) {
            return;
        }
        let due = match &self.last {
            Some(q) if q.session_id == session_id => {
                last || q.state != state
                    || (q.position_ms != position_ms
                        // A clock that went back counts as time enough.
                        && (now < q.at_ms || now - q.at_ms >= REPORT_EVERY_MS))
            }
            _ => true,
        };
        if !due {
            return;
        }
        self.last = Some(Queued {
            session_id: session_id.clone(),
            position_ms,
            state,
            at_ms: now,
        });
        let update = Update {
            session_id,
            position_ms,
            state,
        };
        if self.pending.replace(update).is_some() {
            self.superseded = self.superseded.saturating_add(1);
        }
    }

    pub fn next(&mut self, now_ms: u64) -> Next {
        if self.in_flight || self.pending.is_none() {
            return Next::Idle;
        }
        if now_ms < self.wait_until_ms {
            return Next::WaitMs(self.wait_until_ms - now_ms);
        }
        self.in_flight = true;
        self.pending.take().map_or(Next::Idle, Next::Send)
    }

    pub fn done(&mut self, sent: Update, outcome: Outcome, now_ms: u64) {
        self.in_flight = false;
        match outcome {
            Outcome::Taken => {
                self.failures = 0;
                self.wait_until_ms = 0;
            }
            Outcome::Gone => {
                self.failures = 0;
                self.wait_until_ms = 0;
                if self
                    .pending
                    .as_ref()
                    .is_some_and(|p| p.session_id == sent.session_id)
                {
                    self.pending = None;
                }
                self.gone = Some(sent.session_id);
            }
            Outcome::Failed => {
                self.failures = self.failures.saturating_add(1);
                self.wait_until_ms = now_ms.saturating_add(backoff_ms(self.failures));
                // Try again with the latest: this one, unless a newer one is waiting.
                if self.pending.is_none() {
                    self.pending = Some(sent);
                }
            }
        }
    }
}

/// The host's clock, shared with the sending thread.
pub(crate) type Clock = Arc<dyn crate::facade::TimeSource>;

struct State {
    plan: Plan,
    /// The client for the server `UseServer` named, as of the latest report.
    client: Option<Arc<ApiClient<PlainHttp>>>,
    started: bool,
    closed: bool,
    /// Goes up at each sign-out. A request sent before it doesn't count afterwards.
    generation: u64,
}

/// Sends reports from its own thread, one at a time.
pub(crate) struct Reporter {
    state: Mutex<State>,
    wake: Condvar,
}

impl std::fmt::Debug for Reporter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Reporter").finish_non_exhaustive()
    }
}

impl Reporter {
    pub fn new() -> Arc<Reporter> {
        Arc::new(Reporter {
            state: Mutex::new(State {
                plan: Plan::default(),
                client: None,
                started: false,
                closed: false,
                generation: 0,
            }),
            wake: Condvar::new(),
        })
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Takes the facade's reports. With no server, nothing is kept or sent. Always wakes the
    /// sender, so a wait after a failure is measured on the host's clock as it moves.
    pub fn take(
        self: &Arc<Self>,
        client: Option<Arc<ApiClient<PlainHttp>>>,
        reports: Vec<Report>,
        clock: &Clock,
    ) {
        // WebAssembly has no threads to send from (see the module notes).
        if cfg!(target_arch = "wasm32") {
            return;
        }
        let Some(client) = client else {
            return;
        };
        let now = clock.now_ms();
        let mut state = self.lock();
        if state.closed {
            return;
        }
        state.client = Some(client);
        for report in reports {
            state.plan.report(report, now);
        }
        if !state.started {
            state.started = true;
            let me = Arc::clone(self);
            let clock = Arc::clone(clock);
            let spawned = std::thread::Builder::new()
                .name("core-progress".to_owned())
                .spawn(move || me.run(&clock));
            if spawned.is_err() {
                // No thread, no reports: playback carries on.
                state.closed = true;
            }
        }
        drop(state);
        self.wake.notify_all();
    }

    /// Forgets every report and the server's client, for a sign-out (CORE-169). The thread
    /// stays, idle, for the next server. A request already on its way finishes, and is never
    /// tried again.
    pub fn forget(&self) {
        let mut state = self.lock();
        state.plan = Plan::default();
        state.client = None;
        state.generation = state.generation.wrapping_add(1);
        drop(state);
        self.wake.notify_all();
    }

    /// Whether anything is waiting to be sent. For tests.
    #[cfg(test)]
    pub fn has_pending(&self) -> bool {
        self.lock().plan.pending.is_some()
    }

    /// Stops the sending thread. A request on its way finishes first.
    pub fn close(&self) {
        self.lock().closed = true;
        self.wake.notify_all();
    }

    fn run(&self, clock: &Clock) {
        let mut state = self.lock();
        loop {
            if state.closed {
                return;
            }
            match state.plan.next(clock.now_ms()) {
                Next::Send(update) => {
                    let client = state.client.clone();
                    let generation = state.generation;
                    drop(state);
                    let outcome = client.map_or(Outcome::Failed, |c| send(&c, &update));
                    state = self.lock();
                    // After a sign-out the plan is fresh: this answer belongs to none of it.
                    if state.generation == generation {
                        state.plan.done(update, outcome, clock.now_ms());
                    }
                }
                Next::Idle => {
                    state = self.wake.wait(state).unwrap_or_else(|e| e.into_inner());
                }
                Next::WaitMs(ms) => {
                    let wait = std::time::Duration::from_millis(ms);
                    state = self
                        .wake
                        .wait_timeout(state, wait)
                        .unwrap_or_else(|e| e.into_inner())
                        .0;
                }
            }
        }
    }
}

fn send(client: &ApiClient<PlainHttp>, update: &Update) -> Outcome {
    let progress = PlaybackProgress {
        position_ms: update.position_ms,
        state: update.state.wire(),
    };
    match client.report_playback_progress(&update.session_id, &progress) {
        Ok(()) => Outcome::Taken,
        Err(ApiError::Problem { status: 404, .. } | ApiError::Status { status: 404 }) => {
            Outcome::Gone
        }
        Err(_) => Outcome::Failed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(id: &str, secs: u64, state: PlayState) -> Report {
        Report::At {
            session_id: id.to_owned(),
            position_ms: secs * 1000,
            state,
            last: false,
        }
    }

    fn update(id: &str, secs: u64, state: PlayState) -> Update {
        Update {
            session_id: id.to_owned(),
            position_ms: secs * 1000,
            state,
        }
    }

    use PlayState::*;

    /// Sends whatever is due at `now`, answering with `outcome`, and returns it.
    fn send_due(plan: &mut Plan, now: u64, outcome: Outcome) -> Option<Update> {
        match plan.next(now) {
            Next::Send(u) => {
                plan.done(u.clone(), outcome, now);
                Some(u)
            }
            _ => None,
        }
    }

    #[test]
    fn a_position_goes_at_most_every_ten_seconds_and_a_state_change_at_once() {
        let mut plan = Plan::default();
        let mut sent = Vec::new();
        for s in 0..=25u64 {
            plan.report(at("a", s, Playing), s * 1000);
            sent.extend(send_due(&mut plan, s * 1000, Outcome::Taken));
        }
        assert_eq!(
            sent,
            [
                update("a", 0, Playing),
                update("a", 10, Playing),
                update("a", 20, Playing)
            ]
        );
        plan.report(at("a", 21, Paused), 26_000);
        assert_eq!(
            send_due(&mut plan, 26_000, Outcome::Taken),
            Some(update("a", 21, Paused)),
            "a pause goes at once, 6 s after the last"
        );
        // The end goes even with nothing new.
        plan.report(
            Report::At {
                session_id: "a".to_owned(),
                position_ms: 21_000,
                state: Paused,
                last: true,
            },
            26_500,
        );
        assert_eq!(
            send_due(&mut plan, 26_500, Outcome::Taken),
            Some(update("a", 21, Paused))
        );
    }

    #[test]
    fn one_at_a_time_and_only_the_latest() {
        let mut plan = Plan::default();
        plan.report(at("a", 0, Playing), 0);
        let Next::Send(first) = plan.next(0) else {
            panic!("the first goes at once");
        };
        plan.report(at("a", 1, Paused), 1000);
        plan.report(at("a", 2, Playing), 2000);
        plan.report(at("a", 3, Buffering), 3000);
        assert_eq!(plan.next(3000), Next::Idle, "one is on its way");
        plan.done(first, Outcome::Taken, 3000);
        assert_eq!(plan.next(3000), Next::Send(update("a", 3, Buffering)));
        assert_eq!(plan.superseded, 2);
    }

    #[test]
    fn a_failure_waits_longer_each_time_and_a_success_resets_it() {
        assert_eq!(
            (1..=8).map(backoff_ms).collect::<Vec<_>>(),
            [
                5_000, 10_000, 20_000, 40_000, 80_000, 160_000, 300_000, 300_000
            ]
        );
        let mut plan = Plan::default();
        plan.report(at("a", 0, Playing), 0);
        assert!(send_due(&mut plan, 0, Outcome::Failed).is_some());
        plan.report(at("a", 1, Paused), 1000);
        assert_eq!(plan.next(1000), Next::WaitMs(4000));
        assert_eq!(
            send_due(&mut plan, 5000, Outcome::Failed),
            Some(update("a", 1, Paused)),
            "the latest goes after the wait"
        );
        assert_eq!(plan.next(14_999), Next::WaitMs(1), "then 10 s");
        assert_eq!(
            send_due(&mut plan, 15_000, Outcome::Taken),
            Some(update("a", 1, Paused)),
            "the failed one again, since nothing newer came"
        );
        plan.report(at("a", 2, Playing), 15_001);
        assert!(
            matches!(plan.next(15_001), Next::Send(_)),
            "no wait after a success"
        );
    }

    #[test]
    fn a_session_that_answers_404_gets_nothing_more_until_named_again() {
        let mut plan = Plan::default();
        plan.report(at("a", 0, Playing), 0);
        assert!(send_due(&mut plan, 0, Outcome::Gone).is_some());
        plan.report(at("a", 1, Paused), 1000);
        plan.report(at("a", 2, Playing), 2000);
        assert_eq!(plan.next(2000), Next::Idle);
        // Another session still reports.
        plan.report(at("b", 2, Playing), 2000);
        assert_eq!(
            send_due(&mut plan, 2000, Outcome::Taken),
            Some(update("b", 2, Playing))
        );
        // The host names "a" again, such as a new start that got the same id.
        plan.report(
            Report::Attach {
                session_id: "a".to_owned(),
            },
            3000,
        );
        plan.report(at("a", 3, Playing), 3000);
        assert_eq!(
            send_due(&mut plan, 3000, Outcome::Taken),
            Some(update("a", 3, Playing))
        );
    }

    #[test]
    fn a_404_drops_what_was_waiting_for_that_session() {
        let mut plan = Plan::default();
        plan.report(at("a", 0, Playing), 0);
        let Next::Send(first) = plan.next(0) else {
            panic!()
        };
        plan.report(at("a", 1, Paused), 1000);
        plan.done(first, Outcome::Gone, 1000);
        assert_eq!(plan.next(1000), Next::Idle);
    }
}
