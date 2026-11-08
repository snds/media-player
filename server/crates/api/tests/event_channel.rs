//! SRV-022: the WebSocket event channel, over a real socket.
//!
//! Signing in by one-time ticket or bearer token, and nothing else. A profile with a ceiling, or without a
//! library, never hears of items it can't reach. Watch state goes to the profile's other devices. A client
//! that stops reading is dropped at its queue's bound, one that stops answering is dropped at the idle
//! limit, and signing a device out closes its connection. Changes to the pairing queue (SRV-039) reach
//! admins and nobody else.

mod common;

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use axum::http::StatusCode;
use common::playback::{add_file, library};
use common::{App, OWNER_PASSWORD, token};
use futures_util::{SinkExt, StreamExt};
use mp_api::EventSettings;
use mp_config::Layers;
use mp_db::{ContentRating, FieldSource, FileMatch, ItemFacts, MatchTarget, Sourced};
use mp_events::{Event, ItemChange, ScanProgress, ScanState};
use serde_json::{Value, json};
use tokio::net::{TcpSocket, TcpStream};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::{Error as WsError, Message};

type Ws = WebSocketStream<TcpStream>;

/// How long a test waits for something that should come.
const WAIT: Duration = Duration::from_secs(10);

fn quick() -> EventSettings {
    EventSettings {
        heartbeat: Duration::from_secs(30),
        idle_timeout: Duration::from_secs(60),
        recheck_every: Duration::from_secs(30),
        ticket_life: Duration::from_secs(30),
        queue_capacity: 64,
    }
}

async fn app_with(settings: EventSettings) -> (App, SocketAddr) {
    app_with_layers(Layers::default(), settings).await
}

async fn app_with_layers(layers: Layers, settings: EventSettings) -> (App, SocketAddr) {
    let app = common::claimed_with_events(layers, settings).await;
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
    (app, address)
}

async fn ticket(app: &App, bearer: &str) -> String {
    let (status, _, body) = app
        .send("POST", "/api/v1/events/tickets", None, Some(bearer))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let ticket = body["ticket"].as_str().unwrap().to_owned();
    assert_eq!(body["url"], format!("/api/v1/events?ticket={ticket}"));
    ticket
}

/// Opens the channel on `socket`, with this query and maybe a bearer token. The HTTP status if refused.
async fn open_on(
    socket: TcpStream,
    address: SocketAddr,
    query: &str,
    bearer: Option<&str>,
) -> Result<Ws, StatusCode> {
    let mut request = format!("ws://{address}/api/v1/events{query}")
        .into_client_request()
        .unwrap();
    if let Some(bearer) = bearer {
        request
            .headers_mut()
            .insert("authorization", format!("Bearer {bearer}").parse().unwrap());
    }
    match tokio_tungstenite::client_async(request, socket).await {
        Ok((ws, _)) => Ok(ws),
        Err(WsError::Http(response)) => Err(response.status()),
        Err(other) => panic!("the handshake failed: {other}"),
    }
}

async fn open(address: SocketAddr, query: &str, bearer: Option<&str>) -> Result<Ws, StatusCode> {
    open_on(
        TcpStream::connect(address).await.unwrap(),
        address,
        query,
        bearer,
    )
    .await
}

/// Opens with a fresh ticket, and reads `connection.ready`.
async fn connect(app: &App, address: SocketAddr, bearer: &str) -> Ws {
    let ticket = ticket(app, bearer).await;
    let mut ws = open(address, &format!("?ticket={ticket}"), None)
        .await
        .unwrap();
    let ready = next_event(&mut ws).await;
    assert_eq!(ready["type"], "connection.ready", "{ready}");
    assert_eq!(ready["version"], 1);
    assert!(ready["id"].as_str().unwrap().starts_with("evt_"));
    ws
}

/// The next event, skipping pings. Panics if the connection closes first.
async fn next_event(ws: &mut Ws) -> Value {
    loop {
        let message = tokio::time::timeout(WAIT, ws.next())
            .await
            .expect("an event in time")
            .expect("the connection still open")
            .expect("a readable message");
        match message {
            Message::Text(text) => return serde_json::from_str(text.as_str()).unwrap(),
            Message::Ping(_) | Message::Pong(_) => {}
            other => panic!("expected an event, got {other:?}"),
        }
    }
}

