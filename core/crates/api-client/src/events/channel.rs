//! The connection manager: keeps one event channel open on its own thread, and hands what
//! arrives to an [`EventSink`].
//!
//! Rules, in the order they apply:
//!
//! - **Signing in.** [`ChannelAuth::Bearer`] sends the client's access token on the upgrade.
//!   [`ChannelAuth::Ticket`] asks `POST /api/v1/events/tickets` for a fresh ticket before every
//!   attempt, since a ticket works once.
//! - **Stopping for good.** The server closes with 4001 (`signed_out`) when the device is
//!   signed out or revoked, and 4002 (`replaced`) when the same device opened another channel.
//!   A `connection.closing` event with either reason counts the same, in case the close frame
//!   is lost. A refused upgrade with `401` (the token or ticket isn't good) or `403` (this
//!   device may not) also stops it, and so does an address it can't reach at all, such as
//!   `https://` on plain TCP. None of these is retried: reconnecting can't help, and after a
//!   sign-out it would be wrong.
//! - **Reconnecting.** Anything else that ends a connection or stops one opening is retried:
//!   a dropped socket, 4003 `too_slow`, 4004 `idle`, 1001 `server_stopping`, a broken frame, or
//!   no connection at all. The wait before attempt `n` is "equal jitter": half of
//!   `min(max_wait, first_wait × 2^(n-1))`, plus a random part of the other half. Never less
//!   than half, so a server that keeps refusing isn't hammered, and spread out so many devices
//!   don't come back in step. A connection that got as far as `connection.ready` starts the
//!   count again.
//! - **Keeping alive.** Every ping is answered with a pong carrying its payload. The server
//!   closes a connection it hears nothing from for `idle_timeout_secs` (from
//!   `connection.ready`), so if this side hears nothing for that long, not even a ping, the
//!   connection is taken as dead and opened again. Before `ready`, the handshake timeout
//!   applies instead.
//! - **Resuming.** Events are hints and the server keeps none for a closed connection. So
//!   after a reconnect, [`ChannelState::Connected`] says `resumed: true`, and the app should
//!   fetch again what it shows: [`PullOnWatchState`] pulls sync events then.
//! - **Bad messages.** A message that isn't a valid event goes to
//!   [`EventSink::on_rejected`] and the connection carries on. A frame that breaks the
//!   protocol, or a message over the size limit, ends the connection, which is then retried.

use super::decode::{DecodeError, LiveEvent, MAX_EVENT_BYTES, ReceivedEvent, decode_event};
use super::socket::{EventSocket, OpenError, SignIn};
use crate::client::ApiClient;
use crate::error::ApiError;
use crate::generated::CloseReasonView;
use crate::retry::{ClockJitter, Jitter, Sleeper};
use crate::transport::{Transport, TransportErrorKind};
use core_websocket::{Message, WsError};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Close codes the server sends (SRV-022, `server/crates/api/src/events.rs`).
pub mod close_code {
    pub const NORMAL: u16 = 1000;
    pub const SERVER_STOPPING: u16 = 1001;
    pub const PROTOCOL_ERROR: u16 = 1002;
    pub const TOO_BIG: u16 = 1009;
    pub const SIGNED_OUT: u16 = 4001;
    pub const REPLACED: u16 = 4002;
    pub const TOO_SLOW: u16 = 4003;
    pub const IDLE: u16 = 4004;
}

/// How the channel signs in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChannelAuth {
    /// The access token on the upgrade. For native apps.
    Bearer,
    /// A fresh one-time ticket in the URL for each attempt.
    Ticket,
}

#[derive(Clone, Debug)]
pub struct ChannelSettings {
    pub auth: ChannelAuth,
    /// The ceiling of the first wait. It doubles for each attempt after.
    pub first_wait: Duration,
    /// The ceiling never goes past this.
    pub max_wait: Duration,
    /// Connecting and the handshake, and the wait for `connection.ready`.
    pub handshake_timeout: Duration,
    /// How often the thread looks up from reading, to notice it was asked to stop or that
    /// the connection went quiet.
    pub poll: Duration,
    pub max_event_bytes: usize,
}

