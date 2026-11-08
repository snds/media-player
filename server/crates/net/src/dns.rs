//! DNS messages, only as much as advertising one service over mDNS needs ([RFC 1035 §4], [RFC 6762]).
//!
//! Names are written in full, with no compression. RFC 6762 §18.14 allows that, and our packets stay
//! far below one Ethernet frame. Reading follows compression pointers, because other responders and
//! queriers use them.
//!
//! [RFC 1035 §4]: https://www.rfc-editor.org/rfc/rfc1035#section-4
//! [RFC 6762]: https://www.rfc-editor.org/rfc/rfc6762

use std::net::Ipv4Addr;

/// Record type A: an IPv4 address.
pub const TYPE_A: u16 = 1;
/// Record type PTR: a pointer to another name.
pub const TYPE_PTR: u16 = 12;
/// Record type TXT: key=value strings.
pub const TYPE_TXT: u16 = 16;
/// Record type AAAA: an IPv6 address. Never answered yet.
pub const TYPE_AAAA: u16 = 28;
/// Record type SRV: a port and a host name.
pub const TYPE_SRV: u16 = 33;
/// The "any type" question.
pub const TYPE_ANY: u16 = 255;

const CLASS_IN: u16 = 1;
/// In a record: replace whatever is cached under this name and type (RFC 6762 §10.2). In a
/// question, the same bit asks for a unicast answer (RFC 6762 §5.4).
const TOP_BIT: u16 = 0x8000;
/// Flags of an authoritative response.
const RESPONSE_FLAGS: u16 = 0x8400;
/// A name can't point more often than this, which stops a pointer loop.
const MAX_POINTER_JUMPS: usize = 16;

/// A domain name as a list of labels. A label may hold a dot or a space, which an instance name
/// like "Den v1.2" needs (RFC 6763 §4.3).
#[derive(Debug, Clone)]
pub struct Name(pub Vec<String>);

impl Name {
    /// A name from labels.
    pub fn new<S: Into<String>>(labels: impl IntoIterator<Item = S>) -> Self {
        Self(labels.into_iter().map(Into::into).collect())
    }

    /// This name with more labels after it.
    pub fn then(&self, tail: &Name) -> Name {
        Name(self.0.iter().chain(&tail.0).cloned().collect())
    }
}

/// Names compare without regard to ASCII case (RFC 6762 §16).
impl PartialEq for Name {
    fn eq(&self, other: &Self) -> bool {
        self.0.len() == other.0.len()
            && self
                .0
                .iter()
                .zip(&other.0)
                .all(|(a, b)| a.eq_ignore_ascii_case(b))
    }
}

impl Eq for Name {}

impl std::fmt::Display for Name {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for label in &self.0 {
            write!(f, "{label}.")?;
        }
        Ok(())
    }
}

/// What a record holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Data {
    /// An IPv4 address.
    A(Ipv4Addr),
    /// Another name.
    Ptr(Name),
    /// Where the service listens. Priority and weight are always zero.
    Srv {
        /// The TCP port.
        port: u16,
        /// The host name that holds the addresses.
        target: Name,
    },
    /// Strings, each `key=value` in DNS-SD (RFC 6763 §6).
    Txt(Vec<Vec<u8>>),
    /// A type this code doesn't read.
    Other(u16),
}

impl Data {
    /// The record type number.
    pub fn record_type(&self) -> u16 {
        match self {
            Data::A(_) => TYPE_A,
            Data::Ptr(_) => TYPE_PTR,
            Data::Srv { .. } => TYPE_SRV,
            Data::Txt(_) => TYPE_TXT,
            Data::Other(kind) => *kind,
        }
    }
}

/// One resource record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    /// Its name.
    pub name: Name,
    /// What it holds.
    pub data: Data,
    /// Seconds a cache may keep it. Zero means "forget it now" (RFC 6762 §10.1).
    pub ttl: u32,
    /// Whether only this responder holds this name and type, so caches flush older copies.
    pub unique: bool,
}

/// One question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    /// The name asked about.
    pub name: Name,
    /// The record type asked for.
    pub record_type: u16,
    /// Whether the asker wants the answer sent straight to it (the QU bit).
    pub unicast: bool,
}

/// A decoded message.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Message {
    /// The ID. Zero in multicast mDNS; a legacy querier's own number otherwise.
    pub id: u16,
    /// Whether this is a response.
    pub is_response: bool,
    /// The questions.
    pub questions: Vec<Question>,
    /// The answer records.
    pub answers: Vec<Record>,
    /// The additional records.
    pub additionals: Vec<Record>,
}

/// How a response is written.
#[derive(Debug, Clone, Copy, Default)]
pub struct ResponseStyle {
    /// Every TTL is at most this. Zero for a goodbye, 10 for a legacy unicast answer.
    pub ttl_cap: Option<u32>,
    /// A legacy unicast answer must not set the cache-flush bit (RFC 6762 §6.7).
    pub legacy: bool,
}

