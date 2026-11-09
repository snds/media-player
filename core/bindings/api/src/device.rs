//! Signing in with a code (CORE-023): the device authorization grant of RFC 8628, which the
//! server offers since SRV-033. A TV, which has no good keyboard, shows a short code; a person
//! signed in on a phone or computer types it, or scans it, and approves the TV.
//!
//! Rules (the full text is `core/docs/sync-rules.md` section 17):
//!
//! - **One sign-in by code at a time.** Starting another stops the one before. The
//!   `DeviceSignIn` screen shows where the latest one stands, as [`DeviceSignInState`].
//! - **The core asks at the server's interval**, starting one interval after the code
//!   arrives. `DEVICE.SLOW_DOWN` adds [`SLOW_DOWN_SECS`] to the interval for the rest of that
//!   code's life, as RFC 8628 section 3.5 says. A `429` waits for its `Retry-After`.
//! - **It stops** when someone approves or denies, when the code runs out (by the server's
//!   answer or the core's own count, whichever comes first), when the app cancels, and at
//!   sign-out. Nothing more is sent after that.
//! - **No answer is not the end.** A poll that gets no answer, or a `5xx`, shows
//!   `NetworkTrouble` with the code still on screen, and the core asks again, waiting twice as
//!   long each time up to [`DeviceSignInSettings::max_backoff_secs`], until the code runs out.
//!   The next answer puts it back to `Waiting`.
//! - **Approval goes through the CORE-024 path**, exactly as `Action::SignedIn`: the access
//!   token stays in memory and the refresh token goes only to the app's `SecureStore`.
//! - **The device code is a secret.** It is kept in memory only, blanked from the log and from
//!   problem texts, and overwritten when the flow ends. Only the short user code is shown.
//! - **A late approval is not used.** Tokens that arrive after a cancel, or for a server other
//!   than the one the core already syncs with, are sent back to the server with a sign-out, so
//!   no forgotten sign-in is left working there, and never reach the store.
//! - **Native builds only.** The WebAssembly build has no threads to poll from and no network
//!   of its own; there the screen shows `Failed` with `CORE.DEVICE_SIGN_IN_UNAVAILABLE`.

// The WebAssembly build has no poller, so most of this is unused there.
#![cfg_attr(target_arch = "wasm32", allow(dead_code, unused_imports))]

use crate::facade::Core;
use crate::types::*;
use core_api_client::generated::{StartDeviceCodeRequest, StartedDeviceCode, TokenSet};
use core_api_client::{ApiClient, ApiError, PlainHttp, RetryPolicy, wipe_secret};
use core_diagnostics::{Level, LogEntry};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Weak};
use std::time::Duration;

/// Added to the interval at each `DEVICE.SLOW_DOWN` (RFC 8628 section 3.5).
pub const SLOW_DOWN_SECS: u32 = 5;

/// How a sign-in by code is timed. Apps use the default; tests make a second shorter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeviceSignInSettings {
    /// How long one of the server's seconds really is.
    pub second: Duration,
    /// The longest wait between tries while the network is in trouble, in those seconds.
    pub max_backoff_secs: u32,
    /// For one request, from connecting to the last byte.
    pub request_timeout: Duration,
}

impl Default for DeviceSignInSettings {
    fn default() -> DeviceSignInSettings {
        DeviceSignInSettings {
            second: Duration::from_secs(1),
            max_backoff_secs: 60,
            request_timeout: Duration::from_secs(10),
        }
    }
}

/// What the `DeviceSignIn` screen shows.
#[derive(Clone, Debug)]
pub(crate) struct Shown {
    state: DeviceSignInState,
    user_code: Option<String>,
    verification_uri: Option<String>,
    verification_uri_complete: Option<String>,
    expires_in_secs: u32,
    /// When the code runs out, on the host's clock.
    expires_at_ms: Option<u64>,
    /// One second, in milliseconds, as [`DeviceSignInSettings::second`] says.
    second_ms: u64,
    poll_every_secs: u32,
    problem: Option<CoreError>,
}

impl Default for Shown {
    fn default() -> Shown {
        Shown {
            state: DeviceSignInState::Idle,
            user_code: None,
            verification_uri: None,
            verification_uri_complete: None,
            expires_in_secs: 0,
            expires_at_ms: None,
            second_ms: 1000,
            poll_every_secs: 0,
            problem: None,
        }
    }
}

