//! SRV-273: what playback leaves in the logs. In a file of its own, because a test that captures logs
//! with `set_default` can miss lines if any other thread logs first: `tracing` then caches "nobody's
//! listening" for that line. `server-bin`'s `tests/end_to_end.rs` checks the real binary's logs too.
//!
//! Each request's line names its route pattern, such as `/media/sessions/{session_id}/seg/{file}`, so a
//! failing segment and a failing stream can be told apart (SRV-288). Never the real path, with its session
//! ID, and never the query. A signed link (SRV-223) is in the query, which no line holds.

mod common;

use std::sync::{Arc, Mutex};

use common::{App, token};
use mp_auth::MediaTarget;
use mp_config::Layers;
use mp_dovi::Options;
use mp_dovi::synth::{Layer, p7_clip};
use mp_transcode::FfmpegTools;
use mp_transcode::dv_remux::DvJob;
use mp_transcode::pipeline::AudioStep;
use mp_transcode::session::{SessionConfig, SessionManager};

#[tokio::test]
async fn playback_logs_hold_nothing_private() {
    let sink = Arc::new(Mutex::new(Vec::<u8>::new()));
    let (subscriber, _) = mp_diagnostics::subscriber("trace", sink.clone());
    let _guard = tracing::subscriber::set_default(subscriber);

    // A FFmpeg that can't run, under a name that shows if it gets out, for a film with a title.
    let folder = tempfile::tempdir().unwrap();
    let manager = Arc::new(SessionManager::new(
        FfmpegTools::beside(folder.path().join("SECRETFOLDER").join("ffmpeg")),
        folder.path().join("sessions"),
        SessionConfig::default(),
    ));
    let playback = mp_api::Playback::new(manager.clone());
    let app = common::claimed_with(Layers::default(), playback).await;
    let (viewer, _) = app.user("viewer", "member").await;
    let source = folder.path().join("SECRETTITLE (2026).mkv");
    std::fs::write(&source, p7_clip(Layer::Mel, &[]).unwrap()).unwrap();
    let job = DvJob {
        source: source.clone(),
        video_stream: 0,
        audio: AudioStep::None,
        options: Options::default(),
    };
    let hls = manager
        .start_dv(job.clone(), Some(24000.0 / 1001.0), 0)
        .await
        .unwrap();
    let stream = manager.start_dv_matroska(job, 0).await.unwrap();
    let bearer = token(&viewer);
    let who = app.principal(&viewer).await;
    app.playback.register_session(hls.id(), &who).unwrap();
    app.playback.register_session(stream.id(), &who).unwrap();

    for (uri, status) in [
        (
            format!("/media/sessions/{}/master.m3u8?SECRETQUERY=1", hls.id()),
            500,
        ),
        (
            format!("/media/sessions/{}/seg/SECRETFILE.m4s", hls.id()),
            404,
        ),
        (
            format!("/media/sessions/{}/stream.mkv?SECRETQUERY=1", stream.id()),
            500,
        ),
        (
            format!("/media/sessions/{}/stream/status", stream.id()),
            200,
        ),
        ("/media/sessions/SECRETSESSION/stream.mkv".to_string(), 404),
    ] {
        let request = App::build("GET", &uri, None, Some(bearer), None);
        let response = tower::ServiceExt::oneshot(app.router.clone(), request)
            .await
            .unwrap();
        assert_eq!(response.status(), status, "{uri}");
    }
    let (status, _, _) = app
        .send(
            "GET",
            &format!(
                "/media/sessions/{}/stream.mkv?access_token={bearer}",
                stream.id()
            ),
            None,
            None,
        )
        .await;
    assert_eq!(status, 401);

    // Signed links (SRV-223): one that works, one changed, and one that ran out. None of them, nor any
    // part of one, may reach the log.
    let now = mp_db::now_ms();
    let device = viewer["device_id"].as_str().unwrap();
    let links = app.auth.media_links();
    let good = links
        .sign(MediaTarget::Session, stream.id(), device, now + 60_000, now)
        .unwrap();
    let ran_out = links
        .sign(MediaTarget::Session, stream.id(), device, now - 1, now)
        .unwrap();
    let changed = format!("{good}x");
    let status_path = format!("/media/sessions/{}/stream/status", stream.id());
    for (link, status) in [(&good, 200), (&changed, 401), (&ran_out, 401)] {
        let (got, _, _) = app
            .send("GET", &format!("{status_path}?sig={link}"), None, None)
            .await;
        assert_eq!(got, status, "{link}");
    }
    manager.stop_all().await;

    let logs = String::from_utf8(sink.lock().unwrap().clone()).unwrap();
    assert!(logs.contains("request handled"), "the log is empty: {logs}");
    assert!(logs.contains("a session failed a request"), "{logs}");
    // Each request's line says which route it was, as its pattern (SRV-288).
    for route in [
        "/media/sessions/{session_id}/master.m3u8",
        "/media/sessions/{session_id}/seg/{file}",
        "/media/sessions/{session_id}/stream.mkv",
        "/media/sessions/{session_id}/stream/status",
    ] {
        let field = format!("\"route\":\"{route}\"");
        assert!(logs.contains(&field), "no {field}: {logs}");
    }
    for line in logs.lines().filter(|l| l.contains("request handled")) {
        assert!(!line.contains("[path]"), "a route logged as a path: {line}");
        assert!(
            !line.contains("[redacted"),
            "a route lost to the filter: {line}"
        );
    }
    assert!(!logs.contains("SECRET"), "{logs}");
    assert!(!logs.contains(hls.id()), "a session's ID: {logs}");
    assert!(!logs.contains(stream.id()), "a session's ID: {logs}");
    assert!(!logs.contains(bearer), "a token: {logs}");
    for link in [&good, &ran_out] {
        assert!(!logs.contains(link.as_str()), "a link: {logs}");
        for part in link.split('.').skip(1) {
            assert!(!logs.contains(part), "part of a link: {logs}");
        }
    }
    assert!(!logs.contains("mps_"), "a link's prefix: {logs}");
    assert!(
        !logs.contains(&*folder.path().to_string_lossy()),
        "a local path: {logs}"
    );
}
