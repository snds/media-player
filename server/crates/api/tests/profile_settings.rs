//! SRV-294: a profile's personal settings, kept on the server so every device of the profile sees them.
//! Who may read and save them, what's checked, what's kept, the quality ceiling against the profile's
//! limit, what a child may change, the event, and the defaults they give a play start. The policy walk
//! (`policy_walk.rs`) and the role walk (`security.rs`) also call both routes.

mod common;

use std::net::SocketAddr;
use std::time::Duration;

use axum::http::StatusCode;
use common::playback::{
    FakeProbe, FakeServer, add_file, clip, fake_server, hdr10_hevc_mkv, hdr10_tv, library,
    mac_report, start_body,
};
use common::{App, assert_problem, token};
use futures_util::StreamExt;
use mp_api::{EventSettings, KnownAbilities};
use mp_config::Layers;
use mp_events::Event;
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;

fn uri(profile: &str) -> String {
    format!("/api/v1/profiles/{profile}/settings")
}

/// A full document, as an app would send it.
fn doc() -> Value {
    json!({
        "version": 1,
        "subtitles": {"size": "large", "colour": "yellow", "background": "solid", "edge": "outline"},
        "quality_cap_kbps": 4000,
        "audio_language": "pt-br",
        "subtitle_language": "en",
    })
}

async fn read(app: &App, bearer: &str, profile: &str) -> (StatusCode, Value) {
    let (status, _, body) = app.send("GET", &uri(profile), None, Some(bearer)).await;
    (status, body)
}

async fn save(app: &App, bearer: &str, profile: &str, body: Value) -> (StatusCode, Value) {
    let (status, _, body) = app
        .send("PUT", &uri(profile), Some(body), Some(bearer))
        .await;
    (status, body)
}

fn owner(app: &App) -> String {
    token(app.owner.as_ref().unwrap()).to_owned()
}

fn id(v: &Value) -> String {
    v["id"].as_str().unwrap().to_owned()
}

/// Sam, a member, with a child's profile Mia on his account and Mia's TV; and Ann, another member.
struct Home {
    app: App,
    sam: Value,
    sam_profile: String,
    mia_profile: String,
    mia_tv: Value,
    ann: Value,
    ann_profile: String,
}

async fn home_with(app: App) -> Home {
    let (sam, profile) = app.user("sam", "member").await;
    let (status, _, mia) = app
        .send(
            "POST",
            &format!(
                "/api/v1/users/{}/profiles",
                profile["user_id"].as_str().unwrap()
            ),
            Some(json!({"name": "Mia", "is_child": true, "rating_ceiling_age": 7})),
            Some(token(&sam)),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{mia}");
    let mia_tv = app.pair(token(&sam), &id(&mia), false).await;
    let (ann, ann_profile) = app.user("ann", "member").await;
    Home {
        sam_profile: id(&profile),
        mia_profile: id(&mia),
        app,
        sam,
        mia_tv,
        ann,
        ann_profile: id(&ann_profile),
    }
}

async fn home() -> Home {
    home_with(common::claimed(Layers::default()).await).await
}

#[tokio::test]
async fn a_profile_reads_the_defaults_then_what_it_saved() {
    let h = home().await;
    let (app, sam) = (&h.app, token(&h.sam));
    let (status, body) = read(app, sam, &h.sam_profile).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body,
        json!({
            "version": 1,
            "subtitles": {"size": "medium", "colour": "white", "background": "see_through", "edge": "none"},
            "quality_cap_kbps": null,
            "audio_language": null,
            "subtitle_language": null,
        })
    );
    let (status, saved) = save(app, sam, &h.sam_profile, doc()).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["audio_language"], "pt-BR", "tidied");
    let (_, again) = read(app, sam, &h.sam_profile).await;
    assert_eq!(again, saved);
    // Another device of the same profile reads the same.
    let tablet = app.sign_in("sam").await;
    let (_, there) = read(app, token(&tablet), &h.sam_profile).await;
    assert_eq!(there, saved);
}

