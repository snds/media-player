//! SRV-286: who may see and stop other people's playback. The owner may for anyone, an admin for their
//! own account and anyone below admin, and that stop is in the audit log. To everyone else a session that
//! isn't theirs is just as missing as one that doesn't exist. Direct play needs no FFmpeg, so none is used.

mod common;

use axum::http::StatusCode;
use common::playback::{FakeProbe, add_file, hdr10_tv, library, sdr_h264_mkv, start_body};
use common::{App, assert_problem, token};
use mp_api::Playback;
use mp_config::Layers;
use serde_json::Value;

const LIST: &str = "/api/v1/admin/playback-sessions";

async fn app() -> (App, String) {
    let probe = FakeProbe::new([("film.mkv".to_owned(), sdr_h264_mkv())]);
    let app = common::claimed_with(
        Layers::default(),
        Playback::without_ffmpeg().with_probe(probe),
    )
    .await;
    let films = library(&app, "films").await;
    let file = add_file(&app, &films, "film.mkv", &[0; 4096]).await;
    (app, file)
}

/// Starts direct play for whoever holds `tokens`, and gives back the session's ID and file URL.
async fn start(app: &App, tokens: &Value, file: &str) -> (String, String) {
    let (status, _, answer) = app
        .start_session(token(tokens), start_body(file, &hdr10_tv()))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{answer}");
    let id = answer["session_id"].as_str().unwrap().to_owned();
    (id, answer["urls"]["play"].as_str().unwrap().to_owned())
}

fn stop_uri(id: &str) -> String {
    format!("/api/v1/playback/sessions/{id}")
}

async fn listed(app: &App, tokens: &Value) -> Vec<String> {
    let (status, _, body) = app.send("GET", LIST, None, Some(token(tokens))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.get("next_cursor").is_none(), "{body}");
    body["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].as_str().unwrap().to_owned())
        .collect()
}

/// A stop that's refused: the same 404 problem as a session that never existed.
async fn refused_like_missing(app: &App, tokens: &Value, id: &str, who: &str) {
    let (_, headers, body) = app
        .send("DELETE", &stop_uri(id), None, Some(token(tokens)))
        .await;
    assert_problem(
        &headers,
        &body,
        StatusCode::NOT_FOUND,
        "PLAYBACK.SESSION_NOT_FOUND",
    );
    let (_, _, missing) = app
        .send(
            "DELETE",
            &stop_uri("01J9ZZZZZZZZZZZZZZZZZZZZZZ"),
            None,
            Some(token(tokens)),
        )
        .await;
    for field in ["status", "code", "title", "detail", "type"] {
        assert_eq!(body[field], missing[field], "{who}: {field}");
    }
    let owner = app.owner.clone().unwrap();
    assert!(
        listed(app, &owner).await.iter().any(|s| s == id),
        "{who}: it was stopped"
    );
}

async fn stops_recorded(app: &App) -> Vec<Value> {
    let (status, _, body) = app.get("/api/v1/admin/audit-events?limit=200").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["action"] == "playback.session_stopped")
        .cloned()
        .collect()
}

