//! SRV-290: a direct read is a read of a session. It counts against the profile's streams because the
//! session does, it ends when the session ends, and downloading the whole file needs the download right.
//! None needs FFmpeg. The cuts are checked over a real socket.

mod common;

use std::net::SocketAddr;
use std::time::{Duration, Instant};

use axum::http::{StatusCode, header};
use common::playback::{FakeProbe, add_file, hdr10_tv, library, sdr_h264_mkv, start_body};
use common::{App, assert_problem, token};
use mp_api::Playback;
use mp_api::connection::{Listener, OpenConnections, Peer};
use mp_config::Layers;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpSocket, TcpStream};
use tokio_util::sync::CancellationToken;

struct Served {
    app: App,
    addr: SocketAddr,
    library: Value,
    /// How many connections the server has open.
    open: OpenConnections,
    /// Starts the server's shutdown, as `mp-server` does it: stop taking requests, then `stop_all`.
    shut_down: CancellationToken,
    /// Ends when the server has stopped.
    stopped: tokio::task::JoinHandle<()>,
}

/// A server with no FFmpeg that plays `film.mkv` directly, over a real socket, served as `mp-server`
/// serves, so a cut read closes its connection (SRV-287).
async fn serve() -> Served {
    serve_checking(Duration::from_secs(30)).await
}

/// The same, checking a running read's device every `recheck`.
async fn serve_checking(recheck: Duration) -> Served {
    let probe = FakeProbe::new([("film.mkv".to_owned(), sdr_h264_mkv())]);
    let playback = Playback::without_ffmpeg()
        .with_probe(probe)
        .with_stream_recheck(recheck);
    let app = common::claimed_with(Layers::default(), playback).await;
    let socket = TcpSocket::new_v4().unwrap();
    socket.set_send_buffer_size(32 * 1024).unwrap();
    socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let listener = Listener::new(socket.listen(16).unwrap());
    let addr = axum::serve::Listener::local_addr(&listener).unwrap();
    let open = listener.open_connections();
    let router = app.router.clone();
    let shut_down = CancellationToken::new();
    let stopping = shut_down.clone();
    let playback = app.playback.clone();
    let stopped = tokio::spawn(async move {
        let _ = axum::serve(
            listener,
            router.into_make_service_with_connect_info::<Peer>(),
        )
        .with_graceful_shutdown(async move {
            stopping.cancelled().await;
            playback.stop_all().await;
        })
        .await;
    });
    let library = library(&app, "films").await;
    Served {
        app,
        addr,
        library,
        open,
        shut_down,
        stopped,
    }
}

