//! Telling the local network this server is here, with mDNS and DNS-SD (SRV-024, [RFC 6762],
//! [RFC 6763]). The service type, TXT keys and rules are written up in
//! `engineering/api-style-guide.md` §16.
//!
//! What goes out is only what `GET /.well-known/server` already tells anyone: the server's ID, its
//! name, the API version and whether it speaks TLS. Never a token, an account, a path or the exact
//! build.
//!
//! Two shortcuts from the RFCs, both safe here:
//! - **No probing (RFC 6762 §8).** Both names this responder owns end in part of the server's ID,
//!   so two of our servers can't pick the same one. The instance name reads "Den (r9w2)".
//! - **No random answer delay or known-answer suppression (RFC 6762 §6, §7.1).** They save a little
//!   traffic on a busy network. One small answer per query costs little more.
//!
//! IPv4 only for now. No AAAA records are sent.
//!
//! [RFC 6762]: https://www.rfc-editor.org/rfc/rfc6762
//! [RFC 6763]: https://www.rfc-editor.org/rfc/rfc6763

use std::io;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::time::Duration;

use tokio::net::UdpSocket;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use crate::dns::{self, Data, Name, Question, Record, ResponseStyle, TYPE_ANY};

/// The DNS-SD service type, as apps browse for it. A neutral code name, like the crates (legal check
/// list row 12). It may change once the product has a name (PGM-002).
pub const SERVICE_TYPE: &str = "_mp-server._tcp.local.";
/// The mDNS multicast group and port (RFC 6762 §3).
pub const MDNS_GROUP: SocketAddr =
    SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(224, 0, 0, 251), 5353));
/// Every TXT key this server sends, in order. A test holds the list to exactly these.
pub const TXT_KEYS: [&str; 5] = ["txtvers", "id", "api", "tls", "name"];
/// The TXT format version (RFC 6763 §6.7). Raise it only for a change apps can't ignore.
pub const TXT_VERSION: &str = "1";

/// How long caches keep the records holding a host name: SRV and A (RFC 6762 §10).
const HOST_TTL: u32 = 120;
/// How long caches keep the other records: PTR and TXT.
const OTHER_TTL: u32 = 75 * 60;
/// The longest TTL in an answer to a legacy, one-shot querier (RFC 6762 §6.7).
const LEGACY_TTL: u32 = 10;
/// The longest DNS label.
const MAX_LABEL: usize = 63;
/// The longest TXT string, less room for `name=`.
const MAX_TXT_NAME: usize = 255 - "name=".len();

/// What the server says about itself. The same facts as `GET /.well-known/server`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    /// The server's stable ID.
    pub server_id: String,
    /// The name the owner gave it.
    pub name: String,
    /// The current API major version, such as `v1`.
    pub api_version: String,
    /// Whether the port speaks TLS, so an app knows to use `https` before it connects.
    pub tls: bool,
    /// The TCP port of the API.
    pub port: u16,
}

/// Everything announced: the facts and the addresses the server can be reached on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Advert {
    /// What the server says about itself.
    pub facts: Facts,
    /// IPv4 addresses for the host name.
    pub addresses: Vec<Ipv4Addr>,
}

impl Advert {
    /// The TXT entries as key and value, in [`TXT_KEYS`] order.
    pub fn txt(&self) -> Vec<(&'static str, String)> {
        let name = printable(&self.facts.name);
        vec![
            ("txtvers", TXT_VERSION.to_string()),
            ("id", self.facts.server_id.clone()),
            ("api", self.facts.api_version.clone()),
            ("tls", if self.facts.tls { "1" } else { "0" }.to_string()),
            ("name", cut(&name, MAX_TXT_NAME).to_string()),
        ]
    }

    /// The service instance label: the name, then the end of the ID, within 63 bytes.
    pub fn instance_label(&self) -> String {
        let suffix = format!(" ({})", id_tail(&self.facts.server_id, 4));
        let name = printable(&self.facts.name);
        format!("{}{suffix}", cut(&name, MAX_LABEL - suffix.len()))
    }

