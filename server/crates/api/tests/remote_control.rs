//! SRV-023: remote control between a household's own devices. A phone lists what it may control,
//! sends play, pause, seek and stop to a session on another device, and hands its own session on to
//! another device at its position. Commands reach only their target, over its event channel, and
//! each gets the target's answer or a clear failure. Who may control whom, and the target's own
//! viewing hours and rating ceiling, are checked here too. Direct play needs no FFmpeg, so none is
//! used. The round trip through the server is measured over real loopback sockets.

mod common;

use std::net::SocketAddr;
use std::time::{Duration, Instant};

use axum::http::StatusCode;
use common::playback::{FakeProbe, add_file, hdr10_tv, library, sdr_h264_mkv, start_body};
use common::{App, assert_problem, token};
use futures_util::StreamExt;
use mp_api::{EventSettings, Playback};
use mp_config::Layers;
use mp_db::{ContentRating, FieldSource, FileMatch, ItemFacts, MatchTarget, Sourced};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

/// The films' length, as the fake probe says.
const LENGTH_MS: u64 = 60_000;
/// How long a test waits for something that should come.
const WAIT: Duration = Duration::from_secs(10);
/// The acceptance line: a phone pauses the TV within this, on the home network.
const PAUSE_WITHIN: Duration = Duration::from_millis(300);

type Ws = WebSocketStream<TcpStream>;

fn settings() -> EventSettings {
    EventSettings {
        heartbeat: Duration::from_secs(30),
        idle_timeout: Duration::from_secs(60),
        recheck_every: Duration::from_secs(30),
        ticket_life: Duration::from_secs(30),
        queue_capacity: 64,
    }
}

/// Generous rate limits: the measurement sends many commands from one device.
fn layers() -> Layers {
    Layers::default()
        .with_file_text("[limits]\napi_per_device = 1000000\nevent_tickets_per_account = 1000")
        .unwrap()
}

fn movie(key: &str, title: &str, min_age: i64) -> MatchTarget {
    MatchTarget::Movie(ItemFacts {
        keys: vec![key.into()],
        external_ids: Vec::new(),
        title: Sourced::new(title.into(), FieldSource::Nfo),
        sort_title: None,
        original_title: None,
        year: None,
        overview: None,
        content_rating: Some(Sourced::new(
            ContentRating {
                text: format!("age {min_age}"),
                min_age: Some(min_age),
            },
            FieldSource::Nfo,
        )),
        season_number: None,
        episode_number: None,
        air_date: None,
        match_source: FieldSource::Nfo,
        confidence_pct: 95,
    })
}

/// The household: the owner's laptop (the "phone" here) and living-room TV on the owner's profile,
/// and a child's profile on the same account with a TV and a tablet of its own. Two films, one for
/// everyone and one above the child's ceiling.
struct Home {
    app: App,
    address: SocketAddr,
    phone: Value,
    tv: Value,
    kid_profile: String,
    kid_tv: Value,
    kid_tablet: Value,
    /// For everyone, matched to an item.
    film: String,
    /// Rated 16: above the child's ceiling of 10.
    grown_film: String,
    film_item: String,
}

