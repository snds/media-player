//! The fake's event channel (CORE-022): `GET /api/v1/events` as a WebSocket, driven by tests.
//!
//! Each connection starts with `connection.ready`, like the real server, then sends what the
//! test asks through the [`EventHub`]: events, raw text, pings, a close with a code, or a
//! hang-up with no close at all. Every event it builds is checked against `ServerEvent` in the
//! spec before it goes out. It enforces what the real server does to clients: frames must be
//! masked, and a message over 4 KiB closes the connection. It never pings by itself, so a
//! test decides when a ping comes, and a connection with no pings at all tests the idle rule.

use crate::spec::Spec;
use core_websocket::{Decoder, Message, Opcode, Role, WsError, close_payload, encode_frame};
use serde_json::{Value, json};
use std::io::Write;
use std::net::{Shutdown, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// The largest message the real server takes from a client.
pub const MAX_CLIENT_MESSAGE: usize = 4 * 1024;

/// How a connection signed in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Authed {
    Bearer,
    Ticket,
}

/// What the hub has seen, for tests to check.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    /// Every connection opened, in order.
    pub opened: Vec<Authed>,
    /// Connections open now.
    pub live: usize,
    /// Pong payloads, in order.
    pub pongs: Vec<Vec<u8>>,
    /// The code of each close the client sent. `None` for a close with no code.
    pub client_closes: Vec<Option<u16>>,
}

enum Command {
    Text(String),
    Ping(Vec<u8>),
    Pong(Vec<u8>),
    Close {
        code: u16,
        reason: String,
        closing: Option<String>,
    },
    HangUp,
    /// The client closed or went away. Echo its close if it sent one.
    ClientGone(Option<u16>),
}

#[derive(Default)]
struct HubState {
    heartbeat_secs: u64,
    idle_timeout_secs: u64,
    next_id: u64,
    live: Vec<(u64, Sender<Command>)>,
    seen: Seen,
    violations: Vec<String>,
    hang_up_next: u32,
    sent: u64,
}

/// Drives every event connection the fake has open.
pub struct EventHub {
    state: Mutex<HubState>,
    changed: Condvar,
    spec: &'static Spec,
}

impl std::fmt::Debug for EventHub {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EventHub")
            .field("seen", &self.seen())
            .finish_non_exhaustive()
    }
}