impl Shown {
    fn running(&self) -> bool {
        matches!(
            self.state,
            DeviceSignInState::Starting
                | DeviceSignInState::Waiting
                | DeviceSignInState::NetworkTrouble
        )
    }

    /// A state that ends the flow: the code no longer works, so it no longer shows.
    fn ended(&self, state: DeviceSignInState, problem: Option<CoreError>) -> Shown {
        Shown {
            state,
            user_code: None,
            verification_uri: None,
            verification_uri_complete: None,
            expires_at_ms: None,
            poll_every_secs: 0,
            problem,
            ..self.clone()
        }
    }

    /// The same code, in another running state.
    fn with(
        &self,
        state: DeviceSignInState,
        poll_every_secs: u32,
        problem: Option<CoreError>,
    ) -> Shown {
        Shown {
            state,
            poll_every_secs,
            problem,
            ..self.clone()
        }
    }

    pub(crate) fn view(&self, now_ms: u64) -> ViewState {
        let seconds_left = self.expires_at_ms.map_or(0, |at| {
            let left = at.saturating_sub(now_ms);
            u32::try_from(left.div_ceil(self.second_ms.max(1))).unwrap_or(u32::MAX)
        });
        ViewState::DeviceSignIn {
            state: self.state,
            user_code: self.user_code.clone(),
            verification_uri: self.verification_uri.clone(),
            verification_uri_complete: self.verification_uri_complete.clone(),
            expires_in_secs: self.expires_in_secs,
            seconds_left,
            poll_every_secs: self.poll_every_secs,
            problem: self.problem.clone(),
        }
    }
}

#[derive(Default)]
pub(crate) struct Flow {
    /// Counts starts and cancels. A polling thread whose number is no longer this one stops.
    run: u64,
    shown: Shown,
}

/// The one sign-in by code, shared by the core and its polling thread.
#[derive(Default)]
pub(crate) struct DeviceFlow {
    flow: Mutex<Flow>,
    /// Wakes a waiting poller at once when its run is stopped.
    wake: Condvar,
}

impl DeviceFlow {
    fn lock(&self) -> MutexGuard<'_, Flow> {
        self.flow
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub(crate) fn shown(&self) -> Shown {
        self.lock().shown.clone()
    }

    /// Waits `wait`, or less if run `run` is stopped. True if it is still the current run.
    #[cfg(not(target_arch = "wasm32"))]
    fn wait(&self, run: u64, wait: Duration) -> bool {
        let until = std::time::Instant::now() + wait;
        let mut flow = self.lock();
        loop {
            if flow.run != run {
                return false;
            }
            let left = until.saturating_duration_since(std::time::Instant::now());
            if left.is_zero() {
                return true;
            }
            flow = self
                .wake
                .wait_timeout(flow, left)
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .0;
        }
    }
}

fn line(now_ms: u64, level: Level, text: &str, problem: Option<&CoreError>) -> LogEntry {
    let entry = LogEntry::new(now_ms, level, "sign-in", text);
    match problem {
        Some(CoreError::Failed { code, .. }) => {
            entry.with_code(core_errors::ErrorCode::from(*code).id())
        }
        None => entry,
    }
}

/// What a log line says for each state. Never the codes: the user code is harmless, but the
/// log has no need of it.
fn says(state: DeviceSignInState) -> (&'static str, Level) {
    match state {
        DeviceSignInState::Idle => ("Sign-in with a code: nothing started.", Level::Info),
        DeviceSignInState::Starting => (
            "Sign-in with a code: asking the server for one.",
            Level::Info,
        ),
        DeviceSignInState::Waiting => (
            "Sign-in with a code: waiting for someone to approve it.",
            Level::Info,
        ),
        DeviceSignInState::Approved => {
            ("Sign-in with a code: approved, and signed in.", Level::Info)
        }
        DeviceSignInState::Expired => ("Sign-in with a code: the code ran out.", Level::Info),
        DeviceSignInState::Denied => (
            "Sign-in with a code: turned down on the server.",
            Level::Warn,
        ),
        DeviceSignInState::Cancelled => ("Sign-in with a code: cancelled.", Level::Info),
        DeviceSignInState::NetworkTrouble => (
            "Sign-in with a code: the server didn't answer; trying again.",
            Level::Warn,
        ),
        DeviceSignInState::Failed => ("Sign-in with a code: it couldn't go on.", Level::Warn),
    }
}

