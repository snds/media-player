//! The small part of RFC 6455 (WebSocket) that the event channel needs (CORE-022), for both
//! ends: the core's client, and the fake server in `core/sim/server` that tests it.
//!
//! - The opening handshake's key and its expected answer ([`new_client_key`], [`accept_key`]).
//! - Frames in and out, with masking, length forms, control frames and fragments
//!   ([`encode_frame`], [`Decoder`]).
//! - Close frames: a status code and a reason ([`CloseFrame`]).
//!
//! It refuses what the RFC says an endpoint must refuse: reserved bits, unknown opcodes,
//! control frames that are long or fragmented, a mask in the wrong direction, text that isn't
//! UTF-8, and a continuation with nothing to continue. It also refuses a message bigger than
//! the limit it was given, before reading its body, so a peer can't make it hold much memory.
//!
//! There is no TLS here; that belongs to the transport (see `core/docs/api-client.md`).

use std::fmt;
use std::io::Read;

/// The fixed GUID from RFC 6455 section 1.3, appended to the key before hashing.
const HANDSHAKE_GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

/// The largest payload a control frame may carry (RFC 6455 section 5.5).
pub const MAX_CONTROL_PAYLOAD: usize = 125;

/// Which end this is. A client masks what it sends; a server must not (section 5.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Client,
    Server,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opcode {
    Continuation,
    Text,
    Binary,
    Close,
    Ping,
    Pong,
}

impl Opcode {
    fn bits(self) -> u8 {
        match self {
            Opcode::Continuation => 0x0,
            Opcode::Text => 0x1,
            Opcode::Binary => 0x2,
            Opcode::Close => 0x8,
            Opcode::Ping => 0x9,
            Opcode::Pong => 0xA,
        }
    }

    fn from_bits(bits: u8) -> Option<Opcode> {
        Some(match bits {
            0x0 => Opcode::Continuation,
            0x1 => Opcode::Text,
            0x2 => Opcode::Binary,
            0x8 => Opcode::Close,
            0x9 => Opcode::Ping,
            0xA => Opcode::Pong,
            _ => return None,
        })
    }

    fn is_control(self) -> bool {
        matches!(self, Opcode::Close | Opcode::Ping | Opcode::Pong)
    }
}

/// A close frame's status code and reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CloseFrame {
    pub code: u16,
    pub reason: String,
}

/// One whole message, put together from its frames.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    Text(String),
    Binary(Vec<u8>),
    Ping(Vec<u8>),
    Pong(Vec<u8>),
    /// `None` when the close frame had no status code.
    Close(Option<CloseFrame>),
}

/// Why reading stopped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WsError {
    /// The socket said this. A read timeout comes here as `TimedOut` or `WouldBlock`, and
    /// nothing read so far is lost: call again to carry on.
    Io(std::io::ErrorKind, String),
    /// The connection ended without a close frame.
    Ended,
    /// The peer broke the protocol. The connection can't go on.
    Protocol(&'static str),
    /// A message is bigger than the limit.
    TooBig,
}

impl WsError {
    /// A read timeout: nothing went wrong, nothing arrived yet.
    pub fn is_timeout(&self) -> bool {
        matches!(
            self,
            WsError::Io(
                std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock,
                _
            )
        )
    }
}

impl fmt::Display for WsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WsError::Io(kind, detail) => write!(f, "{kind:?}: {detail}"),
            WsError::Ended => f.write_str("the connection ended without a close frame"),
            WsError::Protocol(why) => write!(f, "protocol error: {why}"),
            WsError::TooBig => f.write_str("a message is bigger than the limit"),
        }
    }
}

impl std::error::Error for WsError {}

