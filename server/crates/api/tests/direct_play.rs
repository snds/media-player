//! SRV-076: the original file over a real socket, with real sign-ins. It needs no FFmpeg.
//!
//! What's measured here is loopback on this machine, on a sparse file. It's a floor on what the code costs,
//! and not the ticket's acceptance, which is about a 60 GB film on a real network and a real disk.

mod common;

use std::net::SocketAddr;
use std::time::{Duration, Instant};

use common::playback::{add_file, folder_of, library, store_row};
use common::{App, token};
use mp_api::Playback;
use mp_config::Layers;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpSocket, TcpStream};

const SOCKET_BUFFER: u32 = 32 * 1024;

struct Served {
    app: App,
    addr: SocketAddr,
    library: Value,
}

async fn serve(recheck: Duration) -> Served {
    let playback = Playback::without_ffmpeg().with_stream_recheck(recheck);
    let app = common::claimed_with(Layers::default(), playback).await;
    let socket = TcpSocket::new_v4().unwrap();
    socket.set_send_buffer_size(SOCKET_BUFFER).unwrap();
    socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let listener = socket.listen(16).unwrap();
    let addr = listener.local_addr().unwrap();
    let router = app.router.clone();
    tokio::spawn(async move {
        let _ = axum::serve(
            listener,
            router.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await;
    });
    let library = library(&app, "films").await;
    Served { app, addr, library }
}

/// Bytes that show where they came from, so a wrong range can't pass.
fn pattern(length: usize) -> Vec<u8> {
    (0..length)
        .map(|n| ((n % 251) as u8) ^ ((n >> 16) as u8))
        .collect()
}

struct Open {
    status: u16,
    head: String,
    socket: BufReader<TcpStream>,
}

async fn open(addr: SocketAddr, line: &str, bearer: Option<&str>, extra: &[&str]) -> Open {
    let socket = TcpSocket::new_v4().unwrap();
    socket.set_recv_buffer_size(SOCKET_BUFFER).unwrap();
    let mut stream = socket.connect(addr).await.unwrap();
    let mut request = format!("{line}\r\nHost: {addr}\r\nConnection: close\r\n");
    if let Some(bearer) = bearer {
        request.push_str(&format!("Authorization: Bearer {bearer}\r\n"));
    }
    for header in extra {
        request.push_str(&format!("{header}\r\n"));
    }
    request.push_str("\r\n");
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut socket = BufReader::with_capacity(4096, stream);
    let mut head = String::new();
    loop {
        let mut text = String::new();
        let read = socket.read_line(&mut text).await.unwrap();
        assert!(read > 0, "the response ended in its head: {head}");
        if text == "\r\n" {
            break;
        }
        head.push_str(&text);
    }
    let status = head.split_whitespace().nth(1).unwrap().parse().unwrap();
    Open {
        status,
        head,
        socket,
    }
}

impl Open {
    fn header(&self, name: &str) -> Option<String> {
        self.head.lines().find_map(|line| {
            let (key, value) = line.split_once(':')?;
            key.eq_ignore_ascii_case(name)
                .then(|| value.trim().to_owned())
        })
    }

    fn length(&self) -> usize {
        self.header("content-length").unwrap().parse().unwrap()
    }

    /// Every byte until the socket closes. `Connection: close` means that's the end of the answer.
    async fn rest(mut self) -> Vec<u8> {
        let mut bytes = Vec::new();
        let _ = self.socket.read_to_end(&mut bytes).await;
        bytes
    }

    /// The same, at no more than this many bytes a second.
    async fn rest_paced(mut self, per_second: f64) -> (Vec<u8>, Instant) {
        let started = tokio::time::Instant::now();
        let mut bytes = Vec::new();
        let mut chunk = vec![0; 16 * 1024];
        loop {
            match self.socket.read(&mut chunk).await {
                Ok(0) | Err(_) => return (bytes, Instant::now()),
                Ok(read) => bytes.extend_from_slice(&chunk[..read]),
            }
            let due = Duration::from_secs_f64(bytes.len() as f64 / per_second);
            tokio::time::sleep_until(started + due).await;
        }
    }
}

fn get_line(file: &str) -> String {
    format!("GET /media/files/{file} HTTP/1.1")
}

#[tokio::test]
async fn the_whole_file_comes_back_byte_identical_with_the_right_headers() {
    let served = serve(Duration::from_secs(30)).await;
    let (viewer, _) = served.app.user("viewer", "member").await;
    let bytes = pattern(3 * 1024 * 1024 + 17);
    let file = add_file(&served.app, &served.library, "SECRETTITLE.mkv", &bytes).await;
    let got = open(served.addr, &get_line(&file), Some(token(&viewer)), &[]).await;
    assert_eq!(got.status, 200);
    assert_eq!(got.length(), bytes.len());
    assert_eq!(got.header("accept-ranges").as_deref(), Some("bytes"));
    assert_eq!(got.header("cache-control").as_deref(), Some("no-store"));
    assert_eq!(
        got.header("content-type").as_deref(),
        Some("video/x-matroska")
    );
    assert_eq!(
        got.header("x-content-type-options").as_deref(),
        Some("nosniff")
    );
    assert_eq!(got.header("content-range"), None);
    assert_eq!(got.header("transfer-encoding"), None);
    assert!(got.header("etag").is_some());
    assert!(!got.head.contains("SECRETTITLE"), "{}", got.head);
    assert!(got.rest().await == bytes, "the bytes differ");
}

#[tokio::test]
async fn single_ranges_answer_exactly_those_bytes() {
    let served = serve(Duration::from_secs(30)).await;
    let (viewer, _) = served.app.user("viewer", "member").await;
    let length = 1024 * 1024 + 7;
    let bytes = pattern(length);
    let file = add_file(&served.app, &served.library, "film.mkv", &bytes).await;
    let line = get_line(&file);
    let last = length - 1;
    for (range, first, end) in [
        ("bytes=0-0", 0, 0),
        ("bytes=0-", 0, last),
        ("bytes=1-1", 1, 1),
        ("bytes=500000-500099", 500_000, 500_099),
        (&format!("bytes={last}-"), last, last),
        (&format!("bytes={last}-{last}"), last, last),
        (&format!("bytes=10-{}", length + 5000), 10, last),
        ("bytes=-1", last, last),
        ("bytes=-1000", length - 1000, last),
        (&format!("bytes=-{}", length + 5), 0, last),
    ] {
        let header = format!("Range: {range}");
        let got = open(served.addr, &line, Some(token(&viewer)), &[&header]).await;
        assert_eq!(got.status, 206, "{range}");
        assert_eq!(got.length(), end - first + 1, "{range}");
        assert_eq!(
            got.header("content-range"),
            Some(format!("bytes {first}-{end}/{length}")),
            "{range}"
        );
        assert_eq!(
            got.header("accept-ranges").as_deref(),
            Some("bytes"),
            "{range}"
        );
        assert!(
            got.rest().await == bytes[first..=end],
            "{range}: wrong bytes"
        );
    }
}

#[tokio::test]
async fn ranges_that_cant_be_answered_are_416_and_say_the_length() {
    let served = serve(Duration::from_secs(30)).await;
    let (viewer, _) = served.app.user("viewer", "member").await;
    let bytes = pattern(1000);
    let file = add_file(&served.app, &served.library, "film.mkv", &bytes).await;
    let line = get_line(&file);
    let head_line = format!("HEAD /media/files/{file} HTTP/1.1");
    for start in [&line, &head_line] {
        for range in [
            "bytes=1000-",
            "bytes=1000-2000",
            "bytes=5000-",
            "bytes=-0",
            "bytes=5-2",
            "bytes=0-1,5-6",
            "bytes=0-0,-1",
            "bytes=abc",
            "bytes=",
        ] {
            let header = format!("Range: {range}");
            let got = open(served.addr, start, Some(token(&viewer)), &[&header]).await;
            assert_eq!(got.status, 416, "{start} {range}");
            assert_eq!(
                got.header("content-range").as_deref(),
                Some("bytes */1000"),
                "{range}"
            );
            assert_eq!(
                got.header("accept-ranges").as_deref(),
                Some("bytes"),
                "{range}"
            );
            assert!(got.rest().await.is_empty(), "{range}");
        }
    }
    // A unit that isn't ours is ignored, as HTTP says.
    let got = open(
        served.addr,
        &line,
        Some(token(&viewer)),
        &["Range: seconds=1-2"],
    )
    .await;
    assert_eq!(got.status, 200);
    assert!(got.rest().await == bytes);
}

#[tokio::test]
async fn an_empty_file_has_no_body_and_no_ranges() {
    let served = serve(Duration::from_secs(30)).await;
    let (viewer, _) = served.app.user("viewer", "member").await;
    let file = add_file(&served.app, &served.library, "empty.mkv", b"").await;
    let got = open(served.addr, &get_line(&file), Some(token(&viewer)), &[]).await;
    assert_eq!(got.status, 200);
    assert_eq!(got.length(), 0);
    assert!(got.rest().await.is_empty());
    let got = open(
        served.addr,
        &get_line(&file),
        Some(token(&viewer)),
        &["Range: bytes=0-"],
    )
    .await;
    assert_eq!(got.status, 416);
    assert_eq!(got.header("content-range").as_deref(), Some("bytes */0"));
}

#[tokio::test]
async fn head_has_the_headers_and_no_body() {
    let served = serve(Duration::from_secs(30)).await;
    let (viewer, _) = served.app.user("viewer", "member").await;
    let bytes = pattern(5000);
    let file = add_file(&served.app, &served.library, "film.mkv", &bytes).await;
    let head_line = format!("HEAD /media/files/{file} HTTP/1.1");
    let whole = open(served.addr, &head_line, Some(token(&viewer)), &[]).await;
    assert_eq!(whole.status, 200);
    assert_eq!(whole.length(), 5000);
    assert_eq!(whole.header("accept-ranges").as_deref(), Some("bytes"));
    assert_eq!(whole.header("cache-control").as_deref(), Some("no-store"));
    let got_etag = whole.header("etag");
    assert!(whole.rest().await.is_empty());
    let part = open(
        served.addr,
        &head_line,
        Some(token(&viewer)),
        &["Range: bytes=10-19"],
    )
    .await;
    assert_eq!(part.status, 206);
    assert_eq!(part.length(), 10);
    assert_eq!(
        part.header("content-range").as_deref(),
        Some("bytes 10-19/5000")
    );
    assert_eq!(part.header("etag"), got_etag);
    assert!(part.rest().await.is_empty());
    // Sign-in comes first on HEAD too.
    assert_eq!(open(served.addr, &head_line, None, &[]).await.status, 401);
}

/// `If-Range` with this file's tag lets the range through. Anything else can't be sure the two are the same
/// bytes, so it gets the whole file.
#[tokio::test]
async fn if_range_only_lets_the_same_file_through() {
    let served = serve(Duration::from_secs(30)).await;
    let (viewer, _) = served.app.user("viewer", "member").await;
    let bytes = pattern(5000);
    let file = add_file(&served.app, &served.library, "film.mkv", &bytes).await;
    let line = get_line(&file);
    let first = open(served.addr, &line, Some(token(&viewer)), &[]).await;
    let etag = first.header("etag").unwrap();
    let matching = format!("If-Range: {etag}");
    let got = open(
        served.addr,
        &line,
        Some(token(&viewer)),
        &["Range: bytes=10-19", &matching],
    )
    .await;
    assert_eq!(got.status, 206);
    for other in [
        "If-Range: \"other\"",
        "If-Range: Wed, 21 Oct 2015 07:28:00 GMT",
    ] {
        let got = open(
            served.addr,
            &line,
            Some(token(&viewer)),
            &["Range: bytes=10-19", other],
        )
        .await;
        assert_eq!(got.status, 200, "{other}");
        assert_eq!(got.length(), 5000, "{other}");
    }
}

/// A file that isn't what the scan found, or isn't there. Each has to be a refusal, and not a wrong film.
#[tokio::test]
async fn a_file_that_changed_or_went_isnt_served_as_if_it_hadnt() {
    let served = serve(Duration::from_secs(30)).await;
    let (viewer, _) = served.app.user("viewer", "member").await;
    let bytes = pattern(5000);
    let file = add_file(&served.app, &served.library, "film.mkv", &bytes).await;
    let path = folder_of(&served.library).join("film.mkv");
    let line = get_line(&file);
    assert_eq!(
        open(served.addr, &line, Some(token(&viewer)), &[])
            .await
            .status,
        200
    );

    std::fs::write(&path, b"a different film").unwrap();
    let got = open(served.addr, &line, Some(token(&viewer)), &[]).await;
    assert_eq!(got.status, 409);
    assert_eq!(got.header("content-length").as_deref(), Some("0"));

    // A scan sees it, and it's fine again, as the new file.
    store_row(&served.app, &served.library, "film.mkv", "matroska,webm").await;
    let got = open(served.addr, &line, Some(token(&viewer)), &[]).await;
    assert_eq!(got.status, 200);
    assert_eq!(got.rest().await, b"a different film");

    std::fs::remove_file(&path).unwrap();
    assert_eq!(
        open(served.addr, &line, Some(token(&viewer)), &[])
            .await
            .status,
        404
    );
}

/// A file cut short while it's being sent must end as an incomplete response. It can't end looking whole,
/// and it can't be padded out. A file changed in place is the same.
#[tokio::test]
async fn a_file_that_shrinks_partway_cuts_the_connection() {
    let served = serve(Duration::from_secs(30)).await;
    let (viewer, _) = served.app.user("viewer", "member").await;
    let length = 32 * 1024 * 1024;
    let bytes = pattern(length);
    let file = add_file(&served.app, &served.library, "film.mkv", &bytes).await;
    let path = folder_of(&served.library).join("film.mkv");
    let got = open(served.addr, &get_line(&file), Some(token(&viewer)), &[]).await;
    assert_eq!(got.status, 200);
    assert_eq!(got.length(), length);
    let reading = tokio::spawn(got.rest_paced(length as f64 / 3.0));
    tokio::time::sleep(Duration::from_millis(300)).await;
    let handle = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
    handle.set_len(1024).unwrap();
    let (body, _) = tokio::time::timeout(Duration::from_secs(20), reading)
        .await
        .expect("it was never cut")
        .unwrap();
    assert!(body.len() < length, "it ended looking whole");
    let matching = body.iter().zip(&bytes).take_while(|(a, b)| a == b).count();
    assert_eq!(
        matching,
        body.len(),
        "what came wasn't the file's own bytes"
    );
}

/// Being signed out cuts a transfer, like a running stream. The twin below shows nothing else does.
#[tokio::test]
async fn revoking_the_device_cuts_a_transfer_mid_file() {
    let check_every = Duration::from_millis(200);
    let served = serve(check_every).await;
    let (viewer, _) = served.app.user("viewer", "member").await;
    let length = 64 * 1024 * 1024;
    let file = add_file(&served.app, &served.library, "film.mkv", &pattern(length)).await;
    let got = open(served.addr, &get_line(&file), Some(token(&viewer)), &[]).await;
    assert_eq!(got.status, 200);
    let reading = tokio::spawn(got.rest_paced(length as f64 / 6.0));
    tokio::time::sleep(check_every * 2).await;
    let revoked_at = Instant::now();
    let uri = format!(
        "/api/v1/devices/{}/revoke",
        viewer["device_id"].as_str().unwrap()
    );
    let (status, _, _) = served.app.call("POST", &uri, None, true).await;
    assert_eq!(status, 204);
    let (body, ended) = tokio::time::timeout(Duration::from_secs(20), reading)
        .await
        .expect("it was never cut")
        .unwrap();
    assert!(body.len() < length, "it ended whole, {} bytes", body.len());
    assert!(!body.is_empty());
    let took = ended.duration_since(revoked_at);
    assert!(took < check_every + Duration::from_secs(3), "{took:?}");
    eprintln!(
        "  revoked: cut {} ms later, after {} bytes",
        took.as_millis(),
        body.len()
    );
}

#[tokio::test]
async fn someone_elses_sign_out_leaves_a_transfer_alone() {
    let check_every = Duration::from_millis(100);
    let served = serve(check_every).await;
    let (viewer, _) = served.app.user("viewer", "member").await;
    let other_device = served.app.sign_in("viewer").await;
    let (other_user, _) = served.app.user("other", "member").await;
    let length = 16 * 1024 * 1024;
    let bytes = pattern(length);
    let file = add_file(&served.app, &served.library, "film.mkv", &bytes).await;
    let got = open(served.addr, &get_line(&file), Some(token(&viewer)), &[]).await;
    assert_eq!(got.status, 200);
    let reading = tokio::spawn(got.rest_paced(length as f64 / 1.5));
    tokio::time::sleep(check_every * 2).await;
    for tokens in [&other_device, &other_user] {
        let uri = format!(
            "/api/v1/devices/{}/revoke",
            tokens["device_id"].as_str().unwrap()
        );
        let (status, _, _) = served.app.call("POST", &uri, None, true).await;
        assert_eq!(status, 204);
    }
    let (body, _) = reading.await.unwrap();
    assert!(body == bytes, "{} of {length} bytes", body.len());
}

#[tokio::test]
async fn a_token_in_the_url_counts_for_nothing_and_no_token_gets_a_problem_document() {
    let served = serve(Duration::from_secs(30)).await;
    let (viewer, _) = served.app.user("viewer", "member").await;
    let file = add_file(&served.app, &served.library, "film.mkv", b"bytes").await;
    let uri = format!("/media/files/{file}?access_token={}", token(&viewer));
    let (status, _, body) = served.app.send("GET", &uri, None, None).await;
    assert_eq!(status, 401);
    assert_eq!(body["code"], "AUTH.TOKEN_INVALID");
}

/// A big file costs no more than a small one. If the whole file were read into memory, or read up to
/// the range asked for, a 60 GiB one would never answer in time. The file is sparse, so this measures the
/// code and not a disk. It says nothing about SRV-076's 500 ms on a real network with a real 60 GB film.
#[cfg(unix)]
#[tokio::test]
async fn a_60_gib_file_answers_a_range_without_reading_the_rest() {
    let served = serve(Duration::from_secs(30)).await;
    let (viewer, _) = served.app.user("viewer", "member").await;
    let path = folder_of(&served.library).join("big.mkv");
    let length: u64 = 60 * 1024 * 1024 * 1024;
    let handle = std::fs::File::create(&path).unwrap();
    handle.set_len(length).unwrap();
    drop(handle);
    let file = store_row(&served.app, &served.library, "big.mkv", "matroska,webm").await;
    let line = get_line(&file);
    let mut slowest = Duration::ZERO;
    for fraction in [0u64, 1, 9, 3, 7, 5, 2, 8, 4, 6] {
        let first = length / 10 * fraction;
        let header = format!("Range: bytes={first}-{}", first + 1024 * 1024 - 1);
        let started = Instant::now();
        let got = open(served.addr, &line, Some(token(&viewer)), &[&header]).await;
        assert_eq!(got.status, 206);
        let body = got.rest().await;
        let took = started.elapsed();
        slowest = slowest.max(took);
        assert_eq!(body.len(), 1024 * 1024);
        assert!(body.iter().all(|b| *b == 0));
    }
    eprintln!(
        "  1 MiB at ten offsets in a sparse 60 GiB file, on loopback, slowest: {} ms",
        slowest.as_millis()
    );
    assert!(slowest < Duration::from_secs(5), "{slowest:?}");

    // The whole file starts as fast, and stopping after a little reads no more of it.
    let started = Instant::now();
    let mut whole = open(served.addr, &line, Some(token(&viewer)), &[]).await;
    assert_eq!(whole.status, 200);
    assert_eq!(whole.length() as u64, length);
    let mut chunk = vec![0; 1024 * 1024];
    whole.socket.read_exact(&mut chunk).await.unwrap();
    assert!(started.elapsed() < Duration::from_secs(5));
    drop(whole);
}
