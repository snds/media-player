//! The mDNS responder, driven over loopback only. A plain loopback socket stands in for the
//! multicast group, so nothing here touches the real network or port 5353.

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use mp_net::dns::{self, Data, Message, Name, Question, Record};
use mp_net::{Advert, Facts, TXT_KEYS, Timing, advertise};
use tokio::net::UdpSocket;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

const WAIT: Duration = Duration::from_secs(3);
const QUIET: Duration = Duration::from_millis(300);

fn advert(name: &str, address: [u8; 4]) -> Advert {
    Advert {
        facts: Facts {
            server_id: "srv_7d3k9q2m8x4v1n6b0c5z7t2r9w".to_string(),
            name: name.to_string(),
            api_version: "v1".to_string(),
            tls: false,
            port: 8096,
        },
        addresses: vec![Ipv4Addr::from(address)],
    }
}

struct Harness {
    /// Stands in for the multicast group: announcements, goodbyes and multicast answers land here.
    group: UdpSocket,
    /// A one-shot querier on its own port.
    querier: UdpSocket,
    responder: SocketAddr,
    wanted: Arc<Mutex<Option<Advert>>>,
    stop: CancellationToken,
    task: JoinHandle<()>,
}

async fn start(initial: Option<Advert>) -> Harness {
    let responder = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let responder_addr = responder.local_addr().unwrap();
    let group = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let querier = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let wanted = Arc::new(Mutex::new(initial));
    let stop = CancellationToken::new();
    let source = wanted.clone();
    let task = tokio::spawn(advertise(
        responder,
        group.local_addr().unwrap(),
        move || source.lock().unwrap().clone(),
        Timing {
            check_every: Duration::from_millis(20),
            announce_gap: Duration::from_millis(60),
        },
        stop.clone(),
    ));
    Harness {
        group,
        querier,
        responder: responder_addr,
        wanted,
        stop,
        task,
    }
}

async fn next(socket: &UdpSocket) -> Message {
    let mut buf = vec![0; 9000];
    let (len, _) = tokio::time::timeout(WAIT, socket.recv_from(&mut buf))
        .await
        .expect("a packet in time")
        .unwrap();
    dns::decode(&buf[..len]).expect("a packet that reads as DNS")
}

async fn silent(socket: &UdpSocket) -> bool {
    let mut buf = vec![0; 9000];
    tokio::time::timeout(QUIET, socket.recv_from(&mut buf))
        .await
        .is_err()
}

fn browse(unicast: bool) -> Vec<u8> {
    dns::encode_query(
        0x1234,
        &[Question {
            name: Name::new(["_mp-server", "_tcp", "local"]),
            record_type: dns::TYPE_PTR,
            unicast,
        }],
    )
}

fn is_goodbye(message: &Message) -> bool {
    !message.answers.is_empty() && message.answers.iter().all(|r| r.ttl == 0)
}

fn txt_of(records: &[Record]) -> Vec<String> {
    records
        .iter()
        .find_map(|r| match &r.data {
            Data::Txt(strings) => Some(
                strings
                    .iter()
                    .map(|s| String::from_utf8(s.clone()).unwrap())
                    .collect(),
            ),
            _ => None,
        })
        .expect("a TXT record")
}

#[tokio::test]
async fn announces_twice_then_answers_a_browse_with_everything_an_app_needs() {
    let wanted = advert("Den", [192, 168, 1, 20]);
    let h = start(Some(wanted.clone())).await;
    for _ in 0..2 {
        let announcement = next(&h.group).await;
        assert!(announcement.is_response);
        assert_eq!(announcement.answers.len(), wanted.records().len());
        assert!(announcement.answers.iter().all(|r| r.ttl > 0));
    }

    // A one-shot querier gets its own ID and question back, short TTLs, and no flush bits.
    h.querier
        .send_to(&browse(false), h.responder)
        .await
        .unwrap();
    let reply = next(&h.querier).await;
    assert_eq!(reply.id, 0x1234);
    assert_eq!(reply.questions.len(), 1);
    assert_eq!(reply.answers.len(), 1);
    let Data::Ptr(instance) = &reply.answers[0].data else {
        panic!("a PTR answer")
    };
    assert_eq!(instance.0[0], "Den (2r9w)");
    let kinds: Vec<u16> = reply
        .additionals
        .iter()
        .map(|r| r.data.record_type())
        .collect();
    assert_eq!(kinds, [dns::TYPE_SRV, dns::TYPE_TXT, dns::TYPE_A]);
    assert!(
        reply
            .answers
            .iter()
            .chain(&reply.additionals)
            .all(|r| r.ttl <= 10 && !r.unique)
    );
    let keys: Vec<String> = txt_of(&reply.additionals)
        .iter()
        .map(|s| s.split('=').next().unwrap().to_string())
        .collect();
    assert_eq!(keys, TXT_KEYS);

    // A full querier on the mDNS port is answered to the group, unless it asked for unicast.
    h.group.send_to(&browse(false), h.responder).await.unwrap();
    let to_group = next(&h.group).await;
    assert_eq!(to_group.id, 0);
    assert!(to_group.questions.is_empty());
    assert!(to_group.additionals.iter().any(|r| r.unique));

    h.stop.cancel();
    h.task.await.unwrap();
}