impl Core {
    /// The `DeviceSignIn` screen.
    pub(crate) fn device_sign_in_view(&self) -> ViewState {
        self.device_flow().shown().view(self.now_ms())
    }

    /// Shows `shown` if `run` is still the current run, and logs the new state. False if the
    /// run was stopped, when nothing changes.
    fn device_show(&self, run: u64, shown: Shown) -> bool {
        let flow = self.device_flow();
        let mut held = flow.lock();
        if held.run != run {
            return false;
        }
        self.device_put(&mut held, shown);
        true
    }

    /// Puts `shown` on screen with the flow held, so no other run can slip in between.
    fn device_put(&self, held: &mut Flow, shown: Shown) {
        let changed = held.shown.state != shown.state;
        let shown = Shown {
            problem: shown.problem.map(|p| self.scrubbed(p)),
            ..shown
        };
        let entry = changed.then(|| {
            let (text, level) = says(shown.state);
            line(self.now_ms(), level, text, shown.problem.as_ref())
        });
        held.shown = shown;
        self.touch_screen(ScreenId::DeviceSignIn);
        if let Some(entry) = entry {
            self.log_lines(vec![entry]);
        }
    }

    /// Stops the sign-in by code that is running, if any, and shows `Cancelled`. Nothing more
    /// goes to the server for it. Tokens it gets after this are never used.
    pub fn cancel_device_sign_in(&self) {
        let flow = self.device_flow();
        let mut held = flow.lock();
        if !held.shown.running() {
            return;
        }
        held.run += 1;
        let cancelled = held.shown.ended(DeviceSignInState::Cancelled, None);
        self.device_put(&mut held, cancelled);
        drop(held);
        flow.wake.notify_all();
    }

    /// For a host that can't run the code flow, such as the WebAssembly build: the screen shows
    /// `Failed` with `CORE.DEVICE_SIGN_IN_UNAVAILABLE`.
    pub fn device_sign_in_unavailable(&self) {
        let flow = self.device_flow();
        let mut held = flow.lock();
        held.run += 1;
        let failed = held.shown.ended(
            DeviceSignInState::Failed,
            Some(CoreError::from_catalogue(
                core_errors::ErrorCode::DeviceSignInUnavailable,
                "This app can't sign in with a code yet. Sign in another way.".to_owned(),
            )),
        );
        self.device_put(&mut held, failed);
        drop(held);
        flow.wake.notify_all();
    }

    /// Someone approved: hand the pair to the CORE-024 path, if `run` is still current. The
    /// pair comes back if it wasn't used, to be signed out on the server.
    fn device_approved(&self, run: u64, server_url: &str, tokens: TokenSet) -> Option<TokenSet> {
        let flow = self.device_flow();
        let mut held = flow.lock();
        if held.run != run {
            return Some(tokens);
        }
        let Some(refresh_token) = tokens.refresh_token.clone() else {
            // The code flow always sends the refresh token in the body. Without one there is
            // nothing to keep the sign-in going with, so it isn't used.
            let failed = held.shown.ended(
                DeviceSignInState::Failed,
                Some(crate::remote::api_problem(ApiError::Unexpected {
                    status: 200,
                    detail: "the approval had no refresh token".to_owned(),
                })),
            );
            self.device_put(&mut held, failed);
            return Some(tokens);
        };
        let accepted = self.signed_in(
            server_url.to_owned(),
            tokens.access_token.clone(),
            refresh_token,
        );
        let shown = if accepted {
            held.shown.ended(DeviceSignInState::Approved, None)
        } else {
            held.shown.ended(
                DeviceSignInState::Failed,
                Some(crate::remote::other_server()),
            )
        };
        self.device_put(&mut held, shown);
        (!accepted).then_some(tokens)
    }
}