/// Writes a response.
pub fn encode_response(
    id: u16,
    questions: &[Question],
    answers: &[Record],
    additionals: &[Record],
    style: ResponseStyle,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(512);
    put_u16(&mut out, id);
    put_u16(&mut out, RESPONSE_FLAGS);
    put_u16(&mut out, count(questions.len()));
    put_u16(&mut out, count(answers.len()));
    put_u16(&mut out, 0);
    put_u16(&mut out, count(additionals.len()));
    for question in questions {
        put_name(&mut out, &question.name);
        put_u16(&mut out, question.record_type);
        put_u16(&mut out, CLASS_IN);
    }
    for record in answers.iter().chain(additionals) {
        put_record(&mut out, record, style);
    }
    out
}

/// Writes a query. Clients and tests use it; the server only answers.
pub fn encode_query(id: u16, questions: &[Question]) -> Vec<u8> {
    let mut out = Vec::with_capacity(64);
    put_u16(&mut out, id);
    put_u16(&mut out, 0);
    put_u16(&mut out, count(questions.len()));
    put_u16(&mut out, 0);
    put_u16(&mut out, 0);
    put_u16(&mut out, 0);
    for question in questions {
        put_name(&mut out, &question.name);
        put_u16(&mut out, question.record_type);
        put_u16(
            &mut out,
            if question.unicast {
                CLASS_IN | TOP_BIT
            } else {
                CLASS_IN
            },
        );
    }
    out
}

/// Reads a message. Anything malformed gives `None`, never a panic. Authority records are skipped.
pub fn decode(buf: &[u8]) -> Option<Message> {
    let id = read_u16(buf, 0)?;
    let flags = read_u16(buf, 2)?;
    let questions = read_u16(buf, 4)?;
    let answers = read_u16(buf, 6)?;
    let authority = read_u16(buf, 8)?;
    let additionals = read_u16(buf, 10)?;
    let mut pos = 12;
    let mut message = Message {
        id,
        is_response: flags & 0x8000 != 0,
        ..Message::default()
    };
    for _ in 0..questions {
        let (name, next) = read_name(buf, pos)?;
        let record_type = read_u16(buf, next)?;
        let class = read_u16(buf, next + 2)?;
        pos = next + 4;
        message.questions.push(Question {
            name,
            record_type,
            unicast: class & TOP_BIT != 0,
        });
    }
    for index in 0..(u32::from(answers) + u32::from(authority) + u32::from(additionals)) {
        let (record, next) = read_record(buf, pos)?;
        pos = next;
        if index < u32::from(answers) {
            message.answers.push(record);
        } else if index >= u32::from(answers) + u32::from(authority) {
            message.additionals.push(record);
        }
    }
    Some(message)
}

fn count(n: usize) -> u16 {
    u16::try_from(n).unwrap_or(u16::MAX)
}

fn put_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_be_bytes());
}

/// Labels are kept to 63 bytes where names are made ([`crate::advertise`]); a longer one here is
/// cut, so a bad caller can only spoil its own name, never the packet.
fn put_name(out: &mut Vec<u8>, name: &Name) {
    for label in &name.0 {
        let bytes = &label.as_bytes()[..label.len().min(63)];
        out.push(bytes.len() as u8);
        out.extend_from_slice(bytes);
    }
    out.push(0);
}

fn put_record(out: &mut Vec<u8>, record: &Record, style: ResponseStyle) {
    put_name(out, &record.name);
    put_u16(out, record.data.record_type());
    let class = if record.unique && !style.legacy {
        CLASS_IN | TOP_BIT
    } else {
        CLASS_IN
    };
    put_u16(out, class);
    let ttl = style.ttl_cap.map_or(record.ttl, |cap| record.ttl.min(cap));
    out.extend_from_slice(&ttl.to_be_bytes());
    let mut data = Vec::new();
    match &record.data {
        Data::A(address) => data.extend_from_slice(&address.octets()),
        Data::Ptr(name) => put_name(&mut data, name),
        Data::Srv { port, target } => {
            put_u16(&mut data, 0);
            put_u16(&mut data, 0);
            put_u16(&mut data, *port);
            put_name(&mut data, target);
        }
        Data::Txt(strings) => {
            for string in strings {
                let bytes = &string[..string.len().min(255)];
                data.push(bytes.len() as u8);
                data.extend_from_slice(bytes);
            }
            if strings.is_empty() {
                data.push(0);
            }
        }
        Data::Other(_) => {}
    }
    put_u16(out, count(data.len()));
    out.extend_from_slice(&data);
}

fn read_u16(buf: &[u8], pos: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*buf.get(pos)?, *buf.get(pos + 1)?]))
}

fn read_name(buf: &[u8], start: usize) -> Option<(Name, usize)> {
    let mut labels = Vec::new();
    let mut pos = start;
    let mut end = None;
    let mut jumps = 0;
    loop {
        let len = usize::from(*buf.get(pos)?);
        match len & 0xC0 {
            0xC0 => {
                let low = usize::from(*buf.get(pos + 1)?);
                end.get_or_insert(pos + 2);
                jumps += 1;
                if jumps > MAX_POINTER_JUMPS {
                    return None;
                }
                pos = ((len & 0x3F) << 8) | low;
            }
            0 if len == 0 => {
                let next = end.unwrap_or(pos + 1);
                return Some((Name(labels), next));
            }
            0 => {
                let label = buf.get(pos + 1..pos + 1 + len)?;
                labels.push(String::from_utf8_lossy(label).into_owned());
                if labels.len() > 127 {
                    return None;
                }
                pos += 1 + len;
            }
            _ => return None,
        }
    }
}