    /// The host label this responder owns, as in `mp-r9w2c5z7t2r9.local`.
    pub fn host_label(&self) -> String {
        format!(
            "mp-{}",
            id_tail(&self.facts.server_id, 12).to_ascii_lowercase()
        )
    }

    /// Every record, in the order an announcement sends them.
    pub fn records(&self) -> Vec<Record> {
        let local = Name::new(["local"]);
        let service = Name::new(["_mp-server", "_tcp"]).then(&local);
        let instance = Name::new([self.instance_label()]).then(&service);
        let host = Name::new([self.host_label()]).then(&local);
        let txt = self
            .txt()
            .into_iter()
            .map(|(key, value)| format!("{key}={value}").into_bytes())
            .collect();
        let mut records = vec![
            Record {
                name: Name::new(["_services", "_dns-sd", "_udp"]).then(&local),
                data: Data::Ptr(service.clone()),
                ttl: OTHER_TTL,
                unique: false,
            },
            Record {
                name: service,
                data: Data::Ptr(instance.clone()),
                ttl: OTHER_TTL,
                unique: false,
            },
            Record {
                name: instance.clone(),
                data: Data::Srv {
                    port: self.facts.port,
                    target: host.clone(),
                },
                ttl: HOST_TTL,
                unique: true,
            },
            Record {
                name: instance,
                data: Data::Txt(txt),
                ttl: OTHER_TTL,
                unique: true,
            },
        ];
        records.extend(self.addresses.iter().map(|address| Record {
            name: host.clone(),
            data: Data::A(*address),
            ttl: HOST_TTL,
            unique: true,
        }));
        records
    }

    /// The announcement packet: every record, unasked (RFC 6762 §8.3).
    pub fn announcement(&self) -> Vec<u8> {
        dns::encode_response(0, &[], &self.records(), &[], ResponseStyle::default())
    }
}

/// Control characters out, so the name can't break a line in a list of servers.
fn printable(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}

/// The longest start of `text` that fits in `max` bytes without splitting a character.
fn cut(text: &str, max: usize) -> &str {
    if text.len() <= max {
        return text;
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// The last `n` letters and digits of the ID.
fn id_tail(id: &str, n: usize) -> String {
    let chars: Vec<char> = id.chars().filter(char::is_ascii_alphanumeric).collect();
    chars[chars.len().saturating_sub(n)..].iter().collect()
}

/// How often things happen.
#[derive(Debug, Clone, Copy)]
pub struct Timing {
    /// How often the wanted advert is checked: a name change, a new address, or advertising
    /// turned off.
    pub check_every: Duration,
    /// The gap between the two copies of each announcement (RFC 6762 §8.3: at least one second).
    pub announce_gap: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            check_every: Duration::from_secs(5),
            announce_gap: Duration::from_secs(1),
        }
    }
}

