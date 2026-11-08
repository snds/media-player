//! SRV-292 and SRV-293: what an admin's list of playback sessions says about each one, the player's own
//! progress reports, the `playback.session_changed` event and who hears it, how often a position goes out,
//! and the machine's processor and graphics use. And SRV-041: a library scan gives way while a session
//! starts and while it plays. Direct play needs no FFmpeg, so none is used here. How a
//! session converts, with real FFmpeg, is in `playback_ffmpeg.rs`.

mod common;

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use axum::http::StatusCode;
use common::playback::{FakeProbe, add_file, hdr10_tv, library, sdr_h264_mkv, start_body};
use common::{App, assert_problem, token};
use futures_util::StreamExt;
use mp_api::{EventSettings, Playback};
use mp_config::Layers;
use mp_db::{FieldSource, FileMatch, ItemFacts, MatchTarget, Sourced};
use mp_scanner::PlaybackGate;
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

const LIST: &str = "/api/v1/admin/playback-sessions";
/// The films' length, as the fake probe says.
const LENGTH_MS: u64 = 60_000;
/// How long a test waits for something that should come.
const WAIT: Duration = Duration::from_secs(10);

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

/// An app that plays two films directly, one matched to an item and one not, served on a real socket
/// for the event channel. Positions go out at most every `position_every`.
async fn app(position_every: Duration) -> (App, SocketAddr, String, String) {
    let probe = FakeProbe::new([
        ("film.mkv".to_owned(), sdr_h264_mkv()),
        ("trailer.mkv".to_owned(), sdr_h264_mkv()),
    ]);
    let playback = Playback::without_ffmpeg()
        .with_probe(probe)
        .with_position_events_every(position_every);
    let app = common::claimed_full(Layers::default(), playback, settings()).await;
    let films = library(&app, "films").await;
    let film = add_file(&app, &films, "film.mkv", &[0; 4096]).await;
    let trailer = add_file(&app, &films, "trailer.mkv", &[0; 4096]).await;
    app.db
        .apply_file_match(&FileMatch {
            file_id: film.clone(),
            library_id: films["id"].as_str().unwrap().to_owned(),
            signature: "sig-film".into(),
            edition: None,
            target: MatchTarget::Movie(ItemFacts {
                keys: vec!["t:film".into()],
                external_ids: Vec::new(),
                title: Sourced::new("The Long Film".into(), FieldSource::Nfo),
                sort_title: None,
                original_title: None,
                year: None,
                overview: None,
                content_rating: None,
                season_number: None,
                episode_number: None,
                air_date: None,
                match_source: FieldSource::Nfo,
                confidence_pct: 95,
            }),
        })
        .await
        .unwrap();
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
    (app, address, film, trailer)
}

/// Starts direct play of `file` at `start_ms`, and gives back the session's ID.
async fn start(app: &App, tokens: &Value, file: &str, start_ms: u64) -> String {
    let mut body = start_body(file, &hdr10_tv());
    body["start_ms"] = json!(start_ms);
    let (status, _, answer) = app.start_session(token(tokens), body).await;
    assert_eq!(status, StatusCode::CREATED, "{answer}");
    assert_eq!(answer["mode"], "direct_play", "{answer}");
    answer["session_id"].as_str().unwrap().to_owned()
}

fn progress_uri(id: &str) -> String {
    format!("/api/v1/playback/sessions/{id}/progress")
}

async fn report(app: &App, tokens: &Value, id: &str, position_ms: u64, state: &str) -> StatusCode {
    let (status, _, body) = app
        .send(
            "PUT",
            &progress_uri(id),
            Some(json!({"position_ms": position_ms, "state": state})),
            Some(token(tokens)),
        )
        .await;
    assert!(body.is_null() || status != StatusCode::NO_CONTENT, "{body}");
    status
}

