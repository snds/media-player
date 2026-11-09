//! SRV-100: a film's subtitles at play start, and each one as WebVTT from the session's own route.
//!
//! The film here is a scan's: a real scan finds the SubRip file beside it, and the play start lists it,
//! picks it from the profile's saved language, and serves it. None of this needs FFmpeg: a track inside a
//! film is pulled out by it, and `playback_ffmpeg.rs` tests that with the real one. All the subtitle files
//! are made up here.

mod common;

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use axum::http::{HeaderMap, StatusCode, header};
use common::playback::{
    FakeProbe, FakeServer, fake_server, folder_of, library, mac_report, sdr_browser, sdr_h264_mkv,
    start_body,
};
use common::{App, assert_problem, token};
use core_mediainfo::{MediaInfo, SubFormat, SubtitleTrack};
use mp_api::KnownAbilities;
use mp_config::Layers;
use mp_db::{ContentRating, FieldSource, FileMatch, ItemFacts, MatchTarget, NewStream, Sourced};
use mp_scanner::{
    PlaybackGate, Probe, ProbeError, ProbeReport, ScanProgress, ScanSettings, scan_library,
};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;
use tower::ServiceExt;

/// A SubRip file as an old Windows tool would save it: Windows-1252, Windows line ends, one cue with no
/// number, one missing its blank line, a `<font>` tag, and a cue out of order.
const FILM_EN_SRT: &[u8] =
    b"1\r\n00:00:01,000 --> 00:00:02,500\r\nCaf\xE9 <font color=\"red\">au lait</font>\r\n\r\n\
00:00:04,000 --> 00:00:05,000\r\n<i>Tom & Jerry</i>\r\n\
3\r\n00:00:03,000 --> 00:00:03,500\r\nEarlier\r\n";

/// What that file becomes.
const FILM_EN_VTT: &str = "WEBVTT\n\n00:00:01.000 --> 00:00:02.500\nCafé au lait\n\n\
00:00:03.000 --> 00:00:03.500\nEarlier\n\n00:00:04.000 --> 00:00:05.000\n<i>Tom &amp; Jerry</i>\n";

/// The scan's probe: every file is a film with a French SubRip track named "Français" at index 3.
struct ScanProbe;

#[async_trait::async_trait]
impl Probe for ScanProbe {
    async fn probe(&self, _: &Path) -> Result<ProbeReport, ProbeError> {
        Ok(ProbeReport {
            container: Some("matroska,webm".into()),
            duration_ms: Some(60_000),
            bit_rate_kbps: None,
            streams: vec![NewStream {
                stream_index: 3,
                kind: "subtitle".into(),
                codec: Some("subrip".into()),
                language: Some("fre".into()),
                title: Some("Français".into()),
                ..Default::default()
            }],
            tags: Default::default(),
        })
    }
}

/// The play start's view of the same film: H.264 and AAC in Matroska, an English picture track at 2 and
/// the French SubRip track at 3.
fn film_with_tracks() -> MediaInfo {
    let mut film = sdr_h264_mkv();
    let track = |index, format, language: &str| SubtitleTrack {
        index,
        format,
        language: Some(language.to_owned()),
        default: false,
        forced: false,
        hearing_impaired: false,
    };
    film.subtitles = vec![
        track(2, SubFormat::Pgs, "eng"),
        track(3, SubFormat::Srt, "fre"),
    ];
    film
}

struct Fixture {
    app: App,
    _server: tempfile::TempDir,
    library_id: String,
    film_id: String,
}

/// A server with no FFmpeg, a library with `Film.mkv` and `Film.en.srt` beside it, scanned for real.
async fn fixture() -> Fixture {
    let FakeServer { playback, folder } = fake_server(
        KnownAbilities::from_report(mac_report()),
        FakeProbe::new([("Film.mkv".to_owned(), film_with_tracks())]),
    );
    // A server that has FFmpeg would have a manager. This one has a manager whose FFmpeg doesn't exist,
    // so the track inside can be offered and then can't be pulled out.
    let app = common::claimed_with(Layers::default(), playback).await;
    let library = library(&app, "films").await;
    let library_id = library["id"].as_str().unwrap().to_owned();
    let root = folder_of(&library);
    std::fs::create_dir_all(root.join("Film")).unwrap();
    std::fs::write(root.join("Film/Film.mkv"), b"not really a film").unwrap();
    std::fs::write(root.join("Film/Film.en.srt"), FILM_EN_SRT).unwrap();
    let settings = ScanSettings {
        probe_workers: 1,
        walk_queue_capacity: 4,
        probe_timeout: Duration::from_secs(10),
        playback_cooldown: Duration::from_millis(1),
    };
    let summary = scan_library(
        &app.db,
        Arc::new(ScanProbe),
        PlaybackGate::default(),
        &settings,
        &library_id,
        &CancellationToken::new(),
        Arc::new(ScanProgress::default()),
    )
    .await
    .unwrap();
    assert_eq!(summary.probed, 1);
    let page = app.db.files_page(&library_id, None, 10).await.unwrap();
    assert_eq!(page.len(), 1);
    Fixture {
        film_id: page[0].id.clone(),
        app,
        _server: folder,
        library_id,
    }
}

