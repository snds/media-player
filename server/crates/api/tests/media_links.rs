//! SRV-223: signed media links, for a player that can't send a header. Each test plays the attack or the
//! receiver through the real router. None needs FFmpeg: a Matroska session answers its status with nothing
//! running, and a direct-play session's file needs none. `playback_ffmpeg.rs` follows a signed HLS session down to
//! real segments, and `media_logs.rs` checks that a link never reaches the log.

mod common;

use std::net::SocketAddr;
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use common::playback::{FakeProbe, add_file, hdr10_tv, library, sdr_h264_mkv, start_body};
use common::{App, assert_problem, token};
use mp_api::Playback;
use mp_auth::{MEDIA_LINK_LIFE_MS, MediaTarget};
use mp_config::Layers;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpSocket, TcpStream};
use tower::ServiceExt;

const MINUTE_MS: i64 = 60_000;

/// The status and bytes of a request with no `Authorization` header, as a receiver sends it.
async fn bare(app: &App, method: &str, uri: &str) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::HOST, "127.0.0.1:8096")
        .body(Body::empty())
        .unwrap();
    let response = app.router.clone().oneshot(request).await.unwrap();
    let (status, headers) = (response.status(), response.headers().clone());
    let bytes = axum::body::to_bytes(response.into_body(), 64 * 1024 * 1024)
        .await
        .unwrap();
    (status, headers, bytes.to_vec())
}

async fn bare_json(app: &App, uri: &str) -> (StatusCode, axum::http::HeaderMap, Value) {
    let (status, headers, bytes) = bare(app, "GET", uri).await;
    (
        status,
        headers,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

fn link_for(app: &App, target: MediaTarget, id: &str, tokens: &Value, life_ms: i64) -> String {
    let now = mp_db::now_ms();
    app.auth
        .media_links()
        .sign(
            target,
            id,
            tokens["device_id"].as_str().unwrap(),
            now + life_ms,
            now,
        )
        .unwrap()
}

fn status_uri(session: &str, link: &str) -> String {
    format!("/media/sessions/{session}/stream/status?sig={link}")
}

async fn revoke(app: &App, tokens: &Value) {
    let uri = format!(
        "/api/v1/devices/{}/revoke",
        tokens["device_id"].as_str().unwrap()
    );
    let (status, _, body) = app.call("POST", &uri, None, true).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
}

/// A session with no FFmpeg running, owned by whoever holds `tokens`.
async fn owned_session(app: &App, folder: &std::path::Path, tokens: &Value) -> String {
    let session = common::matroska_session(app, folder).await;
    app.playback
        .register_session(&session, &app.principal(tokens).await)
        .unwrap();
    session
}

#[tokio::test]
async fn a_direct_play_start_gives_a_signed_link_that_plays_with_no_header() {
    let probe = FakeProbe::new([("film.mkv".to_owned(), sdr_h264_mkv())]);
    let playback = Playback::without_ffmpeg().with_probe(probe);
    let app = common::claimed_with(Layers::default(), playback).await;
    let films = library(&app, "films").await;
    let bytes: Vec<u8> = (0..200_000u32).map(|n| (n % 251) as u8).collect();
    let file = add_file(&app, &films, "film.mkv", &bytes).await;
    let (viewer, profile) = app.user("viewer", "member").await;

    let before = mp_db::now_ms();
    let (status, _, answer) = app
        .start_session(token(&viewer), start_body(&file, &hdr10_tv()))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{answer}");
    let urls = &answer["urls"];
    assert_eq!(urls["kind"], "file");
    let session = answer["session_id"].as_str().unwrap();
    let play = urls["play"].as_str().unwrap();
    assert_eq!(play, format!("/media/sessions/{session}/file"));
    let signed = urls["signed_play"].as_str().unwrap();
    assert!(signed.starts_with(&format!("{play}?sig=mps_")), "{signed}");
    assert!(!signed.contains(token(&viewer)), "a bearer token in a URL");
    assert_eq!(urls.get("signed_stream_status"), None);
    let until = urls["signed_until_ms"].as_i64().unwrap();
    assert!(
        (before + MEDIA_LINK_LIFE_MS..=mp_db::now_ms() + MEDIA_LINK_LIFE_MS).contains(&until),
        "{until}"
    );

    // Nothing but the URL, as a receiver would ask.
    let (status, headers, got) = bare(&app, "GET", signed).await;
    assert_eq!(status, StatusCode::OK);
    assert!(got == bytes, "the bytes differ");
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    let (status, _, got) = bare(&app, "HEAD", signed).await;
    assert_eq!(status, StatusCode::OK);
    assert!(got.is_empty());
    // The bearer URL still needs its header.
    let (status, _, body) = bare_json(&app, play).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["code"], "AUTH.TOKEN_INVALID");

    // The download takes no link at all, only the bearer token (SRV-290).
    let link = signed.split_once("?sig=").unwrap().1;
    let (status, _, body) = bare_json(&app, &format!("/media/files/{file}?sig={link}")).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["code"], "AUTH.TOKEN_INVALID");

    // The library check is made again on every request.
    app.grant(profile["id"].as_str().unwrap(), &[]).await;
    let (status, _, got) = bare(&app, "GET", signed).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(got.is_empty(), "a plain status");
}

