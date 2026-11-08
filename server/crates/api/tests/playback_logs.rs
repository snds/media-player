//! SRV-060: what starting a session leaves in the logs. In a file of its own, for the reason `media_logs.rs`
//! gives: a test that captures logs can miss lines if any other thread logs first.

mod common;

use std::sync::{Arc, Mutex};

use common::playback::{
    FakeProbe, add_file, clip, fake_server, folder_of, hdr10_hevc_mkv, hdr10_tv, library,
    mac_report, sdr_browser, start_body, store_row,
};
use common::token;
use mp_api::KnownAbilities;
use mp_config::Layers;

#[tokio::test]
async fn starting_sessions_logs_nothing_private() {
    let sink = Arc::new(Mutex::new(Vec::<u8>::new()));
    let (subscriber, _) = mp_diagnostics::subscriber("trace", sink.clone());
    let _guard = tracing::subscriber::set_default(subscriber);

    // A tone-map failure with a path and a title in it, so the start fails with the worst words it could.
    let mut broken = mac_report();
    broken.tone_map = Err("/films/SECRETTITLE said something".to_owned());
    let known = KnownAbilities {
        abilities: mac_report().abilities(),
        report: Some(Arc::new(broken)),
    };
    let probe = FakeProbe::new([
        ("SECRETTITLE.mkv".to_owned(), hdr10_hevc_mkv()),
        ("SECRETOTHER.mkv".to_owned(), hdr10_hevc_mkv()),
    ]);
    let server = fake_server(known, probe);
    let app = common::claimed_with(Layers::default(), server.playback).await;
    let films = library(&app, "SECRETLIBRARY").await;
    let bytes = clip();
    let file = add_file(&app, &films, "SECRETTITLE.mkv", &bytes).await;
    let other = add_file(&app, &films, "SECRETOTHER.mkv", &bytes).await;
    let bearer = token(app.owner.as_ref().unwrap()).to_owned();

    // One that fails to start.
    let (status, _, _) = app
        .start_session(&bearer, start_body(&file, &sdr_browser()))
        .await;
    assert_eq!(status, 500);
    // One that plays.
    let (status, _, answer) = app
        .start_session(&bearer, start_body(&other, &hdr10_tv()))
        .await;
    assert_eq!(status, 201, "{answer}");
    let id = answer["session_id"].as_str().unwrap().to_owned();
    // The file itself, through its session, then a file that's changed.
    let uri = answer["urls"]["play"].as_str().unwrap().to_owned();
    let (status, _, _) = app.send("GET", &uri, None, Some(&bearer)).await;
    assert_eq!(status, 200);
    std::fs::write(folder_of(&films).join("SECRETOTHER.mkv"), b"changed").unwrap();
    let (status, _, _) = app.send("GET", &uri, None, Some(&bearer)).await;
    assert_eq!(status, 409);
    store_row(&app, &films, "SECRETOTHER.mkv", "matroska,webm").await;
    app.playback.stop_all().await;

    let logs = String::from_utf8(sink.lock().unwrap().clone()).unwrap();
    assert!(logs.contains("a session couldn't be started"), "{logs}");
    assert!(
        logs.contains("plan_refused"),
        "which kind of failure: {logs}"
    );
    assert!(!logs.contains("SECRET"), "{logs}");
    assert!(!logs.contains(&id), "a session's ID: {logs}");
    assert!(!logs.contains(&bearer), "a token: {logs}");
    assert!(
        !logs.contains(&*server.folder.path().to_string_lossy()),
        "a local path: {logs}"
    );
    assert!(
        !logs.contains(&*app.media.to_string_lossy()),
        "a local path: {logs}"
    );
}