/// The whole list, as this caller sees it.
async fn list(app: &App, tokens: &Value) -> Value {
    let (status, _, body) = app.send("GET", LIST, None, Some(token(tokens))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body
}

/// One session in the owner's list.
async fn seen(app: &App, id: &str) -> Value {
    let owner = app.owner.clone().unwrap();
    list(app, &owner).await["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("{id} isn't listed"))
}

#[tokio::test]
async fn an_admin_sees_what_plays_for_whom_on_what_and_how_far() {
    let (app, _, film, trailer) = app(Duration::from_secs(5)).await;
    let (viewer, viewer_profile) = app.user("viewer", "member").await;
    let (admin, _) = app.user("boss", "admin").await;
    let (stranger, _) = app.user("stranger", "member").await;
    let id = start(&app, &viewer, &film, 30_000).await;
    let item_id: String = sqlx::query_scalar("SELECT item_id FROM media_files WHERE id = $1")
        .bind(&film)
        .fetch_one(app.db.pool())
        .await
        .unwrap();

    // Before the player says anything: where it started, and not yet reported.
    let body = list(&app, &admin).await;
    let session = &body["items"][0];
    assert_eq!(session["id"], id.as_str(), "{body}");
    assert_eq!(session["file_id"], film.as_str());
    assert_eq!(session["item_id"], item_id.as_str());
    assert_eq!(session["item_title"], "The Long Film");
    assert_eq!(session["profile_name"], viewer_profile["name"]);
    assert!(session["profile_name"].is_string(), "{session}");
    assert_eq!(session["device_name"], "Phone");
    assert_eq!(session["device_platform"], "ios");
    assert_eq!(session["duration_ms"], LENGTH_MS);
    assert_eq!(session["position_ms"], 30_000);
    assert_eq!(session["play_state"], "not_reported");
    assert!(session.get("position_reported_at").is_none(), "{session}");
    // Direct play: the player reads the original, so there's no conversion to describe.
    assert_eq!(session["runs_ffmpeg"], false);
    assert!(session.get("conversion").is_none(), "{session}");
    // The fields from before are all still there.
    for field in ["user_id", "profile_id", "device_id", "started_at"] {
        assert!(session[field].is_string(), "{field}: {session}");
    }

    // The machine, on every page.
    let resources = &body["resources"];
    assert!(resources["cpu_cores"].as_u64().unwrap() > 0, "{resources}");
    for share in [
        "machine_cpu_percent",
        "server_cpu_percent",
        "ffmpeg_cpu_percent",
    ] {
        let percent = resources[share].as_f64().unwrap();
        assert!((0.0..=100.0).contains(&percent), "{share}: {resources}");
    }
    assert!(resources["ffmpeg_processes"].is_u64(), "{resources}");
    assert!(resources["read_at"].as_str().unwrap().ends_with('Z'));
    for gpu in resources["gpus"].as_array().unwrap() {
        if let Some(busy) = gpu.get("busy_percent") {
            assert!((0.0..=100.0).contains(&busy.as_f64().unwrap()), "{gpu}");
        }
    }
    eprintln!("  resources on this machine: {resources}");

    // The player says where it is, and the list says so.
    assert_eq!(
        report(&app, &viewer, &id, 45_500, "playing").await,
        StatusCode::NO_CONTENT
    );
    let session = seen(&app, &id).await;
    assert_eq!(session["position_ms"], 45_500);
    assert_eq!(session["play_state"], "playing");
    assert!(
        session["position_reported_at"]
            .as_str()
            .unwrap()
            .ends_with('Z')
    );
    // Past the end counts as the end.
    report(&app, &viewer, &id, 9_999_999, "paused").await;
    let session = seen(&app, &id).await;
    assert_eq!(session["position_ms"], LENGTH_MS);
    assert_eq!(session["play_state"], "paused");

    // Nobody else may report for it, admins included, and to them it's just missing.
    for (tokens, who) in [(&admin, "an admin"), (&stranger, "a stranger")] {
        let (_, headers, refused) = app
            .send(
                "PUT",
                &progress_uri(&id),
                Some(json!({"position_ms": 1, "state": "buffering"})),
                Some(token(tokens)),
            )
            .await;
        assert_problem(
            &headers,
            &refused,
            StatusCode::NOT_FOUND,
            "PLAYBACK.SESSION_NOT_FOUND",
        );
        let (_, _, missing) = app
            .send(
                "PUT",
                &progress_uri("01J9ZZZZZZZZZZZZZZZZZZZZZZ"),
                Some(json!({"position_ms": 1, "state": "buffering"})),
                Some(token(tokens)),
            )
            .await;
        for field in ["status", "code", "title", "detail"] {
            assert_eq!(refused[field], missing[field], "{who}: {field}");
        }
    }
    let session = seen(&app, &id).await;
    assert_eq!(session["position_ms"], LENGTH_MS);
    assert_eq!(session["play_state"], "paused");

    // A state a player can't be in, or the one only the server uses, is refused.
    for state in ["rewinding", "not_reported"] {
        let (_, headers, body) = app
            .send(
                "PUT",
                &progress_uri(&id),
                Some(json!({"position_ms": 1, "state": state})),
                Some(token(&viewer)),
            )
            .await;
        assert_eq!(body["status"], 400, "{state}: {body}");
        assert_eq!(
            headers[axum::http::header::CONTENT_TYPE],
            "application/problem+json"
        );
    }

    // A file matched to no item has no item. And someone without the right still can't list.
    let owner = app.owner.clone().unwrap();
    let own = start(&app, &owner, &trailer, 0).await;
    let session = seen(&app, &own).await;
    assert_eq!(session["file_id"], trailer.as_str());
    assert!(session.get("item_id").is_none(), "{session}");
    assert!(session.get("item_title").is_none(), "{session}");
    let (_, headers, body) = app.send("GET", LIST, None, Some(token(&stranger))).await;
    assert_problem(&headers, &body, StatusCode::FORBIDDEN, "AUTH.FORBIDDEN");
}

// The event channel.

async fn connect(app: &App, address: SocketAddr, tokens: &Value) -> Ws {
    let (status, _, body) = app
        .send("POST", "/api/v1/events/tickets", None, Some(token(tokens)))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let request = format!("ws://{address}{}", body["url"].as_str().unwrap())
        .into_client_request()
        .unwrap();
    let socket = TcpStream::connect(address).await.unwrap();
    let (mut ws, _) = tokio_tungstenite::client_async(request, socket)
        .await
        .unwrap();
    assert_eq!(next_event(&mut ws).await["type"], "connection.ready");
    ws
}

/// The next event within `limit`, skipping pings. `None` if none came.
async fn event_within(ws: &mut Ws, limit: Duration) -> Option<Value> {
    let deadline = tokio::time::Instant::now() + limit;
    loop {
        let message = tokio::time::timeout_at(deadline, ws.next()).await.ok()?;
        match message.expect("the connection still open").unwrap() {
            Message::Text(text) => return Some(serde_json::from_str(text.as_str()).unwrap()),
            Message::Ping(_) | Message::Pong(_) => {}
            other => panic!("expected an event, got {other:?}"),
        }
    }
}

async fn next_event(ws: &mut Ws) -> Value {
    event_within(ws, WAIT).await.expect("an event in time")
}

/// The next event, which must be about this session.
async fn session_event(ws: &mut Ws, id: &str, change: &str) -> Value {
    let event = next_event(ws).await;
    assert_eq!(event["type"], "playback.session_changed", "{event}");
    assert_eq!(event["version"], 1, "{event}");
    let data = event["data"]["playback_session"].clone();
    assert_eq!(data["session_id"], id, "{event}");
    assert_eq!(data["change"], change, "{event}");
    data
}

/// A sync push, so this profile's other devices get `watch_state.changed`: a marker that nothing came
/// before it.
async fn mark(app: &App, tokens: &Value, seq: u64) {
    let (status, _, body) = app
        .send(
            "POST",
            "/api/v1/sync/events",
            Some(json!({"events": [{
                "device_id": tokens["sync_device_id"],
                "seq": seq,
                "time": {"wall_ms": mp_db::now_ms(), "counter": 0},
                "profile_sync_id": tokens["profile_sync_id"],
                "kind": "watched",
                "item_id": "itm_any",
                "is_watched": true,
            }]})),
            Some(token(tokens)),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

async fn nothing_but_the_mark(ws: &mut Ws, who: &str) {
    let event = next_event(ws).await;
    assert_eq!(event["type"], "watch_state.changed", "{who} heard {event}");
}

#[tokio::test]
async fn session_events_reach_only_those_who_may_see_the_session() {
    let (app, address, film, trailer) = app(Duration::from_secs(5)).await;
    let owner = app.owner.clone().unwrap();
    let (admin, _) = app.user("ada", "admin").await;
    let (other_admin, _) = app.user("bea", "admin").await;
    let (viewer, viewer_profile) = app.user("sam", "member").await;
    let (curator, _) = app.user("cat", "curator").await;
    let viewer_tablet = app.sign_in("sam").await;
    let curator_tablet = app.sign_in("cat").await;
    let mut owner_ws = connect(&app, address, &owner).await;
    let mut admin_ws = connect(&app, address, &admin).await;
    let mut viewer_ws = connect(&app, address, &viewer).await;
    let mut curator_ws = connect(&app, address, &curator).await;

    // A member's session: the owner and an admin hear of its start, with whose it is and where.
    let id = start(&app, &viewer, &film, 12_000).await;
    let who = app.principal(&viewer).await;
    for ws in [&mut owner_ws, &mut admin_ws] {
        let data = session_event(ws, &id, "started").await;
        assert_eq!(data["user_id"], who.user_id.as_str());
        assert_eq!(data["profile_id"], viewer_profile["id"]);
        assert_eq!(data["device_id"], who.device_id.as_str());
        assert_eq!(data["play_state"], "not_reported");
        assert_eq!(data["position_ms"], 12_000);
    }

    // Another admin's session: the owner hears of it, and an admin, who can't see it in the list,
    // doesn't. The next thing that admin hears is the member's pause.
    let theirs = start(&app, &other_admin, &trailer, 0).await;
    session_event(&mut owner_ws, &theirs, "started").await;
    report(&app, &viewer, &id, 20_000, "paused").await;
    for ws in [&mut owner_ws, &mut admin_ws] {
        let data = session_event(ws, &id, "state_changed").await;
        assert_eq!(data["play_state"], "paused");
        assert_eq!(data["position_ms"], 20_000);
    }
    let admin_list = list(&app, &admin).await;
    assert!(
        !admin_list.to_string().contains(&theirs),
        "the admin's list shows the other admin's session: {admin_list}"
    );

    // Its end, when the owner stops it.
    let (status, _, _) = app
        .send(
            "DELETE",
            &format!("/api/v1/playback/sessions/{theirs}"),
            None,
            Some(token(&owner)),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    session_event(&mut owner_ws, &theirs, "ended").await;

    // A new start on the member's device ends the old session, and both are heard.
    let again = start(&app, &viewer, &film, 0).await;
    for ws in [&mut owner_ws, &mut admin_ws] {
        session_event(ws, &id, "ended").await;
        session_event(ws, &again, "started").await;
    }

    // Neither the member, whose session it is, nor a curator may see the admin list, so neither heard
    // any of it: the first thing each gets is its own profile's watch state.
    mark(&app, &viewer_tablet, 1).await;
    nothing_but_the_mark(&mut viewer_ws, "the member").await;
    mark(&app, &curator_tablet, 1).await;
    nothing_but_the_mark(&mut curator_ws, "a curator").await;
    // And the admin heard nothing of the other admin's stop.
    assert!(
        event_within(&mut admin_ws, Duration::from_millis(300))
            .await
            .is_none()
    );
}

#[tokio::test]
async fn positions_go_out_at_most_once_an_interval_and_changes_of_state_at_once() {
    const EVERY: Duration = Duration::from_millis(800);
    let (app, address, film, _) = app(EVERY).await;
    let owner = app.owner.clone().unwrap();
    let (viewer, _) = app.user("sam", "member").await;
    let mut ws = connect(&app, address, &owner).await;
    let id = start(&app, &viewer, &film, 0).await;
    session_event(&mut ws, &id, "started").await;

    // Playing: a change of state, so at once, though the start was just now.
    let asked = Instant::now();
    report(&app, &viewer, &id, 1_000, "playing").await;
    let data = session_event(&mut ws, &id, "state_changed").await;
    assert!(asked.elapsed() < EVERY, "{:?}", asked.elapsed());
    assert_eq!(data["play_state"], "playing");
    let last_event = Instant::now();

    // A player reporting many times a second: none of it goes out yet.
    for n in 0..20_u64 {
        report(&app, &viewer, &id, 1_000 + n * 10, "playing").await;
    }
    assert!(last_event.elapsed() < EVERY, "the reports were too slow");
    assert!(
        event_within(&mut ws, EVERY.saturating_sub(last_event.elapsed()) / 2)
            .await
            .is_none(),
        "a position went out within the interval"
    );
    // Once the interval has passed, the next report goes out, with its own position.
    tokio::time::sleep(EVERY.saturating_sub(last_event.elapsed()) + Duration::from_millis(50))
        .await;
    report(&app, &viewer, &id, 5_000, "playing").await;
    let data = session_event(&mut ws, &id, "position").await;
    assert_eq!(data["position_ms"], 5_000);
    assert_eq!(data["play_state"], "playing");

    // Steady reports for three intervals give no more than one event an interval.
    let began = Instant::now();
    let mut reports = 0;
    while began.elapsed() < EVERY * 3 {
        report(&app, &viewer, &id, 5_000 + reports * 100, "playing").await;
        reports += 1;
        tokio::time::sleep(Duration::from_millis(40)).await;
    }
    let mut positions = 0;
    while let Some(event) = event_within(&mut ws, Duration::from_millis(200)).await {
        assert_eq!(
            event["data"]["playback_session"]["change"], "position",
            "{event}"
        );
        positions += 1;
    }
    assert!(reports >= 30, "only {reports} reports");
    assert!(
        (2..=3).contains(&positions),
        "{positions} position events for {reports} reports over three intervals"
    );

    // A pause goes at once, however soon after a position, and so does the end.
    report(&app, &viewer, &id, 9_000, "paused").await;
    let data = session_event(&mut ws, &id, "state_changed").await;
    assert_eq!(data["play_state"], "paused");
    assert_eq!(data["position_ms"], 9_000);
    let (status, _, _) = app
        .send(
            "DELETE",
            &format!("/api/v1/playback/sessions/{id}"),
            None,
            Some(token(&viewer)),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let data = session_event(&mut ws, &id, "ended").await;
    assert_eq!(data["play_state"], "paused");
}

// SRV-041: scans give way while playback starts and plays.

/// A scan's probe that counts how many run at once.
#[derive(Default)]
struct CountingScanProbe {
    now: AtomicUsize,
    peak: AtomicUsize,
}

#[async_trait::async_trait]
impl mp_scanner::Probe for CountingScanProbe {
    async fn probe(
        &self,
        _path: &std::path::Path,
    ) -> Result<mp_scanner::ProbeReport, mp_scanner::ProbeError> {
        let now = self.now.fetch_add(1, Ordering::SeqCst) + 1;
        self.peak.fetch_max(now, Ordering::SeqCst);
        tokio::time::sleep(Duration::from_millis(5)).await;
        self.now.fetch_sub(1, Ordering::SeqCst);
        Ok(mp_scanner::ProbeReport {
            container: Some("matroska".into()),
            duration_ms: Some(1000),
            ..Default::default()
        })
    }
}

/// Scans a new library of twelve files, with four probes allowed at once, and says how many ran at
/// once at most.
async fn scan_peak(app: &App, gate: &PlaybackGate, name: &str) -> usize {
    let scanned = library(app, name).await;
    let folder = common::playback::folder_of(&scanned);
    for n in 0..12 {
        std::fs::write(folder.join(format!("film-{n}.mkv")), b"x").unwrap();
    }
    let probe = Arc::new(CountingScanProbe::default());
    let summary = mp_scanner::scan_library(
        &app.db,
        probe.clone(),
        gate.clone(),
        &mp_scanner::ScanSettings {
            probe_workers: 4,
            walk_queue_capacity: 4,
            probe_timeout: Duration::from_secs(10),
            playback_cooldown: Duration::from_millis(1),
        },
        scanned["id"].as_str().unwrap(),
        &tokio_util::sync::CancellationToken::new(),
        Arc::new(mp_scanner::ScanProgress::default()),
    )
    .await
    .unwrap();
    assert_eq!(summary.probed, 12, "{summary:?}");
    probe.peak.load(Ordering::SeqCst)
}

/// A probe for playback that waits until it's let go, so a start can be held mid-way.
struct HeldProbe {
    release: tokio::sync::Semaphore,
}

#[async_trait::async_trait]
impl mp_api::MediaProbe for HeldProbe {
    async fn probe(
        &self,
        _path: &std::path::Path,
    ) -> Result<mp_api::MediaFacts, mp_api::ProbeFailure> {
        let _go = self.release.acquire().await.unwrap();
        Ok(mp_api::MediaFacts {
            media: sdr_h264_mkv(),
            claimed_peak_nits: None,
        })
    }
}

#[tokio::test]
async fn a_scan_gives_way_while_a_session_starts_and_while_it_plays() {
    let gate = PlaybackGate::default();
    let probe = Arc::new(HeldProbe {
        release: tokio::sync::Semaphore::new(0),
    });
    let playback = Playback::without_ffmpeg()
        .with_probe(probe.clone())
        .with_scan_gate(gate.clone());
    let app = common::claimed_full(Layers::default(), playback, settings()).await;
    let films = library(&app, "films").await;
    let film = add_file(&app, &films, "film.mkv", &[0; 4096]).await;
    let (viewer, _) = app.user("viewer", "member").await;
    assert_eq!(gate.holders(), 0);

    // The start waits in its probe. Meanwhile the gate is held, and a scan goes one file at a time.
    let starting = app.start_session(token(&viewer), start_body(&film, &hdr10_tv()));
    let meanwhile = async {
        let began = Instant::now();
        while gate.holders() == 0 {
            assert!(began.elapsed() < WAIT, "the start never held the gate");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let peak = scan_peak(&app, &gate, "during-start").await;
        probe.release.add_permits(1);
        peak
    };
    let ((status, _, answer), peak_while_starting) = tokio::join!(starting, meanwhile);
    assert_eq!(status, StatusCode::CREATED, "{answer}");
    assert_eq!(peak_while_starting, 1);

    // The session holds it while it lasts: the start's own hold has gone, and one is left.
    assert_eq!(gate.holders(), 1);
    assert_eq!(scan_peak(&app, &gate, "during-play").await, 1);

    // Stopping lets it go, and a scan runs at full width again.
    let id = answer["session_id"].as_str().unwrap();
    let (status, _, _) = app
        .send(
            "DELETE",
            &format!("/api/v1/playback/sessions/{id}"),
            None,
            Some(token(&viewer)),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(gate.holders(), 0);
    assert!(scan_peak(&app, &gate, "after").await > 1);

    // A start that ends with nothing started lets it go too.
    let (status, _, _) = app
        .start_session(
            token(&viewer),
            start_body("fil_01J9ZZZZZZZZZZZZZZZZZZZZZZ", &hdr10_tv()),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(gate.holders(), 0);
}