#[tokio::test]
async fn a_link_opens_only_its_own_session_for_its_own_profile() {
    let fixture = common::playback_with_no_ffmpeg();
    let app = common::claimed_with(Layers::default(), fixture.playback).await;
    let (viewer, _) = app.user("viewer", "member").await;
    let tv = app.sign_in("viewer").await;
    let (stranger, _) = app.user("stranger", "member").await;
    let first = owned_session(&app, fixture.folder.path(), &viewer).await;
    let second = owned_session(&app, fixture.folder.path(), &tv).await;
    let link = link_for(&app, MediaTarget::Session, &first, &viewer, MINUTE_MS);

    let (status, _, body) = bare_json(&app, &status_uri(&first, &link)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["running"], false);

    // Wrong session: the first session's link on the second's routes, the same owner's.
    for tail in [
        "master.m3u8",
        "media.m3u8",
        "init.mp4",
        "seg/00000.m4s",
        "stream.mkv",
        "stream/status",
    ] {
        let uri = format!("/media/sessions/{second}/{tail}?sig={link}");
        let (status, headers, body) = bare_json(&app, &uri).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{tail}: {body}");
        assert_problem(&headers, &body, status, "AUTH.TOKEN_INVALID");
    }
    // Nor on the download of a file with the same ID, nor on stopping.
    let uri = format!("/media/files/{first}?sig={link}");
    assert_eq!(bare_json(&app, &uri).await.0, StatusCode::UNAUTHORIZED);
    let (status, _, _) = app
        .send(
            "DELETE",
            &format!("/api/v1/playback/sessions/{first}?sig={link}"),
            None,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Wrong device: a good link for the right session, made for someone else's device, is that someone,
    // and to them the session doesn't exist.
    let strangers = link_for(&app, MediaTarget::Session, &first, &stranger, MINUTE_MS);
    let (status, headers, got) = bare(&app, "GET", &status_uri(&first, &strangers)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(got.is_empty() && headers.get(header::CONTENT_TYPE).is_none());
    // A device that never existed is as good as signed out.
    let now = mp_db::now_ms();
    let made_up = app
        .auth
        .media_links()
        .sign(
            MediaTarget::Session,
            &first,
            "dev_made_up",
            now + MINUTE_MS,
            now,
        )
        .unwrap();
    let (status, headers, body) = bare_json(&app, &status_uri(&first, &made_up)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_problem(&headers, &body, status, "AUTH.TOKEN_REVOKED");
    // The same profile's other device reaches it, as its token would.
    let tvs = link_for(&app, MediaTarget::Session, &first, &tv, MINUTE_MS);
    assert_eq!(
        bare_json(&app, &status_uri(&first, &tvs)).await.0,
        StatusCode::OK
    );
}

#[tokio::test]
async fn a_link_that_ran_out_or_was_changed_is_refused() {
    let fixture = common::playback_with_no_ffmpeg();
    let app = common::claimed_with(Layers::default(), fixture.playback).await;
    let (viewer, _) = app.user("viewer", "member").await;
    let session = owned_session(&app, fixture.folder.path(), &viewer).await;

    let ran_out = link_for(&app, MediaTarget::Session, &session, &viewer, -1);
    let (status, headers, body) = bare_json(&app, &status_uri(&session, &ran_out)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_problem(&headers, &body, status, "AUTH.TOKEN_EXPIRED");

    let good = link_for(&app, MediaTarget::Session, &session, &viewer, MINUTE_MS);
    let (key, rest) = good.split_once('.').unwrap();
    let (body_part, mac) = rest.split_once('.').unwrap();
    let flipped = |text: &str| {
        let mut chars: Vec<char> = text.chars().collect();
        let last = chars.len() - 1;
        chars[last] = if chars[last] == 'A' { 'B' } else { 'A' };
        chars.into_iter().collect::<String>()
    };
    for bad in [
        format!("{key}.{}.{mac}", flipped(body_part)),
        format!("{key}.{body_part}.{}", flipped(mac)),
        format!("{}.{body_part}.{mac}", flipped(key)),
        format!("{good}&sig={good}"),
        String::new(),
    ] {
        let (status, headers, body) = bare_json(&app, &status_uri(&session, &bad)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{bad}");
        assert_problem(&headers, &body, status, "AUTH.TOKEN_INVALID");
    }
    // A bearer token where the link goes is just a bad link.
    let uri = status_uri(&session, token(&viewer));
    assert_eq!(bare_json(&app, &uri).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(
        bare_json(&app, &status_uri(&session, &good)).await.0,
        StatusCode::OK
    );
}

#[tokio::test]
async fn signing_out_or_disabling_the_account_ends_a_link_at_once() {
    let fixture = common::playback_with_no_ffmpeg();
    let app = common::claimed_with(Layers::default(), fixture.playback).await;
    let (viewer, _) = app.user("viewer", "member").await;
    let (other_user, _) = app.create_user("other", "member").await;
    let other = app.sign_in("other").await;
    let viewers = owned_session(&app, fixture.folder.path(), &viewer).await;
    let others = owned_session(&app, fixture.folder.path(), &other).await;
    let viewer_link = link_for(&app, MediaTarget::Session, &viewers, &viewer, MINUTE_MS);
    let other_link = link_for(&app, MediaTarget::Session, &others, &other, MINUTE_MS);
    for (session, link) in [(&viewers, &viewer_link), (&others, &other_link)] {
        assert_eq!(
            bare_json(&app, &status_uri(session, link)).await.0,
            StatusCode::OK
        );
    }

    revoke(&app, &viewer).await;
    let (status, headers, body) = bare_json(&app, &status_uri(&viewers, &viewer_link)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_problem(&headers, &body, status, "AUTH.TOKEN_REVOKED");

    let disable = format!("/api/v1/users/{}", other_user["id"].as_str().unwrap());
    let (status, _, _) = app
        .call("PATCH", &disable, Some(json!({"is_disabled": true})), true)
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, headers, body) = bare_json(&app, &status_uri(&others, &other_link)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_problem(&headers, &body, status, "AUTH.TOKEN_REVOKED");
}

#[tokio::test]
async fn links_from_before_a_key_rotation_keep_working() {
    let fixture = common::playback_with_no_ffmpeg();
    let app = common::claimed_with(Layers::default(), fixture.playback).await;
    let (viewer, _) = app.user("viewer", "member").await;
    let session = owned_session(&app, fixture.folder.path(), &viewer).await;
    let before = link_for(&app, MediaTarget::Session, &session, &viewer, MINUTE_MS);
    app.auth.media_links().rotate(mp_db::now_ms()).unwrap();
    let after = link_for(&app, MediaTarget::Session, &session, &viewer, MINUTE_MS);
    assert_ne!(
        before.split('.').next(),
        after.split('.').next(),
        "a new key signs"
    );
    for link in [&before, &after] {
        assert_eq!(
            bare_json(&app, &status_uri(&session, link)).await.0,
            StatusCode::OK
        );
    }
    // A key this server never had is a bad link, not a server error.
    let fresh = mp_auth::Auth::new(app.db.clone());
    let now = mp_db::now_ms();
    let foreign = fresh
        .media_links()
        .sign(
            MediaTarget::Session,
            &session,
            viewer["device_id"].as_str().unwrap(),
            now + MINUTE_MS,
            now,
        )
        .unwrap();
    let (status, headers, body) = bare_json(&app, &status_uri(&session, &foreign)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_problem(&headers, &body, status, "AUTH.TOKEN_INVALID");
}

// --- Over a real socket, for the cut mid-transfer ---

async fn serve(app: &App) -> SocketAddr {
    let socket = TcpSocket::new_v4().unwrap();
    socket.set_send_buffer_size(32 * 1024).unwrap();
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
    addr
}

/// Sends a `GET` with no `Authorization`, and reads the head. Comes back with the status and the socket.
async fn open_bare(addr: SocketAddr, uri: &str) -> (u16, BufReader<TcpStream>) {
    let socket = TcpSocket::new_v4().unwrap();
    socket.set_recv_buffer_size(32 * 1024).unwrap();
    let mut stream = socket.connect(addr).await.unwrap();
    let request = format!("GET {uri} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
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

/// A receiver reading a file through its link is cut off when the device that got the link signs out,
/// as a player with the token would be.
#[tokio::test]
async fn signing_out_cuts_a_transfer_through_a_link_mid_file() {
    let check_every = Duration::from_millis(200);
    let probe = FakeProbe::new([("film.mkv".to_owned(), sdr_h264_mkv())]);
    let playback = Playback::without_ffmpeg()
        .with_probe(probe)
        .with_stream_recheck(check_every);
    let app = common::claimed_with(Layers::default(), playback).await;
    let addr = serve(&app).await;
    let films = library(&app, "films").await;
    let (viewer, _) = app.user("viewer", "member").await;
    let length = 64 * 1024 * 1024;
    let file = add_file(&app, &films, "film.mkv", &vec![7u8; length]).await;
    let (status, _, answer) = app
        .start_session(token(&viewer), start_body(&file, &hdr10_tv()))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{answer}");
    let signed = answer["urls"]["signed_play"].as_str().unwrap().to_owned();

    let (status, socket) = open_bare(addr, &signed).await;
    assert_eq!(status, 200);
    let reading = tokio::spawn(read_paced(socket, length as f64 / 6.0));
    tokio::time::sleep(check_every * 2).await;
    let revoked_at = Instant::now();
    revoke(&app, &viewer).await;
    let (read, ended) = tokio::time::timeout(Duration::from_secs(20), reading)
        .await
        .expect("it was never cut")
        .unwrap();
    assert!(read < length, "it ended whole, {read} bytes");
    let took = ended.duration_since(revoked_at);
    assert!(took < check_every + Duration::from_secs(3), "{took:?}");
    eprintln!(
        "  signed link revoked: cut {} ms later, after {read} bytes",
        took.as_millis()
    );

    // And the same link opens nothing now.
    let (status, _) = open_bare(addr, &signed).await;
    assert_eq!(status, 401);
}
