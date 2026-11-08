//! One WebSocket connection to `GET /api/v1/events`, over plain TCP like [`crate::PlainHttp`].
//!
//! It signs in with the bearer token on the upgrade, or with a one-time ticket in the URL, and
//! it checks the server's `Sec-WebSocket-Accept` against the key it sent, so an answer that
//! isn't a real upgrade is refused. Everything it sends is a control frame of 125 bytes or
//! less, well under the server's 4 KiB limit on client messages.

use crate::client::encode;
use crate::generated::{self as api, OPEN_EVENT_CHANNEL};
use crate::transport::{TransportError, TransportErrorKind, parse_url};
use core_websocket::{Decoder, Message, Opcode, Role, WsError, accept_key, close_payload};
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

/// The largest message the server accepts from a client.
pub const MAX_CLIENT_MESSAGE: usize = 4 * 1024;

/// The largest handshake answer it reads, head and body.
const MAX_HANDSHAKE_BYTES: usize = 64 * 1024;

/// How the connection signs in.
#[derive(Clone, Copy, Debug)]
pub enum SignIn<'a> {
    /// `Authorization: Bearer` on the upgrade. Native apps.
    Bearer(&'a str),
    /// `?ticket=` from `POST /api/v1/events/tickets`. Never a token in a URL.
    Ticket(&'a str),
}

/// Why the channel didn't open.
#[derive(Clone, Debug, PartialEq)]
pub enum OpenError {
    /// The server answered, but not with an upgrade: `401`, `403`, `400` and so on.
    Refused {
        status: u16,
        problem: Option<Box<api::Problem>>,
    },
    /// No answer, or a broken one.
    Transport(TransportError),
    /// It said `101` but the handshake was wrong, so it isn't trusted.
    BadHandshake(&'static str),
}

/// An open event channel.
#[derive(Debug)]
pub struct EventSocket {
    stream: TcpStream,
    decoder: Decoder,
}

fn broken(detail: impl Into<String>) -> OpenError {
    OpenError::Transport(TransportError::new(TransportErrorKind::Broken, detail))
}

fn io_err(e: &std::io::Error) -> OpenError {
    use std::io::ErrorKind::{TimedOut, WouldBlock};
    let kind = match e.kind() {
        TimedOut | WouldBlock => TransportErrorKind::Timeout,
        _ => TransportErrorKind::Broken,
    };
    OpenError::Transport(TransportError::new(kind, e.to_string()))
}

impl EventSocket {
    /// Opens the channel on the server at `base_url`, such as `http://192.168.1.20:8096`.
    /// `timeout` covers connecting and the handshake. `max_message` is the largest event it
    /// will put together.
    pub fn open(
        base_url: &str,
        sign_in: SignIn<'_>,
        timeout: Duration,
        max_message: usize,
    ) -> Result<EventSocket, OpenError> {
        let mut path = format!(
            "{}{}",
            base_url.trim_end_matches('/'),
            OPEN_EVENT_CHANNEL.path
        );
        if let SignIn::Ticket(ticket) = sign_in {
            path.push_str(&format!("?ticket={}", encode(ticket)));
        }
        let target = parse_url(&path).map_err(OpenError::Transport)?;
        let host = target.host.trim_start_matches('[').trim_end_matches(']');
        let addrs: Vec<_> = (host, target.port)
            .to_socket_addrs()
            .map_err(|e| {
                OpenError::Transport(TransportError::new(
                    TransportErrorKind::Connect,
                    e.to_string(),
                ))
            })?
            .collect();
        let mut last = TransportError::new(TransportErrorKind::Connect, "no address");
        let mut stream = None;
        for addr in addrs {
            match TcpStream::connect_timeout(&addr, timeout) {
                Ok(s) => {
                    stream = Some(s);
                    break;
                }
                Err(e) => last = TransportError::new(TransportErrorKind::Connect, e.to_string()),
            }
        }
        let mut stream = stream.ok_or(OpenError::Transport(last))?;
        stream
            .set_read_timeout(Some(timeout))
            .and_then(|()| stream.set_write_timeout(Some(timeout)))
            .and_then(|()| stream.set_nodelay(true))
            .map_err(|e| io_err(&e))?;

        let key = core_websocket::new_client_key();
        let authority = if target.port == 80 {
            target.host.clone()
        } else {
            format!("{}:{}", target.host, target.port)
        };
        let mut head = format!(
            "GET {} HTTP/1.1\r\nhost: {authority}\r\nupgrade: websocket\r\nconnection: Upgrade\r\nsec-websocket-key: {key}\r\nsec-websocket-version: 13\r\n",
            target.path
        );
        if let SignIn::Bearer(token) = sign_in {
            if token.contains(['\r', '\n']) {
                return Err(OpenError::Transport(TransportError::new(
                    TransportErrorKind::Unsupported,
                    "the token has a line break in it",
                )));
            }
            head.push_str(&format!("authorization: Bearer {token}\r\n"));
        }
        head.push_str("\r\n");
        stream
            .write_all(head.as_bytes())
            .and_then(|()| stream.flush())
            .map_err(|e| io_err(&e))?;

        let (status, headers, rest) = read_head(&mut stream)?;
        if status != 101 {
            let body = read_body(&mut stream, &headers, rest);
            let problem = serde_json::from_slice::<api::Problem>(&body)
                .ok()
                .map(Box::new);
            return Err(OpenError::Refused { status, problem });
        }
        let header = |name: &str| {
            headers
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, v)| v.as_str())
        };
        if !header("upgrade").is_some_and(|v| v.eq_ignore_ascii_case("websocket")) {
            return Err(OpenError::BadHandshake("no upgrade: websocket"));
        }
        if !header("connection").is_some_and(|v| {
            v.split(',')
                .any(|t| t.trim().eq_ignore_ascii_case("upgrade"))
        }) {
            return Err(OpenError::BadHandshake("no connection: upgrade"));
        }
        if header("sec-websocket-accept") != Some(accept_key(&key).as_str()) {
            return Err(OpenError::BadHandshake("the accept key doesn't match"));
        }
        let mut decoder = Decoder::new(Role::Client, max_message);
        decoder.feed(&rest);
        Ok(EventSocket { stream, decoder })
    }

    /// How long one read waits before giving up with a timeout. Nothing read is lost.
    pub fn set_read_timeout(&self, wait: Duration) -> std::io::Result<()> {
        self.stream.set_read_timeout(Some(wait))
    }

    /// The next whole message.
    pub fn read(&mut self) -> Result<Message, WsError> {
        self.decoder.read_message(&mut self.stream)
    }

    /// Answers a ping with the same payload, as RFC 6455 section 5.5.2 asks.
    pub fn pong(&mut self, payload: &[u8]) -> std::io::Result<()> {
        self.send(Opcode::Pong, payload)
    }

    /// Starts or answers the closing handshake.
    pub fn close(&mut self, code: u16, reason: &str) -> std::io::Result<()> {
        self.send(Opcode::Close, &close_payload(code, reason))
    }

    fn send(&mut self, opcode: Opcode, payload: &[u8]) -> std::io::Result<()> {
        // Only control frames go out, and a control frame is at most 125 bytes.
        if payload.len() > core_websocket::MAX_CONTROL_PAYLOAD || payload.len() > MAX_CLIENT_MESSAGE
        {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "a control frame is at most 125 bytes",
            ));
        }
        let frame = core_websocket::encode_frame(Role::Client, opcode, payload);
        self.stream.write_all(&frame)?;
        self.stream.flush()
    }

    /// Ends the connection at once, without the closing handshake.
    pub fn drop_now(self) {
        let _ = self.stream.shutdown(std::net::Shutdown::Both);
    }
}