/// SHA-1 (FIPS 180-4). Only for the handshake's accept key, which RFC 6455 fixes as SHA-1;
/// it protects nothing.
pub fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [
        0x6745_2301,
        0xEFCD_AB89,
        0x98BA_DCFE,
        0x1032_5476,
        0xC3D2_E1F0,
    ];
    let mut message = data.to_vec();
    let bit_len = (data.len() as u64).wrapping_mul(8);
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_len.to_be_bytes());
    for block in message.as_chunks::<64>().0 {
        let mut w = [0u32; 80];
        for (i, word) in block.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*word);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, word) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5A82_7999),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                _ => (b ^ c ^ d, 0xCA62_C1D6),
            };
            let t = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(*word);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = t;
        }
        for (slot, v) in h.iter_mut().zip([a, b, c, d, e]) {
            *slot = slot.wrapping_add(v);
        }
    }
    let mut out = [0u8; 20];
    for (i, v) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&v.to_be_bytes());
    }
    out
}

/// Standard base64 with padding (RFC 4648 section 4).
pub fn base64(data: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ALPHABET[((n >> (18 - 6 * i)) & 0x3F) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The `Sec-WebSocket-Accept` a server must send back for this `Sec-WebSocket-Key`.
pub fn accept_key(key: &str) -> String {
    base64(&sha1(format!("{}{HANDSHAKE_GUID}", key.trim()).as_bytes()))
}

/// Eight unpredictable bytes. The standard library's hasher keys come from the operating
/// system's random source, so hashing a counter with a fresh one gives bytes a peer can't
/// guess, which is what masking needs (RFC 6455 section 10.3). No crate needed.
pub fn random_u64() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u64(COUNTER.fetch_add(1, Ordering::Relaxed));
    h.finish()
}

/// A fresh `Sec-WebSocket-Key`: 16 random bytes in base64.
pub fn new_client_key() -> String {
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&random_u64().to_le_bytes());
    bytes[8..].copy_from_slice(&random_u64().to_le_bytes());
    base64(&bytes)
}

/// One whole frame with FIN set, ready to write. A client's is masked with a fresh key.
pub fn encode_frame(role: Role, opcode: Opcode, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 14);
    out.push(0x80 | opcode.bits());
    let mask_bit = if role == Role::Client { 0x80 } else { 0 };
    match payload.len() {
        n @ 0..=125 => out.push(mask_bit | n as u8),
        n @ 126..=0xFFFF => {
            out.push(mask_bit | 126);
            out.extend_from_slice(&(n as u16).to_be_bytes());
        }
        n => {
            out.push(mask_bit | 127);
            out.extend_from_slice(&(n as u64).to_be_bytes());
        }
    }
    if role == Role::Client {
        let key = (random_u64() as u32).to_be_bytes();
        out.extend_from_slice(&key);
        out.extend(payload.iter().enumerate().map(|(i, b)| b ^ key[i % 4]));
    } else {
        out.extend_from_slice(payload);
    }
    out
}

/// A close frame's payload: the code, then the reason, cut to fit a control frame.
pub fn close_payload(code: u16, reason: &str) -> Vec<u8> {
    let mut out = code.to_be_bytes().to_vec();
    let mut end = reason.len().min(MAX_CONTROL_PAYLOAD - 2);
    while !reason.is_char_boundary(end) {
        end -= 1;
    }
    out.extend_from_slice(&reason.as_bytes()[..end]);
    out
}

/// Reads frames as bytes arrive and hands back whole messages.
///
/// It keeps what it has read between calls, so a read timeout in the middle of a frame loses
/// nothing. Control frames may arrive between the frames of a fragmented message, and come
/// out at once.
#[derive(Debug)]
pub struct Decoder {
    role: Role,
    max_message: usize,
    buf: Vec<u8>,
    /// A fragmented message so far: its opcode and payload.
    partial: Option<(Opcode, Vec<u8>)>,
}

impl Decoder {
    /// `role` is this end. `max_message` is the largest message it will put together.
    pub fn new(role: Role, max_message: usize) -> Decoder {
        Decoder {
            role,
            max_message,
            buf: Vec::new(),
            partial: None,
        }
    }