async fn home() -> Home {
    let probe = FakeProbe::new([
        ("film.mkv".to_owned(), sdr_h264_mkv()),
        ("grown.mkv".to_owned(), sdr_h264_mkv()),
    ]);
    let playback = Playback::without_ffmpeg().with_probe(probe);
    let app = common::claimed_full(layers(), playback, settings()).await;
    let films = library(&app, "films").await;
    let library_id = films["id"].as_str().unwrap().to_owned();
    let film = add_file(&app, &films, "film.mkv", &[0; 4096]).await;
    let grown_film = add_file(&app, &films, "grown.mkv", &[0; 4096]).await;
    for (file, key, title, age) in [
        (&film, "t:meadow", "Sunny Meadow", 0),
        (&grown_film, "t:night", "Long Night", 16),
    ] {
        app.db
            .apply_file_match(&FileMatch {
                file_id: file.clone(),
                library_id: library_id.clone(),
                signature: format!("sig-{key}"),
                edition: None,
                target: movie(key, title, age),
            })
            .await
            .unwrap();
    }
    let film_item: String = sqlx::query_scalar("SELECT item_id FROM media_files WHERE id = $1")
        .bind(&film)
        .fetch_one(app.db.pool())
        .await
        .unwrap();

    let phone = app.owner.clone().unwrap();
    let (_, _, session) = app.call("GET", "/api/v1/auth/session", None, true).await;
    let owner_id = session["user_id"].as_str().unwrap().to_owned();
    let owner_profile = session["profile"]["id"].as_str().unwrap().to_owned();
    let tv = app.pair(token(&phone), &owner_profile, false).await;
    let (status, _, kid) = app
        .call(
            "POST",
            &format!("/api/v1/users/{owner_id}/profiles"),
            Some(json!({"name": "Mia", "is_child": true, "rating_ceiling_age": 10})),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{kid}");
    let kid_profile = kid["id"].as_str().unwrap().to_owned();
    app.grant(&kid_profile, &[&library_id]).await;
    let kid_tv = app.pair(token(&phone), &kid_profile, false).await;
    let kid_tablet = app.pair(token(&phone), &kid_profile, false).await;

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let router = app.router.clone();
    tokio::spawn(async move {
        axum::serve(
            listener,
            router.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        .unwrap();
    });
    Home {
        app,
        address,
        phone,
        tv,
        kid_profile,
        kid_tv,
        kid_tablet,
        film,
        grown_film,
        film_item,
    }
}

/// Starts direct play of `file` at `start_ms` on this device, and gives back the session's ID.
async fn play(app: &App, tokens: &Value, file: &str, start_ms: u64) -> String {
    let mut body = start_body(file, &hdr10_tv());
    body["start_ms"] = json!(start_ms);
    let (status, _, answer) = app.start_session(token(tokens), body).await;
    assert_eq!(status, StatusCode::CREATED, "{answer}");
    answer["session_id"].as_str().unwrap().to_owned()
}

async fn connect(app: &App, address: SocketAddr, tokens: &Value) -> Ws {
    let (status, _, body) = app
        .send("POST", "/api/v1/events/tickets", None, Some(token(tokens)))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let request = format!("ws://{address}{}", body["url"].as_str().unwrap())
        .into_client_request()
        .unwrap();
    let socket = TcpStream::connect(address).await.unwrap();
    socket.set_nodelay(true).unwrap();
    let (mut ws, _) = tokio_tungstenite::client_async(request, socket)
        .await
        .unwrap();
    let ready = remote_within(&mut ws, WAIT, true).await.unwrap();
    assert_eq!(ready["type"], "connection.ready");
    ws
}

/// The next remote-control message within `limit`, skipping pings and other events. With `any`,
/// the next event of any type. `None` if none came.
async fn remote_within(ws: &mut Ws, limit: Duration, any: bool) -> Option<Value> {
    let deadline = tokio::time::Instant::now() + limit;
    loop {
        let message = tokio::time::timeout_at(deadline, ws.next()).await.ok()??;
        match message.unwrap() {
            Message::Text(text) => {
                let event: Value = serde_json::from_str(text.as_str()).unwrap();
                if any || event["type"].as_str().unwrap().starts_with("remote.") {
                    return Some(event);
                }
            }
            Message::Ping(_) | Message::Pong(_) => {}
            // Replaced by a newer connection of the same device, or closed by the server.
            Message::Close(_) => return None,
            other => panic!("expected an event, got {other:?}"),
        }
    }
}

/// One HTTP/1.1 request over a fresh loopback connection, as a device on the network sends it.
/// Returns the status and the JSON body, if any.
async fn http(
    address: SocketAddr,
    method: &str,
    path: &str,
    bearer: &str,
    body: Option<&Value>,
) -> (u16, Value) {
    let body = body.map(Value::to_string).unwrap_or_default();
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:8096\r\nAuthorization: Bearer {bearer}\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let mut socket = TcpStream::connect(address).await.unwrap();
    socket.set_nodelay(true).unwrap();
    socket.write_all(request.as_bytes()).await.unwrap();
    let mut answer = Vec::new();
    socket.read_to_end(&mut answer).await.unwrap();
    let text = String::from_utf8_lossy(&answer);
    let status = text[9..12].parse().unwrap();
    let json = text
        .split_once("\r\n\r\n")
        .map(|(_, b)| serde_json::from_str(b).unwrap_or(Value::Null))
        .unwrap_or(Value::Null);
    (status, json)
}

/// A device that does what it's told: every remote-control message it gets goes to the test, and
/// it answers at once with `result` over its own HTTP connection.
fn obey(
    address: SocketAddr,
    mut ws: Ws,
    bearer: String,
    result: &'static str,
) -> mpsc::UnboundedReceiver<Value> {
    let (sender, receiver) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        while let Some(event) = remote_within(&mut ws, Duration::from_secs(3600), false).await {
            let command = event["data"]["remote"]["command_id"]
                .as_str()
                .unwrap()
                .to_owned();
            let path = format!("/api/v1/remote/commands/{command}/answer");
            let (status, body) = http(
                address,
                "POST",
                &path,
                &bearer,
                Some(&json!({"result": result})),
            )
            .await;
            assert_eq!(status, 204, "{body}");
            if sender.send(event).is_err() {
                break;
            }
        }
    });
    receiver
}