impl Default for ChannelSettings {
    fn default() -> ChannelSettings {
        ChannelSettings {
            auth: ChannelAuth::Bearer,
            first_wait: Duration::from_secs(1),
            max_wait: Duration::from_secs(60),
            handshake_timeout: Duration::from_secs(10),
            poll: Duration::from_millis(250),
            max_event_bytes: MAX_EVENT_BYTES,
        }
    }
}

impl ChannelSettings {
    /// The wait before attempt `attempt` (1 for the first retry), with "equal jitter".
    pub fn wait_before(&self, attempt: u32, jitter: &dyn Jitter) -> Duration {
        let first = self.first_wait.as_millis() as u64;
        let cap = self.max_wait.as_millis() as u64;
        let ceiling = first
            .saturating_mul(1u64 << attempt.saturating_sub(1).min(32))
            .min(cap);
        let half = ceiling / 2;
        Duration::from_millis(half + jitter.pick(ceiling - half))
    }
}

/// Why the channel stopped for good.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StopReason {
    /// The app closed it.
    Closed,
    /// The server closed it with `signed_out`: this device was signed out or revoked.
    SignedOut,
    /// The server closed it with `replaced`: this device opened another channel.
    Replaced,
    /// No token, or the server refused it or the ticket with `401`. Sign in or refresh, then
    /// open the channel again.
    NotSignedIn,
    /// The server refused this device with `403`.
    Forbidden,
    /// The address can't be reached by this transport at all, such as `https://`.
    Unsupported(String),
}

/// Where the channel stands. Each change goes to [`EventSink::on_state`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChannelState {
    /// Opening, attempt `attempt` (0 for the first).
    Connecting {
        attempt: u32,
    },
    /// `connection.ready` arrived. `resumed` is true after a reconnect: fetch again.
    Connected {
        resumed: bool,
    },
    /// Waiting this long before attempt `attempt`.
    Waiting {
        attempt: u32,
        wait: Duration,
    },
    Stopped(StopReason),
}

/// Where the channel's news goes. Calls come from the channel's own thread, one at a time.
pub trait EventSink: Send + Sync {
    fn on_event(&self, event: &ReceivedEvent);
    fn on_state(&self, state: &ChannelState);
    /// A message that wasn't a valid event. The connection carries on.
    fn on_rejected(&self, error: &DecodeError) {
        let _ = error;
    }
}

/// Calls `pull` when another device changed this profile's watch state, and after a
/// reconnect, since events sent while disconnected are lost. Everything goes on to `inner`.
pub struct PullOnWatchState {
    inner: Arc<dyn EventSink>,
    pull: Box<dyn Fn() + Send + Sync>,
}

impl PullOnWatchState {
    pub fn new(inner: Arc<dyn EventSink>, pull: impl Fn() + Send + Sync + 'static) -> Self {
        PullOnWatchState {
            inner,
            pull: Box::new(pull),
        }
    }
}

impl std::fmt::Debug for PullOnWatchState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PullOnWatchState").finish_non_exhaustive()
    }
}

impl EventSink for PullOnWatchState {
    fn on_event(&self, event: &ReceivedEvent) {
        self.inner.on_event(event);
        if matches!(event.event, LiveEvent::WatchStateChanged(_)) {
            (self.pull)();
        }
    }

    fn on_state(&self, state: &ChannelState) {
        self.inner.on_state(state);
        if *state == (ChannelState::Connected { resumed: true }) {
            (self.pull)();
        }
    }

    fn on_rejected(&self, error: &DecodeError) {
        self.inner.on_rejected(error);
    }
}

/// How the channel waits. Tests record waits instead of taking them.
pub struct Timing {
    pub jitter: Box<dyn Jitter>,
    /// `None` waits on a condition variable, so [`EventChannel::close`] ends a wait at once.
    pub sleeper: Option<Box<dyn Sleeper>>,
}

impl std::fmt::Debug for Timing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Timing")
            .field("records_waits", &self.sleeper.is_some())
            .finish_non_exhaustive()
    }
}

impl Default for Timing {
    fn default() -> Timing {
        Timing {
            jitter: Box::new(ClockJitter::default()),
            sleeper: None,
        }
    }
}