/// Waits until the server has no connection open, for no longer than `limit`. Comes back with how long
/// it took.
async fn all_closed(open: &OpenConnections, limit: Duration, what: &str) -> Duration {
    let from = Instant::now();
    while open.count() > 0 {
        assert!(
            from.elapsed() < limit,
            "{what}: {} connections still open after {} ms",
            open.count(),
            limit.as_millis()
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    from.elapsed()
}

/// Every byte left on a socket, until it closes. Comes back with how many, or panics if it doesn't close
/// within ten seconds.
async fn drain(mut socket: BufReader<TcpStream>) -> usize {
    let mut read = 0;
    let mut chunk = vec![0; 64 * 1024];
    let ending = async {
        loop {
            match socket.read(&mut chunk).await {
                Ok(0) | Err(_) => return,
                Ok(n) => read += n,
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(10), ending)
        .await
        .expect("the socket never closed");
    read
}

/// Bytes that show where they came from, so a wrong range can't pass.
fn pattern(length: usize) -> Vec<u8> {
    (0..length)
        .map(|n| ((n % 251) as u8) ^ ((n >> 16) as u8))
        .collect()
}

/// Starts direct play of `file` for whoever holds `tokens`, and comes back with the answer.
async fn start(app: &App, tokens: &Value, file: &str) -> Value {
    let (status, _, answer) = app
        .start_session(token(tokens), start_body(file, &hdr10_tv()))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{answer}");
    assert_eq!(answer["mode"], "direct_play", "{answer}");
    answer
}

fn play_of(answer: &Value) -> String {
    answer["urls"]["play"].as_str().unwrap().to_owned()
}

/// Sends a `GET` and reads the head. Comes back with the status and the socket.
async fn open(addr: SocketAddr, uri: &str, bearer: &str) -> (u16, BufReader<TcpStream>) {
    let socket = TcpSocket::new_v4().unwrap();
    socket.set_recv_buffer_size(32 * 1024).unwrap();
    let mut stream = socket.connect(addr).await.unwrap();
    let request = format!(
        "GET {uri} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nAuthorization: Bearer {bearer}\r\n\r\n"
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut socket = BufReader::with_capacity(4096, stream);
    let mut head = String::new();
    loop {
        let mut line = String::new();
        assert!(socket.read_line(&mut line).await.unwrap() > 0, "{head}");
        if line == "\r\n" {
            break;
        }
        head.push_str(&line);
    }
    (
        head.split_whitespace().nth(1).unwrap().parse().unwrap(),
        socket,
    )
}

/// Every byte until the socket closes, at no more than this many a second.
async fn read_paced(mut socket: BufReader<TcpStream>, per_second: f64) -> (usize, Instant) {
    let started = tokio::time::Instant::now();
    let mut read_so_far = 0;
    let mut chunk = vec![0; 16 * 1024];
    loop {
        match socket.read(&mut chunk).await {
            Ok(0) | Err(_) => return (read_so_far, Instant::now()),
            Ok(read) => read_so_far += read,
        }
        let due = Duration::from_secs_f64(read_so_far as f64 / per_second);
        tokio::time::sleep_until(started + due).await;
    }
}

/// What a read that isn't allowed gets: a plain 404, as for a session that doesn't exist.
async fn looks_missing(app: &App, uri: &str, bearer: &str, who: &str) {
    for method in ["GET", "HEAD"] {
        let (status, headers, body) = app.send(method, uri, None, Some(bearer)).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{who} {method}: {body}");
        assert_eq!(body, Value::Null, "{who} {method}: a plain status");
        assert_eq!(headers.get(header::ETAG), None, "{who} {method}");
    }
}

#[tokio::test]
async fn a_direct_read_is_only_through_its_own_session_and_seeks_stay_in_it() {
    let served = serve().await;
    let app = &served.app;
    let bytes = pattern(1024 * 1024 + 7);
    let file = add_file(app, &served.library, "film.mkv", &bytes).await;
    let (viewer, _) = app.user("viewer", "member").await;
    let answer = start(app, &viewer, &file).await;
    let play = play_of(&answer);
    let session = answer["session_id"].as_str().unwrap();
    assert_eq!(play, format!("/media/sessions/{session}/file"));

    // Seeks are range requests on the one session, and none of them starts another.
    for (first, last) in [
        (0usize, 99usize),
        (500_000, 500_999),
        (1_048_000, 1_048_582),
        (10, 10),
    ] {
        let mut request = App::build("GET", &play, None, Some(token(&viewer)), None);
        request.headers_mut().insert(
            header::RANGE,
            format!("bytes={first}-{last}").parse().unwrap(),
        );
        let response = tower::ServiceExt::oneshot(app.router.clone(), request)
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
        let got = axum::body::to_bytes(response.into_body(), 4 << 20)
            .await
            .unwrap();
        assert!(got[..] == bytes[first..=last], "{first}-{last}");
    }
    let (status, headers, _) = app.send("HEAD", &play, None, Some(token(&viewer))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::ACCEPT_RANGES], "bytes");
    assert_eq!(app.playback.session_count(), 1);

    // No session, someone else's, or one that has stopped: nothing to read.
    let (stranger, _) = app.user("stranger", "member").await;
    looks_missing(app, &play, token(&stranger), "another account").await;
    let made_up = "/media/sessions/01J9ZZZZZZZZZZZZZZZZZZZZZZ/file";
    looks_missing(app, made_up, token(&viewer), "a made-up session").await;
    let stop = answer["urls"]["stop"].as_str().unwrap();
    let (status, _, _) = app.send("DELETE", stop, None, Some(token(&viewer))).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    looks_missing(app, &play, token(&viewer), "a stopped session").await;
    assert_eq!(app.playback.session_count(), 0);
}

/// The stream limit holds for direct play, because there's no way to read without a session, and a
/// session is only started inside the limit.
#[tokio::test]
async fn a_profile_at_its_stream_limit_gets_no_second_read() {
    let served = serve().await;
    let app = &served.app;
    let file = add_file(app, &served.library, "film.mkv", &pattern(4096)).await;
    let (viewer, profile) = app.user("viewer", "member").await;
    app.set_max_streams(profile["id"].as_str().unwrap(), 1)
        .await;
    let phone = app.sign_in("viewer").await;
    let answer = start(app, &viewer, &file).await;
    let (status, _, body) = app
        .start_session(token(&phone), start_body(&file, &hdr10_tv()))
        .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{body}");
    assert_eq!(body["code"], "PLAYBACK.TOO_MANY_STREAMS");
    // The phone is the same profile, so it may read the one session there is, and that's still one.
    let (status, _, _) = app
        .send("GET", &play_of(&answer), None, Some(token(&phone)))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(app.playback.session_count(), 1);
}

/// `can_download` decides the download, from the role's default or the profile's own setting. Playing
/// doesn't need it.
#[tokio::test]
async fn only_a_profile_allowed_to_download_can_download() {
    let served = serve().await;
    let app = &served.app;
    let bytes = pattern(70_000);
    let file = add_file(app, &served.library, "film.mkv", &bytes).await;
    let download = format!("/media/files/{file}");

    // A member may by default, and a download isn't a stream.
    let (member, member_profile) = app.user("member", "member").await;
    let (status, _, _) = app.send("GET", &download, None, Some(token(&member))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(app.playback.session_count(), 0);

    // The same member with the right taken away plays but can't download.
    sqlx::query("UPDATE profiles SET can_download = 0 WHERE id = $1")
        .bind(member_profile["id"].as_str().unwrap())
        .execute(app.db.pool())
        .await
        .unwrap();
    for method in ["GET", "HEAD"] {
        let (status, headers, body) = app
            .send(method, &download, None, Some(token(&member)))
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method}");
        if method == "GET" {
            assert_problem(&headers, &body, status, "AUTH.FORBIDDEN");
        }
        assert_eq!(
            headers.get(header::ETAG),
            None,
            "{method}: nothing about the file"
        );
    }
    let answer = start(app, &member, &file).await;
    let request = App::build("GET", &play_of(&answer), None, Some(token(&member)), None);
    let response = tower::ServiceExt::oneshot(app.router.clone(), request)
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let got = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap();
    assert!(got[..] == bytes[..]);

    // A guest has no right by default, once it can reach the library at all.
    let (guest, guest_profile) = app.user("guest", "guest").await;
    let (status, _, _) = app.send("GET", &download, None, Some(token(&guest))).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "no library yet, so no file");
    app.grant(
        guest_profile["id"].as_str().unwrap(),
        &[served.library["id"].as_str().unwrap()],
    )
    .await;
    let (status, _, body) = app.send("GET", &download, None, Some(token(&guest))).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    // Given it by name, it may.
    sqlx::query("UPDATE profiles SET can_download = 1 WHERE id = $1")
        .bind(guest_profile["id"].as_str().unwrap())
        .execute(app.db.pool())
        .await
        .unwrap();
    let (status, _, _) = app.send("GET", &download, None, Some(token(&guest))).await;
    assert_eq!(status, StatusCode::OK);
}

/// A device's new start cuts the read of its old one, and stopping a session cuts its read, each well
/// before the film could have been sent.
#[tokio::test]
async fn a_new_start_or_a_stop_cuts_the_old_read_mid_file() {
    let served = serve().await;
    let app = &served.app;
    let length = 64 * 1024 * 1024;
    let file = add_file(app, &served.library, "film.mkv", &pattern(length)).await;
    let (viewer, _) = app.user("viewer", "member").await;

    for how in ["a new start on the same device", "stopping it"] {
        let answer = start(app, &viewer, &file).await;
        let play = play_of(&answer);
        let (status, socket) = open(served.addr, &play, token(&viewer)).await;
        assert_eq!(status, 200, "{how}");
        // Six seconds for the whole film, at this pace.
        let reading = tokio::spawn(read_paced(socket, length as f64 / 6.0));
        tokio::time::sleep(Duration::from_millis(300)).await;
        let ended_at = Instant::now();
        let next = if how == "stopping it" {
            let stop = answer["urls"]["stop"].as_str().unwrap();
            let (status, _, _) = app.send("DELETE", stop, None, Some(token(&viewer))).await;
            assert_eq!(status, StatusCode::NO_CONTENT);
            None
        } else {
            Some(start(app, &viewer, &file).await)
        };
        let (read, ended) = tokio::time::timeout(Duration::from_secs(20), reading)
            .await
            .expect("it was never cut")
            .unwrap();
        assert!(read < length, "{how}: it ended whole, {read} bytes");
        let took = ended.duration_since(ended_at);
        assert!(took < Duration::from_secs(3), "{how}: {took:?}");
        eprintln!(
            "  {how}: cut {} ms later, after {read} bytes",
            took.as_millis()
        );
        // The old session's file is gone, and the new one's plays.
        looks_missing(app, &play, token(&viewer), how).await;
        if let Some(next) = next {
            let (status, _, _) = app
                .send("HEAD", &play_of(&next), None, Some(token(&viewer)))
                .await;
            assert_eq!(status, StatusCode::OK, "{how}");
            app.playback.stop_all().await;
        }
    }
}

/// A session that isn't direct play has no file to read, even for its owner.
#[tokio::test]
async fn a_session_that_isnt_direct_play_has_no_file() {
    let fixture = common::playback_with_no_ffmpeg();
    let app = common::claimed_with(Layers::default(), fixture.playback).await;
    let (viewer, _) = app.user("viewer", "member").await;
    let session = common::matroska_session(&app, fixture.folder.path()).await;
    app.playback
        .register_session(&session, &app.principal(&viewer).await)
        .unwrap();
    let status_uri = format!("/media/sessions/{session}/stream/status");
    let (status, _, _) = app
        .send("GET", &status_uri, None, Some(token(&viewer)))
        .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "the owner reaches the session itself"
    );
    let file = format!("/media/sessions/{session}/file");
    looks_missing(&app, &file, token(&viewer), "a Matroska session").await;
    app.playback.stop_all().await;
}

/// Another device's new start, even on the same profile, leaves this device's read alone.
#[tokio::test]
async fn another_devices_start_leaves_a_read_alone() {
    let served = serve().await;
    let app = &served.app;
    let length = 8 * 1024 * 1024;
    let bytes = pattern(length);
    let file = add_file(app, &served.library, "film.mkv", &bytes).await;
    let (viewer, _) = app.user("viewer", "member").await;
    let phone = app.sign_in("viewer").await;
    let answer = start(app, &viewer, &file).await;
    let (status, socket) = open(served.addr, &play_of(&answer), token(&viewer)).await;
    assert_eq!(status, 200);
    let reading = tokio::spawn(read_paced(socket, length as f64 / 1.0));
    tokio::time::sleep(Duration::from_millis(200)).await;
    start(app, &phone, &file).await;
    let (read, _) = reading.await.unwrap();
    // The head was already read, so what's left is the body, whole.
    assert_eq!(read, length);
}

/// SRV-287. A client that has stopped reading fills its socket, and hyper doesn't look at a body while
/// the socket is full, so a cut used to wait for it to read again. Now each cut closes the connection
/// at once, while the client still isn't reading: a stop, a new start on the device, and a sign-out
/// within its check's time. What the client finds when it does read is what the socket held, and no
/// more.
#[tokio::test]
async fn a_cut_read_closes_its_connection_even_when_the_client_isnt_reading() {
    let check_every = Duration::from_millis(500);
    let served = serve_checking(check_every).await;
    let app = &served.app;
    let length = 64 * 1024 * 1024;
    let file = add_file(app, &served.library, "film.mkv", &pattern(length)).await;

    for (n, how) in [
        "stopping it",
        "a new start on the same device",
        "signing out",
    ]
    .into_iter()
    .enumerate()
    {
        let (viewer, _) = app.user(&format!("viewer{n}"), "member").await;
        let answer = start(app, &viewer, &file).await;
        let (status, socket) = open(served.addr, &play_of(&answer), token(&viewer)).await;
        assert_eq!(status, 200, "{how}");
        // Long enough for everything between the file and the client to fill up.
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(served.open.count(), 1, "{how}");
        let limit = match how {
            "stopping it" => {
                let stop = answer["urls"]["stop"].as_str().unwrap();
                let (status, _, _) = app.send("DELETE", stop, None, Some(token(&viewer))).await;
                assert_eq!(status, StatusCode::NO_CONTENT);
                Duration::from_secs(2)
            }
            "a new start on the same device" => {
                start(app, &viewer, &file).await;
                Duration::from_secs(2)
            }
            _ => {
                let device = viewer["device_id"].as_str().unwrap();
                let uri = format!("/api/v1/devices/{device}/revoke");
                let (status, _, body) = app.call("POST", &uri, None, true).await;
                assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
                check_every + Duration::from_secs(2)
            }
        };
        let took = all_closed(&served.open, limit, how).await;
        let read = drain(socket).await;
        assert!(
            read < length / 4,
            "{how}: {read} bytes got out after the cut"
        );
        eprintln!(
            "  {how}: closed {} ms later, unread; {read} bytes were left in the socket",
            took.as_millis()
        );
        app.playback.stop_all().await;
    }
}

/// The control for the test above: a client that stops reading and isn't cut keeps its connection,
/// and gets the rest of the file when it reads again.
#[tokio::test]
async fn a_client_that_pauses_keeps_its_connection_and_the_whole_file() {
    let served = serve_checking(Duration::from_millis(200)).await;
    let app = &served.app;
    let length = 16 * 1024 * 1024;
    let file = add_file(app, &served.library, "film.mkv", &pattern(length)).await;
    let (viewer, _) = app.user("viewer", "member").await;
    let answer = start(app, &viewer, &file).await;
    let (status, socket) = open(served.addr, &play_of(&answer), token(&viewer)).await;
    assert_eq!(status, 200);
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(
        served.open.count(),
        1,
        "a paused client lost its connection"
    );
    assert_eq!(drain(socket).await, length);
}

/// Shutting down (`stop_all`) cuts a read that's going, and a download whose client has stopped reading,
/// and closes both connections, so the server stops at once instead of waiting out its grace time.
#[tokio::test]
async fn stopping_everything_cuts_reads_and_downloads_and_the_server_stops_at_once() {
    let served = serve().await;
    let app = &served.app;
    let length = 64 * 1024 * 1024;
    let file = add_file(app, &served.library, "film.mkv", &pattern(length)).await;
    let (viewer, _) = app.user("viewer", "member").await;
    let (saver, _) = app.user("saver", "member").await;

    let answer = start(app, &viewer, &file).await;
    let (status, socket) = open(served.addr, &play_of(&answer), token(&viewer)).await;
    assert_eq!(status, 200);
    // Six seconds for the whole film, at this pace.
    let reading = tokio::spawn(read_paced(socket, length as f64 / 6.0));
    let download_uri = format!("/media/files/{file}");
    let (status, download) = open(served.addr, &download_uri, token(&saver)).await;
    assert_eq!(status, 200);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(served.open.count(), 2);

    let stopping_at = Instant::now();
    served.shut_down.cancel();
    tokio::time::timeout(Duration::from_secs(3), served.stopped)
        .await
        .expect("the server didn't stop")
        .unwrap();
    let took = stopping_at.elapsed();
    assert_eq!(served.open.count(), 0);
    let (read, _) = tokio::time::timeout(Duration::from_secs(3), reading)
        .await
        .expect("the read was never cut")
        .unwrap();
    assert!(read < length, "the read ended whole");
    let saved = drain(download).await;
    assert!(saved < length / 4, "{saved} bytes of the download got out");
    eprintln!(
        "  stopped {} ms later; the read got {read} bytes and the download {saved}",
        took.as_millis()
    );
}