/// Starts signing in with a code to `server_url`, as the device `device_name` (shown to the
/// person who approves it; the platform is the `surface` the core started with). It returns
/// at once: a thread of its own asks the server for a code, then asks at the server's interval
/// whether someone approved, and changes the `DeviceSignIn` screen as it goes. `after` runs
/// after each change, so a host can tell its listeners. A sign-in by code already running is
/// stopped first. The thread holds the core weakly, so dropping the core stops it too.
pub fn start_device_sign_in(
    core: &Arc<Core>,
    server_url: String,
    device_name: String,
    settings: DeviceSignInSettings,
    after: Arc<dyn Fn() + Send + Sync>,
) {
    if cfg!(target_arch = "wasm32") {
        core.device_sign_in_unavailable();
        after();
        return;
    }
    let flow = Arc::clone(core.device_flow());
    let run = {
        let mut held = flow.lock();
        held.run += 1;
        let starting = Shown {
            state: DeviceSignInState::Starting,
            second_ms: u64::try_from(settings.second.as_millis())
                .unwrap_or(u64::MAX)
                .max(1),
            ..Shown::default()
        };
        core.device_put(&mut held, starting);
        held.run
    };
    flow.wake.notify_all();
    #[cfg(not(target_arch = "wasm32"))]
    {
        let poller = Poller {
            core: Arc::downgrade(core),
            flow,
            run,
            url: server_url.trim().trim_end_matches('/').to_owned(),
            device_name,
            settings,
            after: Arc::clone(&after),
        };
        let spawned = std::thread::Builder::new()
            .name("core-device-sign-in".to_owned())
            .spawn(move || poller.run());
        if let Err(e) = spawned {
            let failed = core.device_flow().shown().ended(
                DeviceSignInState::Failed,
                Some(CoreError::from_catalogue(
                    core_errors::ErrorCode::BadRequest,
                    format!("Signing in with a code couldn't start. ({e})"),
                )),
            );
            core.device_show(run, failed);
        }
    }
    #[cfg(target_arch = "wasm32")]
    let _ = (run, server_url, device_name);
    after();
}

/// What one poll's answer means.
#[derive(Debug, PartialEq)]
enum Heard {
    Pending,
    SlowDown,
    /// `429`: wait this many seconds, at least.
    RateLimited(u32),
    Expired,
    Denied,
    /// No answer, or the server failing: try again later.
    Trouble,
    /// Anything else ends it.
    Other,
}

fn heard(e: &ApiError) -> Heard {
    match e {
        ApiError::Problem { problem, .. } if problem.code == "DEVICE.AUTHORIZATION_PENDING" => {
            Heard::Pending
        }
        ApiError::Problem { problem, .. } if problem.code == "DEVICE.SLOW_DOWN" => Heard::SlowDown,
        ApiError::Problem { problem, .. } if problem.code == "DEVICE.CODE_EXPIRED" => {
            Heard::Expired
        }
        ApiError::Problem { problem, .. } if problem.code == "DEVICE.ACCESS_DENIED" => {
            Heard::Denied
        }
        ApiError::Problem {
            status: 429,
            retry_after,
            ..
        } => Heard::RateLimited(
            retry_after.map_or(0, |d| u32::try_from(d.as_secs()).unwrap_or(u32::MAX)),
        ),
        ApiError::Transport(_) => Heard::Trouble,
        ApiError::Problem { status, .. } | ApiError::Status { status } if *status >= 500 => {
            Heard::Trouble
        }
        _ => Heard::Other,
    }
}

/// The wait before the next poll, in the server's seconds: the interval, doubled for each
/// failure in a row up to `max` (but never below the interval).
pub(crate) fn backoff(interval: u32, failures: u32, max: u32) -> u32 {
    if failures == 0 {
        return interval;
    }
    let doubled = u64::from(interval) << failures.min(16);
    u32::try_from(doubled.min(u64::from(max.max(interval)))).unwrap_or(u32::MAX)
}

fn trouble(e: &ApiError) -> CoreError {
    CoreError::from_catalogue(
        e.error_code(),
        format!(
            "The server can't be reached right now. Still trying until the code runs out. ({e})"
        ),
    )
}

fn start_problem(e: &ApiError) -> CoreError {
    CoreError::from_catalogue(
        e.error_code(),
        format!("Signing in with a code couldn't start. ({e})"),
    )
}