/// Answers mDNS queries on `socket` until `stop`, and announces to `group`.
///
/// `wanted` says what to advertise right now, or `None` for nothing. It's asked at once and then
/// every [`Timing::check_every`]. When its answer changes, records that went away get a goodbye
/// (TTL zero) and the new ones are announced twice. On `stop`, everything gets a goodbye.
///
/// A query from `group`'s port is a full mDNS querier, and its answer goes to `group`. From any
/// other port it's a one-shot "legacy" querier, answered straight back (RFC 6762 §6.7). In use
/// that's port 5353; tests pass a loopback socket as the group, so nothing leaves the computer.
pub async fn advertise<F>(
    socket: UdpSocket,
    group: SocketAddr,
    mut wanted: F,
    timing: Timing,
    stop: CancellationToken,
) where
    F: FnMut() -> Option<Advert>,
{
    let mut current: Option<Advert> = None;
    let mut records: Vec<Record> = Vec::new();
    let mut repeat_at: Option<Instant> = None;
    let mut check = tokio::time::interval(timing.check_every);
    check.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut buf = vec![0_u8; 9000];
    loop {
        tokio::select! {
            () = stop.cancelled() => {
                if !records.is_empty() {
                    send(&socket, &goodbye(&records), group).await;
                    tracing::info!("stopped advertising on the local network");
                }
                return;
            }
            _ = check.tick() => {
                let next = wanted();
                if next == current {
                    continue;
                }
                let next_records = next.as_ref().map(Advert::records).unwrap_or_default();
                let gone: Vec<Record> = records
                    .iter()
                    .filter(|r| !next_records.contains(r))
                    .cloned()
                    .collect();
                if !gone.is_empty() {
                    send(&socket, &goodbye(&gone), group).await;
                }
                match (&current, &next) {
                    (None, Some(_)) => tracing::info!("advertising on the local network"),
                    (Some(_), None) => tracing::info!("stopped advertising on the local network"),
                    _ => tracing::info!("the local network advert changed"),
                }
                current = next;
                records = next_records;
                repeat_at = None;
                if let Some(advert) = &current {
                    send(&socket, &advert.announcement(), group).await;
                    repeat_at = Some(Instant::now() + timing.announce_gap);
                }
            }
            () = sleep_until(repeat_at), if repeat_at.is_some() => {
                repeat_at = None;
                if let Some(advert) = &current {
                    send(&socket, &advert.announcement(), group).await;
                }
            }
            received = socket.recv_from(&mut buf) => {
                match received {
                    Ok((len, from)) => {
                        if let Some((bytes, to)) = reply(&buf[..len], from, group, &records) {
                            send(&socket, &bytes, to).await;
                        }
                    }
                    // Windows reports an earlier send's ICMP error here. Pause so it can't spin.
                    Err(_) => tokio::time::sleep(Duration::from_millis(50)).await,
                }
            }
        }
    }
}

async fn sleep_until(at: Option<Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}

async fn send(socket: &UdpSocket, bytes: &[u8], to: SocketAddr) {
    if let Err(error) = socket.send_to(bytes, to).await {
        tracing::debug!(%error, "an mDNS packet couldn't be sent");
    }
}

fn goodbye(records: &[Record]) -> Vec<u8> {
    dns::encode_response(
        0,
        &[],
        records,
        &[],
        ResponseStyle {
            ttl_cap: Some(0),
            legacy: false,
        },
    )
}

/// The answer to one packet, and where it goes. `None` for responses, junk and questions about
/// anything else.
fn reply(
    packet: &[u8],
    from: SocketAddr,
    group: SocketAddr,
    records: &[Record],
) -> Option<(Vec<u8>, SocketAddr)> {
    let query = dns::decode(packet)?;
    if query.is_response {
        return None;
    }
    let (answers, additionals) = answer(&query.questions, records);
    if answers.is_empty() {
        return None;
    }
    if from.port() != group.port() {
        let style = ResponseStyle {
            ttl_cap: Some(LEGACY_TTL),
            legacy: true,
        };
        let bytes = dns::encode_response(query.id, &query.questions, &answers, &additionals, style);
        return Some((bytes, from));
    }
    let bytes = dns::encode_response(0, &[], &answers, &additionals, ResponseStyle::default());
    let to = if query.questions.iter().all(|q| q.unicast) {
        from
    } else {
        group
    };
    Some((bytes, to))
}

/// The records that answer the questions, and the extra ones DNS-SD says to add so an app needs no
/// second query (RFC 6763 §12).
fn answer(questions: &[Question], records: &[Record]) -> (Vec<Record>, Vec<Record>) {
    let mut answers: Vec<Record> = Vec::new();
    for question in questions {
        for record in records {
            let type_matches = question.record_type == TYPE_ANY
                || question.record_type == record.data.record_type();
            if record.name == question.name && type_matches && !answers.contains(record) {
                answers.push(record.clone());
            }
        }
    }
    let mut additionals: Vec<Record> = Vec::new();
    let add = |record: &Record, additionals: &mut Vec<Record>| {
        if !answers.contains(record) && !additionals.contains(record) {
            additionals.push(record.clone());
        }
    };
    for found in &answers {
        if let Data::Ptr(target) = &found.data {
            for record in records
                .iter()
                .filter(|r| &r.name == target && matches!(r.data, Data::Srv { .. } | Data::Txt(_)))
            {
                add(record, &mut additionals);
            }
        }
    }
    let srv_targets: Vec<Name> = answers
        .iter()
        .chain(&additionals)
        .filter_map(|r| match &r.data {
            Data::Srv { target, .. } => Some(target.clone()),
            _ => None,
        })
        .collect();
    for target in srv_targets {
        for record in records
            .iter()
            .filter(|r| r.name == target && matches!(r.data, Data::A(_)))
        {
            add(record, &mut additionals);
        }
    }
    (answers, additionals)
}