#[tokio::test]
async fn only_the_account_and_those_who_manage_it_reach_a_profiles_settings() {
    let h = home().await;
    let app = &h.app;
    let (sam, ann) = (token(&h.sam), token(&h.ann));

    // Another account's profile reads as one that doesn't exist, both ways.
    for profile in [h.sam_profile.as_str(), h.mia_profile.as_str()] {
        for (method, body) in [("GET", None), ("PUT", Some(doc()))] {
            let (status, headers, problem) = app
                .send(method, &uri(profile), body.clone(), Some(ann))
                .await;
            assert_problem(&headers, &problem, status, "REQUEST.NOT_FOUND");
            let (other, _, made_up) = app.send(method, &uri("prf_made_up"), body, Some(ann)).await;
            assert_eq!((status, &problem["title"]), (other, &made_up["title"]));
        }
    }
    let (_, untouched) = read(app, sam, &h.sam_profile).await;
    assert_eq!(untouched["quality_cap_kbps"], Value::Null);

    // Sam manages his account's child profile from his phone.
    let (status, body) = save(app, sam, &h.mia_profile, doc()).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // Mia's TV reads its own, but not Sam's.
    let mia = token(&h.mia_tv);
    let (status, body) = read(app, mia, &h.mia_profile).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["quality_cap_kbps"], 4000);
    let (status, _) = read(app, mia, &h.sam_profile).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = save(app, mia, &h.sam_profile, doc()).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // A TV paired to Sam's own profile reads and saves that one only.
    let tv = app.pair(sam, &h.sam_profile, false).await;
    let (status, _) = save(app, token(&tv), &h.sam_profile, doc()).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = read(app, token(&tv), &h.mia_profile).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Nothing here wrote to the audit log: these are the account's own profiles.
    let log = app.db.audit_page(None, 200).await.unwrap();
    assert!(
        !log.iter().any(|e| e.action == "profile.settings_changed"),
        "{log:?}"
    );
}

#[tokio::test]
async fn an_admin_reads_and_saves_them_for_accounts_it_manages() {
    let h = home().await;
    let app = &h.app;
    let (admin, admin_profile) = app.user("ada", "admin").await;
    let admin = token(&admin);
    let (status, body) = save(app, admin, &h.ann_profile, doc()).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, anns) = read(app, token(&h.ann), &h.ann_profile).await;
    assert_eq!(anns["subtitles"]["colour"], "yellow");
    let (status, _) = read(app, admin, &h.mia_profile).await;
    assert_eq!(status, StatusCode::OK);

    // Another account's settings changed by an admin are in the audit log.
    let log = app.db.audit_page(None, 200).await.unwrap();
    let changed: Vec<_> = log
        .iter()
        .filter(|e| e.action == "profile.settings_changed")
        .collect();
    assert_eq!(changed.len(), 1, "{log:?}");
    assert_eq!(
        changed[0].target_id.as_deref(),
        Some(h.ann_profile.as_str())
    );

    // An admin doesn't manage the owner, as everywhere else; the owner manages admins.
    let (_, _, session) = app.call("GET", "/api/v1/auth/session", None, true).await;
    let owner_profile = session["profile"]["id"].as_str().unwrap().to_owned();
    let (status, _) = read(app, admin, &owner_profile).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = save(app, &owner(app), &id(&admin_profile), doc()).await;
    assert_eq!(status, StatusCode::OK);
    // A member manages no one else.
    let (status, _) = read(app, token(&h.sam), &id(&admin_profile)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_save_is_checked_and_capped() {
    let h = home().await;
    let (app, sam) = (&h.app, token(&h.sam));
    let p = &h.sam_profile;

    let mut bad = doc();
    bad["subtitles"]["background"] = json!("see-through");
    bad["quality_cap_kbps"] = json!(-5);
    bad["audio_language"] = json!("English");
    let (status, problem) = save(app, sam, p, bad).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{problem}");
    assert_eq!(problem["code"], "REQUEST.INVALID");
    assert_eq!(
        problem["errors"],
        json!([
            {"field": "subtitles.background", "code": "REQUEST.OUT_OF_RANGE"},
            {"field": "quality_cap_kbps", "code": "REQUEST.OUT_OF_RANGE"},
            {"field": "audio_language", "code": "REQUEST.INVALID"},
        ])
    );
    let (status, problem) = save(app, sam, p, json!({"subtitles": doc()["subtitles"]})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(problem["errors"][0]["field"], "version");
    let (status, problem) = save(app, sam, p, json!(["not", "an", "object"])).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(problem["code"], "REQUEST.INVALID_BODY");

    let mut big = doc();
    big["notes"] = json!("x".repeat(9 * 1024));
    let (status, headers, problem) = app.send("PUT", &uri(p), Some(big), Some(sam)).await;
    assert_problem(&headers, &problem, status, "REQUEST.TOO_LARGE");
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);

    // Nothing refused was kept.
    let (_, now) = read(app, sam, p).await;
    assert_eq!(now["subtitles"]["background"], "see_through");
    assert!(now.get("notes").is_none());
}

#[tokio::test]
async fn fields_a_newer_app_wrote_survive_an_older_apps_save() {
    let h = home().await;
    let (app, sam) = (&h.app, token(&h.sam));
    let p = &h.sam_profile;
    let mut newer = doc();
    newer["version"] = json!(2);
    newer["dialogue_boost"] = json!({"level": 3});
    newer["subtitles"]["font"] = json!("serif");
    let (status, body) = save(app, sam, p, newer).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let mut older = doc();
    older["subtitles"]["size"] = json!("small");
    older["audio_language"] = Value::Null;
    let (status, body) = save(app, sam, p, older).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, got) = read(app, sam, p).await;
    assert_eq!(got["dialogue_boost"], json!({"level": 3}));
    assert_eq!(got["subtitles"]["font"], "serif");
    assert_eq!(got["subtitles"]["size"], "small");
    assert_eq!(got["audio_language"], Value::Null);
    assert_eq!(got["version"], 2);
}