/// A `GET` whose answer is text, not JSON.
async fn fetch(app: &App, uri: &str, bearer: Option<&str>) -> (StatusCode, HeaderMap, String) {
    let request = App::build("GET", uri, None, bearer, None);
    let response = app.router.clone().oneshot(request).await.unwrap();
    let (status, headers) = (response.status(), response.headers().clone());
    let bytes = axum::body::to_bytes(response.into_body(), 1024 * 1024)
        .await
        .unwrap();
    (status, headers, String::from_utf8(bytes.to_vec()).unwrap())
}

async fn save_subtitle_language(app: &App, bearer: &str, profile_id: &str, language: Value) {
    let uri = format!("/api/v1/profiles/{profile_id}/settings");
    let (status, _, mut settings) = app.send("GET", &uri, None, Some(bearer)).await;
    assert_eq!(status, StatusCode::OK, "{settings}");
    settings["subtitle_language"] = language;
    let (status, _, body) = app.send("PUT", &uri, Some(settings), Some(bearer)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

fn by_id(answer: &Value, id: u64) -> &Value {
    answer["subtitles"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == id)
        .unwrap_or_else(|| panic!("no subtitle {id}: {answer}"))
}

#[tokio::test]
async fn a_play_start_lists_the_films_subtitles_picks_the_saved_language_and_serves_the_file_beside_it()
 {
    let fx = fixture().await;
    let app = &fx.app;
    let (viewer, profile) = app.user("viewer", "member").await;
    let bearer = token(&viewer).to_owned();
    let profile_id = profile["id"].as_str().unwrap();
    save_subtitle_language(app, &bearer, profile_id, json!("en")).await;

    let (status, _, answer) = app
        .start_session(&bearer, start_body(&fx.film_id, &sdr_browser()))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{answer}");
    let ids: Vec<u64> = answer["subtitles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].as_u64().unwrap())
        .collect();
    assert_eq!(ids, [2, 3, 10_000], "{answer}");

    // The picture track is listed, with no URL: pictures can't become WebVTT.
    let picture = by_id(&answer, 2);
    assert_eq!(picture["kind"], "image");
    assert_eq!(picture["format"], "pgs");
    assert_eq!(picture["language"], "eng");
    assert!(picture.get("url").is_none(), "{picture}");
    // The track inside has its title from the scan, and a URL.
    let inside = by_id(&answer, 3);
    assert_eq!(inside["title"], "Français");
    assert_eq!(inside["kind"], "text");
    assert_eq!(inside["beside"], false);
    // The file beside, in the saved language. Text comes before pictures, so it's the one shown, and
    // this browser gets it as WebVTT.
    let beside = by_id(&answer, 10_000);
    assert_eq!(beside["language"], "en");
    assert_eq!(beside["format"], "srt");
    assert_eq!(beside["beside"], true);
    assert_eq!(beside["is_forced"], false);
    assert_eq!(beside["is_default"], false);
    assert_eq!(beside["chosen"], true, "{answer}");
    assert_eq!(beside["in_play"], false);
    assert_eq!(
        answer["plan"]["subtitles"],
        json!({"ConvertToWebVtt": {"track": 10_000}})
    );
    assert!(answer["plan"].get("subtitle_error").is_none(), "{answer}");
    let codes: Vec<&str> = answer["reasons"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|r| r["code"].as_str())
        .collect();
    assert!(!codes.contains(&"ROUTE.NOT_BUILT"), "{answer}");

    // It comes as WebVTT, with the bearer token...
    let session = answer["session_id"].as_str().unwrap();
    let url = beside["url"].as_str().unwrap();
    assert_eq!(
        url,
        format!("/media/sessions/{session}/subtitles/10000.vtt")
    );
    let (status, headers, text) = fetch(app, url, Some(&bearer)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert_eq!(headers[header::CONTENT_TYPE], "text/vtt; charset=utf-8");
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    assert_eq!(text, FILM_EN_VTT);
    // ...and with the signed link alone, as a receiver would fetch it.
    let signed = beside["signed_url"].as_str().unwrap();
    assert!(signed.starts_with(&format!("{url}?sig=")), "{signed}");
    let (status, _, text) = fetch(app, signed, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(text, FILM_EN_VTT);

    // Picture subtitles are refused with a code, never a body that pretends.
    let (status, headers, body) = app
        .send(
            "GET",
            &format!("/media/sessions/{session}/subtitles/2.vtt"),
            None,
            Some(&bearer),
        )
        .await;
    assert_problem(&headers, &body, status, "SUBTITLE.IMAGE_ONLY");
    assert_eq!(status, StatusCode::CONFLICT);
    // The track inside needs an FFmpeg this server doesn't really have.
    let (status, headers, body) = app
        .send("GET", inside["url"].as_str().unwrap(), None, Some(&bearer))
        .await;
    assert_problem(&headers, &body, status, "SUBTITLE.UNREADABLE");
    // A track the session never offered, or a name that isn't one, is nothing.
    for name in ["9.vtt", "10001.vtt", "10000", "x.vtt", ".vtt", "+3.vtt"] {
        let uri = format!("/media/sessions/{session}/subtitles/{name}");
        let (status, _, body) = fetch(app, &uri, Some(&bearer)).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{name}");
        assert_eq!(body, "", "{name}: a plain status");
    }

    // With no saved language and French sound, nothing forced is there to pick, so nothing shows.
    save_subtitle_language(app, &bearer, profile_id, Value::Null).await;
    let (status, _, answer) = app
        .start_session(&bearer, start_body(&fx.film_id, &sdr_browser()))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{answer}");
    assert_eq!(answer["plan"]["subtitles"], "Off");
    // A choice the client sends wins over the saved language.
    save_subtitle_language(app, &bearer, profile_id, json!("en")).await;
    let mut body = start_body(&fx.film_id, &sdr_browser());
    body["choice"] = serde_json::to_value(core_decision::UserChoice {
        subtitles: core_decision::SubtitleChoice::Track(3),
        ..Default::default()
    })
    .unwrap();
    let (status, _, answer) = app.start_session(&bearer, body).await;
    assert_eq!(status, StatusCode::CREATED, "{answer}");
    assert_eq!(by_id(&answer, 3)["chosen"], true);
    assert_eq!(by_id(&answer, 10_000)["chosen"], false);
}

/// A file's rating, as matching would store it.
async fn rate(app: &App, library_id: &str, file_id: &str, age: i64) {
    let found = FileMatch {
        file_id: file_id.to_owned(),
        library_id: library_id.to_owned(),
        signature: format!("sig-{file_id}-{age}"),
        edition: None,
        target: MatchTarget::Movie(ItemFacts {
            keys: vec![format!("t:{file_id}")],
            external_ids: Vec::new(),
            title: Sourced::new("Film".to_owned(), FieldSource::Nfo),
            sort_title: None,
            original_title: None,
            year: None,
            overview: None,
            content_rating: Some(Sourced::new(
                ContentRating {
                    text: format!("age {age}"),
                    min_age: Some(age),
                },
                FieldSource::Nfo,
            )),
            season_number: None,
            episode_number: None,
            air_date: None,
            match_source: FieldSource::Nfo,
            confidence_pct: 95,
        }),
    };
    app.db.apply_file_match(&found).await.unwrap();
}

/// A child can't fetch the subtitles of a film it can't play: not from another profile's session, not
/// once the film's rating goes above its ceiling, and not outside its time windows. Each is the same
/// plain 404 as a session that doesn't exist.
#[tokio::test]
async fn a_child_cant_fetch_the_subtitles_of_a_film_it_cant_play() {
    let fx = fixture().await;
    let app = &fx.app;
    rate(app, &fx.library_id, &fx.film_id, 7).await;
    let (_, child) = app.create_user("kid", "child").await;
    let child_profile = child["id"].as_str().unwrap().to_owned();
    assert_eq!(child["rating_ceiling_age"], 10);
    app.grant(&child_profile, &[&fx.library_id]).await;
    let owner = token(app.owner.as_ref().unwrap()).to_owned();
    let kid = app.pair(&owner, &child_profile, false).await;
    let kid = token(&kid).to_owned();

    // A grown-up's session on the same film is not the child's.
    let (status, _, grown) = app
        .start_session(&owner, start_body(&fx.film_id, &sdr_browser()))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{grown}");
    let grown_url = by_id(&grown, 10_000)["url"].as_str().unwrap().to_owned();
    let (status, _, body) = fetch(app, &grown_url, Some(&kid)).await;
    assert_eq!((status, body.as_str()), (StatusCode::NOT_FOUND, ""));

    // Its own session, on a film it may watch, works.
    let (status, _, own) = app
        .start_session(&kid, start_body(&fx.film_id, &sdr_browser()))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{own}");
    let url = by_id(&own, 10_000)["url"].as_str().unwrap().to_owned();
    let signed = by_id(&own, 10_000)["signed_url"]
        .as_str()
        .unwrap()
        .to_owned();
    let (status, _, text) = fetch(app, &url, Some(&kid)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(text, FILM_EN_VTT);

    // The film is rated above its ceiling now. Its token and its link get nothing.
    rate(app, &fx.library_id, &fx.film_id, 16).await;
    for (uri, bearer) in [(url.as_str(), Some(kid.as_str())), (signed.as_str(), None)] {
        let (status, headers, body) = fetch(app, uri, bearer).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
        assert_eq!(body, "", "{uri}: a plain status");
        assert_eq!(headers.get(header::CONTENT_TYPE), None);
    }

    // Back within its ceiling, but outside its time windows.
    rate(app, &fx.library_id, &fx.film_id, 7).await;
    let (status, _, _) = fetch(app, &url, Some(&kid)).await;
    assert_eq!(status, StatusCode::OK);
    app.set_time_windows(&child_profile, json!([])).await;
    let (status, _, body) = fetch(app, &url, Some(&kid)).await;
    assert_eq!((status, body.as_str()), (StatusCode::NOT_FOUND, ""));
}