/// Signs out a pair the core won't use, so it isn't left working on the server. Best effort:
/// tried once, for at most 5 s.
fn send_back(url: &str, tokens: TokenSet) {
    let client = ApiClient::new(url, PlainHttp::default()).with_policy(RetryPolicy {
        max_attempts: 1,
        request_timeout: Duration::from_secs(5),
        ..RetryPolicy::default()
    });
    client.set_access_token(Some(tokens.access_token));
    let _ = client.sign_out();
    client.set_access_token(None);
    if let Some(refresh) = tokens.refresh_token {
        wipe_secret(refresh);
    }
}

struct Poller {
    core: Weak<Core>,
    flow: Arc<DeviceFlow>,
    run: u64,
    url: String,
    device_name: String,
    settings: DeviceSignInSettings,
    after: Arc<dyn Fn() + Send + Sync>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Poller {
    fn seconds(&self, n: u32) -> Duration {
        self.settings.second.saturating_mul(n)
    }

    fn run(self) {
        let client = ApiClient::new(&self.url, PlainHttp::default()).with_policy(RetryPolicy {
            max_attempts: 1,
            request_timeout: self.settings.request_timeout,
            ..RetryPolicy::default()
        });
        let Some(started) = self.start(&client) else {
            (self.after)();
            return;
        };
        let device_code = started.device_code.clone();
        (self.after)();
        self.poll(&client, &started, &device_code);
        wipe_secret(device_code);
        let StartedDeviceCode { device_code, .. } = started;
        wipe_secret(device_code);
    }

    /// Asks for a code and shows it. `None` if that failed, or the run stopped.
    fn start(&self, client: &ApiClient<PlainHttp>) -> Option<StartedDeviceCode> {
        let core = self.core.upgrade()?;
        let request = StartDeviceCodeRequest {
            device_name: self.device_name.clone(),
            platform: core.surface().to_owned(),
        };
        drop(core);
        let outcome = client.start_device_code(&request);
        let core = self.core.upgrade()?;
        let shown = core.device_flow().shown();
        let started = match outcome {
            Ok(started) => started,
            Err(e) => {
                core.device_show(
                    self.run,
                    shown.ended(DeviceSignInState::Failed, Some(start_problem(&e))),
                );
                return None;
            }
        };
        core.keep_secret(&started.device_code);
        let interval = u32::try_from(started.interval_secs.clamp(1, 3600)).unwrap_or(5);
        let life = u32::try_from(started.expires_in_secs.clamp(1, 86_400)).unwrap_or(600);
        let waiting = Shown {
            state: DeviceSignInState::Waiting,
            user_code: Some(started.user_code.clone()),
            verification_uri: Some(started.verification_uri.clone()),
            verification_uri_complete: Some(started.verification_uri_complete.clone()),
            expires_in_secs: life,
            expires_at_ms: Some(core.now_ms() + u64::from(life) * shown.second_ms),
            poll_every_secs: interval,
            problem: None,
            ..shown
        };
        if !core.device_show(self.run, waiting) {
            return None;
        }
        Some(started)
    }

    fn poll(&self, client: &ApiClient<PlainHttp>, started: &StartedDeviceCode, device_code: &str) {
        let mut interval = u32::try_from(started.interval_secs.clamp(1, 3600)).unwrap_or(5);
        let mut failures = 0u32;
        let mut at_least = 0u32;
        loop {
            let Some(core) = self.core.upgrade() else {
                return;
            };
            let shown = core.device_flow().shown();
            let Some(expires_at) = shown.expires_at_ms else {
                return;
            };
            let wait_secs =
                backoff(interval, failures, self.settings.max_backoff_secs).max(at_least);
            at_least = 0;
            // Never past the code's end, so running out shows on time.
            let left_ms = expires_at.saturating_sub(core.now_ms());
            drop(core);
            let wait = self.seconds(wait_secs).min(Duration::from_millis(left_ms));
            if !self.flow.wait(self.run, wait) {
                return;
            }
            let Some(core) = self.core.upgrade() else {
                return;
            };
            if core.now_ms() >= expires_at {
                core.device_show(
                    self.run,
                    shown.ended(DeviceSignInState::Expired, Some(expired())),
                );
                (self.after)();
                return;
            }
            drop(core);
            let outcome = client.poll_device_code(device_code);
            let Some(core) = self.core.upgrade() else {
                if let Ok(tokens) = outcome {
                    send_back(&self.url, tokens);
                }
                return;
            };
            let shown = core.device_flow().shown();
            let next = match outcome {
                Ok(tokens) => {
                    if let Some(unused) = core.device_approved(self.run, &self.url, tokens) {
                        send_back(&self.url, unused);
                    }
                    (self.after)();
                    return;
                }
                Err(e) => match heard(&e) {
                    Heard::Pending => {
                        failures = 0;
                        shown.with(DeviceSignInState::Waiting, interval, None)
                    }
                    Heard::SlowDown => {
                        failures = 0;
                        interval = interval.saturating_add(SLOW_DOWN_SECS);
                        shown.with(DeviceSignInState::Waiting, interval, None)
                    }
                    Heard::RateLimited(secs) => {
                        at_least = secs;
                        shown.with(DeviceSignInState::Waiting, interval.max(secs), None)
                    }
                    Heard::Trouble => {
                        failures = failures.saturating_add(1);
                        let next = backoff(interval, failures, self.settings.max_backoff_secs);
                        shown.with(DeviceSignInState::NetworkTrouble, next, Some(trouble(&e)))
                    }
                    Heard::Expired => shown.ended(DeviceSignInState::Expired, Some(expired())),
                    Heard::Denied => shown.ended(
                        DeviceSignInState::Denied,
                        Some(CoreError::from_catalogue(
                            core_errors::ErrorCode::DeviceAccessDenied,
                            "This device was turned down on the server. Ask whoever runs it, \
                             or try again."
                                .to_owned(),
                        )),
                    ),
                    Heard::Other => shown.ended(
                        DeviceSignInState::Failed,
                        Some(CoreError::from_catalogue(
                            e.error_code(),
                            format!("Signing in with a code stopped. ({e})"),
                        )),
                    ),
                },
            };
            let done = !next.running();
            let changed =
                next.state != shown.state || next.poll_every_secs != shown.poll_every_secs;
            if changed && !core.device_show(self.run, next) {
                return;
            }
            drop(core);
            if changed {
                (self.after)();
            }
            if done {
                return;
            }
        }
    }
}

fn expired() -> CoreError {
    CoreError::from_catalogue(
        core_errors::ErrorCode::DeviceCodeExpired,
        "The code ran out before anyone approved it. Get a new one.".to_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wait_doubles_with_each_failure_up_to_the_cap_and_never_below_the_interval() {
        assert_eq!(backoff(5, 0, 60), 5);
        assert_eq!(backoff(5, 1, 60), 10);
        assert_eq!(backoff(5, 2, 60), 20);
        assert_eq!(backoff(5, 4, 60), 60);
        assert_eq!(backoff(5, 40, 60), 60);
        assert_eq!(backoff(90, 3, 60), 90, "a long interval is never shortened");
    }

    #[test]
    fn answers_are_read_as_rfc_8628_says() {
        let problem = |status: u16, code: &str| ApiError::Problem {
            status,
            problem: Box::new(
                serde_json::from_value(serde_json::json!({
                    "type": "about:blank", "title": "t", "status": status, "code": code,
                    "retryable": false, "correlation_id": "c"
                }))
                .unwrap(),
            ),
            retry_after: Some(Duration::from_secs(7)),
        };
        assert_eq!(
            heard(&problem(400, "DEVICE.AUTHORIZATION_PENDING")),
            Heard::Pending
        );
        assert_eq!(heard(&problem(400, "DEVICE.SLOW_DOWN")), Heard::SlowDown);
        assert_eq!(heard(&problem(400, "DEVICE.CODE_EXPIRED")), Heard::Expired);
        assert_eq!(heard(&problem(400, "DEVICE.ACCESS_DENIED")), Heard::Denied);
        assert_eq!(
            heard(&problem(429, "REQUEST.RATE_LIMITED")),
            Heard::RateLimited(7)
        );
        assert_eq!(heard(&problem(503, "SERVER.INTERNAL")), Heard::Trouble);
        assert_eq!(heard(&ApiError::Status { status: 502 }), Heard::Trouble);
        assert_eq!(heard(&problem(400, "REQUEST.INVALID_BODY")), Heard::Other);
    }
}