/// Reads to the end: the closing event's reason and the close frame's code.
async fn closing(ws: &mut Ws) -> (String, u16) {
    let event = next_event(ws).await;
    assert_eq!(event["type"], "connection.closing", "{event}");
    let reason = event["data"]["closing"]["reason"]
        .as_str()
        .unwrap()
        .to_owned();
    loop {
        match tokio::time::timeout(WAIT, ws.next())
            .await
            .expect("a close in time")
        {
            Some(Ok(Message::Close(Some(frame)))) => return (reason, u16::from(frame.code)),
            Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
            other => panic!("expected a close frame, got {other:?}"),
        }
    }
}

async fn wait_for(what: &str, check: impl Fn() -> bool) {
    let started = Instant::now();
    while !check() {
        assert!(started.elapsed() < WAIT, "{what} didn't happen in time");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn facts(key: &str, age: Option<i64>) -> ItemFacts {
    ItemFacts {
        keys: vec![key.to_owned()],
        external_ids: Vec::new(),
        title: Sourced::new(key.to_owned(), FieldSource::Nfo),
        sort_title: None,
        original_title: None,
        year: None,
        overview: None,
        content_rating: age.map(|a| {
            Sourced::new(
                ContentRating {
                    text: format!("age {a}"),
                    min_age: Some(a),
                },
                FieldSource::Nfo,
            )
        }),
        season_number: None,
        episode_number: None,
        air_date: None,
        match_source: FieldSource::Nfo,
        confidence_pct: 95,
    }
}

/// A film in this library, rated for this age or not at all. Returns its item.
async fn film(app: &App, library: &Value, name: &str, age: Option<i64>) -> String {
    let file_id = add_file(app, library, &format!("{name}.mkv"), b"film").await;
    let items = app
        .db
        .apply_file_match_items(&FileMatch {
            file_id,
            library_id: library["id"].as_str().unwrap().to_owned(),
            signature: format!("sig-{name}"),
            edition: None,
            target: MatchTarget::Movie(facts(name, age)),
        })
        .await
        .unwrap();
    assert!(items[0].created);
    items[0].id.clone()
}

fn changed(library: &Value, items: &[&str]) -> Event {
    Event::ItemsChanged {
        library_id: library["id"].as_str().unwrap().to_owned(),
        items: items
            .iter()
            .map(|id| ItemChange {
                item_id: (*id).to_owned(),
                kind: "movie".into(),
                parent_id: None,
                added: true,
            })
            .collect(),
    }
}

fn ids_in(event: &Value) -> Vec<String> {
    event["data"]["items"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_str().unwrap().to_owned())
        .collect()
}

async fn set_ceiling(app: &App, profile_id: &str, age: Option<i64>) {
    sqlx::query("UPDATE profiles SET rating_ceiling_age = $1 WHERE id = $2")
        .bind(age)
        .bind(profile_id)
        .execute(app.db.pool())
        .await
        .unwrap();
}

#[tokio::test]
async fn the_channel_opens_only_with_a_fresh_unused_ticket_or_a_bearer_token() {
    let mut settings = quick();
    settings.ticket_life = Duration::from_millis(300);
    let (app, address) = app_with(settings).await;
    let owner = token(app.owner.as_ref().unwrap()).to_owned();

    // Nothing at all, and things that aren't tickets.
    assert_eq!(
        open(address, "", None).await.err(),
        Some(StatusCode::UNAUTHORIZED)
    );
    assert_eq!(
        open(address, "?ticket=", None).await.err(),
        Some(StatusCode::UNAUTHORIZED)
    );
    assert_eq!(
        open(address, "?ticket=mpe_made_up", None).await.err(),
        Some(StatusCode::UNAUTHORIZED)
    );
    // An access token is never read from a URL, even where a ticket goes.
    for query in [format!("?ticket={owner}"), format!("?access_token={owner}")] {
        assert_eq!(
            open(address, &query, None).await.err(),
            Some(StatusCode::UNAUTHORIZED),
            "{query}"
        );
    }
    // The ticket route itself needs a token.
    let (status, _, _) = app.send("POST", "/api/v1/events/tickets", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // A ticket works once.
    let once = ticket(&app, &owner).await;
    let mut ws = open(address, &format!("?ticket={once}"), None)
        .await
        .unwrap();
    assert_eq!(next_event(&mut ws).await["type"], "connection.ready");
    assert_eq!(
        open(address, &format!("?ticket={once}"), None).await.err(),
        Some(StatusCode::UNAUTHORIZED),
        "a used ticket"
    );
    // Two tickets in one URL count as none.
    let (a, b) = (ticket(&app, &owner).await, ticket(&app, &owner).await);
    assert_eq!(
        open(address, &format!("?ticket={a}&ticket={b}"), None)
            .await
            .err(),
        Some(StatusCode::UNAUTHORIZED)
    );

    // An out-of-date one doesn't.
    let late = ticket(&app, &owner).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(
        open(address, &format!("?ticket={late}"), None).await.err(),
        Some(StatusCode::UNAUTHORIZED),
        "an out-of-date ticket"
    );

    // A ticket whose device was signed out after asking for it doesn't either.
    let (sam, _) = app.user("sam", "member").await;
    let sams = ticket(&app, token(&sam)).await;
    let (status, _, _) = app
        .send("POST", "/api/v1/auth/sign-out", None, Some(token(&sam)))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        open(address, &format!("?ticket={sams}"), None).await.err(),
        Some(StatusCode::UNAUTHORIZED),
        "a signed-out device's ticket"
    );

    // A native app may send its bearer token on the upgrade instead.
    let mut native = open(address, "", Some(&owner)).await.unwrap();
    assert_eq!(next_event(&mut native).await["type"], "connection.ready");
    assert_eq!(
        open(address, "", Some("mpa_not_a_real_token")).await.err(),
        Some(StatusCode::UNAUTHORIZED)
    );

    // A plain request with a good token is told it's the wrong kind.
    let (status, _, body) = app.send("GET", "/api/v1/events", None, Some(&owner)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["code"], "REQUEST.INVALID");
}

#[tokio::test]
async fn a_profile_hears_only_of_items_it_may_reach_by_library_and_ceiling() {
    let mut settings = quick();
    settings.recheck_every = Duration::from_millis(100);
    let (app, address) = app_with(settings).await;
    let owner = token(app.owner.as_ref().unwrap()).to_owned();
    let shared = library(&app, "Shared").await;
    let private = library(&app, "Private").await;
    let allowed = film(&app, &shared, "allowed", Some(6)).await;
    let teen = film(&app, &shared, "teen", Some(8)).await;
    let above = film(&app, &shared, "above", Some(13)).await;
    let unrated = film(&app, &shared, "unrated", None).await;
    let elsewhere = film(&app, &private, "elsewhere", Some(0)).await;

    // A member with a ceiling of 10, granted only the shared library.
    let (capped, profile) = app.user("casey", "member").await;
    let profile_id = profile["id"].as_str().unwrap().to_owned();
    app.grant(&profile_id, &[shared["id"].as_str().unwrap()])
        .await;
    set_ceiling(&app, &profile_id, Some(10)).await;
    // A child, on a TV the owner paired.
    let (_, child_profile) = app.create_user("kid", "child").await;
    let child_profile_id = child_profile["id"].as_str().unwrap();
    app.grant(child_profile_id, &[shared["id"].as_str().unwrap()])
        .await;
    let child = app.pair(&owner, child_profile_id, false).await;

    let mut owner_ws = connect(&app, address, &owner).await;
    let mut capped_ws = connect(&app, address, token(&capped)).await;
    let mut child_ws = connect(&app, address, token(&child)).await;

    // Nothing in these is for the member: one library it can't reach, then items above or without a
    // rating. The last one is, so when it comes, everything before it was looked at and left out.
    app.events.bus.publish(changed(&private, &[&elsewhere]));
    app.events
        .bus
        .publish(changed(&shared, &[&above, &unrated]));
    app.events
        .bus
        .publish(changed(&shared, &[&above, &allowed, &unrated, &teen]));

    let first = next_event(&mut capped_ws).await;
    assert_eq!(first["type"], "library.items_changed", "{first}");
    assert_eq!(first["data"]["items"]["library_id"], shared["id"]);
    assert_eq!(ids_in(&first), vec![allowed.clone(), teen.clone()]);
    assert_eq!(first["data"]["items"]["items"][0]["kind"], "movie");
    assert_eq!(first["data"]["items"]["items"][0]["change"], "added");

    // A child's ceiling is 10 too.
    let kid = next_event(&mut child_ws).await;
    assert_eq!(ids_in(&kid), vec![allowed.clone(), teen.clone()]);

    // The owner, with no ceiling and every library, hears of all of it, in order.
    assert_eq!(
        ids_in(&next_event(&mut owner_ws).await),
        vec![elsewhere.clone()]
    );
    assert_eq!(
        ids_in(&next_event(&mut owner_ws).await),
        vec![above.clone(), unrated.clone()]
    );
    assert_eq!(ids_in(&next_event(&mut owner_ws).await).len(), 4);

    // A ceiling lowered while connected counts from the next check.
    set_ceiling(&app, &profile_id, Some(7)).await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    app.events.bus.publish(changed(&shared, &[&teen]));
    app.events.bus.publish(changed(&shared, &[&allowed]));
    assert_eq!(
        ids_in(&next_event(&mut capped_ws).await),
        vec![allowed.clone()]
    );

    // So does a library taken away.
    app.grant(&profile_id, &[]).await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    app.events.bus.publish(changed(&shared, &[&allowed]));
    app.events.bus.publish(Event::WatchStateChanged {
        profile_id: profile_id.clone(),
        by_device_id: "dev_elsewhere".into(),
    });
    assert_eq!(
        next_event(&mut capped_ws).await["type"],
        "watch_state.changed"
    );
}

#[tokio::test]
async fn scan_progress_goes_only_to_those_who_may_see_jobs_on_libraries_they_reach() {
    let (app, address) = app_with(quick()).await;
    let owner = token(app.owner.as_ref().unwrap()).to_owned();
    let films = library(&app, "Films").await;
    let (member, profile) = app.user("sam", "member").await;
    app.grant(
        profile["id"].as_str().unwrap(),
        &[films["id"].as_str().unwrap()],
    )
    .await;
    let mut owner_ws = connect(&app, address, &owner).await;
    let mut member_ws = connect(&app, address, token(&member)).await;

    let progress = |library_id: &str, state| {
        Event::ScanProgressed(ScanProgress {
            library_id: library_id.to_owned(),
            job_id: Some("job_1".into()),
            state,
            files_seen: 12,
            files_done: 3,
            files_expected: None,
        })
    };
    app.events
        .bus
        .publish(progress("lib_that_isnt_there", ScanState::Running));
    app.events
        .bus
        .publish(progress(films["id"].as_str().unwrap(), ScanState::Finished));
    let event = next_event(&mut owner_ws).await;
    assert_eq!(event["type"], "library.scan_progressed", "{event}");
    let scan = &event["data"]["scan"];
    assert_eq!(scan["library_id"], films["id"]);
    assert_eq!(scan["job_id"], "job_1");
    assert_eq!(scan["state"], "finished");
    assert_eq!(scan["files_seen"], 12);
    assert_eq!(scan["files_done"], 3);

    // A member can't see background work, even on a library it reaches.
    app.events.bus.publish(Event::WatchStateChanged {
        profile_id: profile["id"].as_str().unwrap().to_owned(),
        by_device_id: "dev_elsewhere".into(),
    });
    assert_eq!(
        next_event(&mut member_ws).await["type"],
        "watch_state.changed"
    );
}

/// A health check's change of status (SRV-048) reaches those who manage the server, and nobody else.
#[tokio::test]
async fn a_health_change_goes_only_to_those_who_manage_the_server() {
    let (app, address) = app_with(quick()).await;
    let owner = token(app.owner.as_ref().unwrap()).to_owned();
    let (admin, _) = app.user("ada", "admin").await;
    let (curator, curator_profile) = app.user("cleo", "curator").await;
    let mut owner_ws = connect(&app, address, &owner).await;
    let mut admin_ws = connect(&app, address, token(&admin)).await;
    let mut curator_ws = connect(&app, address, token(&curator)).await;

    app.events.bus.publish(Event::HealthChanged {
        check: mp_events::HealthCheck::FileWatching,
        status: "refused",
    });
    for ws in [&mut owner_ws, &mut admin_ws] {
        let event = next_event(ws).await;
        assert_eq!(event["type"], "server.health_changed", "{event}");
        assert_eq!(
            event["data"]["health"],
            json!({"check": "file_watching", "status": "refused"}),
            "{event}"
        );
    }
    // A curator manages metadata, not the server: the next thing it hears is its own.
    app.events.bus.publish(Event::WatchStateChanged {
        profile_id: curator_profile["id"].as_str().unwrap().to_owned(),
        by_device_id: "dev_elsewhere".into(),
    });
    assert_eq!(
        next_event(&mut curator_ws).await["type"],
        "watch_state.changed"
    );
}

fn sync_event(tokens: &Value, seq: u64) -> Value {
    json!({"events": [{
        "device_id": tokens["sync_device_id"],
        "seq": seq,
        "time": {"wall_ms": mp_db::now_ms(), "counter": 0},
        "profile_sync_id": tokens["profile_sync_id"],
        "kind": "watched",
        "item_id": "itm_any",
        "is_watched": true,
    }]})
}

#[tokio::test]
async fn a_sync_push_tells_the_profiles_other_devices_and_nobody_else() {
    let (app, address) = app_with(quick()).await;
    let owner = token(app.owner.as_ref().unwrap()).to_owned();
    let (phone, profile) = app.user("sam", "member").await;
    let tablet = app.sign_in("sam").await;
    let mut phone_ws = connect(&app, address, token(&phone)).await;
    let mut tablet_ws = connect(&app, address, token(&tablet)).await;
    let mut owner_ws = connect(&app, address, &owner).await;

    let (status, _, body) = app
        .send(
            "POST",
            "/api/v1/sync/events",
            Some(sync_event(&phone, 1)),
            Some(token(&phone)),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let event = next_event(&mut tablet_ws).await;
    assert_eq!(event["type"], "watch_state.changed", "{event}");
    assert_eq!(event["data"]["watch_state"]["profile_id"], profile["id"]);
    assert_eq!(
        event["data"]["watch_state"]["by_device_id"],
        phone["device_id"]
    );
    // It names no items.
    assert_eq!(event["data"]["watch_state"].as_object().unwrap().len(), 2);

    // The tablet pushes next. The phone hears only of that, so it never heard of its own push.
    let (status, _, _) = app
        .send(
            "POST",
            "/api/v1/sync/events",
            Some(sync_event(&tablet, 1)),
            Some(token(&tablet)),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let event = next_event(&mut phone_ws).await;
    assert_eq!(
        event["data"]["watch_state"]["by_device_id"],
        tablet["device_id"]
    );

    // Another profile hears of neither: the next thing the owner gets is its own profile's.
    let owner_tablet = app
        .send(
            "POST",
            "/api/v1/auth/password",
            Some(json!({
                "username": "owner",
                "password": OWNER_PASSWORD,
                "device_name": "Tablet",
                "platform": "ios",
            })),
            None,
        )
        .await
        .2;
    let (status, _, _) = app
        .send(
            "POST",
            "/api/v1/sync/events",
            Some(sync_event(&owner_tablet, 1)),
            Some(token(&owner_tablet)),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let event = next_event(&mut owner_ws).await;
    assert_eq!(
        event["data"]["watch_state"]["by_device_id"],
        owner_tablet["device_id"]
    );
}

/// A TV on the local network asks to pair. Returns what it got.
async fn lan_tv_asks(app: &App, address: &str) -> Value {
    let (status, _, started) = app
        .request(App::build(
            "POST",
            "/api/v1/device-codes/local-requests",
            Some(json!({"device_name": "TV", "platform": "tvos"})),
            None,
            Some(address),
        ))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{started}");
    started
}

fn assert_pairing(event: &Value, request_id: &Value, change: &str) {
    assert_eq!(event["type"], "pairing.queue_changed", "{event}");
    assert_eq!(
        event["data"]["pairing"]["request_id"], *request_id,
        "{event}"
    );
    assert_eq!(event["data"]["pairing"]["change"], change, "{event}");
    assert_eq!(
        event["data"]["pairing"].as_object().unwrap().len(),
        2,
        "it names the request and nothing else: {event}"
    );
}

#[tokio::test]
async fn admins_hear_when_the_pairing_queue_changes_and_nobody_else_does() {
    let layers = Layers::default()
        .with_file_text("[discovery]\nadvertise = true\n")
        .unwrap();
    let (app, address) = app_with_layers(layers, quick()).await;
    let owner = token(app.owner.as_ref().unwrap()).to_owned();
    let (admin, admin_profile) = app.user("ada", "admin").await;
    let (member, _) = app.user("sam", "member").await;
    let member_tablet = app.sign_in("sam").await;
    let mut owner_ws = connect(&app, address, &owner).await;
    let mut admin_ws = connect(&app, address, token(&admin)).await;
    let mut member_ws = connect(&app, address, token(&member)).await;

    let first = lan_tv_asks(&app, "192.168.1.40").await;
    for ws in [&mut owner_ws, &mut admin_ws] {
        assert_pairing(&next_event(ws).await, &first["request_id"], "requested");
    }
    let uri = format!(
        "/api/v1/pairing-requests/{}/deny",
        first["request_id"].as_str().unwrap()
    );
    let (status, _, _) = app.send("POST", &uri, None, Some(token(&admin))).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    for ws in [&mut owner_ws, &mut admin_ws] {
        assert_pairing(&next_event(ws).await, &first["request_id"], "denied");
    }

    // Approved from the queue, or by its typed code: either way admins hear of it.
    let second = lan_tv_asks(&app, "192.168.1.41").await;
    assert_pairing(
        &next_event(&mut admin_ws).await,
        &second["request_id"],
        "requested",
    );
    let uri = format!(
        "/api/v1/pairing-requests/{}/approve",
        second["request_id"].as_str().unwrap()
    );
    let (status, _, body) = app
        .send(
            "POST",
            &uri,
            Some(json!({"profile_id": admin_profile["id"]})),
            Some(token(&admin)),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    assert_pairing(
        &next_event(&mut admin_ws).await,
        &second["request_id"],
        "approved",
    );
    let third = lan_tv_asks(&app, "192.168.1.42").await;
    assert_pairing(
        &next_event(&mut admin_ws).await,
        &third["request_id"],
        "requested",
    );
    let (status, _, body) = app
        .send(
            "POST",
            "/api/v1/device-codes/approve",
            Some(json!({"user_code": third["user_code"], "profile_id": admin_profile["id"]})),
            Some(token(&admin)),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    assert_pairing(
        &next_event(&mut admin_ws).await,
        &third["request_id"],
        "approved",
    );

    // A member heard none of it: the next thing it gets is its own profile's watch state.
    let (status, _, _) = app
        .send(
            "POST",
            "/api/v1/sync/events",
            Some(sync_event(&member_tablet, 1)),
            Some(token(&member_tablet)),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let event = next_event(&mut member_ws).await;
    assert_eq!(event["type"], "watch_state.changed", "{event}");

    // A typed code that was never queued leaves the queue as it was, so admins hear nothing of it.
    let (status, _, plain) = app
        .send(
            "POST",
            "/api/v1/device-codes",
            Some(json!({"device_name": "Phone", "platform": "ios"})),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, _, _) = app
        .send(
            "POST",
            "/api/v1/device-codes/deny",
            Some(json!({"user_code": plain["user_code"]})),
            Some(token(&admin)),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let fourth = lan_tv_asks(&app, "192.168.1.43").await;
    assert_pairing(
        &next_event(&mut admin_ws).await,
        &fourth["request_id"],
        "requested",
    );
}

#[tokio::test]
async fn signing_out_revoking_or_disabling_closes_the_connection_at_once() {
    // The device is looked up again only every 30 s here, so each close below comes from the route itself.
    let (app, address) = app_with(quick()).await;
    let owner = token(app.owner.as_ref().unwrap()).to_owned();

    // The device signs itself out.
    let (sam, _) = app.user("sam", "member").await;
    let mut ws = connect(&app, address, token(&sam)).await;
    let (status, _, _) = app
        .send("POST", "/api/v1/auth/sign-out", None, Some(token(&sam)))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(closing(&mut ws).await, ("signed_out".to_owned(), 4001));

    // The owner revokes someone's device.
    let (alex, _) = app.user("alex", "member").await;
    let mut ws = connect(&app, address, token(&alex)).await;
    let device = alex["device_id"].as_str().unwrap();
    let (status, _, _) = app
        .send(
            "POST",
            &format!("/api/v1/devices/{device}/revoke"),
            None,
            Some(&owner),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(closing(&mut ws).await, ("signed_out".to_owned(), 4001));

    // The owner disables an account.
    let (jo, _) = app.user("jo", "member").await;
    let mut ws = connect(&app, address, token(&jo)).await;
    let jo_id = app.principal(&jo).await.user_id;
    let (status, _, body) = app
        .send(
            "PATCH",
            &format!("/api/v1/users/{jo_id}"),
            Some(json!({"is_disabled": true})),
            Some(&owner),
        )
        .await;
    assert!(status.is_success(), "{status} {body}");
    assert_eq!(closing(&mut ws).await, ("signed_out".to_owned(), 4001));

    // Changing a password signs out the account's other devices, and leaves this one.
    let (laptop, profile) = app.user("pat", "member").await;
    let phone = app.sign_in("pat").await;
    let mut laptop_ws = connect(&app, address, token(&laptop)).await;
    let mut phone_ws = connect(&app, address, token(&phone)).await;
    let (status, _, body) = app
        .send(
            "POST",
            "/api/v1/auth/change-password",
            Some(json!({
                "current_password": common::PASSWORD,
                "new_password": "a brand new long passphrase",
            })),
            Some(token(&laptop)),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    assert_eq!(
        closing(&mut phone_ws).await,
        ("signed_out".to_owned(), 4001)
    );
    app.events.bus.publish(Event::WatchStateChanged {
        profile_id: profile["id"].as_str().unwrap().to_owned(),
        by_device_id: "dev_elsewhere".into(),
    });
    assert_eq!(
        next_event(&mut laptop_ws).await["type"],
        "watch_state.changed"
    );
    assert_eq!(app.events.bus.subscriptions(), 1);
}

#[tokio::test]
async fn a_device_signed_out_some_other_way_goes_at_the_next_check() {
    let mut settings = quick();
    settings.recheck_every = Duration::from_millis(200);
    let (app, address) = app_with(settings).await;
    // Here straight in the database, as a used refresh token coming back or a cookie sign-out would.
    let (kim, _) = app.user("kim", "member").await;
    let mut ws = connect(&app, address, token(&kim)).await;
    app.db
        .revoke_device(kim["device_id"].as_str().unwrap())
        .await
        .unwrap();
    assert_eq!(closing(&mut ws).await, ("signed_out".to_owned(), 4001));
    wait_for("every connection gone", || {
        app.events.bus.subscriptions() == 0
    })
    .await;
}

#[tokio::test]
async fn a_device_has_one_connection_and_a_new_one_replaces_the_old() {
    let (app, address) = app_with(quick()).await;
    let owner = token(app.owner.as_ref().unwrap()).to_owned();
    let mut first = connect(&app, address, &owner).await;
    let _second = connect(&app, address, &owner).await;
    assert_eq!(closing(&mut first).await, ("replaced".to_owned(), 4002));
    wait_for("one connection left", || {
        app.events.bus.subscriptions() == 1
    })
    .await;
}

#[tokio::test]
async fn a_client_that_stops_answering_is_closed_at_the_idle_limit() {
    let mut settings = quick();
    settings.heartbeat = Duration::from_millis(100);
    settings.idle_timeout = Duration::from_millis(400);
    let (app, address) = app_with(settings).await;
    let owner = token(app.owner.as_ref().unwrap()).to_owned();
    let (sam, _) = app.user("sam", "member").await;

    // This one reads, so its pongs go back.
    let mut awake = connect(&app, address, &owner).await;
    let pings = tokio::spawn(async move {
        let mut pings = 0;
        let until = Instant::now() + Duration::from_millis(1500);
        while Instant::now() < until {
            match tokio::time::timeout(Duration::from_millis(200), awake.next()).await {
                Ok(Some(Ok(Message::Ping(_)))) => pings += 1,
                Ok(Some(Ok(_))) | Err(_) => {}
                Ok(other) => panic!("the reading client lost its connection: {other:?}"),
            }
        }
        (pings, awake)
    });
    // This one opens, then never reads again, so it never answers a ping.
    let asleep = connect(&app, address, token(&sam)).await;
    wait_for("two connections", || app.events.bus.subscriptions() == 2).await;
    let started = Instant::now();
    wait_for("the silent one closed", || {
        app.events.bus.subscriptions() == 1
    })
    .await;
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "{:?}",
        started.elapsed()
    );
    let (pings, mut awake) = pings.await.unwrap();
    assert!(pings >= 5, "{pings} pings");
    assert_eq!(app.events.bus.subscriptions(), 1);
    awake.send(Message::Close(None)).await.unwrap();
    drop(asleep);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_client_that_stops_reading_is_dropped_at_its_queue_bound_and_a_reader_is_not() {
    let mut settings = quick();
    settings.queue_capacity = 16;
    let (app, address) = app_with(settings).await;
    let films = library(&app, "Films").await;
    let library_id = films["id"].as_str().unwrap().to_owned();
    let owner = token(app.owner.as_ref().unwrap()).to_owned();
    let second = app
        .send(
            "POST",
            "/api/v1/auth/password",
            Some(json!({
                "username": "owner",
                "password": OWNER_PASSWORD,
                "device_name": "Tablet",
                "platform": "ios",
            })),
            None,
        )
        .await
        .2;

    // The reader counts every scan event it gets, and shows how far it has got.
    let mut reader = connect(&app, address, &owner).await;
    let read = Arc::new(AtomicU64::new(0));
    let counted = tokio::spawn({
        let read = read.clone();
        async move {
            let mut seen = 0u64;
            loop {
                let event = next_event(&mut reader).await;
                if event["type"] == "library.scan_progressed" {
                    seen += 1;
                    read.store(seen, Ordering::SeqCst);
                    if event["data"]["scan"]["state"] == "finished" {
                        return (seen, reader);
                    }
                }
            }
        }
    });
    // The other takes a tiny receive buffer, opens, and never reads again.
    let socket = TcpSocket::new_v4().unwrap();
    socket.set_recv_buffer_size(4096).unwrap();
    let stream = socket.connect(address).await.unwrap();
    let ticket = ticket(&app, token(&second)).await;
    let stuck = open_on(stream, address, &format!("?ticket={ticket}"), None)
        .await
        .unwrap();
    wait_for("two connections", || app.events.bus.subscriptions() == 2).await;

    // Large events until the stuck one is dropped: its socket fills, then its queue, which never grows
    // past 16. Each is published only once the reader has read all but `AHEAD` of the ones before, so at
    // most `AHEAD` (half its queue) are ever on their way to the reader. However slowly this machine runs
    // the reader, its queue can't fill, and only the client that stopped reading can be dropped. Pacing by
    // the clock instead let a busy CI runner drop the reader as too slow.
    const AHEAD: u64 = 8;
    let padding = "j".repeat(4096);
    let mut sent = 0u64;
    while app.events.bus.subscriptions() == 2 {
        assert!(sent < 20_000, "the stuck client was never dropped");
        let deadline = Instant::now() + WAIT;
        while sent - read.load(Ordering::SeqCst) >= AHEAD {
            assert!(Instant::now() < deadline, "the reader stopped reading");
            tokio::task::yield_now().await;
        }
        app.events.bus.publish(Event::ScanProgressed(ScanProgress {
            library_id: library_id.clone(),
            job_id: Some(padding.clone()),
            state: ScanState::Running,
            files_seen: sent,
            files_done: sent,
            files_expected: None,
        }));
        sent += 1;
    }
    assert_eq!(app.events.bus.subscriptions(), 1);
    // The reader is still there, and got every one.
    app.events.bus.publish(Event::ScanProgressed(ScanProgress {
        library_id: library_id.clone(),
        job_id: None,
        state: ScanState::Finished,
        files_seen: sent,
        files_done: sent,
        files_expected: None,
    }));
    let (seen, _reader) = tokio::time::timeout(WAIT, counted).await.unwrap().unwrap();
    assert_eq!(seen, sent + 1);
    drop(stuck);
}

fn assert_library(event: &Value, library_id: &Value, change: &str) {
    assert_eq!(event["type"], "library.changed", "{event}");
    assert_eq!(
        event["data"]["library"]["library_id"], *library_id,
        "{event}"
    );
    assert_eq!(event["data"]["library"]["change"], change, "{event}");
}

async fn grant_only(app: &App, profile: &Value, library: &Value) {
    let (status, _, _) = app
        .call(
            "PUT",
            &format!(
                "/api/v1/profiles/{}/library-access",
                profile["id"].as_str().unwrap()
            ),
            Some(json!({"all_libraries": false, "library_ids": [library["id"]]})),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn library_changes_reach_those_who_may_reach_the_library_even_once_its_deleted() {
    let (app, address) = app_with(quick()).await;
    let owner = token(app.owner.as_ref().unwrap()).to_owned();
    let mut owner_ws = connect(&app, address, &owner).await;
    let first = library(&app, "first").await;
    let second = library(&app, "second").await;
    assert_library(&next_event(&mut owner_ws).await, &first["id"], "created");
    assert_library(&next_event(&mut owner_ws).await, &second["id"], "created");

    let (guest, guest_profile) = app.user("gail", "guest").await;
    grant_only(&app, &guest_profile, &first).await;
    let mut guest_ws = connect(&app, address, token(&guest)).await;

    // A rename of the library the guest can't reach goes to the owner only: the guest's first
    // event is the second rename.
    for library in [&second, &first] {
        let uri = format!("/api/v1/libraries/{}", library["id"].as_str().unwrap());
        let (status, _, body) = app
            .call("PATCH", &uri, Some(json!({"name": "Renamed"})), true)
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_library(&next_event(&mut owner_ws).await, &library["id"], "updated");
    }
    assert_library(&next_event(&mut guest_ws).await, &first["id"], "updated");

    // A folder added, then the library deleted: the guest hears of the deletion though its grant
    // went with the library.
    let more = app.media.join("first-more");
    std::fs::create_dir_all(&more).unwrap();
    let uri = format!("/api/v1/libraries/{}", first["id"].as_str().unwrap());
    let (status, _, body) = app
        .call(
            "POST",
            &format!("{uri}/folders"),
            Some(json!({"path": more.to_str().unwrap()})),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let (status, _, _) = app.call("DELETE", &uri, None, true).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    for ws in [&mut owner_ws, &mut guest_ws] {
        assert_library(&next_event(ws).await, &first["id"], "folders_changed");
        assert_library(&next_event(ws).await, &first["id"], "deleted");
    }

    // The second library's deletion doesn't reach the guest: its next event is a later change to a
    // library it was granted since.
    let (status, _, _) = app
        .call(
            "DELETE",
            &format!("/api/v1/libraries/{}", second["id"].as_str().unwrap()),
            None,
            true,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_library(&next_event(&mut owner_ws).await, &second["id"], "deleted");
    let third = library(&app, "third").await;
    grant_only(&app, &guest_profile, &third).await;
    let (status, _, _) = app
        .call(
            "PATCH",
            &format!("/api/v1/libraries/{}", third["id"].as_str().unwrap()),
            Some(json!({"name": "Third"})),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_library(&next_event(&mut guest_ws).await, &third["id"], "updated");
}