#[tokio::test]
async fn the_quality_ceiling_never_exceeds_the_profiles_limit() {
    let app = common::claimed(Layers::default()).await;
    // A guest's profile is limited to 8 Mbps by its role.
    let (guest, profile) = app.user("gus", "guest").await;
    let (guest, p) = (token(&guest), id(&profile));
    assert_eq!(profile["max_bitrate_kbps"], 8000);

    // Above the limit is refused, not quietly lowered, so the app can say why.
    let mut fast = doc();
    fast["quality_cap_kbps"] = json!(20_000);
    let (status, problem) = save(&app, guest, &p, fast.clone()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{problem}");
    assert_eq!(problem["code"], "PROFILE.QUALITY_ABOVE_LIMIT");
    assert_eq!(problem["errors"][0]["field"], "quality_cap_kbps");
    // An admin is held to it too: the limit is what to change.
    let (status, problem) = save(&app, &owner(&app), &p, fast.clone()).await;
    assert_eq!(problem["code"], "PROFILE.QUALITY_ABOVE_LIMIT", "{status}");

    fast["quality_cap_kbps"] = json!(8000);
    let (status, _) = save(&app, guest, &p, fast).await;
    assert_eq!(status, StatusCode::OK);

    // The limit is lowered later: what's read is the limit, not what was saved.
    sqlx::query("UPDATE profiles SET max_bitrate_kbps = 3000 WHERE id = $1")
        .bind(&p)
        .execute(app.db.pool())
        .await
        .unwrap();
    let (_, got) = read(&app, guest, &p).await;
    assert_eq!(got["quality_cap_kbps"], 3000);
    // Raised again, the saved choice is back.
    sqlx::query("UPDATE profiles SET max_bitrate_kbps = 10000 WHERE id = $1")
        .bind(&p)
        .execute(app.db.pool())
        .await
        .unwrap();
    let (_, got) = read(&app, guest, &p).await;
    assert_eq!(got["quality_cap_kbps"], 8000);
}

#[tokio::test]
async fn a_child_changes_only_how_its_subtitles_look() {
    let h = home().await;
    let app = &h.app;
    let (sam, mia) = (token(&h.sam), token(&h.mia_tv));
    let p = &h.mia_profile;
    // A grown-up sets a ceiling and languages.
    let (status, _) = save(app, sam, p, doc()).await;
    assert_eq!(status, StatusCode::OK);

    // The child sends back what's there, with a bigger text size.
    let (_, mut mine) = read(app, mia, p).await;
    mine["subtitles"]["size"] = json!("largest");
    mine["subtitles"]["background"] = json!("none");
    let (status, body) = save(app, mia, p, mine.clone()).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["subtitles"]["size"], "largest");

    // Anything else is locked to it.
    for (field, value) in [
        ("quality_cap_kbps", json!(20_000)),
        ("quality_cap_kbps", Value::Null),
        ("audio_language", json!("fr")),
        ("subtitle_language", Value::Null),
        ("added_by_a_newer_app", json!(1)),
    ] {
        let mut changed = mine.clone();
        changed[field] = value;
        let (status, headers, problem) = app.send("PUT", &uri(p), Some(changed), Some(mia)).await;
        assert_problem(&headers, &problem, status, "PROFILE.SETTING_LOCKED");
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(problem["errors"][0]["field"], field);
    }
    let (_, now) = read(app, mia, p).await;
    assert_eq!(now["quality_cap_kbps"], 4000);
    assert_eq!(now["audio_language"], "pt-BR");
    assert_eq!(now["subtitles"]["size"], "largest");

    // The grown-up still changes the rest.
    let mut lower = now.clone();
    lower["quality_cap_kbps"] = json!(1500);
    let (status, body) = save(app, sam, p, lower).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["subtitles"]["size"], "largest",
        "the child's choice stays"
    );
    let (_, now) = read(app, mia, p).await;
    assert_eq!(now["quality_cap_kbps"], 1500);
}