#[tokio::test]
async fn turning_advertising_off_says_goodbye_and_stops_answering() {
    let wanted = advert("Den", [192, 168, 1, 20]);
    let h = start(Some(wanted.clone())).await;
    next(&h.group).await;
    next(&h.group).await;

    *h.wanted.lock().unwrap() = None;
    let goodbye = next(&h.group).await;
    assert!(is_goodbye(&goodbye), "{goodbye:?}");
    assert_eq!(goodbye.answers.len(), wanted.records().len());

    h.querier
        .send_to(&browse(false), h.responder)
        .await
        .unwrap();
    assert!(silent(&h.querier).await, "answered while off");
    assert!(silent(&h.group).await, "announced while off");

    // And back on: announced again.
    *h.wanted.lock().unwrap() = Some(wanted);
    assert!(!is_goodbye(&next(&h.group).await));

    h.stop.cancel();
    h.task.await.unwrap();
}

#[tokio::test]
async fn a_new_name_or_address_withdraws_the_old_records_and_announces_the_new() {
    let h = start(Some(advert("Den", [192, 168, 1, 20]))).await;
    next(&h.group).await;
    next(&h.group).await;

    *h.wanted.lock().unwrap() = Some(advert("Living room", [192, 168, 1, 20]));
    let goodbye = next(&h.group).await;
    assert!(is_goodbye(&goodbye));
    let gone: Vec<u16> = goodbye
        .answers
        .iter()
        .map(|r| r.data.record_type())
        .collect();
    assert_eq!(
        gone,
        [dns::TYPE_PTR, dns::TYPE_SRV, dns::TYPE_TXT],
        "only the records under the old instance name go"
    );
    let announced = next(&h.group).await;
    assert!(txt_of(&announced.answers).contains(&"name=Living room".to_string()));
    next(&h.group).await;

    *h.wanted.lock().unwrap() = Some(advert("Living room", [10, 0, 0, 7]));
    let goodbye = next(&h.group).await;
    assert!(is_goodbye(&goodbye));
    assert_eq!(
        goodbye.answers.iter().map(|r| &r.data).collect::<Vec<_>>(),
        [&Data::A(Ipv4Addr::new(192, 168, 1, 20))]
    );
    let announced = next(&h.group).await;
    assert!(
        announced
            .answers
            .iter()
            .any(|r| r.data == Data::A(Ipv4Addr::new(10, 0, 0, 7)))
    );

    h.stop.cancel();
    h.task.await.unwrap();
}

#[tokio::test]
async fn shutdown_withdraws_everything_and_ends() {
    let wanted = advert("Den", [192, 168, 1, 20]);
    let h = start(Some(wanted.clone())).await;
    next(&h.group).await;
    next(&h.group).await;

    h.stop.cancel();
    let goodbye = next(&h.group).await;
    assert!(is_goodbye(&goodbye));
    assert_eq!(goodbye.answers.len(), wanted.records().len());
    tokio::time::timeout(WAIT, h.task)
        .await
        .expect("the responder ends")
        .unwrap();
}

#[tokio::test]
async fn junk_responses_and_other_questions_get_no_answer() {
    let h = start(Some(advert("Den", [192, 168, 1, 20]))).await;
    next(&h.group).await;
    next(&h.group).await;

    let other = dns::encode_query(
        1,
        &[Question {
            name: Name::new(["_other", "_tcp", "local"]),
            record_type: dns::TYPE_PTR,
            unicast: false,
        }],
    );
    // A response that repeats our question, as a legacy answer does. Answering it would let two
    // responders answer each other forever.
    let mut response = browse(false);
    response[2] = 0x84;
    for packet in [vec![0xFF; 40], vec![], other, response] {
        h.querier.send_to(&packet, h.responder).await.unwrap();
    }
    assert!(silent(&h.querier).await);

    // Still alive afterwards.
    h.querier
        .send_to(&browse(false), h.responder)
        .await
        .unwrap();
    assert_eq!(next(&h.querier).await.id, 0x1234);

    h.stop.cancel();
    h.task.await.unwrap();
}

#[tokio::test]
async fn with_nothing_to_advertise_nothing_is_sent() {
    let h = start(None).await;
    h.querier
        .send_to(&browse(false), h.responder)
        .await
        .unwrap();
    assert!(silent(&h.querier).await);
    h.stop.cancel();
    h.task.await.unwrap();
    assert!(silent(&h.group).await, "no announcement and no goodbye");
}

/// Opens the real mDNS socket and finds this computer's address. It joins the multicast group on
/// the real network, so it's ignored by default. Run it with `cargo test -p mp-net -- --ignored`.
#[tokio::test]
#[ignore = "joins the real mDNS multicast group"]
async fn the_real_multicast_socket_opens() {
    let socket = mp_net::multicast_socket().unwrap();
    assert_eq!(socket.local_addr().unwrap().port(), 5353);
    assert!(mp_net::lan_ipv4().is_some(), "no local network address");
}