fn read_record(buf: &[u8], pos: usize) -> Option<(Record, usize)> {
    let (name, next) = read_name(buf, pos)?;
    let record_type = read_u16(buf, next)?;
    let class = read_u16(buf, next + 2)?;
    let ttl = u32::from_be_bytes(buf.get(next + 4..next + 8)?.try_into().ok()?);
    let len = usize::from(read_u16(buf, next + 8)?);
    let start = next + 10;
    let raw = buf.get(start..start + len)?;
    let data = match record_type {
        TYPE_A => Data::A(Ipv4Addr::from(<[u8; 4]>::try_from(raw).ok()?)),
        TYPE_PTR => Data::Ptr(read_name(buf, start)?.0),
        TYPE_SRV => Data::Srv {
            port: read_u16(raw, 4)?,
            target: read_name(buf, start + 6)?.0,
        },
        TYPE_TXT => {
            let mut strings = Vec::new();
            let mut at = 0;
            while at < raw.len() {
                let n = usize::from(raw[at]);
                strings.push(raw.get(at + 1..at + 1 + n)?.to_vec());
                at += 1 + n;
            }
            Data::Txt(strings)
        }
        other => Data::Other(other),
    };
    Some((
        Record {
            name,
            data,
            ttl,
            unique: class & TOP_BIT != 0,
        },
        start + len,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn records() -> Vec<Record> {
        let service = Name::new(["_mp-server", "_tcp", "local"]);
        let instance = Name::new(["Den v1.2 (abcd)"]).then(&service);
        let host = Name::new(["mp-abcd", "local"]);
        vec![
            Record {
                name: service,
                data: Data::Ptr(instance.clone()),
                ttl: 4500,
                unique: false,
            },
            Record {
                name: instance.clone(),
                data: Data::Srv {
                    port: 8096,
                    target: host.clone(),
                },
                ttl: 120,
                unique: true,
            },
            Record {
                name: instance,
                data: Data::Txt(vec![b"id=srv_1".to_vec(), b"tls=0".to_vec()]),
                ttl: 4500,
                unique: true,
            },
            Record {
                name: host,
                data: Data::A(Ipv4Addr::new(192, 168, 1, 20)),
                ttl: 120,
                unique: true,
            },
        ]
    }

    #[test]
    fn a_response_reads_back_as_written_with_dots_inside_a_label() {
        let written = records();
        let bytes = encode_response(
            0,
            &[],
            &written[..1],
            &written[1..],
            ResponseStyle::default(),
        );
        let read = decode(&bytes).unwrap();
        assert!(read.is_response);
        assert_eq!(read.answers, written[..1]);
        assert_eq!(read.additionals, written[1..]);
        assert_eq!(read.answers[0].data, written[0].data);
    }

    #[test]
    fn goodbye_and_legacy_styles_change_ttl_and_flush_bits() {
        let written = records();
        let goodbye = decode(&encode_response(
            0,
            &[],
            &written,
            &[],
            ResponseStyle {
                ttl_cap: Some(0),
                legacy: false,
            },
        ))
        .unwrap();
        assert!(goodbye.answers.iter().all(|r| r.ttl == 0));
        assert!(goodbye.answers[1].unique);
        let legacy = decode(&encode_response(
            7,
            &[],
            &written,
            &[],
            ResponseStyle {
                ttl_cap: Some(10),
                legacy: true,
            },
        ))
        .unwrap();
        assert_eq!(legacy.id, 7);
        assert!(legacy.answers.iter().all(|r| r.ttl <= 10 && !r.unique));
    }

    #[test]
    fn compressed_names_are_followed_and_loops_are_refused() {
        // A query for "a.local" whose second name points back at the first.
        let mut buf = vec![0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0];
        buf.extend_from_slice(&[1, b'a', 5, b'l', b'o', b'c', b'a', b'l', 0, 0, 12, 0, 1]);
        buf.extend_from_slice(&[0xC0, 12, 0, 12, 0x80, 1]);
        let read = decode(&buf).unwrap();
        assert_eq!(read.questions[1].name, Name::new(["A", "LOCAL"]));
        assert!(read.questions[1].unicast);

        let mut looped = vec![0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
        looped.extend_from_slice(&[0xC0, 12, 0, 12, 0, 1]);
        assert_eq!(decode(&looped), None);
    }

    #[test]
    fn truncated_or_junk_input_gives_none() {
        let bytes = encode_response(0, &[], &records(), &[], ResponseStyle::default());
        for cut in 0..bytes.len() {
            assert_eq!(decode(&bytes[..cut]), None, "cut at {cut}");
        }
        assert_eq!(decode(&[]), None);
        assert_eq!(decode(&[0xFF; 11]), None);
    }
}
