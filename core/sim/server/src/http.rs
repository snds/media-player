//! A tiny HTTP/1.1 server on the loopback address that answers from a script.
//!
//! It keeps every request it saw, and each connection gets its own thread, so a slow or
//! silent answer never holds up the next one. Nothing leaves this machine.

use crate::net::{Conditions, Fault};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// One request, as the fake read it.
#[derive(Clone, Debug)]
pub struct Seen {
    pub method: String,
    /// The path with its query.
    pub target: String,
    /// Names are lower case.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Seen {
    /// The first header with this name. `name` must be lower case.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }

    /// The body as JSON. Panics if it isn't: only tests call this.
    pub fn json(&self) -> serde_json::Value {
        serde_json::from_slice(&self.body).expect("the client sent JSON")
    }
}

/// What the fake does with one request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    /// Status, extra headers, body.
    Answer(u16, Vec<(&'static str, String)>, String),
    /// Read the request, then say nothing for this long, then hang up.
    Silent(Duration),
    /// Hang up straight after reading the request.
    HangUp,
    /// Send the head with the body's full length, then only the first `keep` bytes, then
    /// hang up.
    Partial {
        status: u16,
        headers: Vec<(&'static str, String)>,
        body: String,
        keep: usize,
    },
    /// Read the request and never answer, until the server is dropped.
    Hang,
    /// Switch to WebSocket: answer `101` with this accept key, then hand the connection to
    /// the session (see [`crate::events`]).
    Upgrade(Upgrade),
}

type Session = dyn Fn(TcpStream, &AtomicBool) + Send + Sync;

/// What runs on a connection after `101`. It's given the socket and the server's stop flag,
/// and should end soon after the flag is set.
#[derive(Clone)]
pub struct Upgrade {
    pub accept: String,
    pub session: Arc<Session>,
}

impl Upgrade {
    pub fn new(
        accept: String,
        session: impl Fn(TcpStream, &AtomicBool) + Send + Sync + 'static,
    ) -> Upgrade {
        Upgrade {
            accept,
            session: Arc::new(session),
        }
    }
}

impl std::fmt::Debug for Upgrade {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Upgrade")
            .field("accept", &self.accept)
            .finish_non_exhaustive()
    }
}

impl PartialEq for Upgrade {
    fn eq(&self, other: &Upgrade) -> bool {
        self.accept == other.accept && Arc::ptr_eq(&self.session, &other.session)
    }
}

impl Eq for Upgrade {}

/// An answer with a JSON body.
pub fn json(status: u16, body: serde_json::Value) -> Reply {
    Reply::Answer(status, vec![], body.to_string())
}

/// A problem document, as the server writes one.
pub fn problem(status: u16, code: &str, retryable: bool, retry_after: Option<u64>) -> Reply {
    let body = serde_json::json!({
        "type": "urn:mp-server:error:test",
        "title": "A test problem.",
        "status": status,
        "code": code,
        "retryable": retryable,
        "correlation_id": "req_test",
    });
    let headers = retry_after
        .map(|s| vec![("retry-after", s.to_string())])
        .unwrap_or_default();
    Reply::Answer(status, headers, body.to_string())
}

type Script = dyn Fn(usize, &Seen) -> Reply + Send + Sync;

/// A running fake. Dropping it stops it, and ends any answer that is hanging.
pub struct FakeServer {
    pub url: String,
    addr: SocketAddr,
    seen: Arc<Mutex<Vec<Seen>>>,
    stop: Arc<AtomicBool>,
}

impl std::fmt::Debug for FakeServer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FakeServer")
            .field("url", &self.url)
            .finish_non_exhaustive()
    }
}

impl FakeServer {
    /// Starts a server on a free loopback port that answers each request with
    /// `script(request_number, &request)`. Request numbers start at 0.
    pub fn start(script: impl Fn(usize, &Seen) -> Reply + Send + Sync + 'static) -> FakeServer {
        FakeServer::start_with(Conditions::default(), script)
    }

    /// The same, with bad network conditions on top of the script's answers.
    pub fn start_with(
        conditions: Conditions,
        script: impl Fn(usize, &Seen) -> Reply + Send + Sync + 'static,
    ) -> FakeServer {
        FakeServer::bind("127.0.0.1:0", conditions, script).expect("loopback is free")
    }