    /// Bytes read from the peer.
    pub fn feed(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    /// The next whole message, if the bytes so far hold one.
    pub fn next_message(&mut self) -> Result<Option<Message>, WsError> {
        loop {
            let Some((fin, opcode, payload)) = self.next_frame()? else {
                return Ok(None);
            };
            if opcode.is_control() {
                return control(opcode, payload).map(Some);
            }
            match (opcode, self.partial.take()) {
                (Opcode::Continuation, None) => {
                    return Err(WsError::Protocol("a continuation with nothing to continue"));
                }
                (Opcode::Continuation, Some((first, mut so_far))) => {
                    so_far.extend_from_slice(&payload);
                    if fin {
                        return data(first, so_far).map(Some);
                    }
                    self.partial = Some((first, so_far));
                }
                (_, Some(_)) => {
                    return Err(WsError::Protocol("a new message inside a fragmented one"));
                }
                (first, None) => {
                    if fin {
                        return data(first, payload).map(Some);
                    }
                    self.partial = Some((first, payload));
                }
            }
        }
    }

    /// Reads from `reader` until a whole message is in. A read timeout returns
    /// [`WsError::Io`] and keeps what was read.
    pub fn read_message(&mut self, reader: &mut impl Read) -> Result<Message, WsError> {
        let mut chunk = [0u8; 4096];
        loop {
            if let Some(message) = self.next_message()? {
                return Ok(message);
            }
            match reader.read(&mut chunk) {
                Ok(0) => return Err(WsError::Ended),
                Ok(n) => self.feed(&chunk[..n]),
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => return Err(WsError::Io(e.kind(), e.to_string())),
            }
        }
    }

    /// One whole frame from the buffer, unmasked, or `None` if it isn't all here yet.
    fn next_frame(&mut self) -> Result<Option<(bool, Opcode, Vec<u8>)>, WsError> {
        let buf = &self.buf;
        if buf.len() < 2 {
            return Ok(None);
        }
        let fin = buf[0] & 0x80 != 0;
        if buf[0] & 0x70 != 0 {
            return Err(WsError::Protocol("a reserved bit is set"));
        }
        let opcode =
            Opcode::from_bits(buf[0] & 0x0F).ok_or(WsError::Protocol("an unknown opcode"))?;
        let masked = buf[1] & 0x80 != 0;
        if masked != (self.role == Role::Server) {
            return Err(WsError::Protocol(if masked {
                "a server's frame is masked"
            } else {
                "a client's frame isn't masked"
            }));
        }
        let (len, mut at) = match buf[1] & 0x7F {
            126 => {
                if buf.len() < 4 {
                    return Ok(None);
                }
                (u64::from(u16::from_be_bytes([buf[2], buf[3]])), 4)
            }
            127 => {
                if buf.len() < 10 {
                    return Ok(None);
                }
                let mut b = [0u8; 8];
                b.copy_from_slice(&buf[2..10]);
                (u64::from_be_bytes(b), 10)
            }
            n => (u64::from(n), 2),
        };
        if opcode.is_control() && (!fin || len > MAX_CONTROL_PAYLOAD as u64) {
            return Err(WsError::Protocol(
                "a control frame is fragmented or too long",
            ));
        }
        let so_far = self.partial.as_ref().map_or(0, |(_, p)| p.len()) as u64;
        if !opcode.is_control() && len.saturating_add(so_far) > self.max_message as u64 {
            return Err(WsError::TooBig);
        }
        let len = len as usize;
        let key = if masked {
            if buf.len() < at + 4 {
                return Ok(None);
            }
            let k = [buf[at], buf[at + 1], buf[at + 2], buf[at + 3]];
            at += 4;
            Some(k)
        } else {
            None
        };
        if buf.len() < at + len {
            return Ok(None);
        }
        let mut payload: Vec<u8> = self.buf.drain(..at + len).skip(at).collect();
        if let Some(key) = key {
            for (i, b) in payload.iter_mut().enumerate() {
                *b ^= key[i % 4];
            }
        }
        Ok(Some((fin, opcode, payload)))
    }
}

fn data(opcode: Opcode, payload: Vec<u8>) -> Result<Message, WsError> {
    match opcode {
        Opcode::Text => String::from_utf8(payload)
            .map(Message::Text)
            .map_err(|_| WsError::Protocol("text that isn't UTF-8")),
        _ => Ok(Message::Binary(payload)),
    }
}

fn control(opcode: Opcode, payload: Vec<u8>) -> Result<Message, WsError> {
    match opcode {
        Opcode::Ping => Ok(Message::Ping(payload)),
        Opcode::Pong => Ok(Message::Pong(payload)),
        _ => match payload.len() {
            0 => Ok(Message::Close(None)),
            1 => Err(WsError::Protocol("a close frame with half a code")),
            _ => {
                let code = u16::from_be_bytes([payload[0], payload[1]]);
                let reason = String::from_utf8(payload[2..].to_vec())
                    .map_err(|_| WsError::Protocol("a close reason that isn't UTF-8"))?;
                Ok(Message::Close(Some(CloseFrame { code, reason })))
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn sha1_and_base64_match_their_published_vectors() {
        // FIPS 180-4 examples.
        assert_eq!(
            hex(&sha1(b"abc")),
            "a9993e364706816aba3e25717850c26c9cd0d89d"
        );
        assert_eq!(hex(&sha1(b"")), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
        assert_eq!(
            hex(&sha1(
                b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"
            )),
            "84983e441c3bd26ebaae4aa1f95129e5e54670f1"
        );
        // RFC 4648 section 10.
        let cases = [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ];
        for (plain, encoded) in cases {
            assert_eq!(base64(plain.as_bytes()), encoded);
        }
    }

    #[test]
    fn the_accept_key_is_the_rfc_example() {
        // RFC 6455 section 1.3.
        assert_eq!(
            accept_key("dGhlIHNhbXBsZSBub25jZQ=="),
            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
        );
        let (a, b) = (new_client_key(), new_client_key());
        assert_ne!(a, b);
        assert_eq!(a.len(), 24);
    }

    fn round_trip(from: Role, to: Role, opcode: Opcode, payload: &[u8]) -> Message {
        let mut d = Decoder::new(to, 1 << 20);
        d.feed(&encode_frame(from, opcode, payload));
        d.next_message().unwrap().unwrap()
    }

    #[test]
    fn frames_of_every_length_form_come_back_whole() {
        for len in [0usize, 5, 125, 126, 300, 65_535, 65_536, 70_000] {
            let text = "x".repeat(len);
            assert_eq!(
                round_trip(Role::Client, Role::Server, Opcode::Text, text.as_bytes()),
                Message::Text(text.clone())
            );
            assert_eq!(
                round_trip(Role::Server, Role::Client, Opcode::Text, text.as_bytes()),
                Message::Text(text)
            );
        }
        let close = round_trip(
            Role::Server,
            Role::Client,
            Opcode::Close,
            &close_payload(4001, "signed_out"),
        );
        assert_eq!(
            close,
            Message::Close(Some(CloseFrame {
                code: 4001,
                reason: "signed_out".to_owned()
            }))
        );
    }

    #[test]
    fn a_client_masks_and_a_server_does_not() {
        let c = encode_frame(Role::Client, Opcode::Pong, b"hi");
        assert_eq!(c[1] & 0x80, 0x80);
        assert_eq!(c.len(), 2 + 4 + 2);
        let s = encode_frame(Role::Server, Opcode::Ping, b"hi");
        assert_eq!(s, [0x89, 0x02, b'h', b'i']);
        // Each end refuses the other direction's rule.
        let mut d = Decoder::new(Role::Client, 100);
        d.feed(&c);
        assert!(matches!(d.next_message(), Err(WsError::Protocol(_))));
        let mut d = Decoder::new(Role::Server, 100);
        d.feed(&s);
        assert!(matches!(d.next_message(), Err(WsError::Protocol(_))));
    }

    #[test]
    fn bytes_can_arrive_one_at_a_time() {
        let frame = encode_frame(Role::Server, Opcode::Text, "hello".as_bytes());
        let mut d = Decoder::new(Role::Client, 100);
        for b in &frame[..frame.len() - 1] {
            d.feed(&[*b]);
            assert_eq!(d.next_message().unwrap(), None);
        }
        d.feed(&frame[frame.len() - 1..]);
        assert_eq!(
            d.next_message().unwrap(),
            Some(Message::Text("hello".to_owned()))
        );
    }

    #[test]
    fn fragments_join_and_a_ping_can_come_between_them() {
        // RFC 6455 section 5.6's example: "Hel" then "lo", with a ping in the middle.
        let mut d = Decoder::new(Role::Client, 100);
        d.feed(&[0x01, 0x03, b'H', b'e', b'l']);
        d.feed(&[0x89, 0x01, b'p']);
        d.feed(&[0x80, 0x02, b'l', b'o']);
        assert_eq!(
            d.next_message().unwrap(),
            Some(Message::Ping(b"p".to_vec()))
        );
        assert_eq!(
            d.next_message().unwrap(),
            Some(Message::Text("Hello".to_owned()))
        );
    }

    #[test]
    fn broken_frames_are_refused() {
        let refused = |bytes: &[u8]| {
            let mut d = Decoder::new(Role::Client, 16);
            d.feed(bytes);
            d.next_message().unwrap_err()
        };
        assert_eq!(
            refused(&[0xC1, 0x00]),
            WsError::Protocol("a reserved bit is set")
        );
        assert_eq!(
            refused(&[0x83, 0x00]),
            WsError::Protocol("an unknown opcode")
        );
        assert_eq!(
            refused(&[0x09, 0x00]),
            WsError::Protocol("a control frame is fragmented or too long")
        );
        assert_eq!(
            refused(&[0x89, 126, 0, 126]),
            WsError::Protocol("a control frame is fragmented or too long")
        );
        assert_eq!(
            refused(&[0x80, 0x00]),
            WsError::Protocol("a continuation with nothing to continue")
        );
        assert_eq!(
            refused(&[0x01, 0x01, b'a', 0x81, 0x01, b'b']),
            WsError::Protocol("a new message inside a fragmented one")
        );
        assert_eq!(
            refused(&[0x81, 0x02, 0xC3, 0x28]),
            WsError::Protocol("text that isn't UTF-8")
        );
        assert_eq!(
            refused(&[0x88, 0x01, 0x03]),
            WsError::Protocol("a close frame with half a code")
        );
        // Too big is refused from the header alone, before the body arrives.
        assert_eq!(refused(&[0x81, 17]), WsError::TooBig);
        assert_eq!(
            refused(&[0x81, 127, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]),
            WsError::TooBig
        );
        // And across fragments too.
        assert_eq!(
            refused(&[0x01, 10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x80, 7]),
            WsError::TooBig
        );
    }

    #[test]
    fn a_timeout_mid_frame_loses_nothing() {
        struct Trickle(Vec<Vec<u8>>);
        impl Read for Trickle {
            fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
                if self.0.is_empty() {
                    return Ok(0);
                }
                let next = self.0.remove(0);
                if next.is_empty() {
                    return Err(std::io::ErrorKind::WouldBlock.into());
                }
                out[..next.len()].copy_from_slice(&next);
                Ok(next.len())
            }
        }
        let frame = encode_frame(Role::Server, Opcode::Text, b"abc");
        let mut r = Trickle(vec![frame[..3].to_vec(), vec![], frame[3..].to_vec()]);
        let mut d = Decoder::new(Role::Client, 100);
        let err = d.read_message(&mut r).unwrap_err();
        assert!(err.is_timeout());
        assert_eq!(
            d.read_message(&mut r).unwrap(),
            Message::Text("abc".to_owned())
        );
        assert_eq!(d.read_message(&mut r).unwrap_err(), WsError::Ended);
    }

    #[test]
    fn a_long_close_reason_is_cut_on_a_character() {
        let reason = "é".repeat(100);
        let p = close_payload(1000, &reason);
        assert!(p.len() <= MAX_CONTROL_PAYLOAD);
        assert!(String::from_utf8(p[2..].to_vec()).is_ok());
    }
}