#[derive(Default)]
struct StopSignal {
    stopped: Mutex<bool>,
    wake: Condvar,
}

impl StopSignal {
    fn is_set(&self) -> bool {
        *self.stopped.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn set(&self) {
        *self.stopped.lock().unwrap_or_else(|e| e.into_inner()) = true;
        self.wake.notify_all();
    }

    /// Waits up to `how_long`, or less if stopped. Returns whether it was stopped.
    fn wait(&self, how_long: Duration) -> bool {
        let guard = self.stopped.lock().unwrap_or_else(|e| e.into_inner());
        let (guard, _) = self
            .wake
            .wait_timeout_while(guard, how_long, |stopped| !*stopped)
            .unwrap_or_else(|e| e.into_inner());
        *guard
    }
}

/// Stops one event channel without holding it (see [`EventChannel::stopper`]).
#[derive(Clone)]
pub struct ChannelStop(Arc<StopSignal>);

impl std::fmt::Debug for ChannelStop {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChannelStop")
            .field("stopped", &self.0.is_set())
            .finish()
    }
}

impl ChannelStop {
    /// Tells the channel to close. Returns at once; its thread ends soon after.
    pub fn stop(&self) {
        self.0.set();
    }

    /// Whether the channel was told to close, by this handle or by its holder.
    pub fn is_stopped(&self) -> bool {
        self.0.is_set()
    }
}

/// A running event channel. Dropping it closes it.
pub struct EventChannel {
    stop: Arc<StopSignal>,
    thread: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for EventChannel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EventChannel")
            .field("running", &self.is_running())
            .finish_non_exhaustive()
    }
}