fn commands_uri(session: &str) -> String {
    format!("/api/v1/playback/sessions/{session}/commands")
}

async fn command(
    app: &App,
    tokens: &Value,
    session: &str,
    body: Value,
) -> (StatusCode, axum::http::HeaderMap, Value) {
    app.send(
        "POST",
        &commands_uri(session),
        Some(body),
        Some(token(tokens)),
    )
    .await
}

async fn handoff(
    app: &App,
    tokens: &Value,
    session: &str,
    body: Value,
) -> (StatusCode, axum::http::HeaderMap, Value) {
    app.send(
        "POST",
        &format!("/api/v1/playback/sessions/{session}/handoff"),
        Some(body),
        Some(token(tokens)),
    )
    .await
}

async fn targets(app: &App, tokens: &Value) -> Vec<Value> {
    let (status, _, body) = app
        .send("GET", "/api/v1/remote/targets", None, Some(token(tokens)))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body["items"].as_array().unwrap().clone()
}

fn device(tokens: &Value) -> &str {
    tokens["device_id"].as_str().unwrap()
}

#[tokio::test]
async fn a_phone_pauses_the_tv_through_the_server_and_every_command_reaches_it() {
    let h = home().await;
    let app = &h.app;
    let session = play(app, &h.tv, &h.film, 5_000).await;
    let ws = connect(app, h.address, &h.tv).await;
    let mut tv = obey(h.address, ws, token(&h.tv).to_owned(), "done");
    // Another device of the account listens too, and must hear none of the TV's commands; nor the
    // phone that sends them.
    let mut kid_tv = obey(
        h.address,
        connect(app, h.address, &h.kid_tv).await,
        token(&h.kid_tv).to_owned(),
        "done",
    );
    let mut phone_ws = connect(app, h.address, &h.phone).await;

    // The phone sees the TV, connected and playing.
    let listed = targets(app, &h.phone).await;
    let seen = listed
        .iter()
        .find(|t| t["device_id"] == device(&h.tv))
        .unwrap_or_else(|| panic!("the TV is listed: {listed:?}"));
    assert_eq!(seen["is_listening"], true);
    assert_eq!(seen["device_name"], "Living Room TV");
    assert_eq!(seen["session"]["session_id"], session.as_str());
    assert_eq!(seen["session"]["item_title"], "Sunny Meadow");
    assert_eq!(seen["session"]["position_ms"], 5_000);
    assert!(
        listed.iter().all(|t| t["device_id"] != device(&h.phone)),
        "not itself: {listed:?}"
    );

    // Each command reaches the TV with what it needs, and the phone hears it was done.
    for (body, kind) in [
        (json!({"action": "pause"}), "remote.pause"),
        (json!({"action": "play"}), "remote.play"),
        (
            json!({"action": "seek", "position_ms": 30_000}),
            "remote.seek",
        ),
        (json!({"action": "stop"}), "remote.stop"),
    ] {
        let (status, _, done) = command(app, &h.phone, &session, body).await;
        assert_eq!(status, StatusCode::OK, "{kind}: {done}");
        let got = tokio::time::timeout(WAIT, tv.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(got["type"], kind, "{got}");
        let data = &got["data"]["remote"];
        assert_eq!(data["session_id"], session.as_str());
        assert_eq!(data["from_device_id"], device(&h.phone));
        assert_eq!(data["command_id"], done["command_id"]);
        assert!(data["answer_by_ms"].as_i64().unwrap() > mp_db::now_ms());
        assert_eq!(done["target_device_id"], device(&h.tv));
        if kind == "remote.seek" {
            assert_eq!(data["position_ms"], 30_000);
            assert_eq!(done["position_ms"], 30_000);
        } else {
            assert!(data.get("position_ms").is_none(), "{got}");
        }
    }
    // A seek past the end goes to the end.
    let (status, _, done) = command(
        app,
        &h.phone,
        &session,
        json!({"action": "seek", "position_ms": LENGTH_MS * 10}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{done}");
    let got = tv.recv().await.unwrap();
    assert_eq!(got["data"]["remote"]["position_ms"], LENGTH_MS);
    // A seek needs a place, and nothing else takes one.
    for body in [
        json!({"action": "seek"}),
        json!({"action": "pause", "position_ms": 1}),
        json!({"action": "rewind"}),
    ] {
        let (status, headers, problem) = command(app, &h.phone, &session, body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{problem}");
        assert_eq!(headers["content-type"], "application/problem+json");
    }

    // The measurement: pause, as a phone on the home network sends it, over its own connection,
    // through the server, to the TV's event channel, the TV's answer over its connection, and back.
    let mut round_trips = Vec::new();
    let mut answered = Vec::new();
    for _ in 0..50 {
        let started = Instant::now();
        let (status, done) = http(
            h.address,
            "POST",
            &commands_uri(&session),
            token(&h.phone),
            Some(&json!({"action": "pause"})),
        )
        .await;
        round_trips.push(started.elapsed());
        assert_eq!(status, 200, "{done}");
        answered.push(done["answered_in_ms"].as_u64().unwrap());
        assert_eq!(tv.recv().await.unwrap()["type"], "remote.pause");
    }
    round_trips.sort();
    answered.sort_unstable();
    let median = round_trips[round_trips.len() / 2];
    let slowest = *round_trips.last().unwrap();
    eprintln!(
        "  pause round trip over loopback, 50 tries: median {:.2} ms, slowest {:.2} ms; \
         server's own count from send to answer: median {} ms, slowest {} ms",
        median.as_secs_f64() * 1000.0,
        slowest.as_secs_f64() * 1000.0,
        answered[answered.len() / 2],
        answered.last().unwrap()
    );
    assert!(
        slowest < PAUSE_WITHIN,
        "the slowest pause took {slowest:?}, over {PAUSE_WITHIN:?}"
    );

    // Over 50 commands, the other devices heard none of them.
    assert!(kid_tv.try_recv().is_err(), "another device heard a command");
    assert!(
        remote_within(&mut phone_ws, Duration::from_millis(200), false)
            .await
            .is_none(),
        "the sender heard its own command"
    );
}

#[tokio::test]
async fn a_handoff_starts_the_target_at_the_senders_position() {
    let h = home().await;
    let app = &h.app;
    let session = play(app, &h.phone, &h.film, 0).await;
    let (status, _, body) = app
        .send(
            "PUT",
            &format!("/api/v1/playback/sessions/{session}/progress"),
            Some(json!({"position_ms": 42_000, "state": "playing"})),
            Some(token(&h.phone)),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let ws = connect(app, h.address, &h.tv).await;
    let mut tv = obey(h.address, ws, token(&h.tv).to_owned(), "done");

    // Left out, the position is the session's last report.
    let (status, _, done) = handoff(
        app,
        &h.phone,
        &session,
        json!({"target_device_id": device(&h.tv)}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{done}");
    assert_eq!(done["position_ms"], 42_000);
    let got = tokio::time::timeout(WAIT, tv.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(got["type"], "remote.handoff", "{got}");
    let data = &got["data"]["remote"];
    assert_eq!(data["position_ms"], 42_000);
    assert_eq!(data["file_id"], h.film.as_str());
    assert_eq!(data["item_id"], h.film_item.as_str());
    assert_eq!(data["from_session_id"], session.as_str());
    assert_eq!(data["from_device_id"], device(&h.phone));
    assert!(data.get("session_id").is_none(), "{got}");

    // The TV starts it where it was told, as its own profile, and the server has it there.
    let tv_session = play(
        app,
        &h.tv,
        data["file_id"].as_str().unwrap(),
        data["position_ms"].as_u64().unwrap(),
    )
    .await;
    let listed = targets(app, &h.phone).await;
    let seen = listed
        .iter()
        .find(|t| t["device_id"] == device(&h.tv))
        .unwrap();
    assert_eq!(seen["session"]["session_id"], tv_session.as_str());
    assert_eq!(seen["session"]["position_ms"], 42_000);

    // The sender's own word wins over its last report, held to the film's end.
    let (status, _, done) = handoff(
        app,
        &h.phone,
        &session,
        json!({"target_device_id": device(&h.tv), "position_ms": 51_500}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{done}");
    assert_eq!(
        tv.recv().await.unwrap()["data"]["remote"]["position_ms"],
        51_500
    );
    let (status, _, _) = handoff(
        app,
        &h.phone,
        &session,
        json!({"target_device_id": device(&h.tv), "position_ms": LENGTH_MS + 1}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        tv.recv().await.unwrap()["data"]["remote"]["position_ms"],
        LENGTH_MS
    );

    // Only the session's own account and profile hand it on: to the child's TV, it isn't there.
    let (status, headers, problem) = handoff(
        app,
        &h.kid_tv,
        &session,
        json!({"target_device_id": device(&h.phone)}),
    )
    .await;
    assert_problem(&headers, &problem, status, "PLAYBACK.SESSION_NOT_FOUND");
    // A device that doesn't exist.
    let (status, headers, problem) = handoff(
        app,
        &h.phone,
        &session,
        json!({"target_device_id": "dev_made_up"}),
    )
    .await;
    assert_problem(&headers, &problem, status, "REMOTE.TARGET_GONE");
}

#[tokio::test]
async fn control_is_allowed_only_where_it_should_be() {
    let h = home().await;
    let app = &h.app;
    // Another account in the home, and a guest: each an account of its own.
    let (sam, _) = app.user("sam", "member").await;
    let (guest, _) = app.user("guest", "guest").await;
    let sam_session = play(app, &sam, &h.film, 0).await;
    let tv_session = play(app, &h.tv, &h.film, 0).await;
    let kid_session = play(app, &h.kid_tv, &h.film, 0).await;
    let _tv = obey(
        h.address,
        connect(app, h.address, &h.tv).await,
        token(&h.tv).to_owned(),
        "done",
    );
    let mut kid_tv = obey(
        h.address,
        connect(app, h.address, &h.kid_tv).await,
        token(&h.kid_tv).to_owned(),
        "done",
    );
    let _sam = obey(
        h.address,
        connect(app, h.address, &sam).await,
        token(&sam).to_owned(),
        "done",
    );

    // Another account's session isn't there, to anyone outside it, whichever way round.
    for (who, session) in [
        (&h.phone, &sam_session),
        (&sam, &tv_session),
        (&guest, &tv_session),
        (&guest, &kid_session),
    ] {
        let (status, headers, problem) =
            command(app, who, session, json!({"action": "pause"})).await;
        assert_problem(&headers, &problem, status, "REMOTE.TARGET_GONE");
    }
    let (status, headers, problem) = handoff(
        app,
        &sam,
        &sam_session,
        json!({"target_device_id": device(&h.tv)}),
    )
    .await;
    assert_problem(&headers, &problem, status, "REMOTE.TARGET_GONE");
    // Nor in its list.
    let theirs = targets(app, &sam).await;
    assert!(theirs.is_empty(), "{theirs:?}");
    assert!(targets(app, &guest).await.is_empty());
    let mine = targets(app, &h.phone).await;
    let mut listed: Vec<&str> = mine
        .iter()
        .map(|t| t["device_id"].as_str().unwrap())
        .collect();
    listed.sort_unstable();
    let mut wanted = vec![device(&h.tv), device(&h.kid_tv)];
    wanted.sort_unstable();
    assert_eq!(listed, wanted, "the account's own, and not sam's: {mine:?}");

    // A parent may pause the child's TV.
    let (status, _, done) = command(app, &h.phone, &kid_session, json!({"action": "pause"})).await;
    assert_eq!(status, StatusCode::OK, "{done}");
    assert_eq!(kid_tv.recv().await.unwrap()["type"], "remote.pause");

    // The child's tablet may control its own profile's TV, and lists only that.
    let own = targets(app, &h.kid_tablet).await;
    let own: Vec<&str> = own
        .iter()
        .map(|t| t["device_id"].as_str().unwrap())
        .collect();
    assert_eq!(own, vec![device(&h.kid_tv)]);
    let (status, _, done) =
        command(app, &h.kid_tablet, &kid_session, json!({"action": "play"})).await;
    assert_eq!(status, StatusCode::OK, "{done}");
    assert_eq!(kid_tv.recv().await.unwrap()["type"], "remote.play");

    // The target's own ceiling counts: a parent can't hand a film above it to the child's TV.
    let grown = play(app, &h.phone, &h.grown_film, 0).await;
    let (status, headers, problem) = handoff(
        app,
        &h.phone,
        &grown,
        json!({"target_device_id": device(&h.kid_tv)}),
    )
    .await;
    assert_problem(&headers, &problem, status, "REMOTE.TARGET_CANT_PLAY");
    // It goes to the grown-up's TV.
    let (status, _, done) = handoff(
        app,
        &h.phone,
        &grown,
        json!({"target_device_id": device(&h.tv)}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{done}");

    // The target's viewing hours count: outside them, play and seek are refused on the child's TV,
    // while pause and stop still go through.
    app.set_time_windows(&h.kid_profile, json!([])).await;
    for body in [
        json!({"action": "play"}),
        json!({"action": "seek", "position_ms": 1000}),
    ] {
        let (status, headers, problem) = command(app, &h.phone, &kid_session, body).await;
        assert_problem(
            &headers,
            &problem,
            status,
            "REMOTE.TARGET_OUTSIDE_TIME_WINDOW",
        );
    }
    let (status, headers, problem) = handoff(
        app,
        &h.phone,
        &grown,
        json!({"target_device_id": device(&h.kid_tv)}),
    )
    .await;
    assert_problem(
        &headers,
        &problem,
        status,
        "REMOTE.TARGET_OUTSIDE_TIME_WINDOW",
    );
    let (status, _, done) = command(app, &h.phone, &kid_session, json!({"action": "pause"})).await;
    assert_eq!(status, StatusCode::OK, "{done}");
    assert_eq!(kid_tv.recv().await.unwrap()["type"], "remote.pause");
    // The child's own list is closed outside its hours, like every other content route.
    let (status, headers, problem) = app
        .send(
            "GET",
            "/api/v1/remote/targets",
            None,
            Some(token(&h.kid_tablet)),
        )
        .await;
    assert_problem(&headers, &problem, status, "POLICY.OUTSIDE_TIME_WINDOW");
}

#[tokio::test]
async fn a_child_cant_control_a_grown_ups_session() {
    let h = home().await;
    let app = &h.app;
    let tv_session = play(app, &h.tv, &h.film, 0).await;
    let mut tv = obey(
        h.address,
        connect(app, h.address, &h.tv).await,
        token(&h.tv).to_owned(),
        "done",
    );
    let kid_session = play(app, &h.kid_tv, &h.film, 0).await;

    for action in [
        json!({"action": "pause"}),
        json!({"action": "play"}),
        json!({"action": "stop"}),
        json!({"action": "seek", "position_ms": 1}),
    ] {
        let (status, headers, problem) = command(app, &h.kid_tablet, &tv_session, action).await;
        assert_problem(&headers, &problem, status, "REMOTE.NOT_ALLOWED");
    }
    // Nor hand its own film to the grown-up's TV.
    let (status, headers, problem) = handoff(
        app,
        &h.kid_tv,
        &kid_session,
        json!({"target_device_id": device(&h.tv)}),
    )
    .await;
    assert_problem(&headers, &problem, status, "REMOTE.NOT_ALLOWED");
    // The grown-up's TV isn't in its list, and heard nothing.
    let listed = targets(app, &h.kid_tablet).await;
    assert!(
        listed.iter().all(|t| t["device_id"] != device(&h.tv)),
        "{listed:?}"
    );
    assert!(
        tokio::time::timeout(Duration::from_millis(300), tv.recv())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn a_command_to_an_ended_session_fails_cleanly() {
    let h = home().await;
    let app = &h.app;
    app.events
        .set_command_answer_wait(Duration::from_millis(300));
    let session = play(app, &h.tv, &h.film, 0).await;

    // Playing, but its app isn't connected: the command can't reach it, though the phone itself is.
    let _phone_ws = connect(app, h.address, &h.phone).await;
    let (status, headers, problem) =
        command(app, &h.phone, &session, json!({"action": "pause"})).await;
    assert_problem(&headers, &problem, status, "REMOTE.TARGET_NOT_LISTENING");
    assert_eq!(problem["retryable"], true);

    // Connected, but it never answers.
    let mut ws = connect(app, h.address, &h.tv).await;
    let started = Instant::now();
    let (status, headers, problem) =
        command(app, &h.phone, &session, json!({"action": "pause"})).await;
    assert_problem(&headers, &problem, status, "REMOTE.NO_ANSWER");
    assert!(started.elapsed() >= Duration::from_millis(300));
    let heard = remote_within(&mut ws, WAIT, false).await.unwrap();
    // Too late now: the command was given up on.
    let late = heard["data"]["remote"]["command_id"].as_str().unwrap();
    let (status, headers, problem) = app
        .send(
            "POST",
            &format!("/api/v1/remote/commands/{late}/answer"),
            Some(json!({"result": "done"})),
            Some(token(&h.tv)),
        )
        .await;
    assert_problem(&headers, &problem, status, "REMOTE.COMMAND_NOT_FOUND");
    drop(ws);

    // It says it couldn't.
    app.events.set_command_answer_wait(Duration::from_secs(3));
    let mut tv = obey(
        h.address,
        connect(app, h.address, &h.tv).await,
        token(&h.tv).to_owned(),
        "failed",
    );
    let (status, headers, problem) =
        command(app, &h.phone, &session, json!({"action": "play"})).await;
    assert_problem(&headers, &problem, status, "REMOTE.COMMAND_FAILED");
    assert_eq!(tv.recv().await.unwrap()["type"], "remote.play");

    // Only the target may answer, and only once.
    let mut ws = connect(app, h.address, &h.tv).await;
    let app_router = app.router.clone();
    let phone = token(&h.phone).to_owned();
    let uri = commands_uri(&session);
    let waiting = tokio::spawn(async move {
        let request = App::build(
            "POST",
            &uri,
            Some(json!({"action": "stop"})),
            Some(&phone),
            None,
        );
        tower::ServiceExt::oneshot(app_router, request)
            .await
            .unwrap()
            .status()
    });
    let heard = remote_within(&mut ws, WAIT, false).await.unwrap();
    let id = heard["data"]["remote"]["command_id"].as_str().unwrap();
    let answer_uri = format!("/api/v1/remote/commands/{id}/answer");
    for who in [&h.phone, &h.kid_tv] {
        let (status, headers, problem) = app
            .send(
                "POST",
                &answer_uri,
                Some(json!({"result": "done"})),
                Some(token(who)),
            )
            .await;
        assert_problem(&headers, &problem, status, "REMOTE.COMMAND_NOT_FOUND");
    }
    let (status, _, _) = app
        .send(
            "POST",
            &answer_uri,
            Some(json!({"result": "done"})),
            Some(token(&h.tv)),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _, _) = app
        .send(
            "POST",
            &answer_uri,
            Some(json!({"result": "done"})),
            Some(token(&h.tv)),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "answered already");
    assert_eq!(waiting.await.unwrap(), StatusCode::OK);

    // The session ends: a command to it fails at once, and the TV hears nothing. Another session
    // still plays elsewhere in the home, and the command doesn't land there either.
    let _other = play(app, &h.kid_tv, &h.film, 0).await;
    let (status, _, _) = app
        .send(
            "DELETE",
            &format!("/api/v1/playback/sessions/{session}"),
            None,
            Some(token(&h.tv)),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let started = Instant::now();
    for action in [
        json!({"action": "pause"}),
        json!({"action": "play"}),
        json!({"action": "stop"}),
    ] {
        let (status, headers, problem) = command(app, &h.phone, &session, action).await;
        assert_problem(&headers, &problem, status, "REMOTE.TARGET_GONE");
    }
    assert!(
        started.elapsed() < Duration::from_millis(300),
        "it didn't wait for an answer"
    );
    assert!(
        remote_within(&mut ws, Duration::from_millis(300), false)
            .await
            .is_none()
    );
    // And it's gone from the phone's list of sessions; the TV is still there, connected.
    let listed = targets(app, &h.phone).await;
    let seen = listed
        .iter()
        .find(|t| t["device_id"] == device(&h.tv))
        .unwrap();
    assert!(seen.get("session").is_none(), "{seen}");
    assert_eq!(seen["is_listening"], true);
    let _ = &mut tv;
}
