//! SRV-060: starting a playback session through the real route, with no FFmpeg.
//!
//! The abilities and a film's facts are written by hand here, and the sessions are real ones that have
//! nothing to run. `tests/playback_ffmpeg.rs` has the same route with real FFmpeg and real bytes.

mod common;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use axum::http::{StatusCode, header};
use common::playback::{
    self as fixtures, FakeProbe, FakeServer, add_file, clip, dv_profile8_device, fake_server,
    folder_of, hdr10_hevc_mkv, hdr10_tv, library, mac_report, report, sdr_browser, sdr_h264_mkv,
    sdr_h264_mp4, software_report, start_body, store_row,
};
use common::{App, assert_problem, token};
use core_mediainfo::{MediaInfo, SubFormat, SubtitleTrack, VideoCodec};
use mp_api::{KnownAbilities, Playback, ProbeFailure};
use mp_config::Layers;
use serde_json::{Value, json};

const GOLDEN: &str = "tests/golden/playback_sessions.json";

fn golden_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(GOLDEN)
}

/// An app with these films in a library, each named after its key.
async fn app_with(
    known: KnownAbilities,
    films: Vec<(&'static str, MediaInfo)>,
) -> (App, Keep, BTreeMap<&'static str, String>) {
    let probe = FakeProbe::new(films.iter().map(|(n, m)| (format!("{n}.mkv"), m.clone())));
    let FakeServer { playback, folder } = fake_server(known, probe);
    let app = common::claimed_with(Layers::default(), playback).await;
    let library = library(&app, "films").await;
    let bytes = clip();
    let mut ids = BTreeMap::new();
    for (name, _) in films {
        ids.insert(
            name,
            add_file(&app, &library, &format!("{name}.mkv"), &bytes).await,
        );
    }
    (app, Keep { _folder: folder }, ids)
}

/// Keeps the sessions' folder for as long as the test runs.
struct Keep {
    _folder: tempfile::TempDir,
}

fn owner(app: &App) -> String {
    token(app.owner.as_ref().unwrap()).to_owned()
}

/// What a golden row holds, from a real answer.
fn row_of(status: StatusCode, body: &Value, file_id: &str) -> Value {
    let session = body["session_id"].as_str().unwrap_or("no session");
    let play = body["urls"]["play"]
        .as_str()
        .map(|p| p.replace(session, "{id}").replace(file_id, "{file}"));
    let reasons: Vec<&Value> = body["reasons"]
        .as_array()
        .map(|r| r.iter().map(|r| &r["code"]).collect())
        .unwrap_or_default();
    json!({
        "http": status.as_u16(),
        "mode": body["mode"],
        "play": play,
        "video": body["plan"]["video"],
        "audio": body["plan"]["audio"],
        "picture": body["plan"]["expected"]["picture"],
        "atmos": body["plan"]["expected"]["has_atmos"],
        "reasons": reasons,
    })
}

type MakeReport = fn() -> mp_transcode::SelfTest;

fn servers() -> [(&'static str, MakeReport); 2] {
    [("mac", mac_report), ("software", software_report)]
}

/// Every row, asked through the route, in a stable order.
async fn answers_now() -> BTreeMap<String, Value> {
    let mut out = BTreeMap::new();
    for (server, make_report) in servers() {
        let known = KnownAbilities::from_report(make_report());
        let (app, _keep, ids) = app_with(known, fixtures::films()).await;
        let bearer = owner(&app);
        for (device_name, caps) in fixtures::devices() {
            for (film, file_id) in &ids {
                let (status, _, body) =
                    app.start_session(&bearer, start_body(file_id, &caps)).await;
                out.insert(
                    format!("{server} / {device_name} / {film}"),
                    row_of(status, &body, file_id),
                );
            }
        }
        app.playback.stop_all().await;
    }
    out
}

fn differences(expected: &BTreeMap<String, Value>, got: &BTreeMap<String, Value>) -> Vec<String> {
    let mut out = Vec::new();
    for (key, want) in expected {
        match got.get(key) {
            None => out.push(format!("{key}: no answer")),
            Some(found) if found != want => {
                out.push(format!("{key}:\n  stored: {want}\n  now:    {found}"));
            }
            _ => {}
        }
    }
    for key in got.keys() {
        if !expected.contains_key(key) {
            out.push(format!("{key}: not in the file"));
        }
    }
    out
}

fn stored() -> BTreeMap<String, Value> {
    let text = std::fs::read_to_string(golden_path()).expect("the golden file exists");
    serde_json::from_str(&text).expect("the golden file is JSON")
}

#[tokio::test]
async fn golden_mode_urls_and_reasons_for_each_capability_report() {
    let got = answers_now().await;
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        let lines: Vec<String> = got
            .iter()
            .map(|(key, row)| format!("  {}: {row}", Value::from(key.as_str())))
            .collect();
        let text = format!("{{\n{}\n}}\n", lines.join(",\n"));
        std::fs::write(golden_path(), text).unwrap();
    }
    let problems = differences(&stored(), &got);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert_eq!(got.len(), 2 * 5 * 6);
}

/// The table has to be able to fail. Three wrong plans, each from a different way of being wrong, go through
/// the same route and the same comparison, and each has to show up.
#[tokio::test]
async fn golden_negative_control_a_wrong_plan_fails_the_comparison() {
    let stored = stored();
    let compare = async |known: KnownAbilities,
                         films: Vec<(&'static str, MediaInfo)>,
                         caps: core_capabilities::DeviceCaps,
                         key: &str,
                         film: &'static str| {
        let (app, _keep, ids) = app_with(known, films).await;
        let (status, _, body) = app
            .start_session(&owner(&app), start_body(&ids[film], &caps))
            .await;
        let got = BTreeMap::from([(key.to_owned(), row_of(status, &body, &ids[film]))]);
        let want = BTreeMap::from([(key.to_owned(), stored[key].clone())]);
        app.playback.stop_all().await;
        differences(&want, &got)
    };

    // A control that this comparison passes when nothing is wrong, or the three below prove nothing.
    let key = "mac / dv_profile8_device / dv_profile7_mkv";
    let right = compare(
        KnownAbilities::from_report(mac_report()),
        fixtures::films(),
        dv_profile8_device(),
        key,
        "dv_profile7_mkv",
    )
    .await;
    assert_eq!(right, Vec::<String>::new());

    // The server says it can't rewrite Dolby Vision, so the same device gets its base layer.
    let mut no_rewrite = mac_report();
    no_rewrite.dv_rewrite = Err("failed its self-test".into());
    let wrong = compare(
        KnownAbilities::from_report(no_rewrite),
        fixtures::films(),
        dv_profile8_device(),
        key,
        "dv_profile7_mkv",
    )
    .await;
    assert_eq!(
        wrong.len(),
        1,
        "a server that can't rewrite passed: {wrong:?}"
    );

    // The file's facts lie: profile 7 read as plain HDR10.
    let mut lying = fixtures::films();
    for (name, media) in &mut lying {
        if *name == "dv_profile7_mkv" {
            *media = hdr10_hevc_mkv();
        }
    }
    let wrong = compare(
        KnownAbilities::from_report(mac_report()),
        lying,
        dv_profile8_device(),
        key,
        "dv_profile7_mkv",
    )
    .await;
    assert_eq!(wrong.len(), 1, "wrong facts passed: {wrong:?}");

    // The device's report is another device's.
    let wrong = compare(
        KnownAbilities::from_report(mac_report()),
        fixtures::films(),
        sdr_browser(),
        key,
        "dv_profile7_mkv",
    )
    .await;
    assert_eq!(wrong.len(), 1, "another device's report passed: {wrong:?}");
}

/// SRV-218: the report decides, not who the device says it is. Two devices naming different makes and
/// models with the same report get the same plan.
#[tokio::test]
async fn the_devices_name_changes_nothing() {
    let (app, _keep, ids) =
        app_with(KnownAbilities::from_report(mac_report()), fixtures::films()).await;
    let bearer = owner(&app);
    for (device_name, caps) in fixtures::devices() {
        for file_id in ids.values() {
            let mut renamed = caps.clone();
            renamed.model.make = "Sony".to_owned();
            renamed.model.model = "XR-77A95L".to_owned();
            renamed.surface = "webos".to_owned();
            let (_, _, first) = app.start_session(&bearer, start_body(file_id, &caps)).await;
            let (_, _, second) = app
                .start_session(&bearer, start_body(file_id, &renamed))
                .await;
            assert_eq!(first["plan"], second["plan"], "{device_name}");
            assert_eq!(first["reasons"], second["reasons"], "{device_name}");
        }
    }
    app.playback.stop_all().await;
}

// --- Who may play ---

/// Matches a file to a film rated for every age, so a child's ceiling lets it through.
async fn rate_for_all_ages(app: &App, library_id: &str, file_id: &str) {
    use mp_db::{ContentRating, FieldSource, FileMatch, ItemFacts, MatchTarget, Sourced};
    let facts = ItemFacts {
        keys: vec![format!("t:{file_id}")],
        external_ids: Vec::new(),
        title: Sourced::new("A Film".into(), FieldSource::Nfo),
        sort_title: None,
        original_title: None,
        year: None,
        overview: None,
        content_rating: Some(Sourced::new(
            ContentRating {
                text: "G".into(),
                min_age: Some(0),
            },
            FieldSource::Nfo,
        )),
        season_number: None,
        episode_number: None,
        air_date: None,
        match_source: FieldSource::Nfo,
        confidence_pct: 95,
    };
    app.db
        .apply_file_match(&FileMatch {
            file_id: file_id.to_owned(),
            library_id: library_id.to_owned(),
            signature: "m".into(),
            edition: None,
            target: MatchTarget::Movie(facts),
        })
        .await
        .unwrap();
}

/// What someone who can't reach a file gets on both routes. It has to be what a made-up ID gets.
async fn looks_missing(app: &App, file_id: &str, bearer: &str, who: &str) {
    let caps = hdr10_tv();
    let (status, headers, mut body) = app.start_session(bearer, start_body(file_id, &caps)).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{who}: {body}");
    assert_problem(&headers, &body, status, "PLAYBACK.FILE_NOT_FOUND");
    let (_, _, mut made_up) = app
        .start_session(bearer, start_body("file_made_up", &caps))
        .await;
    body["correlation_id"] = Value::Null;
    made_up["correlation_id"] = Value::Null;
    assert_eq!(body, made_up, "{who}: an ID must reveal nothing");
    for method in ["GET", "HEAD"] {
        let uri = format!("/media/files/{file_id}");
        let (status, headers, body) = app.send(method, &uri, None, Some(bearer)).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{who} {method}: {body}");
        assert_eq!(body, Value::Null, "{who} {method}: a plain status");
        assert_eq!(headers.get(header::CONTENT_TYPE), None, "{who} {method}");
        assert_eq!(headers.get(header::ETAG), None, "{who} {method}");
    }
}

#[tokio::test]
async fn nobody_outside_the_library_can_tell_a_file_exists() {
    let films = vec![("film", hdr10_hevc_mkv())];
    let (app, _keep, ids) = app_with(KnownAbilities::from_report(mac_report()), films).await;
    let file = &ids["film"];

    // Another account, whose profile was only let into another library.
    let other_library = library(&app, "other").await;
    let (_, stranger_profile) = app.create_user("stranger", "member").await;
    let stranger = app.sign_in("stranger").await;
    app.grant(
        stranger_profile["id"].as_str().unwrap(),
        &[other_library["id"].as_str().unwrap()],
    )
    .await;
    looks_missing(&app, file, token(&stranger), "another account").await;

    // Another profile on an account that can reach it.
    let (member_user, _) = app.create_user("member", "member").await;
    let member = app.sign_in("member").await;
    let uri = format!(
        "/api/v1/users/{}/profiles",
        member_user["id"].as_str().unwrap()
    );
    let (status, _, second) = app
        .send(
            "POST",
            &uri,
            Some(json!({"name": "Den"})),
            Some(token(&member)),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{second}");
    app.grant(second["id"].as_str().unwrap(), &[]).await;
    let tablet = app
        .pair(token(&member), second["id"].as_str().unwrap(), false)
        .await;
    looks_missing(&app, file, token(&tablet), "another profile").await;

    // A child with no grant.
    let (_, child_profile) = app.create_user("kid", "child").await;
    let kid_tv = app
        .pair(
            token(app.owner.as_ref().unwrap()),
            child_profile["id"].as_str().unwrap(),
            false,
        )
        .await;
    looks_missing(&app, file, token(&kid_tv), "a child with no grant").await;

    // A guest, who reaches nothing unless told.
    let (guest, _) = app.user("guest", "guest").await;
    looks_missing(&app, file, token(&guest), "a guest").await;

    // A child stays held to what was granted by name, whatever the "all libraries" flag says. With a
    // grant, and the file matched to a film its ceiling allows (SRV-291), the same child gets in.
    sqlx::query("UPDATE profiles SET all_libraries = 1 WHERE id = $1")
        .bind(child_profile["id"].as_str().unwrap())
        .execute(app.db.pool())
        .await
        .unwrap();
    looks_missing(&app, file, token(&kid_tv), "a child flagged all-libraries").await;
    let (library_id,): (String,) =
        sqlx::query_as("SELECT library_id FROM media_files WHERE id = $1")
            .bind(file)
            .fetch_one(app.db.pool())
            .await
            .unwrap();
    app.grant(child_profile["id"].as_str().unwrap(), &[&library_id])
        .await;
    looks_missing(
        &app,
        file,
        token(&kid_tv),
        "a granted child, before the film has a rating",
    )
    .await;
    rate_for_all_ages(&app, &library_id, file).await;
    let (status, _, body) = app
        .start_session(token(&kid_tv), start_body(file, &hdr10_tv()))
        .await;
    assert_eq!(status, StatusCode::CREATED, "a granted child: {body}");

    // All those refusals started nothing.
    assert_eq!(app.playback.session_count(), 1);
    app.playback.stop_all().await;
}

/// Automation has no library scope, so to a tool a file doesn't exist either.
#[tokio::test]
async fn a_tool_reaches_no_file() {
    let films = vec![("film", hdr10_hevc_mkv())];
    let (app, _keep, ids) = app_with(KnownAbilities::from_report(mac_report()), films).await;
    // A tool's own tokens are SRV-221, which isn't built. This is a role, read afresh on every request.
    let (robot, profile) = app.user("robot", "member").await;
    sqlx::query("UPDATE users SET role = 'automation' WHERE id = (SELECT user_id FROM profiles WHERE id = $1)")
        .bind(profile["id"].as_str().unwrap())
        .execute(app.db.pool())
        .await
        .unwrap();
    assert!(app.principal(&robot).await.library_scope().is_err());
    looks_missing(&app, &ids["film"], token(&robot), "a tool").await;
}

#[tokio::test]
async fn a_file_thats_missing_or_unreadable_is_refused_clearly_and_only_to_who_can_reach_it() {
    let films = vec![("gone", hdr10_hevc_mkv()), ("bad", hdr10_hevc_mkv())];
    let (app, _keep, ids) = app_with(KnownAbilities::from_report(mac_report()), films).await;
    let bearer = owner(&app);
    sqlx::query("UPDATE media_files SET missing_since_ms = 1 WHERE id = $1")
        .bind(&ids["gone"])
        .execute(app.db.pool())
        .await
        .unwrap();
    sqlx::query("UPDATE media_files SET probe_status = 'failed' WHERE id = $1")
        .bind(&ids["bad"])
        .execute(app.db.pool())
        .await
        .unwrap();
    let caps = hdr10_tv();
    for (file, code, plain) in [
        (&ids["gone"], "PLAYBACK.FILE_MISSING", 404),
        (&ids["bad"], "PLAYBACK.FILE_UNREADABLE", 409),
    ] {
        let (status, headers, body) = app.start_session(&bearer, start_body(file, &caps)).await;
        assert_eq!(status, StatusCode::CONFLICT, "{body}");
        assert_problem(&headers, &body, status, code);
        let uri = format!("/media/files/{file}");
        let (status, _, _) = app.send("GET", &uri, None, Some(&bearer)).await;
        assert_eq!(status, plain);
    }
    assert_eq!(app.playback.session_count(), 0);

    // The same two, to someone who can't reach them, are only missing.
    let (guest, _) = app.user("guest", "guest").await;
    looks_missing(&app, &ids["gone"], token(&guest), "a guest").await;
    looks_missing(&app, &ids["bad"], token(&guest), "a guest").await;
}

// --- Paths ---

#[tokio::test]
async fn a_stored_path_cant_climb_out_of_its_folder() {
    let films = vec![("film", hdr10_hevc_mkv())];
    let (app, _keep, ids) = app_with(KnownAbilities::from_report(mac_report()), films).await;
    let bearer = owner(&app);
    let (folder,): (String,) = sqlx::query_as(
        "SELECT d.path FROM media_files f JOIN library_folders d ON d.id = f.folder_id WHERE f.id = $1",
    )
    .bind(&ids["film"])
    .fetch_one(app.db.pool())
    .await
    .unwrap();
    let outside = PathBuf::from(&folder).parent().unwrap().join("SECRET.mkv");
    std::fs::write(&outside, b"not in the library").unwrap();
    for relative in [
        "../SECRET.mkv",
        "sub/../../SECRET.mkv",
        outside.to_str().unwrap(),
    ] {
        sqlx::query("UPDATE media_files SET relative_path = $1 WHERE id = $2")
            .bind(relative)
            .bind(&ids["film"])
            .execute(app.db.pool())
            .await
            .unwrap();
        let (status, _, body) = app
            .start_session(&bearer, start_body(&ids["film"], &hdr10_tv()))
            .await;
        assert_eq!(status, StatusCode::CONFLICT, "{relative}: {body}");
        assert_eq!(body["code"], "PLAYBACK.FILE_MISSING", "{relative}");
        assert!(!body.to_string().contains("SECRET"), "{relative}: {body}");
        let uri = format!("/media/files/{}", ids["film"]);
        let (status, _, _) = app.send("GET", &uri, None, Some(&bearer)).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{relative}");
    }
}

#[cfg(unix)]
#[tokio::test]
async fn a_symlink_out_of_the_folder_is_refused_and_one_inside_is_fine() {
    let probe = FakeProbe::new(
        ["film", "link", "alias", "SECRET"].map(|name| (format!("{name}.mkv"), hdr10_hevc_mkv())),
    );
    let FakeServer {
        playback,
        folder: keep,
    } = fake_server(KnownAbilities::from_report(mac_report()), probe);
    let app = common::claimed_with(Layers::default(), playback).await;
    let bearer = owner(&app);
    let films_library = library(&app, "films").await;
    let root = folder_of(&films_library);
    let inside = add_file(&app, &films_library, "film.mkv", &clip()).await;
    let outside = root.parent().unwrap().join("SECRET.mkv");
    std::fs::write(&outside, b"not in the library").unwrap();

    std::os::unix::fs::symlink(&outside, root.join("link.mkv")).unwrap();
    let link = store_row(&app, &films_library, "link.mkv", "matroska,webm").await;
    let (status, _, body) = app
        .start_session(&bearer, start_body(&link, &hdr10_tv()))
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["code"], "PLAYBACK.FILE_MISSING");
    let uri = format!("/media/files/{link}");
    let (status, _, _) = app.send("GET", &uri, None, Some(&bearer)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // A folder symlinked out does the same.
    let away = root.parent().unwrap().join("away");
    std::fs::create_dir_all(&away).unwrap();
    std::fs::write(away.join("SECRET.mkv"), b"not in the library").unwrap();
    std::os::unix::fs::symlink(&away, root.join("sub")).unwrap();
    let through = store_row(&app, &films_library, "sub/SECRET.mkv", "matroska,webm").await;
    let (status, _, body) = app
        .start_session(&bearer, start_body(&through, &hdr10_tv()))
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");

    // A symlink that stays inside.
    std::os::unix::fs::symlink(root.join("film.mkv"), root.join("alias.mkv")).unwrap();
    let alias = store_row(&app, &films_library, "alias.mkv", "matroska,webm").await;
    let uri = format!("/media/files/{alias}");
    let (status, _, _) = app.send("GET", &uri, None, Some(&bearer)).await;
    assert_eq!(status, StatusCode::OK);

    let (status, _, _) = app
        .start_session(&bearer, start_body(&inside, &hdr10_tv()))
        .await;
    assert_eq!(status, StatusCode::CREATED);
    app.playback.stop_all().await;
    drop(keep);
}

/// A plan's words, a reason's params and the URLs can't hold a path or a title, whatever the file says.
#[tokio::test]
async fn nothing_private_is_in_an_answer() {
    let mut film = sdr_h264_mkv();
    film.audio[0].language = Some("/films/SECRET TITLE".to_owned());
    film.subtitles = vec![SubtitleTrack {
        index: 2,
        format: SubFormat::Pgs,
        language: Some("SECRET TITLE".to_owned()),
        default: false,
        forced: true,
        hearing_impaired: false,
    }];
    let (app, _keep, ids) = app_with(
        KnownAbilities::from_report(mac_report()),
        vec![("SECRETTITLE", film)],
    )
    .await;
    let bearer = owner(&app);
    let (folder,): (String,) = sqlx::query_as("SELECT path FROM library_folders")
        .fetch_one(app.db.pool())
        .await
        .unwrap();
    for caps in [sdr_browser(), hdr10_tv(), dv_profile8_device()] {
        let (status, headers, body) = app
            .start_session(&bearer, start_body(&ids["SECRETTITLE"], &caps))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        let text = format!("{body} {:?}", headers);
        for private in ["SECRET", &folder, "ffmpeg", ".mkv"] {
            assert!(!text.contains(private), "holds {private:?}: {text}");
        }
        // Each URL is relative, and nothing was built from `Host`.
        for url in ["play", "stop"] {
            let url = body["urls"][url].as_str().unwrap();
            assert!(url.starts_with('/') && !url.contains("://"), "{url}");
            assert!(!url.contains("127.0.0.1"), "{url}");
        }
    }
    app.playback.stop_all().await;
}

// --- What the server decides ---

/// A guest's cap and the route aren't the client's to set, and neither are the abilities. A client sending
/// them gets the same answer.
#[tokio::test]
async fn the_route_limits_and_abilities_arent_the_clients_to_set() {
    let films = vec![("film", hdr10_hevc_mkv())];
    let (app, _keep, ids) = app_with(KnownAbilities::from_report(mac_report()), films).await;
    let (library_id,): (String,) = sqlx::query_as("SELECT id FROM libraries")
        .fetch_one(app.db.pool())
        .await
        .unwrap();
    let (guest, profile) = app.user("guest", "guest").await;
    app.grant(profile["id"].as_str().unwrap(), &[&library_id])
        .await;
    let plain = start_body(&ids["film"], &hdr10_tv());
    let mut forged = plain.clone();
    forged["network"] = json!({"route": "Offline", "measured_kbps": 1});
    forged["route"] = json!("Remote");
    forged["policy"] = json!({"role_cap_kbps": null});
    forged["role_cap_kbps"] = json!(1_000_000);
    forged["server"] = json!({"remux": true, "dv_rewrite": true, "video_encoders": ["Hevc"]});
    let (status, _, honest) = app.start_session(token(&guest), plain).await;
    assert_eq!(status, StatusCode::CREATED, "{honest}");
    // Guests are capped at 8 Mbit/s, and this film is 40.
    assert_eq!(honest["mode"], "transcode");
    let codes: Vec<&str> = honest["reasons"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["code"].as_str().unwrap())
        .collect();
    assert!(codes.contains(&"POLICY.GUEST_LIMIT"), "{codes:?}");
    let (status, _, got) = app.start_session(token(&guest), forged).await;
    assert_eq!(status, StatusCode::CREATED, "{got}");
    assert_eq!(got["plan"], honest["plan"]);
    assert_eq!(got["reasons"], honest["reasons"]);

    // Nothing is granted by where a request comes from, or says it comes from.
    let mut request = App::build(
        "POST",
        "/api/v1/playback/sessions",
        Some(start_body(&ids["film"], &hdr10_tv())),
        Some(token(&guest)),
        Some("192.168.1.20"),
    );
    request
        .headers_mut()
        .insert("x-forwarded-for", "127.0.0.1".parse().unwrap());
    let (status, _, got) = app.request(request).await;
    assert_eq!(status, StatusCode::CREATED, "{got}");
    assert_eq!(got["plan"], honest["plan"]);
    app.playback.stop_all().await;
}

#[tokio::test]
async fn a_bad_report_gets_a_problem_document_that_echoes_nothing() {
    let films = vec![("film", hdr10_hevc_mkv())];
    let (app, _keep, ids) = app_with(KnownAbilities::from_report(mac_report()), films).await;
    let bearer = owner(&app);
    let good = start_body(&ids["film"], &hdr10_tv());
    let mut cases: Vec<(&str, Value, &str)> = vec![];
    let mut bad = good.clone();
    bad["capabilities"]["engines"][0]["containers"][0]["value"] = json!("SECRETFORMAT");
    cases.push(("an unknown value", bad, "REQUEST.INVALID_BODY"));
    let mut bad = good.clone();
    bad["capabilities"]["SECRETFIELD"] = json!(1);
    bad["capabilities"]
        .as_object_mut()
        .unwrap()
        .remove("engines");
    cases.push(("a missing field", bad, "REQUEST.INVALID_BODY"));
    let mut bad = good.clone();
    bad["capabilities"] = json!("SECRETTEXT");
    cases.push(("not an object", bad, "REQUEST.INVALID_BODY"));
    let mut bad = good.clone();
    bad["start_ms"] = json!(-1);
    cases.push(("a negative position", bad, "REQUEST.INVALID_BODY"));
    let mut bad = good.clone();
    bad["capabilities"]["schema_version"] = json!(99);
    cases.push(("a report from the future", bad, "REQUEST.INVALID"));
    let mut bad = good.clone();
    bad["capabilities"]["engines"] = json!([]);
    cases.push(("no engines", bad, "REQUEST.INVALID"));
    let mut bad = good.clone();
    let engine = bad["capabilities"]["engines"][0].clone();
    bad["capabilities"]["engines"] = Value::Array(vec![engine; 9]);
    cases.push(("too many engines", bad, "REQUEST.INVALID"));
    let mut bad = good.clone();
    bad["choice"] = serde_json::to_value(core_decision::UserChoice {
        version: Some("SECRETVERSION".to_owned()),
        ..Default::default()
    })
    .unwrap();
    cases.push(("another file's version", bad, "REQUEST.INVALID"));
    for (what, body, code) in cases {
        let (status, headers, problem) = app.start_session(&bearer, body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{what}: {problem}");
        assert_problem(&headers, &problem, status, code);
        let text = problem.to_string();
        for leak in [
            "SECRET",
            "unknown variant",
            "missing field",
            "line 1",
            "serde",
        ] {
            assert!(!text.contains(leak), "{what} holds {leak:?}: {text}");
        }
    }
    assert_eq!(app.playback.session_count(), 0);
}

// --- Abilities ---

#[tokio::test]
async fn until_the_self_test_is_done_a_start_is_told_to_try_again() {
    let folder = tempfile::tempdir().unwrap();
    let manager = mp_transcode::SessionManager::new(
        mp_transcode::FfmpegTools::beside(folder.path().join("no-such-ffmpeg")),
        folder.path().join("sessions"),
        mp_transcode::SessionConfig::default(),
    );
    let probe = FakeProbe::new([("film.mkv".to_owned(), sdr_h264_mkv())]);
    let playback = Playback::new(Arc::new(manager)).with_probe(probe);
    let app = common::claimed_with(Layers::default(), playback).await;
    let films = library(&app, "films").await;
    let file = add_file(&app, &films, "film.mkv", &clip()).await;
    let body = start_body(&file, &hdr10_tv());
    let bearer = owner(&app);

    let (status, headers, problem) = app.start_session(&bearer, body.clone()).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{problem}");
    assert_problem(&headers, &problem, status, "PLAYBACK.STILL_TESTING");
    assert_eq!(problem["retryable"], true);
    assert_eq!(headers[header::RETRY_AFTER], "5");

    // Someone who can't reach the file learns nothing from it, even now.
    let (guest, _) = app.user("guest", "guest").await;
    let (status, _, _) = app.start_session(token(&guest), body.clone()).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // A self-test that can't run: there's no FFmpeg. Direct play needs none.
    app.playback.clone().learn_abilities().await;
    let (status, _, answer) = app.start_session(&bearer, body).await;
    assert_eq!(status, StatusCode::CREATED, "{answer}");
    assert_eq!(answer["mode"], "direct_play");
    app.playback.stop_all().await;
}

#[tokio::test]
async fn with_no_ffmpeg_direct_play_works_and_anything_else_is_unplayable() {
    let probe = FakeProbe::new([("film.mkv".to_owned(), sdr_h264_mkv())]);
    let playback = Playback::without_ffmpeg().with_probe(probe);
    let app = common::claimed_with(Layers::default(), playback).await;
    let films = library(&app, "films").await;
    let bytes = clip();
    let file = add_file(&app, &films, "film.mkv", &bytes).await;
    let bearer = owner(&app);

    let (status, headers, answer) = app
        .start_session(&bearer, start_body(&file, &hdr10_tv()))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{answer}");
    assert_eq!(answer["status"], "ready");
    assert_eq!(answer["mode"], "direct_play");
    let session = answer["session_id"].as_str().unwrap();
    assert_eq!(
        answer["urls"]["play"],
        format!("/media/sessions/{session}/file")
    );
    assert_eq!(answer["urls"]["kind"], "file");
    let stop = format!("/api/v1/playback/sessions/{session}");
    assert_eq!(answer["urls"]["stop"], stop);
    assert_eq!(headers[header::LOCATION], stop.as_str());
    assert_eq!(app.playback.session_count(), 1);

    // A browser can't read Matroska, and nothing here can change it.
    let (status, _, answer) = app
        .start_session(&bearer, start_body(&file, &sdr_browser()))
        .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(answer["status"], "unplayable");
    assert_eq!(answer.get("session_id"), None);
    assert_eq!(answer.get("urls"), None);
    assert_eq!(answer.get("mode"), None);
    assert_eq!(answer["plan"]["ladder_step"], 0);
    assert_eq!(
        answer["decision_rules_version"],
        core_decision::DECISION_RULES_VERSION
    );
    let first = &answer["reasons"][0];
    assert_eq!(first["severity"], "blocking", "{answer}");
    assert!(!first["message"].as_str().unwrap().is_empty());

    // Stopping it frees its place, and its record goes.
    let (status, _, _) = app.send("DELETE", &stop, None, Some(&bearer)).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(app.playback.session_count(), 0);
    let (status, _, _) = app.send("DELETE", &stop, None, Some(&bearer)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_server_with_nothing_to_read_facts_with_says_so() {
    let app = common::claimed(Layers::default()).await;
    let films = library(&app, "films").await;
    let file = add_file(&app, &films, "film.mkv", &clip()).await;
    let (status, headers, problem) = app
        .start_session(&owner(&app), start_body(&file, &hdr10_tv()))
        .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{problem}");
    assert_problem(&headers, &problem, status, "PLAYBACK.FACTS_UNAVAILABLE");
}

// --- Facts ---

#[tokio::test]
async fn a_files_facts_are_probed_once_until_the_file_changes() {
    let probe = FakeProbe::new([("film.mkv".to_owned(), sdr_h264_mkv())]);
    let FakeServer {
        playback,
        folder: _keep,
    } = fake_server(KnownAbilities::from_report(mac_report()), probe.clone());
    let app = common::claimed_with(Layers::default(), playback).await;
    let films = library(&app, "films").await;
    let file = add_file(&app, &films, "film.mkv", &clip()).await;
    let bearer = owner(&app);
    let body = start_body(&file, &hdr10_tv());
    for _ in 0..3 {
        let (status, _, answer) = app.start_session(&bearer, body.clone()).await;
        assert_eq!(status, StatusCode::CREATED, "{answer}");
    }
    assert_eq!(probe.asked(), 1);

    // The file changes on disk. Until a scan sees it, it can't be the film that was planned for.
    std::fs::write(folder_of(&films).join("film.mkv"), b"another film, longer").unwrap();
    let (status, _, problem) = app.start_session(&bearer, body.clone()).await;
    assert_eq!(status, StatusCode::CONFLICT, "{problem}");
    assert_eq!(problem["code"], "PLAYBACK.FILE_CHANGED");
    assert_eq!(probe.asked(), 1);

    // A scan has seen it, so it's probed afresh.
    store_row(&app, &films, "film.mkv", "matroska,webm").await;
    let (status, _, answer) = app.start_session(&bearer, body).await;
    assert_eq!(status, StatusCode::CREATED, "{answer}");
    assert_eq!(probe.asked(), 2);
    app.playback.stop_all().await;
}

#[tokio::test]
async fn a_probe_that_fails_is_a_clear_refusal() {
    for (failure, http, code) in [
        (
            ProbeFailure::Unreadable,
            StatusCode::CONFLICT,
            "PLAYBACK.FILE_UNREADABLE",
        ),
        (
            ProbeFailure::TimedOut,
            StatusCode::SERVICE_UNAVAILABLE,
            "PLAYBACK.FILE_SLOW",
        ),
        (
            ProbeFailure::NoTool,
            StatusCode::SERVICE_UNAVAILABLE,
            "PLAYBACK.FACTS_UNAVAILABLE",
        ),
    ] {
        let probe = FakeProbe::failing("film.mkv", failure);
        let FakeServer {
            playback,
            folder: _keep,
        } = fake_server(KnownAbilities::from_report(mac_report()), probe.clone());
        let app = common::claimed_with(Layers::default(), playback).await;
        let films = library(&app, "films").await;
        let file = add_file(&app, &films, "film.mkv", &clip()).await;
        let body = start_body(&file, &hdr10_tv());
        let (status, headers, problem) = app.start_session(&owner(&app), body.clone()).await;
        assert_eq!(status, http, "{problem}");
        assert_problem(&headers, &problem, status, code);
        // A failure isn't remembered, so it can come right.
        app.start_session(&owner(&app), body).await;
        assert_eq!(probe.asked(), 2, "{code}");
        assert_eq!(app.playback.session_count(), 0);
    }
}

// --- When a route fails or isn't built ---

fn codes_of(answer: &Value) -> Vec<String> {
    answer["reasons"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["code"].as_str().unwrap().to_owned())
        .collect()
}

/// A film in MPEG-2, which no device here decodes, so it has to be encoded.
fn mpeg2_mkv() -> MediaInfo {
    let mut film = sdr_h264_mkv();
    film.video[0].codec = VideoCodec::Mpeg2;
    film
}

/// A device that takes HEVC or H.264 in HLS, and no Matroska.
fn hls_device_with_both_codecs() -> core_capabilities::DeviceCaps {
    let mut caps = hdr10_tv();
    caps.engines[0]
        .containers
        .retain(|f| f.value == core_mediainfo::Container::FragmentedMp4Hls);
    caps
}

/// The abilities say HEVC. The report behind them has no HEVC encoder, so starting one refuses and names
/// the route. The next plan is what runs, and the answer says what happened.
#[tokio::test]
async fn a_route_that_refuses_at_start_gets_the_next_plan() {
    let known = KnownAbilities {
        abilities: {
            let mut abilities = mac_report().abilities();
            abilities.video_encoders = vec![VideoCodec::Hevc, VideoCodec::H264];
            abilities
        },
        report: Some(Arc::new(report(&[("h264_videotoolbox", false)]))),
    };
    let (app, _keep, ids) = app_with(known, vec![("film", mpeg2_mkv())]).await;
    let (status, _, answer) = app
        .start_session(
            &owner(&app),
            start_body(&ids["film"], &hls_device_with_both_codecs()),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{answer}");
    assert_eq!(answer["mode"], "transcode");
    assert_eq!(
        answer["plan"]["video"]["Transcode"]["encode"]["codec"], "H264",
        "{answer}"
    );
    let fallback = answer["reasons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["code"] == "ROUTE.FALLBACK")
        .expect("no fallback reason");
    assert!(
        fallback["params"]["failed"]
            .as_str()
            .unwrap()
            .contains("video-encode:Hevc"),
        "{fallback}"
    );
    assert_eq!(app.playback.session_count(), 1);
    app.playback.stop_all().await;
}

/// The same when no encoder is left: unplayable, with reasons, and nothing running.
#[tokio::test]
async fn when_every_route_refuses_the_answer_is_unplayable() {
    let known = KnownAbilities {
        abilities: {
            let mut abilities = mac_report().abilities();
            abilities.video_encoders = vec![VideoCodec::Hevc, VideoCodec::H264];
            abilities
        },
        report: Some(Arc::new(report(&[]))),
    };
    let (app, _keep, ids) = app_with(known, vec![("film", mpeg2_mkv())]).await;
    let (status, _, answer) = app
        .start_session(
            &owner(&app),
            start_body(&ids["film"], &hls_device_with_both_codecs()),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(answer["status"], "unplayable");
    assert!(
        codes_of(&answer).contains(&"TRANSCODE.FAILED".to_owned()),
        "{answer}"
    );
    assert_eq!(app.playback.session_count(), 0);
    assert!(
        app.playback
            .manager()
            .unwrap()
            .get(answer["session_id"].as_str().unwrap_or("none"))
            .is_none()
    );
}

/// A start error that names no route is a real failure. There's nothing to report back, so no other
/// plan would help. This one is the tone-map test having failed, with abilities that claim otherwise.
#[tokio::test]
async fn a_start_error_with_no_route_ends_it() {
    let mut broken = mac_report();
    broken.tone_map = Err("/films/SECRET TITLE said something".to_owned());
    let known = KnownAbilities {
        abilities: mac_report().abilities(),
        report: Some(Arc::new(broken)),
    };
    let (app, _keep, ids) = app_with(known, vec![("film", hdr10_hevc_mkv())]).await;
    let (status, headers, problem) = app
        .start_session(&owner(&app), start_body(&ids["film"], &sdr_browser()))
        .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{problem}");
    assert_problem(&headers, &problem, status, "PLAYBACK.START_FAILED");
    assert!(!problem.to_string().contains("SECRET"), "{problem}");
    assert_eq!(app.playback.session_count(), 0);
}

/// SRV-074: a plan that needs only a new container is a plain remux. The picture is copied, nothing says it
/// was converted, and the session is an HLS one.
#[tokio::test]
async fn a_plain_remux_copies_the_picture_and_says_nothing_of_converting() {
    let (app, _keep, ids) = app_with(
        KnownAbilities::from_report(mac_report()),
        vec![("film", sdr_h264_mkv())],
    )
    .await;
    let (status, _, answer) = app
        .start_session(&owner(&app), start_body(&ids["film"], &sdr_browser()))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{answer}");
    assert_eq!(answer["mode"], "direct_stream");
    assert_eq!(answer["plan"]["video"], "Copy", "{answer}");
    let codes = codes_of(&answer);
    assert!(!codes.contains(&"ROUTE.NOT_BUILT".to_owned()), "{codes:?}");
    assert!(
        !codes.contains(&"ROUTE.CONVERTED_INSTEAD".to_owned()),
        "{codes:?}"
    );
    assert_eq!(answer["urls"]["kind"], "hls");
    let id = answer["session_id"].as_str().unwrap();
    assert!(matches!(
        app.playback.manager().unwrap().get(id),
        Some(mp_transcode::ActiveSession::Remux(_))
    ));
    app.playback.stop_all().await;
}

/// A picture the plain remux isn't built for, which the device decodes: the engine's remux is ruled out,
/// so it converts, and says why, and doesn't say anyone asked for it.
#[tokio::test]
async fn a_remux_that_isnt_built_converts_and_says_so() {
    let mut film = sdr_h264_mkv();
    film.video[0].codec = VideoCodec::Vp9;
    let mut device = sdr_browser();
    let mut vp9 = device.engines[0].video[0].clone();
    vp9.codec = VideoCodec::Vp9;
    device.engines[0].video.push(vp9);
    let (app, _keep, ids) = app_with(
        KnownAbilities::from_report(mac_report()),
        vec![("film", film)],
    )
    .await;
    let (status, _, answer) = app
        .start_session(&owner(&app), start_body(&ids["film"], &device))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{answer}");
    assert_eq!(answer["mode"], "transcode");
    let codes = codes_of(&answer);
    assert!(codes.contains(&"ROUTE.NOT_BUILT".to_owned()), "{codes:?}");
    assert!(
        codes.contains(&"ROUTE.CONVERTED_INSTEAD".to_owned()),
        "{codes:?}"
    );
    assert!(!codes.contains(&"USER.REQUESTED".to_owned()), "{codes:?}");
    assert_eq!(answer["urls"]["kind"], "hls");
    // Nothing offered is a route that isn't built.
    for alternative in answer["alternatives"].as_array().unwrap() {
        assert_ne!(alternative["mode"], "direct_stream", "{alternative}");
    }
    app.playback.stop_all().await;
}

// --- Sessions: reaching them, and limits ---

/// A device that plays the film by a route the manager holds: a Matroska stream, which runs nothing
/// until it's asked, so a test of who reaches it needs no FFmpeg.
async fn matroska_app() -> (App, Keep, String) {
    let (app, keep, ids) = app_with(
        KnownAbilities::from_report(mac_report()),
        vec![("film", fixtures::dv_profile7_truehd_mkv())],
    )
    .await;
    let file = ids["film"].clone();
    (app, keep, file)
}

#[tokio::test]
async fn a_started_session_is_its_owners_at_once_and_nobody_elses() {
    let (app, _keep, file) = matroska_app().await;
    let (viewer, _) = app.user("viewer", "member").await;
    let (other, _) = app.user("other", "member").await;
    let (status, headers, answer) = app
        .start_session(
            token(&viewer),
            start_body(&file, &fixtures::passthrough_receiver()),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{answer}");
    assert_eq!(answer["urls"]["kind"], "matroska");
    assert_eq!(answer["mode"], "direct_stream");
    let id = answer["session_id"].as_str().unwrap();
    assert_eq!(
        answer["urls"]["play"],
        format!("/media/sessions/{id}/stream.mkv")
    );
    assert_eq!(
        headers[header::LOCATION],
        format!("/api/v1/playback/sessions/{id}").as_str()
    );

    let status_uri = answer["urls"]["stream_status"].as_str().unwrap();
    let (status, _, body) = app
        .send("GET", status_uri, None, Some(token(&viewer)))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let play = answer["urls"]["play"].as_str().unwrap();
    let (status, _, _) = app.send("HEAD", play, None, Some(token(&viewer))).await;
    assert_eq!(status, StatusCode::OK);

    let (status, _, _) = app.send("GET", status_uri, None, Some(token(&other))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = app.send("HEAD", play, None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let stop = answer["urls"]["stop"].as_str().unwrap();
    let (status, _, _) = app.send("DELETE", stop, None, Some(token(&other))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(app.playback.session_count(), 1);

    let (status, _, _) = app.send("DELETE", stop, None, Some(token(&viewer))).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(app.playback.session_count(), 0);
    assert!(app.playback.manager().unwrap().get(id).is_none());
}

#[tokio::test]
async fn starting_again_on_a_device_stops_its_old_session() {
    let (app, _keep, file) = matroska_app().await;
    let (viewer, _) = app.user("viewer", "member").await;
    let caps = fixtures::passthrough_receiver();
    let (_, _, first) = app
        .start_session(token(&viewer), start_body(&file, &caps))
        .await;
    let first_id = first["session_id"].as_str().unwrap();

    // Back from a long pause, at its position.
    let mut body = start_body(&file, &caps);
    body["start_ms"] = json!(45_000);
    let (status, _, second) = app.start_session(token(&viewer), body).await;
    assert_eq!(status, StatusCode::CREATED, "{second}");
    let second_id = second["session_id"].as_str().unwrap();
    assert_ne!(first_id, second_id);
    let manager = app.playback.manager().unwrap();
    assert!(
        manager.get(first_id).is_none(),
        "the old one is still there"
    );
    assert!(manager.get(second_id).is_some());
    let old = first["urls"]["stream_status"].as_str().unwrap();
    let (status, _, _) = app.send("GET", old, None, Some(token(&viewer))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(app.playback.session_count(), 1);

    // Another device of the same profile leaves it alone.
    let phone = app.sign_in("viewer").await;
    let (status, _, third) = app
        .start_session(token(&phone), start_body(&file, &caps))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{third}");
    assert!(manager.get(second_id).is_some());
    assert_eq!(app.playback.session_count(), 2);
    app.playback.stop_all().await;
}

/// A film that can't play starts nothing, and so stops nothing.
#[tokio::test]
async fn an_unplayable_answer_leaves_what_was_running_alone() {
    let (app, _keep, ids) = app_with(
        KnownAbilities::from_report(software_report()),
        vec![
            ("plays", fixtures::dv_profile7_truehd_mkv()),
            ("not", {
                let mut film = sdr_h264_mkv();
                film.video[0].codec = VideoCodec::Av1;
                film
            }),
        ],
    )
    .await;
    let (viewer, _) = app.user("viewer", "member").await;
    let caps = fixtures::passthrough_receiver();
    let (status, _, first) = app
        .start_session(token(&viewer), start_body(&ids["plays"], &caps))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{first}");
    let mut no_encoder = caps.clone();
    no_encoder.engines[0]
        .video
        .retain(|f| f.codec == VideoCodec::Hevc);
    let (status, _, answer) = app
        .start_session(token(&viewer), start_body(&ids["not"], &no_encoder))
        .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(answer["status"], "unplayable", "{answer}");
    assert!(
        app.playback
            .manager()
            .unwrap()
            .get(first["session_id"].as_str().unwrap())
            .is_some()
    );
    app.playback.stop_all().await;
}

fn assert_limit(headers: &axum::http::HeaderMap, body: &Value, status: StatusCode, code: &str) {
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{body}");
    assert_problem(headers, body, status, code);
    assert_eq!(body["retryable"], true);
    assert_eq!(headers[header::RETRY_AFTER], "30");
}

#[tokio::test]
async fn over_a_profiles_stream_limit_is_refused_and_nothing_is_left_running() {
    let (app, _keep, ids) = app_with(
        KnownAbilities::from_report(mac_report()),
        vec![
            ("stream", fixtures::dv_profile7_truehd_mkv()),
            ("direct", sdr_h264_mkv()),
        ],
    )
    .await;
    let (viewer, profile) = app.user("viewer", "member").await;
    app.set_max_streams(profile["id"].as_str().unwrap(), 1)
        .await;
    let phone = app.sign_in("viewer").await;
    let caps = fixtures::passthrough_receiver();
    let (status, _, first) = app
        .start_session(token(&viewer), start_body(&ids["stream"], &caps))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{first}");
    let first_id = first["session_id"].as_str().unwrap();

    // On another device, by each route. Direct play counts here too.
    for (file, caps) in [(&ids["stream"], caps.clone()), (&ids["direct"], hdr10_tv())] {
        let (status, headers, body) = app
            .start_session(token(&phone), start_body(file, &caps))
            .await;
        assert_limit(&headers, &body, status, "PLAYBACK.TOO_MANY_STREAMS");
    }
    assert_eq!(app.playback.session_count(), 1);
    let manager = app.playback.manager().unwrap();
    assert!(manager.get(first_id).is_some());

    // The same device isn't over: its new session replaces its old one.
    let (status, _, second) = app
        .start_session(token(&viewer), start_body(&ids["direct"], &hdr10_tv()))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{second}");
    assert_eq!(second["mode"], "direct_play");
    assert!(manager.get(first_id).is_none());
    assert_eq!(app.playback.session_count(), 1);

    // Stopping it frees the place for the other device.
    let stop = second["urls"]["stop"].as_str().unwrap();
    let (status, _, _) = app.send("DELETE", stop, None, Some(token(&viewer))).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _, _) = app
        .start_session(token(&phone), start_body(&ids["direct"], &hdr10_tv()))
        .await;
    assert_eq!(status, StatusCode::CREATED);

    // Another profile has its own count.
    let (other, _) = app.user("other", "member").await;
    let (status, _, _) = app
        .start_session(token(&other), start_body(&ids["direct"], &hdr10_tv()))
        .await;
    assert_eq!(status, StatusCode::CREATED);
    app.playback.stop_all().await;
}

#[tokio::test]
async fn over_the_servers_ffmpeg_limit_is_refused_and_direct_play_isnt_counted() {
    let probe = FakeProbe::new([
        ("stream.mkv".to_owned(), fixtures::dv_profile7_truehd_mkv()),
        ("direct.mkv".to_owned(), sdr_h264_mkv()),
    ]);
    let FakeServer {
        playback,
        folder: _keep,
    } = fake_server(KnownAbilities::from_report(mac_report()), probe);
    let app = common::claimed_with(Layers::default(), playback.with_ffmpeg_session_limit(1)).await;
    let films = library(&app, "films").await;
    let bytes = clip();
    let stream = add_file(&app, &films, "stream.mkv", &bytes).await;
    let direct = add_file(&app, &films, "direct.mkv", &bytes).await;
    let (first, _) = app.user("first", "member").await;
    let (second, _) = app.user("second", "member").await;
    let (third, _) = app.user("third", "member").await;
    let caps = fixtures::passthrough_receiver();

    // Direct play isn't FFmpeg, so it doesn't use the one place.
    let (status, _, _) = app
        .start_session(token(&third), start_body(&direct, &hdr10_tv()))
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, _, running) = app
        .start_session(token(&first), start_body(&stream, &caps))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{running}");
    let (status, headers, body) = app
        .start_session(token(&second), start_body(&stream, &caps))
        .await;
    assert_limit(&headers, &body, status, "PLAYBACK.SERVER_BUSY");
    assert_eq!(app.playback.session_count(), 2);
    // Direct play still goes through with the cap full.
    let (status, _, _) = app
        .start_session(token(&second), start_body(&direct, &hdr10_tv()))
        .await;
    assert_eq!(status, StatusCode::CREATED);

    // The same device again is a replacement, so it's not over.
    let (status, _, again) = app
        .start_session(token(&first), start_body(&stream, &caps))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{again}");
    assert_eq!(app.playback.session_count(), 3);
    app.playback.stop_all().await;
}

/// Many rounds on real threads, because one round can pass by luck.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_starts_at_once_against_a_limit_of_one_exactly_one_wins() {
    let (app, _keep, file) = matroska_app().await;
    let (viewer, profile) = app.user("viewer", "member").await;
    app.set_max_streams(profile["id"].as_str().unwrap(), 1)
        .await;
    let phone = app.sign_in("viewer").await;
    let caps = fixtures::passthrough_receiver();
    let body = start_body(&file, &caps);
    let router = app.router.clone();
    let post = |tokens: Value| {
        let router = router.clone();
        let body = body.clone();
        tokio::spawn(async move {
            let request = App::build(
                "POST",
                "/api/v1/playback/sessions",
                Some(body),
                Some(token(&tokens)),
                None,
            );
            let response = tower::ServiceExt::oneshot(router, request).await.unwrap();
            let status = response.status();
            let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
                .await
                .unwrap();
            (status, serde_json::from_slice::<Value>(&bytes).unwrap())
        })
    };
    for round in 0..20 {
        let (one, two) = tokio::join!(post(viewer.clone()), post(phone.clone()));
        let (one, two) = (one.unwrap(), two.unwrap());
        let wins = [&one, &two]
            .iter()
            .filter(|(status, _)| *status == StatusCode::CREATED)
            .count();
        assert_eq!(wins, 1, "round {round}: {one:?} {two:?}");
        assert_eq!(app.playback.session_count(), 1, "round {round}");
        let (_, winner) = [&one, &two]
            .into_iter()
            .find(|(status, _)| *status == StatusCode::CREATED)
            .unwrap();
        let (_, loser) = [&one, &two]
            .into_iter()
            .find(|(status, _)| *status != StatusCode::CREATED)
            .unwrap();
        assert_eq!(loser["code"], "PLAYBACK.TOO_MANY_STREAMS", "round {round}");
        let holder = if one.0 == StatusCode::CREATED {
            &viewer
        } else {
            &phone
        };
        let stop = winner["urls"]["stop"].as_str().unwrap().to_owned();
        let (status, _, _) = app.send("DELETE", &stop, None, Some(token(holder))).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "round {round}");
    }
    app.playback.stop_all().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_starts_at_once_against_the_ffmpeg_limit_exactly_one_wins() {
    let probe = FakeProbe::new([("film.mkv".to_owned(), fixtures::dv_profile7_truehd_mkv())]);
    let FakeServer {
        playback,
        folder: _keep,
    } = fake_server(KnownAbilities::from_report(mac_report()), probe);
    let app = common::claimed_with(Layers::default(), playback.with_ffmpeg_session_limit(1)).await;
    let films = library(&app, "films").await;
    let file = add_file(&app, &films, "film.mkv", &clip()).await;
    let (first, _) = app.user("first", "member").await;
    let (second, _) = app.user("second", "member").await;
    let caps = fixtures::passthrough_receiver();
    let body = start_body(&file, &caps);
    let router = app.router.clone();
    let post = |tokens: Value| {
        let router = router.clone();
        let body = body.clone();
        tokio::spawn(async move {
            let request = App::build(
                "POST",
                "/api/v1/playback/sessions",
                Some(body),
                Some(token(&tokens)),
                None,
            );
            let response = tower::ServiceExt::oneshot(router, request).await.unwrap();
            let status = response.status();
            let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
                .await
                .unwrap();
            (status, serde_json::from_slice::<Value>(&bytes).unwrap())
        })
    };
    for round in 0..20 {
        let (one, two) = tokio::join!(post(first.clone()), post(second.clone()));
        let (one, two) = (one.unwrap(), two.unwrap());
        let wins = [&one, &two]
            .iter()
            .filter(|(status, _)| *status == StatusCode::CREATED)
            .count();
        assert_eq!(wins, 1, "round {round}: {one:?} {two:?}");
        app.playback.stop_all().await;
    }
}

/// A direct-play session goes when it's idle, unless a file is still being sent. Sending one isn't idle,
/// however long it takes.
#[tokio::test]
async fn an_idle_direct_play_session_goes_and_a_transfer_keeps_it() {
    let (app, _keep, ids) = app_with(
        KnownAbilities::from_report(mac_report()),
        vec![("film", sdr_h264_mkv())],
    )
    .await;
    let bearer = owner(&app);
    let (status, _, answer) = app
        .start_session(&bearer, start_body(&ids["film"], &hdr10_tv()))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{answer}");

    // A response held open, its body unread, is a transfer still going.
    let uri = answer["urls"]["play"].as_str().unwrap();
    let request = App::build("GET", uri, None, Some(&bearer), None);
    let open = tower::ServiceExt::oneshot(app.router.clone(), request)
        .await
        .unwrap();
    assert_eq!(open.status(), StatusCode::OK);
    assert_eq!(app.playback.reap_idle(Duration::ZERO).await, 0);
    assert_eq!(app.playback.session_count(), 1);
    drop(open);

    tokio::time::sleep(Duration::from_millis(5)).await;
    assert_eq!(app.playback.reap_idle(Duration::ZERO).await, 1);
    assert_eq!(app.playback.session_count(), 0);
    let (status, _, _) = app
        .send(
            "DELETE",
            answer["urls"]["stop"].as_str().unwrap(),
            None,
            Some(&bearer),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_subtitle_the_server_cant_carry_says_so_and_the_film_plays() {
    let mut film = sdr_h264_mp4();
    film.video[0].bit_rate_kbps = None;
    film.subtitles = vec![SubtitleTrack {
        index: 2,
        format: SubFormat::Pgs,
        language: Some("en".to_owned()),
        default: false,
        forced: false,
        hearing_impaired: false,
    }];
    let (app, _keep, ids) = app_with(
        KnownAbilities::from_report(mac_report()),
        vec![("film", film)],
    )
    .await;
    let mut body = start_body(&ids["film"], &sdr_browser());
    body["choice"] = serde_json::to_value(core_decision::UserChoice {
        subtitles: core_decision::SubtitleChoice::Track(2),
        ..Default::default()
    })
    .unwrap();
    let (status, _, answer) = app.start_session(&owner(&app), body).await;
    assert_eq!(status, StatusCode::CREATED, "{answer}");
    assert_eq!(answer["mode"], "direct_play", "{answer}");
    assert_eq!(answer["plan"]["subtitles"], "Off");
    assert_eq!(answer["plan"]["subtitle_error"]["track"], 2);
    let codes = codes_of(&answer);
    assert!(codes.contains(&"SUBS.NOT_SHOWN".to_owned()), "{codes:?}");
    assert!(codes.contains(&"ROUTE.NOT_BUILT".to_owned()), "{codes:?}");
    app.playback.stop_all().await;
}