/// The real mDNS socket: port 5353 on every IPv4 interface, in the multicast group, shared with the
/// computer's own responder (Bonjour, Avahi or Windows' own).
pub fn multicast_socket() -> io::Result<UdpSocket> {
    use socket2::{Domain, Protocol, Socket, Type};
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    socket.set_reuse_address(true)?;
    #[cfg(all(unix, not(any(target_os = "solaris", target_os = "illumos"))))]
    socket.set_reuse_port(true)?;
    socket.bind(&SocketAddr::from((Ipv4Addr::UNSPECIFIED, MDNS_GROUP.port())).into())?;
    if let SocketAddr::V4(group) = MDNS_GROUP {
        socket.join_multicast_v4(group.ip(), &Ipv4Addr::UNSPECIFIED)?;
    }
    socket.set_multicast_loop_v4(true)?;
    socket.set_multicast_ttl_v4(255)?;
    socket.set_nonblocking(true)?;
    UdpSocket::from_std(socket.into())
}

/// This computer's address on the local network: the one it would send mDNS from. Connecting a UDP
/// socket only picks a route, and sends nothing. `None` with no network.
pub fn lan_ipv4() -> Option<Ipv4Addr> {
    let socket = std::net::UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect(MDNS_GROUP).ok()?;
    match socket.local_addr().ok()? {
        SocketAddr::V4(local) if !local.ip().is_unspecified() && !local.ip().is_loopback() => {
            Some(*local.ip())
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn advert(name: &str) -> Advert {
        Advert {
            facts: Facts {
                server_id: "srv_7d3k9q2m8x4v1n6b0c5z7t2r9w".to_string(),
                name: name.to_string(),
                api_version: "v1".to_string(),
                tls: false,
                port: 8096,
            },
            addresses: vec![Ipv4Addr::new(192, 168, 1, 20)],
        }
    }

    #[test]
    fn labels_fit_dns_limits_without_splitting_a_character() {
        let long = advert(&"é".repeat(200));
        assert!(long.instance_label().len() <= MAX_LABEL);
        assert!(long.instance_label().ends_with("é (2r9w)"));
        let name = &long.txt()[4].1;
        assert!(name.len() <= MAX_TXT_NAME);
        assert!(name.chars().all(|c| c == 'é'));
        assert_eq!(advert("Den").instance_label(), "Den (2r9w)");
        assert_eq!(advert("Den").host_label(), "mp-6b0c5z7t2r9w");
        assert_eq!(advert("a\nb").txt()[4].1, "ab");
    }

    #[test]
    fn a_ptr_query_gets_srv_txt_and_address_as_extras() {
        let records = advert("Den").records();
        let question = Question {
            name: Name::new(["_MP-SERVER", "_tcp", "local"]),
            record_type: dns::TYPE_PTR,
            unicast: false,
        };
        let (answers, extras) = answer(&[question], &records);
        assert_eq!(answers, records[1..2]);
        assert_eq!(extras, records[2..]);
    }

    #[test]
    fn questions_about_other_names_or_types_get_nothing() {
        let records = advert("Den").records();
        for (name, kind) in [
            (Name::new(["_other", "_tcp", "local"]), dns::TYPE_PTR),
            (Name::new(["mp-6b0c5z7t2r9w", "local"]), dns::TYPE_AAAA),
        ] {
            let question = Question {
                name,
                record_type: kind,
                unicast: false,
            };
            assert!(answer(&[question], &records).0.is_empty());
        }
    }
}
