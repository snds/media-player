//! How a request reaches the server.
//!
//! The client only talks to a [`Transport`]. On native targets the core brings its own; on
//! WebAssembly the host supplies `fetch` (core/05 section 3.7). [`PlainHttp`] is the one
//! that ships now: plain HTTP/1.1 over a TCP socket, with no TLS.

use std::fmt;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

/// One request, already built.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpRequest {
    pub method: &'static str,
    /// Absolute: `http://host:port/path?query`.
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
    /// How long the whole exchange may take.
    pub timeout: Duration,
}

/// One response, read in full.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpResponse {
    pub status: u16,
    /// Names are lower case.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl HttpResponse {
    /// The first header with this name. `name` must be lower case.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }
}

/// What went wrong below HTTP.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransportErrorKind {
    /// The request never left: no connection was made. Safe to retry any method.
    Connect,
    /// It was sent, or may have been, and no full answer came in time.
    Timeout,
    /// The connection broke after the request may have been sent, or the answer was garbled.
    Broken,
    /// This transport can't make this request, such as `https` on [`PlainHttp`].
    Unsupported,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransportError {
    pub kind: TransportErrorKind,
    pub detail: String,
}

impl TransportError {
    pub fn new(kind: TransportErrorKind, detail: impl Into<String>) -> TransportError {
        TransportError {
            kind,
            detail: detail.into(),
        }
    }
}

impl fmt::Display for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}: {}", self.kind, self.detail)
    }
}

impl std::error::Error for TransportError {}

/// Sends one request and returns the whole answer, or says why it couldn't.
pub trait Transport: Send + Sync {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, TransportError>;
}

/// Plain HTTP/1.1 over TCP, one connection per request.
///
/// For a server on this machine or the home network over `http://`, and for tests. It refuses
/// `https://`: TLS needs a library whose licence is checked first (see the client's docs).
#[derive(Clone, Debug)]
pub struct PlainHttp {
    pub connect_timeout: Duration,
    /// The largest answer it will read.
    pub max_body_bytes: usize,
}

impl Default for PlainHttp {
    fn default() -> PlainHttp {
        PlainHttp {
            connect_timeout: Duration::from_secs(5),
            max_body_bytes: 16 * 1024 * 1024,
        }
    }
}

pub(crate) struct Target {
    pub(crate) host: String,
    pub(crate) port: u16,
    pub(crate) path: String,
}

pub(crate) fn parse_url(url: &str) -> Result<Target, TransportError> {
    let rest = url.strip_prefix("http://").ok_or_else(|| {
        TransportError::new(
            TransportErrorKind::Unsupported,
            "only http:// is supported by this transport",
        )
    })?;
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let bad = || TransportError::new(TransportErrorKind::Unsupported, "can't read the address");
    // An IPv6 address sits in brackets, so only a colon after the `]` starts the port.
    let host_end = authority.find(']').map_or(0, |i| i + 1);
    let (host, port) = match authority[host_end..].rfind(':') {
        Some(i) => {
            let i = host_end + i;
            (
                authority[..i].to_owned(),
                authority[i + 1..].parse().map_err(|_| bad())?,
            )
        }
        None => (authority.to_owned(), 80),
    };
    if host.is_empty() || authority.contains('@') {
        return Err(bad());
    }
    Ok(Target {
        host,
        port,
        path: path.to_owned(),
    })
}

fn io_error(e: &std::io::Error) -> TransportError {
    use std::io::ErrorKind::{TimedOut, WouldBlock};
    let kind = match e.kind() {
        TimedOut | WouldBlock => TransportErrorKind::Timeout,
        _ => TransportErrorKind::Broken,
    };
    TransportError::new(kind, e.to_string())
}

fn broken(detail: &str) -> TransportError {
    TransportError::new(TransportErrorKind::Broken, detail)
}

impl Transport for PlainHttp {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, TransportError> {
        let target = parse_url(&request.url)?;
        let host = target.host.trim_start_matches('[').trim_end_matches(']');
        let addrs: Vec<_> = (host, target.port)
            .to_socket_addrs()
            .map_err(|e| TransportError::new(TransportErrorKind::Connect, e.to_string()))?
            .collect();
        let mut last = TransportError::new(TransportErrorKind::Connect, "no address");
        let mut stream = None;
        for addr in addrs {
            match TcpStream::connect_timeout(&addr, self.connect_timeout) {
                Ok(s) => {
                    stream = Some(s);
                    break;
                }
                Err(e) => last = TransportError::new(TransportErrorKind::Connect, e.to_string()),
            }
        }
        let mut stream = stream.ok_or(last)?;
        stream
            .set_read_timeout(Some(request.timeout))
            .and_then(|()| stream.set_write_timeout(Some(request.timeout)))
            .map_err(|e| io_error(&e))?;