impl EventHub {
    /// Says a 30 s heartbeat and a 75 s idle limit in `connection.ready`, like the server.
    pub fn new(spec: &'static Spec) -> EventHub {
        EventHub {
            state: Mutex::new(HubState {
                heartbeat_secs: 30,
                idle_timeout_secs: 75,
                ..HubState::default()
            }),
            changed: Condvar::new(),
            spec,
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HubState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// What later connections say in `connection.ready`.
    pub fn set_keepalive(&self, heartbeat_secs: u64, idle_timeout_secs: u64) {
        let mut s = self.lock();
        s.heartbeat_secs = heartbeat_secs;
        s.idle_timeout_secs = idle_timeout_secs;
    }

    /// The next `n` upgrades are answered by hanging up, as a server going away would.
    pub fn hang_up_next(&self, n: u32) {
        self.lock().hang_up_next = n;
    }

    pub(crate) fn take_hang_up(&self) -> bool {
        let mut s = self.lock();
        if s.hang_up_next > 0 {
            s.hang_up_next -= 1;
            true
        } else {
            false
        }
    }

    pub fn seen(&self) -> Seen {
        self.lock().seen.clone()
    }

    /// Events the fake built that the spec doesn't allow, and protocol faults by the client.
    /// Tests expect none.
    pub fn violations(&self) -> Vec<String> {
        self.lock().violations.clone()
    }

    /// Waits up to `timeout` for `test` to hold. Returns whether it did.
    pub fn wait_for(&self, timeout: Duration, test: impl Fn(&Seen) -> bool) -> bool {
        let deadline = Instant::now() + timeout;
        let mut s = self.lock();
        loop {
            if test(&s.seen) {
                return true;
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            s = self
                .changed
                .wait_timeout(s, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }

    fn violation(&self, why: String) {
        self.lock().violations.push(why);
        self.changed.notify_all();
    }

    fn broadcast(&self, make: impl Fn() -> Command) {
        let s = self.lock();
        for (_, tx) in &s.live {
            let _ = tx.send(make());
        }
    }

    /// Builds one `ServerEvent`, checks it against the spec, and returns it as text.
    pub fn build(&self, event_type: &str, member: &str, data: Value) -> String {
        let n = {
            let mut s = self.lock();
            s.sent += 1;
            s.sent
        };
        let event = json!({
            "type": event_type,
            "version": 1,
            "id": format!("evt_sim{n:020}"),
            "occurred_at_ms": 1_800_000_000_000_i64 + n as i64,
            "data": { member: data },
        });
        if let Err(why) = self.spec.validate_named(&event, "ServerEvent") {
            self.violation(format!("{event_type}: {why}"));
        }
        event.to_string()
    }

    /// Sends an event to every open connection: `data` goes in the member `member`.
    pub fn send(&self, event_type: &str, member: &str, data: Value) {
        let text = self.build(event_type, member, data);
        self.broadcast(|| Command::Text(text.clone()));
    }

    /// Sends text as it is, unchecked, such as a malformed event.
    pub fn send_raw(&self, text: &str) {
        self.broadcast(|| Command::Text(text.to_owned()));
    }

    pub fn ping(&self, payload: &[u8]) {
        self.broadcast(|| Command::Ping(payload.to_vec()));
    }

    /// Closes every open connection with this code. With `closing`, sends
    /// `connection.closing` with that reason first, as the real server does.
    pub fn close(&self, code: u16, reason: &str, closing: Option<&str>) {
        self.broadcast(|| Command::Close {
            code,
            reason: reason.to_owned(),
            closing: closing.map(str::to_owned),
        });
    }

    /// Drops every open connection with no close frame.
    pub fn hang_up(&self) {
        self.broadcast(|| Command::HangUp);
    }

    /// The session for one accepted upgrade.
    pub(crate) fn session(
        self: &Arc<EventHub>,
        how: Authed,
    ) -> impl Fn(TcpStream, &AtomicBool) + Send + Sync + 'static {
        let hub = Arc::clone(self);
        move |stream, stopping| hub.run(stream, stopping, how)
    }

    fn run(self: &Arc<EventHub>, mut stream: TcpStream, stopping: &AtomicBool, how: Authed) {
        let (tx, rx) = mpsc::channel();
        let (id, heartbeat, idle) = {
            let mut s = self.lock();
            s.next_id += 1;
            let id = s.next_id;
            s.live.push((id, tx.clone()));
            s.seen.opened.push(how);
            s.seen.live = s.live.len();
            (id, s.heartbeat_secs, s.idle_timeout_secs)
        };
        self.changed.notify_all();

        if let Ok(reading) = stream.try_clone() {
            let hub = Arc::clone(self);
            std::thread::spawn(move || hub.read_client(reading, tx));
        }
        let ready = self.build(
            "connection.ready",
            "ready",
            json!({"device_id": "dev_sim", "heartbeat_secs": heartbeat, "idle_timeout_secs": idle}),
        );
        let mut write = |opcode: Opcode, payload: &[u8]| {
            stream
                .write_all(&encode_frame(Role::Server, opcode, payload))
                .and_then(|()| stream.flush())
                .is_ok()
        };
        let mut open = write(Opcode::Text, ready.as_bytes());
        let mut closed_by_us = false;
        while open {
            if stopping.load(Ordering::SeqCst) {
                break;
            }
            let command = match rx.recv_timeout(Duration::from_millis(20)) {
                Ok(c) => c,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => break,
            };
            match command {
                Command::Text(text) => open = write(Opcode::Text, text.as_bytes()),
                Command::Ping(p) => open = write(Opcode::Ping, &p),
                Command::Pong(p) => open = write(Opcode::Pong, &p),
                Command::Close {
                    code,
                    reason,
                    closing,
                } => {
                    if let Some(reason) = closing {
                        let event = self.build(
                            "connection.closing",
                            "closing",
                            json!({ "reason": reason }),
                        );
                        write(Opcode::Text, event.as_bytes());
                    }
                    write(Opcode::Close, &close_payload(code, &reason));
                    closed_by_us = true;
                    // Give the client a moment to answer the close.
                    let deadline = Instant::now() + Duration::from_secs(1);
                    while Instant::now() < deadline {
                        if let Ok(Command::ClientGone(_)) =
                            rx.recv_timeout(Duration::from_millis(20))
                        {
                            break;
                        }
                    }
                    open = false;
                }
                Command::HangUp => open = false,
                Command::ClientGone(code) => {
                    if let (Some(code), false) = (code, closed_by_us) {
                        write(Opcode::Close, &close_payload(code, ""));
                    }
                    open = false;
                }
            }
        }
        let _ = stream.shutdown(Shutdown::Both);
        {
            let mut s = self.lock();
            s.live.retain(|(i, _)| *i != id);
            s.seen.live = s.live.len();
        }
        self.changed.notify_all();
    }

    fn read_client(&self, mut stream: TcpStream, tx: Sender<Command>) {
        let mut decoder = Decoder::new(Role::Server, MAX_CLIENT_MESSAGE);
        loop {
            match decoder.read_message(&mut stream) {
                Ok(Message::Pong(p)) => {
                    self.lock().seen.pongs.push(p);
                    self.changed.notify_all();
                }
                Ok(Message::Ping(p)) => {
                    let _ = tx.send(Command::Pong(p));
                }
                Ok(Message::Close(frame)) => {
                    let code = frame.map(|f| f.code);
                    self.lock().seen.client_closes.push(code);
                    self.changed.notify_all();
                    let _ = tx.send(Command::ClientGone(Some(code.unwrap_or(1000))));
                    return;
                }
                // The real server ignores anything else a client says.
                Ok(Message::Text(_) | Message::Binary(_)) => {}
                Err(WsError::TooBig) => {
                    self.violation("a client message over 4 KiB".to_owned());
                    let _ = tx.send(Command::Close {
                        code: 1009,
                        reason: "too big".to_owned(),
                        closing: None,
                    });
                    return;
                }
                Err(WsError::Protocol(why)) => {
                    self.violation(format!("the client broke the protocol: {why}"));
                    let _ = tx.send(Command::HangUp);
                    return;
                }
                Err(_) => {
                    let _ = tx.send(Command::ClientGone(None));
                    return;
                }
            }
        }
    }
}