    /// Starts on a chosen address, such as `127.0.0.1:8096`.
    pub fn bind(
        addr: &str,
        conditions: Conditions,
        script: impl Fn(usize, &Seen) -> Reply + Send + Sync + 'static,
    ) -> std::io::Result<FakeServer> {
        let listener = TcpListener::bind(addr)?;
        let addr = listener.local_addr()?;
        let url = format!("http://{addr}");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let log = Arc::clone(&seen);
        let stopping = Arc::clone(&stop);
        let script: Arc<Script> = Arc::new(script);
        let conditions = Arc::new(conditions);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                if stopping.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(stream) = stream else { continue };
                let log = Arc::clone(&log);
                let script = Arc::clone(&script);
                let conditions = Arc::clone(&conditions);
                let stopping = Arc::clone(&stopping);
                std::thread::spawn(move || {
                    let Some(request) = read_request(&stream) else {
                        return;
                    };
                    // Written down as soon as it arrives, before any delay.
                    let n = {
                        let mut log = log.lock().unwrap_or_else(|e| e.into_inner());
                        log.push(request.clone());
                        log.len() - 1
                    };
                    let plan = conditions.plan(n);
                    let reply = script(n, &request);
                    let reply = match plan.fault {
                        Some(fault) => fault.apply(reply),
                        None => reply,
                    };
                    if !plan.delay.is_zero() {
                        std::thread::sleep(plan.delay);
                    }
                    answer(stream, reply, &stopping);
                });
            }
        });
        Ok(FakeServer {
            url,
            addr,
            seen,
            stop,
        })
    }

    /// Every request so far, in the order they arrived.
    pub fn seen(&self) -> Vec<Seen> {
        self.seen.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl Drop for FakeServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // Wakes the accept loop so it sees the flag.
        let _ = TcpStream::connect_timeout(&self.addr, Duration::from_millis(200));
    }
}

/// An address where nothing listens, so connecting fails at once.
pub fn closed_address() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("loopback is free");
    let url = format!("http://{}", listener.local_addr().expect("bound"));
    drop(listener);
    url
}

fn read_request(stream: &TcpStream) -> Option<Seen> {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let mut parts = line.split_whitespace();
    let method = parts.next()?.to_owned();
    let target = parts.next()?.to_owned();
    let mut headers = Vec::new();
    loop {
        let mut h = String::new();
        reader.read_line(&mut h).ok()?;
        let h = h.trim_end();
        if h.is_empty() {
            break;
        }
        let (name, value) = h.split_once(':')?;
        headers.push((name.trim().to_ascii_lowercase(), value.trim().to_owned()));
    }
    let len = headers
        .iter()
        .find(|(n, _)| n == "content-length")
        .and_then(|(_, v)| v.parse().ok())
        .unwrap_or(0);
    let mut body = vec![0; len];
    reader.read_exact(&mut body).ok()?;
    Some(Seen {
        method,
        target,
        headers,
        body,
    })
}

fn head(status: u16, headers: &[(&'static str, String)], body_len: usize) -> String {
    let kind = if status >= 400 {
        "application/problem+json"
    } else {
        "application/json"
    };
    let mut head =
        format!("HTTP/1.1 {status} X\r\ncontent-type: {kind}\r\ncontent-length: {body_len}\r\n");
    for (n, v) in headers {
        head.push_str(&format!("{n}: {v}\r\n"));
    }
    head.push_str("\r\n");
    head
}

fn answer(mut stream: TcpStream, reply: Reply, stopping: &AtomicBool) {
    match reply {
        Reply::Answer(status, headers, body) => {
            let _ = stream.write_all(head(status, &headers, body.len()).as_bytes());
            let _ = stream.write_all(body.as_bytes());
        }
        Reply::Partial {
            status,
            headers,
            body,
            keep,
        } => {
            let _ = stream.write_all(head(status, &headers, body.len()).as_bytes());
            let _ = stream.write_all(&body.as_bytes()[..keep.min(body.len())]);
            let _ = stream.flush();
        }
        Reply::Upgrade(upgrade) => {
            let head = format!(
                "HTTP/1.1 101 Switching Protocols\r\nupgrade: websocket\r\nconnection: Upgrade\r\nsec-websocket-accept: {}\r\n\r\n",
                upgrade.accept
            );
            if stream.write_all(head.as_bytes()).is_ok() {
                (upgrade.session)(stream, stopping);
            }
        }
        Reply::Silent(how_long) => std::thread::sleep(how_long),
        Reply::HangUp => {}
        Reply::Hang => {
            while !stopping.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

impl Fault {
    /// What this fault does to the answer the script picked.
    pub fn apply(self, reply: Reply) -> Reply {
        match self {
            Fault::Drop => Reply::HangUp,
            Fault::Stall(how_long) => Reply::Silent(how_long),
            Fault::Hang => Reply::Hang,
            Fault::PartialBody => match reply {
                Reply::Answer(status, headers, body) if !body.is_empty() => {
                    let keep = body.len() / 2;
                    Reply::Partial {
                        status,
                        headers,
                        body,
                        keep,
                    }
                }
                // Nothing to cut: the connection just breaks.
                Reply::Answer(..) => Reply::HangUp,
                other => other,
            },
        }
    }
}