        let mut head = format!(
            "{} {} HTTP/1.1\r\nhost: {}\r\nconnection: close\r\n",
            request.method,
            target.path,
            if target.port == 80 {
                target.host.clone()
            } else {
                format!("{}:{}", target.host, target.port)
            }
        );
        for (name, value) in &request.headers {
            if name.contains(['\r', '\n', ':']) || value.contains(['\r', '\n']) {
                return Err(TransportError::new(
                    TransportErrorKind::Unsupported,
                    "a header has a line break in it",
                ));
            }
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        let body = request.body.as_deref().unwrap_or_default();
        if request.body.is_some() || request.method != "GET" {
            head.push_str(&format!("content-length: {}\r\n", body.len()));
        }
        head.push_str("\r\n");
        stream
            .write_all(head.as_bytes())
            .and_then(|()| stream.write_all(body))
            .and_then(|()| stream.flush())
            .map_err(|e| io_error(&e))?;

        read_response(BufReader::new(stream), self.max_body_bytes)
    }
}

fn read_line(reader: &mut impl BufRead) -> Result<String, TransportError> {
    let mut line = String::new();
    let n = reader.read_line(&mut line).map_err(|e| io_error(&e))?;
    if n == 0 {
        return Err(broken("the connection closed before the answer ended"));
    }
    Ok(line.trim_end_matches(['\r', '\n']).to_owned())
}

fn read_response(mut reader: impl BufRead, max: usize) -> Result<HttpResponse, TransportError> {
    let status_line = read_line(&mut reader)?;
    let mut parts = status_line.splitn(3, ' ');
    let version = parts.next().unwrap_or_default();
    let status: u16 = parts
        .next()
        .and_then(|s| s.parse().ok())
        .filter(|_| version.starts_with("HTTP/1."))
        .ok_or_else(|| broken("the answer doesn't start with an HTTP status"))?;
    let mut headers = Vec::new();
    loop {
        let line = read_line(&mut reader)?;
        if line.is_empty() {
            break;
        }
        let (name, value) = line
            .split_once(':')
            .ok_or_else(|| broken("a header has no colon"))?;
        headers.push((name.trim().to_ascii_lowercase(), value.trim().to_owned()));
    }
    let find = |n: &str| headers.iter().find(|(k, _)| k == n).map(|(_, v)| v.clone());
    let mut body = Vec::new();
    if status == 204 || status == 304 || (100..200).contains(&status) {
        // No body, whatever the headers say.
    } else if find("transfer-encoding").is_some_and(|v| v.eq_ignore_ascii_case("chunked")) {
        loop {
            let size_line = read_line(&mut reader)?;
            let size_text = size_line.split(';').next().unwrap_or_default().trim();
            let size = usize::from_str_radix(size_text, 16)
                .map_err(|_| broken("a chunk size isn't a number"))?;
            if size == 0 {
                // Trailers, then the blank line.
                while !read_line(&mut reader)?.is_empty() {}
                break;
            }
            if body.len() + size > max {
                return Err(broken("the answer is too big"));
            }
            let start = body.len();
            body.resize(start + size, 0);
            reader
                .read_exact(&mut body[start..])
                .map_err(|e| io_error(&e))?;
            read_line(&mut reader)?;
        }
    } else if let Some(len) = find("content-length") {
        let len: usize = len
            .parse()
            .map_err(|_| broken("content-length isn't a number"))?;
        if len > max {
            return Err(broken("the answer is too big"));
        }
        body.resize(len, 0);
        reader.read_exact(&mut body).map_err(|e| io_error(&e))?;
    } else {
        reader
            .take(max as u64 + 1)
            .read_to_end(&mut body)
            .map_err(|e| io_error(&e))?;
        if body.len() > max {
            return Err(broken("the answer is too big"));
        }
    }
    Ok(HttpResponse {
        status,
        headers,
        body,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_chunked_and_sized_answers() {
        let chunked = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n2;x=y\r\nde\r\n0\r\n\r\n";
        let r = read_response(&chunked[..], 100).unwrap();
        assert_eq!(r.body, b"abcde");
        let sized = b"HTTP/1.1 404 Not Found\r\nContent-Length: 2\r\nX-A: b\r\n\r\nhi";
        let r = read_response(&sized[..], 100).unwrap();
        assert_eq!(
            (r.status, r.body.as_slice(), r.header("x-a")),
            (404, &b"hi"[..], Some("b"))
        );
    }

    #[test]
    fn refuses_garbage_big_answers_and_https() {
        assert!(read_response(&b"SSH-2.0\r\n\r\n"[..], 100).is_err());
        let big = b"HTTP/1.1 200 OK\r\nContent-Length: 500\r\n\r\n";
        assert!(read_response(&big[..], 100).is_err());
        let err = parse_url("https://example.invalid/").err().unwrap();
        assert_eq!(err.kind, TransportErrorKind::Unsupported);
        assert!(parse_url("http://user@host/").is_err());
        let t = parse_url("http://127.0.0.1:8096/api?x=1").unwrap();
        assert_eq!(
            (t.host.as_str(), t.port, t.path.as_str()),
            ("127.0.0.1", 8096, "/api?x=1")
        );
        let t = parse_url("http://[::1]:9/x").unwrap();
        assert_eq!((t.host.as_str(), t.port), ("[::1]", 9));
        let t = parse_url("http://[::1]").unwrap();
        assert_eq!(
            (t.host.as_str(), t.port, t.path.as_str()),
            ("[::1]", 80, "/")
        );
    }
}