#[tokio::test]
async fn an_admin_sees_and_stops_a_members_session_and_the_stop_is_recorded() {
    let (app, file) = app().await;
    let (viewer, viewer_profile) = app.user("viewer", "member").await;
    let (admin, _) = app.user("boss", "admin").await;
    let (stranger, _) = app.user("stranger", "member").await;
    let (curator, _) = app.user("curator", "curator").await;
    let (id, play) = start(&app, &viewer, &file).await;
    let who = app.principal(&viewer).await;

    // The admin sees it, with whose it is and what it plays.
    let (status, _, body) = app.send("GET", LIST, None, Some(token(&admin))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let session = &body["items"][0];
    assert_eq!(body["items"].as_array().unwrap().len(), 1, "{body}");
    assert_eq!(session["id"], id.as_str());
    assert_eq!(session["user_id"], who.user_id.as_str());
    assert_eq!(session["profile_id"], viewer_profile["id"]);
    assert_eq!(session["device_id"], who.device_id.as_str());
    assert_eq!(session["runs_ffmpeg"], false);
    assert_eq!(session["file_id"], file.as_str());
    assert!(session["started_at"].as_str().unwrap().ends_with('Z'));

    // Nobody without the right may list, and to them someone else's session doesn't exist.
    for (tokens, who) in [(&stranger, "a member"), (&curator, "a curator")] {
        let (status, headers, body) = app.send("GET", LIST, None, Some(token(tokens))).await;
        assert_problem(&headers, &body, StatusCode::FORBIDDEN, "AUTH.FORBIDDEN");
        assert_eq!(status, StatusCode::FORBIDDEN, "{who}");
        refused_like_missing(&app, tokens, &id, who).await;
    }
    assert!(stops_recorded(&app).await.is_empty());

    // The admin stops it. Its file is gone, and the stop is in the log with who did it to whom.
    let (status, _, body) = app
        .send("DELETE", &stop_uri(&id), None, Some(token(&admin)))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let (status, _, _) = app.send("HEAD", &play, None, Some(token(&viewer))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(listed(&app, &admin).await.is_empty());
    let boss = app.principal(&admin).await;
    let stops = stops_recorded(&app).await;
    assert_eq!(stops.len(), 1, "{stops:?}");
    assert_eq!(stops[0]["actor_user_id"], boss.user_id.as_str());
    assert_eq!(stops[0]["actor_device_id"], boss.device_id.as_str());
    assert_eq!(stops[0]["target_id"], id.as_str());
    assert_eq!(stops[0]["detail"]["user_id"], who.user_id.as_str());
    assert_eq!(stops[0]["detail"]["profile_id"], viewer_profile["id"]);
    assert_eq!(stops[0]["detail"]["device_id"], who.device_id.as_str());

    // Stopping it again is stopping nothing.
    refused_like_missing_after_stop(&app, &admin, &id).await;

    // Someone stopping their own session is ordinary playback, and isn't recorded.
    let (own, _) = start(&app, &viewer, &file).await;
    let (status, _, _) = app
        .send("DELETE", &stop_uri(&own), None, Some(token(&viewer)))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(stops_recorded(&app).await.len(), 1);
}

async fn refused_like_missing_after_stop(app: &App, tokens: &Value, id: &str) {
    let (_, headers, body) = app
        .send("DELETE", &stop_uri(id), None, Some(token(tokens)))
        .await;
    assert_problem(
        &headers,
        &body,
        StatusCode::NOT_FOUND,
        "PLAYBACK.SESSION_NOT_FOUND",
    );
}

/// An admin has no say over the owner or another admin, the same as with their devices. The owner has
/// a say over everyone.
#[tokio::test]
async fn an_admin_cant_see_or_stop_the_owners_or_another_admins_session() {
    let (app, file) = app().await;
    let owner = app.owner.clone().unwrap();
    let (admin, _) = app.user("boss", "admin").await;
    let (other_admin, _) = app.user("deputy", "admin").await;
    let (owners_session, _) = start(&app, &owner, &file).await;
    let (deputys_session, _) = start(&app, &other_admin, &file).await;
    let (own_session, _) = start(&app, &admin, &file).await;

    assert_eq!(listed(&app, &admin).await, vec![own_session.clone()]);
    refused_like_missing(&app, &admin, &owners_session, "the owner's").await;
    refused_like_missing(&app, &admin, &deputys_session, "another admin's").await;

    let mut all = vec![
        owners_session.clone(),
        deputys_session.clone(),
        own_session.clone(),
    ];
    all.sort();
    assert_eq!(listed(&app, &owner).await, all);
    for id in [&deputys_session, &own_session] {
        let (status, _, _) = app
            .send("DELETE", &stop_uri(id), None, Some(token(&owner)))
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }
    assert_eq!(listed(&app, &owner).await, vec![owners_session]);
    assert_eq!(stops_recorded(&app).await.len(), 2);
}

/// The right comes from a person signed in, never from a paired TV, even an owner's.
#[tokio::test]
async fn a_paired_tv_of_the_owner_cant_stop_anyone_elses_playback() {
    let (app, file) = app().await;
    let owner = app.owner.clone().unwrap();
    let (viewer, _) = app.user("viewer", "member").await;
    let owner_profile = app.principal(&owner).await.profile_id;
    let tv = app.pair(token(&owner), &owner_profile, false).await;
    let (id, _) = start(&app, &viewer, &file).await;
    let (status, _, _) = app.send("GET", LIST, None, Some(token(&tv))).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    refused_like_missing(&app, &tv, &id, "a paired TV").await;
}

/// The list pages like every other list.
#[tokio::test]
async fn the_list_pages_with_cursors() {
    let (app, file) = app().await;
    let owner = app.owner.clone().unwrap();
    let mut started = Vec::new();
    for name in ["a", "b", "c"] {
        let (tokens, _) = app.user(name, "member").await;
        started.push(start(&app, &tokens, &file).await.0);
    }
    started.sort();
    let mut seen = Vec::new();
    let mut uri = format!("{LIST}?limit=2");
    loop {
        let (status, _, body) = app.send("GET", &uri, None, Some(token(&owner))).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        for item in body["items"].as_array().unwrap() {
            seen.push(item["id"].as_str().unwrap().to_owned());
        }
        match body["next_cursor"].as_str() {
            Some(cursor) => uri = format!("{LIST}?limit=2&cursor={cursor}"),
            None => break,
        }
    }
    assert_eq!(seen, started);
    let (status, headers, body) = app
        .send("GET", &format!("{LIST}?limit=0"), None, Some(token(&owner)))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_problem(&headers, &body, status, "REQUEST.INVALID");
}

/// SRV-078: every page says how full the disk space for segments is, when there's an FFmpeg to make
/// them. With none, there's nothing to say, and it's left out.
#[tokio::test]
async fn the_list_says_how_full_the_segment_cache_is() {
    let (app, _) = app().await;
    let owner = app.owner.clone().unwrap();
    let (status, _, body) = app.send("GET", LIST, None, Some(token(&owner))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.get("segment_cache").is_none(), "{body}");

    let work = tempfile::tempdir().unwrap();
    // Nothing runs this. Listing sessions never starts FFmpeg.
    let tools = mp_transcode::FfmpegTools::beside(work.path().join("ffmpeg"));
    let manager = mp_transcode::SessionManager::new(
        tools,
        work.path().join("sessions"),
        mp_transcode::SessionConfig::default(),
    )
    .with_cache_limits(mp_transcode::CacheLimits {
        max_bytes: 512 * 1024 * 1024,
        ..mp_transcode::CacheLimits::default()
    });
    let app = common::claimed_with(
        Layers::default(),
        Playback::new(std::sync::Arc::new(manager)),
    )
    .await;
    let owner = app.owner.clone().unwrap();
    let (status, _, body) = app.send("GET", LIST, None, Some(token(&owner))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["segment_cache"],
        serde_json::json!({"used_bytes": 0, "max_bytes": 536870912, "evicted_segments": 0}),
        "{body}"
    );
}