impl EventChannel {
    /// Starts the channel on its own thread.
    pub fn open<T: Transport + 'static>(
        client: Arc<ApiClient<T>>,
        settings: ChannelSettings,
        sink: Arc<dyn EventSink>,
    ) -> EventChannel {
        EventChannel::open_with(client, settings, sink, Timing::default())
    }

    /// The same, with its own timing.
    pub fn open_with<T: Transport + 'static>(
        client: Arc<ApiClient<T>>,
        settings: ChannelSettings,
        sink: Arc<dyn EventSink>,
        timing: Timing,
    ) -> EventChannel {
        let stop = Arc::new(StopSignal::default());
        let worker = Worker {
            client,
            settings,
            sink,
            timing,
            stop: Arc::clone(&stop),
        };
        let thread = std::thread::Builder::new()
            .name("core-events".to_owned())
            .spawn(move || worker.run())
            .ok();
        EventChannel { stop, thread }
    }

    /// A handle that stops this channel from anywhere, without waiting for its thread. The
    /// channel closes as [`EventChannel::close`] does; whoever holds the channel still joins
    /// the thread when it closes or drops it.
    pub fn stopper(&self) -> ChannelStop {
        ChannelStop(Arc::clone(&self.stop))
    }

    /// Whether the thread is still going: connected, connecting or waiting.
    pub fn is_running(&self) -> bool {
        self.thread.as_ref().is_some_and(|t| !t.is_finished())
    }

    /// Closes the channel with a normal close, and waits for the thread to end.
    pub fn close(mut self) {
        self.shut();
    }

    fn shut(&mut self) {
        self.stop.set();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for EventChannel {
    fn drop(&mut self) {
        self.shut();
    }
}

/// How one connection ended.
enum Ended {
    ByApp,
    /// For good.
    Stop(StopReason),
    /// Retry. `ready` says whether it got as far as `connection.ready`.
    Retry {
        ready: bool,
    },
}

struct Worker<T: Transport> {
    client: Arc<ApiClient<T>>,
    settings: ChannelSettings,
    sink: Arc<dyn EventSink>,
    timing: Timing,
    stop: Arc<StopSignal>,
}

impl<T: Transport> Worker<T> {
    fn run(self) {
        let mut attempt = 0u32;
        let mut was_connected = false;
        loop {
            if self.stop.is_set() {
                self.sink
                    .on_state(&ChannelState::Stopped(StopReason::Closed));
                return;
            }
            self.sink.on_state(&ChannelState::Connecting { attempt });
            let ended = match self.open() {
                Ok(socket) => self.session(socket, was_connected),
                Err(ended) => ended,
            };
            match ended {
                Ended::ByApp => {
                    self.sink
                        .on_state(&ChannelState::Stopped(StopReason::Closed));
                    return;
                }
                Ended::Stop(reason) => {
                    self.sink.on_state(&ChannelState::Stopped(reason));
                    return;
                }
                Ended::Retry { ready } => {
                    if ready {
                        was_connected = true;
                        attempt = 0;
                    }
                }
            }
            attempt += 1;
            let wait = self
                .settings
                .wait_before(attempt, self.timing.jitter.as_ref());
            self.sink.on_state(&ChannelState::Waiting { attempt, wait });
            let stopped = match &self.timing.sleeper {
                Some(sleeper) => {
                    sleeper.sleep(wait);
                    self.stop.is_set()
                }
                None => self.stop.wait(wait),
            };
            if stopped {
                self.sink
                    .on_state(&ChannelState::Stopped(StopReason::Closed));
                return;
            }
        }
    }

    fn open(&self) -> Result<EventSocket, Ended> {
        let ticket;
        // Empty unless the channel signs in with the bearer token.
        let mut token = String::new();
        let sign_in = match self.settings.auth {
            ChannelAuth::Bearer => {
                token = self
                    .client
                    .access_token()
                    .ok_or(Ended::Stop(StopReason::NotSignedIn))?;
                SignIn::Bearer(&token)
            }
            ChannelAuth::Ticket => {
                ticket = match self.client.create_event_ticket() {
                    Ok(t) => t.ticket,
                    Err(ApiError::NotSignedIn) => return Err(Ended::Stop(StopReason::NotSignedIn)),
                    Err(
                        ApiError::Problem { status: 401, .. } | ApiError::Status { status: 401 },
                    ) => {
                        return Err(Ended::Stop(StopReason::NotSignedIn));
                    }
                    Err(
                        ApiError::Problem { status: 403, .. } | ApiError::Status { status: 403 },
                    ) => {
                        return Err(Ended::Stop(StopReason::Forbidden));
                    }
                    Err(_) => return Err(Ended::Retry { ready: false }),
                };
                SignIn::Ticket(&ticket)
            }
        };
        let refused = |e: &OpenError| matches!(e, OpenError::Refused { status: 401, .. });
        let opened = EventSocket::open(
            self.client.base_url(),
            sign_in,
            self.settings.handshake_timeout,
            self.settings.max_event_bytes,
        );
        // A bearer token the server refused may only have run out: refresh once and try once
        // more (CORE-024). A ticket was just made with a token that worked, so it isn't that.
        let opened = match (opened, self.settings.auth) {
            (Err(e), ChannelAuth::Bearer) if refused(&e) => {
                match self.client.renew_token(Some(&token)) {
                    Ok(fresh) => EventSocket::open(
                        self.client.base_url(),
                        SignIn::Bearer(&fresh),
                        self.settings.handshake_timeout,
                        self.settings.max_event_bytes,
                    ),
                    Err(_) => Err(e),
                }
            }
            (other, _) => other,
        };
        opened.map_err(|e| match e {
            OpenError::Refused { status: 401, .. } => Ended::Stop(StopReason::NotSignedIn),
            OpenError::Refused { status: 403, .. } => Ended::Stop(StopReason::Forbidden),
            OpenError::Transport(t) if t.kind == TransportErrorKind::Unsupported => {
                Ended::Stop(StopReason::Unsupported(t.detail))
            }
            _ => Ended::Retry { ready: false },
        })
    }

    /// Reads one connection until it ends.
    fn session(&self, mut socket: EventSocket, was_connected: bool) -> Ended {
        if socket.set_read_timeout(self.settings.poll).is_err() {
            return Ended::Retry { ready: false };
        }
        let mut ready = false;
        let mut quiet_limit = self.settings.handshake_timeout;
        let mut last_heard = Instant::now();
        let mut closing: Option<CloseReasonView> = None;
        loop {
            if self.stop.is_set() {
                let _ = socket.close(close_code::NORMAL, "closing");
                return Ended::ByApp;
            }
            let message = match socket.read() {
                Ok(m) => m,
                Err(e) if e.is_timeout() => {
                    if last_heard.elapsed() >= quiet_limit {
                        // The server would have closed this by now; it's dead.
                        socket.drop_now();
                        return Ended::Retry { ready };
                    }
                    continue;
                }
                Err(WsError::TooBig) => {
                    let _ = socket.close(close_code::TOO_BIG, "too big");
                    return Ended::Retry { ready };
                }
                Err(WsError::Protocol(_)) => {
                    let _ = socket.close(close_code::PROTOCOL_ERROR, "protocol error");
                    return Ended::Retry { ready };
                }
                Err(_) => return self.after_close(None, closing, ready),
            };
            last_heard = Instant::now();
            match message {
                Message::Text(text) => match decode_event(&text) {
                    Ok(event) => {
                        match &event.event {
                            LiveEvent::Ready(r) => {
                                quiet_limit = Duration::from_secs(r.idle_timeout_secs.max(1));
                            }
                            LiveEvent::Closing(c) => closing = Some(c.reason),
                            _ => {}
                        }
                        self.sink.on_event(&event);
                        if matches!(event.event, LiveEvent::Ready(_)) && !ready {
                            ready = true;
                            self.sink.on_state(&ChannelState::Connected {
                                resumed: was_connected,
                            });
                        }
                    }
                    Err(e) => self.sink.on_rejected(&e),
                },
                Message::Ping(payload) => {
                    if socket.pong(&payload).is_err() {
                        return Ended::Retry { ready };
                    }
                }
                Message::Pong(_) | Message::Binary(_) => {}
                Message::Close(frame) => {
                    let code = frame.as_ref().map(|f| f.code);
                    // Answer the close, as the RFC asks, with the same code.
                    let _ = socket.close(code.unwrap_or(close_code::NORMAL), "");
                    return self.after_close(code, closing, ready);
                }
            }
        }
    }

    /// Whether a close is for good: by its code, or by the `connection.closing` before it.
    fn after_close(
        &self,
        code: Option<u16>,
        closing: Option<CloseReasonView>,
        ready: bool,
    ) -> Ended {
        match (code, closing) {
            (Some(close_code::SIGNED_OUT), _) | (_, Some(CloseReasonView::SignedOut)) => {
                Ended::Stop(StopReason::SignedOut)
            }
            (Some(close_code::REPLACED), _) | (_, Some(CloseReasonView::Replaced)) => {
                Ended::Stop(StopReason::Replaced)
            }
            _ => Ended::Retry { ready },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Top;
    impl Jitter for Top {
        fn pick(&self, max_ms: u64) -> u64 {
            max_ms
        }
    }
    struct Bottom;
    impl Jitter for Bottom {
        fn pick(&self, _: u64) -> u64 {
            0
        }
    }

    #[test]
    fn waits_double_to_the_cap_and_never_fall_below_half() {
        let s = ChannelSettings::default();
        let top: Vec<u64> = (1..=9).map(|n| s.wait_before(n, &Top).as_secs()).collect();
        assert_eq!(top, [1, 2, 4, 8, 16, 32, 60, 60, 60]);
        let bottom: Vec<u64> = (1..=8)
            .map(|n| s.wait_before(n, &Bottom).as_millis() as u64)
            .collect();
        assert_eq!(
            bottom,
            [500, 1_000, 2_000, 4_000, 8_000, 16_000, 30_000, 30_000]
        );
        // A huge attempt number doesn't overflow.
        assert_eq!(s.wait_before(u32::MAX, &Top), Duration::from_secs(60));
    }

    #[test]
    fn a_stop_ends_a_wait_at_once() {
        let stop = Arc::new(StopSignal::default());
        let other = Arc::clone(&stop);
        let started = Instant::now();
        let t = std::thread::spawn(move || other.wait(Duration::from_secs(30)));
        std::thread::sleep(Duration::from_millis(20));
        stop.set();
        assert!(t.join().unwrap());
        assert!(started.elapsed() < Duration::from_secs(5));
        assert!(!StopSignal::default().wait(Duration::from_millis(1)));
    }
}