type Head = (u16, Vec<(String, String)>, Vec<u8>);

/// Reads up to the blank line. Returns the status, the headers with lower-case names, and
/// any bytes read past the head, which belong to the frames.
fn read_head(stream: &mut TcpStream) -> Result<Head, OpenError> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 1024];
    let end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
        if buf.len() > MAX_HANDSHAKE_BYTES {
            return Err(broken("the handshake answer is too big"));
        }
        match stream.read(&mut chunk) {
            Ok(0) => return Err(broken("the connection closed during the handshake")),
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(io_err(&e)),
        }
    };
    let rest = buf[end + 4..].to_vec();
    let text = std::str::from_utf8(&buf[..end]).map_err(|_| broken("the head isn't text"))?;
    let mut lines = text.split("\r\n");
    let status_line = lines.next().unwrap_or_default();
    let mut parts = status_line.splitn(3, ' ');
    let version = parts.next().unwrap_or_default();
    let status = parts
        .next()
        .and_then(|s| s.parse::<u16>().ok())
        .filter(|_| version.starts_with("HTTP/1."))
        .ok_or_else(|| broken("the answer doesn't start with an HTTP status"))?;
    let mut headers = Vec::new();
    for line in lines {
        let (name, value) = line
            .split_once(':')
            .ok_or_else(|| broken("a header has no colon"))?;
        headers.push((name.trim().to_ascii_lowercase(), value.trim().to_owned()));
    }
    Ok((status, headers, rest))
}

/// The body of a refusal, as far as `content-length` says and the limit allows. A broken
/// body only loses the problem's details, so errors here are swallowed.
fn read_body(stream: &mut TcpStream, headers: &[(String, String)], mut body: Vec<u8>) -> Vec<u8> {
    let len = headers
        .iter()
        .find(|(n, _)| n == "content-length")
        .and_then(|(_, v)| v.parse::<usize>().ok())
        .unwrap_or(0)
        .min(MAX_HANDSHAKE_BYTES);
    let mut chunk = [0u8; 1024];
    while body.len() < len {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => body.extend_from_slice(&chunk[..n]),
        }
    }
    body.truncate(len);
    body
}