// --- The event ---

type Ws = WebSocketStream<TcpStream>;

async fn served(app: &App) -> SocketAddr {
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
    address
}

async fn next_event(ws: &mut Ws) -> Value {
    loop {
        let message = tokio::time::timeout(Duration::from_secs(10), ws.next())
            .await
            .expect("an event in time")
            .expect("the connection still open")
            .expect("a readable message");
        if let Message::Text(text) = message {
            return serde_json::from_str(text.as_str()).unwrap();
        }
    }
}

async fn connect(app: &App, address: SocketAddr, tokens: &Value) -> Ws {
    let (status, _, body) = app
        .send("POST", "/api/v1/events/tickets", None, Some(token(tokens)))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let url = format!("ws://{address}{}", body["url"].as_str().unwrap());
    let socket = TcpStream::connect(address).await.unwrap();
    let (mut ws, _) = tokio_tungstenite::client_async(url, socket).await.unwrap();
    assert_eq!(next_event(&mut ws).await["type"], "connection.ready");
    ws
}

/// The profile named in the next `profile.settings_changed` this connection gets.
async fn next_settings_change(ws: &mut Ws) -> String {
    let event = next_event(ws).await;
    assert_eq!(event["type"], "profile.settings_changed", "{event}");
    event["data"]["profile_settings"]["profile_id"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[tokio::test]
async fn a_save_tells_the_accounts_other_devices_that_may_read_it() {
    let app = common::claimed_with_events(
        Layers::default(),
        EventSettings {
            heartbeat: Duration::from_secs(30),
            idle_timeout: Duration::from_secs(60),
            recheck_every: Duration::from_secs(30),
            ticket_life: Duration::from_secs(30),
            queue_capacity: 64,
        },
    )
    .await;
    let h = home_with(app).await;
    let app = &h.app;
    let address = served(app).await;
    let tablet = app.sign_in("sam").await;
    let tablet_device = app.principal(&tablet).await.device_id;
    let mut sam_phone = connect(app, address, &h.sam).await;
    let mut sam_tablet = connect(app, address, &tablet).await;
    let mut mia_tv = connect(app, address, &h.mia_tv).await;
    let mut ann = connect(app, address, &h.ann).await;

    // Sam saves his own from the tablet: his phone hears, the tablet doesn't, nor do Mia's TV or Ann.
    let (status, _) = save(app, token(&tablet), &h.sam_profile, doc()).await;
    assert_eq!(status, StatusCode::OK);
    let event = next_event(&mut sam_phone).await;
    assert_eq!(event["type"], "profile.settings_changed", "{event}");
    assert_eq!(
        event["data"]["profile_settings"],
        json!({"profile_id": h.sam_profile, "by_device_id": tablet_device})
    );

    // Sam saves Mia's from the phone: the tablet and Mia's TV hear.
    let (status, _) = save(app, token(&h.sam), &h.mia_profile, doc()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(next_settings_change(&mut sam_tablet).await, h.mia_profile);
    assert_eq!(next_settings_change(&mut mia_tv).await, h.mia_profile);

    // A marker every connection of these accounts would get, so what came before it is known.
    let ann_user = app.principal(&h.ann).await.user_id;
    let sam_user = app.principal(&h.sam).await.user_id;
    for (user, profile) in [(&sam_user, &h.mia_profile), (&ann_user, &h.ann_profile)] {
        app.events.bus.publish(Event::ProfileSettingsChanged {
            user_id: user.clone(),
            profile_id: profile.clone(),
            by_device_id: "dev_marker".to_owned(),
        });
    }
    // Ann heard nothing of Sam's account; the tablet nothing of its own save; Mia's TV nothing of Sam's.
    assert_eq!(next_settings_change(&mut ann).await, h.ann_profile);
    assert_eq!(next_settings_change(&mut sam_tablet).await, h.mia_profile);
    assert_eq!(next_settings_change(&mut mia_tv).await, h.mia_profile);
    assert_eq!(next_settings_change(&mut sam_phone).await, h.mia_profile);
}

// --- Play start ---

/// The track the plan's audio step uses.
fn audio_track(answer: &Value) -> u64 {
    let audio = &answer["plan"]["audio"];
    audio
        .as_object()
        .and_then(|o| o.values().next())
        .and_then(|step| step["track"].as_u64())
        .unwrap_or_else(|| panic!("no audio track in {answer}"))
}

fn reason_codes(answer: &Value) -> Vec<String> {
    answer["reasons"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["code"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn a_play_start_takes_the_saved_quality_and_audio_language_when_the_client_sends_none() {
    // An HDR10 film of 40 Mbps with English sound first and French second.
    let mut film = hdr10_hevc_mkv();
    let mut french = film.audio[0].clone();
    french.index = 2;
    french.default = false;
    french.language = Some("fre".to_owned());
    film.audio.push(french);
    let probe = FakeProbe::new([("film.mkv".to_owned(), film)]);
    let FakeServer {
        playback,
        folder: _folder,
    } = fake_server(KnownAbilities::from_report(mac_report()), probe);
    let app = common::claimed_with(Layers::default(), playback).await;
    let library = library(&app, "films").await;
    let file = add_file(&app, &library, "film.mkv", &clip()).await;
    let owner = owner(&app);
    let (_, _, session) = app.call("GET", "/api/v1/auth/session", None, true).await;
    let profile = session["profile"]["id"].as_str().unwrap().to_owned();
    let start = || start_body(&file, &hdr10_tv());

    // Nothing saved: the film plays as it is, in English.
    let (status, _, plain) = app.start_session(&owner, start()).await;
    assert_eq!(status, StatusCode::CREATED, "{plain}");
    assert_eq!(plain["mode"], "direct_play");
    assert_eq!(audio_track(&plain), 1);
    assert!(!reason_codes(&plain).contains(&"POLICY.QUALITY_LIMIT".to_owned()));

    // Saved: up to 8 Mbps, in French.
    let mut settings = doc();
    settings["quality_cap_kbps"] = json!(8000);
    settings["audio_language"] = json!("fr");
    let (status, _) = save(&app, &owner, &profile, settings).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, chosen) = app.start_session(&owner, start()).await;
    assert_eq!(status, StatusCode::CREATED, "{chosen}");
    assert_eq!(chosen["mode"], "transcode", "{chosen}");
    assert!(
        reason_codes(&chosen).contains(&"POLICY.QUALITY_LIMIT".to_owned()),
        "{chosen}"
    );
    assert_eq!(audio_track(&chosen), 2);

    // What the client sends wins.
    let mut own = start();
    own["choice"] = serde_json::to_value(core_decision::UserChoice {
        audio_track: Some(1),
        quality_cap_kbps: Some(100_000),
        ..Default::default()
    })
    .unwrap();
    let (status, _, theirs) = app.start_session(&owner, own).await;
    assert_eq!(status, StatusCode::CREATED, "{theirs}");
    assert_eq!(theirs["mode"], "direct_play");
    assert_eq!(audio_track(&theirs), 1);

    // A language the film's default track is already in asks for nothing.
    let mut english = doc();
    english["quality_cap_kbps"] = Value::Null;
    english["audio_language"] = json!("en-GB");
    save(&app, &owner, &profile, english).await;
    let (_, _, again) = app.start_session(&owner, start()).await;
    assert_eq!(again["mode"], "direct_play", "{again}");
    assert_eq!(audio_track(&again), 1);
    app.playback.stop_all().await;
}
