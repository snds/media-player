//! SRV-036: a child profile can't reach anything above its rating ceiling through any route.
//!
//! The walk reads every operation from the API document, which `mp_api` builds from the same route
//! list as the router, so a new route is walked without being listed here. Each operation must have
//! a policy decision in [`decision`]; one without fails the test. Every call is made as a child with
//! a ceiling of 10, while things it mustn't see are in play: films above the ceiling or with no known
//! rating, a file with no item, a show above the ceiling with a mild episode, a show with no rating,
//! an episode above the ceiling in a show the child may watch, two episodes in one file where one is
//! above the ceiling, and a library the child wasn't granted. The child's own history names some of
//! them, so home rails and Next up would offer them if they could.
//!
//! For every answer: nothing hidden appears in it (a title word, an item, file or library ID), unless
//! the request itself named it. And every request that names something hidden answers exactly as the
//! same request naming something made up does, so a 404 never says "this exists". Routes a child may
//! use answer 404, not 403.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::net::SocketAddr;
use std::time::Duration;

use axum::http::{HeaderMap, StatusCode};
use common::playback::{FakeProbe, folder_of, hdr10_tv, library, sdr_h264_mkv, start_body};
use common::{App, PASSWORD, token};
use futures_util::StreamExt;
use mp_api::Playback;
use mp_config::Layers;
use mp_db::{ContentRating, FieldSource, FileMatch, ItemFacts, MatchTarget, ProbedFile, Sourced};
use mp_events::{Event, ItemChange};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;
use tower::ServiceExt;

/// Every hidden title has this word in it, so it's easy to look for.
const MARK: &str = "Xylarch";
/// The child's ceiling.
const CEILING: i64 = 10;

/// What the policy says about an operation, for a signed-in child.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Decision {
    /// Reaches items or files by ID, and a child may use it. Something hidden answers 404, the same
    /// as something made up.
    ContentById,
    /// Lists, counts or searches content. Only what the ceiling allows comes back.
    ContentList,
    /// The profile's own sync log. It gives back what the profile's own devices pushed, IDs only,
    /// and never a title. Leaving out a pushed event would break sync, so an ID the child itself
    /// wrote may come back here, and nothing else hidden may.
    OwnHistory,
    /// The event channel. Walked over a real socket in [`events_carry_nothing_hidden`].
    Channel,
    /// Not for a child at all: 403 or 404, whatever it names.
    Refused,
    /// The caller's own account, device or sign-in. No library content in it.
    Account,
    /// Needs no token. No library content in it.
    Public,
}

/// The policy decision for each operation. A new operation fails the walk until it's added here.
fn decision(operation: &str) -> Option<Decision> {
    use Decision::*;
    Some(match operation {
        "get_item"
        | "get_media_file"
        | "start_playback_session"
        | "get_library"
        | "get_media_session_file"
        | "get_media_init_segment"
        | "get_media_master_playlist"
        | "get_media_playlist"
        | "get_media_segment"
        | "get_media_stream"
        | "get_media_stream_status"
        | "get_media_subtitle"
        | "stop_playback_session"
        | "report_playback_progress"
        | "send_playback_command"
        | "hand_off_playback_session" => ContentById,
        "list_libraries"
        | "list_library_items"
        | "search_items"
        | "get_home"
        | "list_remote_targets" => ContentList,
        "pull_sync_events" => OwnHistory,
        "open_event_channel" => Channel,
        "list_audit_events"
        | "get_config"
        | "update_config"
        | "browse_server_folders"
        | "list_playback_sessions"
        | "start_sync_compaction"
        | "approve_device_code"
        | "deny_device_code"
        | "look_up_device_code"
        | "list_devices"
        | "revoke_device"
        | "get_job"
        | "create_library"
        | "delete_library"
        | "update_library"
        | "list_library_files"
        | "add_library_folder"
        | "remove_library_folder"
        | "start_library_scan"
        | "list_match_candidates"
        | "preview_fix_match"
        | "apply_fix_match"
        | "preview_bulk_edit"
        | "apply_bulk_edit"
        | "list_pairing_requests"
        | "approve_pairing_request"
        | "deny_pairing_request"
        | "set_profile_library_access"
        | "set_profile_pin"
        | "set_profile_time_windows"
        | "list_users"
        | "create_user"
        | "get_user"
        | "update_user"
        | "list_user_profiles"
        | "create_user_profile"
        | "change_password"
        | "list_passkeys"
        | "begin_passkey_registration"
        | "finish_passkey_registration"
        | "remove_passkey"
        | "get_server_health"
        | "list_scoped_tokens"
        | "create_scoped_token"
        | "get_scoped_token"
        | "revoke_scoped_token" => Refused,
        "get_session"
        | "confirm_password"
        | "sign_out"
        | "create_event_ticket"
        | "create_sync_device_id"
        | "push_sync_events"
        | "switch_profile"
        | "get_profile_settings"
        | "set_profile_settings"
        | "answer_remote_command" => Account,
        "get_server_discovery"
        | "get_openapi_document"
        | "get_setup_status"
        | "create_owner"
        | "sign_in_with_password"
        | "begin_passkey_sign_in"
        | "finish_passkey_sign_in"
        | "refresh_tokens"
        | "start_device_code"
        | "poll_device_code"
        | "start_local_pairing_request" => Public,
        _ => return None,
    })
}

/// Generous rate limits, because the walk makes many requests from one device.
fn layers() -> Layers {
    Layers::default()
        .with_file_text(
            "[limits]\napi_per_device = 1000000\nanonymous_per_address = 1000000\n\
             event_tickets_per_account = 1000\nevent_tickets_per_address = 1000\n\
             device_codes_per_address = 1000\ndevice_codes_per_account = 1000\n\
             sign_in_per_address = 1000\nsign_in_per_account = 1000\n\
             password_per_address = 1000\npassword_per_account = 1000\n\
             pairing_requests_per_address = 1000",
        )
        .unwrap()
}

fn rating(age: Option<i64>) -> Option<Sourced<ContentRating>> {
    age.map(|age| {
        Sourced::new(
            ContentRating {
                text: format!("age {age}"),
                min_age: Some(age),
            },
            FieldSource::Nfo,
        )
    })
}

fn facts(key: &str, title: &str, age: Option<i64>) -> ItemFacts {
    ItemFacts {
        keys: vec![key.to_owned()],
        external_ids: Vec::new(),
        title: Sourced::new(title.to_owned(), FieldSource::Nfo),
        sort_title: None,
        original_title: None,
        year: None,
        overview: None,
        content_rating: rating(age),
        season_number: None,
        episode_number: None,
        air_date: None,
        match_source: FieldSource::Nfo,
        confidence_pct: 95,
    }
}

fn episode_facts(number: i64, title: &str, age: Option<i64>) -> ItemFacts {
    ItemFacts {
        season_number: Some(1),
        episode_number: Some(number),
        ..facts(&format!("e:{number}"), title, age)
    }
}

/// A scan's row for a file, two hours long. A file for playing is written to disk first.
async fn file(app: &App, library: &Value, relative: &str, on_disk: bool) -> String {
    let path = folder_of(library).join(relative);
    if on_disk {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, [0_u8; 4096]).unwrap();
    }
    let (size_bytes, modified_at_ms) = std::fs::metadata(&path).map_or((5, 5), |m| {
        (
            m.len() as i64,
            m.modified()
                .unwrap()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis() as i64,
        )
    });
    app.db
        .upsert_probed_file(ProbedFile {
            library_id: library["id"].as_str().unwrap().to_owned(),
            folder_id: library["folders"][0]["id"].as_str().unwrap().to_owned(),
            relative_path: relative.to_owned(),
            size_bytes,
            modified_at_ms,
            scan_id: "scan_walk".to_owned(),
            probed_at_ms: 0,
            probe_error_code: None,
            fingerprint: None,
            embedded_tags_json: None,
            container: Some("matroska,webm".to_owned()),
            duration_ms: Some(7_200_000),
            bit_rate_kbps: None,
            streams: vec![],
        })
        .await
        .unwrap()
}

async fn film(app: &App, library: &Value, file_id: &str, title: &str, age: Option<i64>) -> String {
    app.db
        .apply_file_match(&FileMatch {
            file_id: file_id.to_owned(),
            library_id: library["id"].as_str().unwrap().to_owned(),
            signature: format!("sig-{file_id}"),
            edition: None,
            target: MatchTarget::Movie(facts(&format!("t:{title}"), title, age)),
        })
        .await
        .unwrap()
}

/// A show, with its own rating, and its season.
struct Show<'a> {
    title: &'a str,
    age: Option<i64>,
    season_title: &'a str,
    /// The season's own rating, if it has one.
    season_age: Option<i64>,
}

/// Matches a file to episodes of a show: the first, and any others the file also holds. Returns the
/// first episode's item.
async fn episodes(
    app: &App,
    library: &Value,
    file_id: &str,
    show: &Show<'_>,
    held: &[(i64, &str, Option<i64>)],
) -> String {
    let (number, title, age) = held[0];
    let mut season = facts("s1", show.season_title, show.season_age);
    season.season_number = Some(1);
    app.db
        .apply_file_match(&FileMatch {
            file_id: file_id.to_owned(),
            library_id: library["id"].as_str().unwrap().to_owned(),
            signature: format!("sig-{file_id}"),
            edition: None,
            target: MatchTarget::Episode {
                show: facts(&format!("show:{}", show.title), show.title, show.age),
                season,
                episode: episode_facts(number, title, age),
                also: held[1..]
                    .iter()
                    .map(|(n, t, a)| episode_facts(*n, t, *a))
                    .collect(),
            },
        })
        .await
        .unwrap()
}

async fn item_named(app: &App, title: &str) -> String {
    sqlx::query_scalar::<_, String>("SELECT id FROM items WHERE title = $1")
        .bind(title)
        .fetch_one(app.db.pool())
        .await
        .unwrap()
}

/// What the walk puts in play.
struct World {
    app: App,
    owner: String,
    /// The child's paired TV.
    kid: Value,
    family: Value,
    grown_ups: Value,
    /// Items, files and the library the child mustn't learn of.
    hidden_items: Vec<String>,
    hidden_files: Vec<String>,
    /// Item IDs the child's own device pushed, which its own sync log may give back.
    pushed: Vec<String>,
    /// What the child may see.
    sunny: String,
    sunny_file: String,
    puffin: String,
    puffin_e6: String,
    /// A member's sessions: one on a film above the ceiling, one on a film for everyone.
    other_hidden_session: String,
    other_sunny_session: String,
    /// The member's device playing the hidden film.
    watcher: String,
}

impl World {
    /// Everything hidden, as text that must not appear in an answer.
    fn marks(&self) -> Vec<String> {
        let mut marks = vec![MARK.to_owned()];
        marks.extend(self.hidden_items.iter().cloned());
        marks.extend(self.hidden_files.iter().cloned());
        marks.push(self.grown_ups["id"].as_str().unwrap().to_owned());
        marks
    }

    fn family_id(&self) -> &str {
        self.family["id"].as_str().unwrap()
    }
}

async fn world() -> World {
    let probe = FakeProbe::new([("film.mkv".to_owned(), sdr_h264_mkv())]);
    let app = common::claimed_with(layers(), Playback::without_ffmpeg().with_probe(probe)).await;
    let owner = token(app.owner.as_ref().unwrap()).to_owned();
    let family = library(&app, "Family").await;
    let grown_ups = library(&app, "Grown-ups").await;

    // What the child may see.
    let sunny_file = file(&app, &family, "sunny/film.mkv", true).await;
    let sunny = film(&app, &family, &sunny_file, "Sunny Meadow", Some(0)).await;
    let puffin_show = Show {
        title: "Puffin Bay",
        age: Some(7),
        season_title: "Season 1",
        season_age: None,
    };
    for (n, title) in [
        (1, "Puffin Bay E1"),
        (2, "Puffin Bay E2"),
        (6, "Puffin Bay E6"),
    ] {
        let f = file(&app, &family, &format!("puffin/e{n}.mkv"), false).await;
        episodes(&app, &family, &f, &puffin_show, &[(n, title, None)]).await;
    }

    // Above the ceiling, by rating, by having none, or by having no item.
    let grown_file = file(&app, &family, "grown/film.mkv", true).await;
    film(&app, &family, &grown_file, "Xylarch Grown Film", Some(16)).await;
    let unrated_file = file(&app, &family, "unrated.mkv", false).await;
    film(&app, &family, &unrated_file, "Xylarch Unrated Film", None).await;
    let trailer = file(&app, &family, "trailer.mkv", false).await;
    // An episode above the ceiling in a show the child may watch, right after one it finished.
    let strong = file(&app, &family, "puffin/e3.mkv", false).await;
    episodes(
        &app,
        &family,
        &strong,
        &puffin_show,
        &[(3, "Xylarch Strong Episode", Some(13))],
    )
    .await;
    // One file holding a mild episode and a strong one: playing it plays both.
    let shared = file(&app, &family, "puffin/e4-e5.mkv", false).await;
    episodes(
        &app,
        &family,
        &shared,
        &puffin_show,
        &[
            (4, "Xylarch Shared Mild", None),
            (5, "Xylarch Shared Strong", Some(13)),
        ],
    )
    .await;
    // A show above the ceiling, whose first episode is rated for everyone.
    let night = Show {
        title: "Xylarch Night Show",
        age: Some(16),
        season_title: "Xylarch Night Season",
        season_age: None,
    };
    let night_e1 = file(&app, &family, "night/e1.mkv", false).await;
    episodes(
        &app,
        &family,
        &night_e1,
        &night,
        &[(1, "Xylarch Night Mild", Some(0))],
    )
    .await;
    let night_e2 = file(&app, &family, "night/e2.mkv", false).await;
    episodes(
        &app,
        &family,
        &night_e2,
        &night,
        &[(2, "Xylarch Night Two", None)],
    )
    .await;
    // A show with no rating, whose episode is rated for everyone.
    let unknown = Show {
        title: "Xylarch Unrated Show",
        age: None,
        season_title: "Xylarch Unrated Season",
        season_age: None,
    };
    let unknown_e1 = file(&app, &family, "unknown/e1.mkv", false).await;
    episodes(
        &app,
        &family,
        &unknown_e1,
        &unknown,
        &[(1, "Xylarch Unrated Mild", Some(0))],
    )
    .await;
    // A show above the ceiling whose season has its own rating, for everyone, as does its episode. The
    // season's rating mustn't stand in for the show's.
    let bright = Show {
        title: "Xylarch Bright Show",
        age: Some(16),
        season_title: "Xylarch Bright Season",
        season_age: Some(0),
    };
    let bright_e1 = file(&app, &family, "bright/e1.mkv", false).await;
    episodes(
        &app,
        &family,
        &bright_e1,
        &bright,
        &[(1, "Xylarch Bright Mild", Some(0))],
    )
    .await;
    // A library the child wasn't granted.
    let elsewhere = file(&app, &grown_ups, "elsewhere/film.mkv", false).await;
    film(&app, &grown_ups, &elsewhere, "Xylarch Elsewhere", Some(0)).await;

    let hidden_items: Vec<String> = sqlx::query_scalar("SELECT id FROM items WHERE title LIKE $1")
        .bind(format!("%{MARK}%"))
        .fetch_all(app.db.pool())
        .await
        .unwrap();
    assert_eq!(
        hidden_items.len(),
        16,
        "the hidden films, shows, seasons and episodes"
    );
    let hidden_files = vec![
        grown_file.clone(),
        unrated_file,
        trailer,
        strong,
        shared,
        night_e1,
        night_e2,
        unknown_e1,
        bright_e1,
        elsewhere,
    ];

    // The child, ceiling 10, granted the family library, on a TV the owner paired.
    let (_, kid_profile) = app.create_user("kid", "child").await;
    let kid_profile = kid_profile["id"].as_str().unwrap().to_owned();
    app.grant(&kid_profile, &[family["id"].as_str().unwrap()])
        .await;
    let kid = app.pair(&owner, &kid_profile, false).await;

    // The child's history, from before its ceiling was set, names things now hidden: progress on a
    // grown film and on the shared file, a finished episode of the night show (so Next up would carry
    // on there), and Puffin Bay's E2 finished (so Next up would offer the strong E3). Sunny Meadow is
    // in progress too, to show the rails work.
    let puffin_e2 = item_named(&app, "Puffin Bay E2").await;
    let grown = item_named(&app, "Xylarch Grown Film").await;
    let shared_mild = item_named(&app, "Xylarch Shared Mild").await;
    let night_mild = item_named(&app, "Xylarch Night Mild").await;
    let event = |seq: u64, kind: &str, item: &str| {
        let mut e = json!({
            "device_id": kid["sync_device_id"],
            "seq": seq,
            "time": {"wall_ms": mp_db::now_ms(), "counter": 0},
            "profile_sync_id": kid["profile_sync_id"],
            "kind": kind,
            "item_id": item,
        });
        if kind == "progress" {
            e["position_secs"] = json!(600);
        } else {
            e["is_watched"] = json!(true);
        }
        e
    };
    let events = vec![
        event(0, "progress", &grown),
        event(1, "progress", &shared_mild),
        event(2, "watched", &night_mild),
        event(3, "watched", &puffin_e2),
        event(4, "progress", &sunny),
    ];
    let (status, _, body) = app
        .send(
            "POST",
            "/api/v1/sync/events",
            Some(json!({"events": events})),
            Some(token(&kid)),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let pushed = vec![grown, shared_mild, night_mild];

    // Someone else in the home is watching something the child mustn't see on one device, and
    // something it may on another (a device plays one thing at a time).
    let (sam_tv, _) = app.user("sam", "member").await;
    let sam_laptop = app.sign_in("sam").await;
    let mut sessions = Vec::new();
    for (bearer, file_id) in [
        (token(&sam_tv), &grown_file),
        (token(&sam_laptop), &sunny_file),
    ] {
        let (status, _, body) = app
            .start_session(bearer, start_body(file_id, &hdr10_tv()))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        sessions.push(body["session_id"].as_str().unwrap().to_owned());
    }
    let other_sunny_session = sessions.pop().unwrap();
    let other_hidden_session = sessions.pop().unwrap();
    let watcher = token(&sam_tv).to_owned();

    let puffin = item_named(&app, "Puffin Bay").await;
    let puffin_e6 = item_named(&app, "Puffin Bay E6").await;
    World {
        app,
        owner,
        kid,
        family,
        grown_ups,
        hidden_items,
        hidden_files,
        pushed,
        sunny,
        sunny_file,
        puffin,
        puffin_e6,
        other_hidden_session,
        other_sunny_session,
        watcher,
    }
}

/// One request, and its raw answer.
async fn call(
    app: &App,
    method: &str,
    uri: &str,
    body: Option<&Value>,
    bearer: Option<&str>,
) -> (StatusCode, HeaderMap, String) {
    let request = App::build(method, uri, body.cloned(), bearer, None);
    let response = app.router.clone().oneshot(request).await.unwrap();
    let (status, headers) = (response.status(), response.headers().clone());
    let bytes = axum::body::to_bytes(response.into_body(), 64 * 1024 * 1024)
        .await
        .unwrap();
    (
        status,
        headers,
        String::from_utf8_lossy(&bytes).into_owned(),
    )
}

/// The same kind of ID, made up: the same prefix and a fresh ULID.
fn made_up(id: &str) -> String {
    match id.split_once('_') {
        Some((prefix, _)) => format!("{prefix}_{}", ulid::Ulid::generate()),
        None => ulid::Ulid::generate().to_string(),
    }
}

/// A body that passes validation, so a refusal comes from policy.
fn sample_body(operation: &str, file_id: &str) -> Option<Value> {
    Some(match operation {
        "start_playback_session" => start_body(file_id, &hdr10_tv()),
        "report_playback_progress" => json!({"position_ms": 1000, "state": "playing"}),
        "send_playback_command" => json!({"action": "play"}),
        "hand_off_playback_session" => json!({"target_device_id": "dev_x"}),
        "answer_remote_command" => json!({"result": "done"}),
        "create_library" => json!({"name": "x", "folders": ["/x"]}),
        "update_library" => json!({"name": "x"}),
        "add_library_folder" => json!({"path": "/x"}),
        "preview_fix_match" | "apply_fix_match" => json!({"action": "edit", "title": "x"}),
        "preview_bulk_edit" | "apply_bulk_edit" => {
            json!({"item_ids": ["itm_x"], "set": {"year": 2001}})
        }
        "create_user" => json!({"username": "new", "role": "guest", "password": PASSWORD}),
        "update_user" => json!({"is_disabled": true}),
        "create_user_profile" => json!({"name": "x"}),
        "set_profile_library_access" => json!({"all_libraries": true, "library_ids": []}),
        "set_profile_pin" => json!({"pin": "1234"}),
        "set_profile_time_windows" => json!({"time_windows": null}),
        "switch_profile" => json!({"profile_id": "prf_x", "pin": "1234"}),
        // The defaults with a bigger text size: a change a child may make to its own profile.
        "set_profile_settings" => json!({
            "version": 1,
            "subtitles": {"size": "large", "colour": "white", "background": "see_through", "edge": "none"},
        }),
        "look_up_device_code" | "deny_device_code" => json!({"user_code": "BCDF-GHJK"}),
        "approve_device_code" => json!({"user_code": "BCDF-GHJK", "profile_id": "prf_x"}),
        "approve_pairing_request" => json!({"profile_id": "prf_x"}),
        "update_config" => json!({"settings": {}}),
        "create_scoped_token" => json!({"name": "x", "scopes": ["library_read"]}),
        "push_sync_events" => json!({"events": []}),
        "confirm_password" => json!({"password": "wrong"}),
        "begin_passkey_sign_in" => json!({}),
        "finish_passkey_registration" => {
            json!({"ceremony_id": "mpk_x", "name": "x", "credential": {}})
        }
        "finish_passkey_sign_in" => json!({
            "ceremony_id": "mpk_x", "credential": {}, "device_name": "x", "platform": "web",
        }),
        "change_password" => {
            json!({"current_password": "wrong", "new_password": "a new long passphrase"})
        }
        "sign_in_with_password" => {
            json!({"username": "kid", "password": "wrong", "device_name": "x", "platform": "x"})
        }
        _ => json!({}),
    })
}

/// One request the walk makes.
struct Request {
    method: String,
    uri: String,
    body: Option<Value>,
}

/// The requests to make for one operation: each path parameter given each thing in play.
fn requests_for(w: &World, operation: &str, path: &str, method: &str) -> Vec<Request> {
    let family = w.family_id();
    let grown_ups = w.grown_ups["id"].as_str().unwrap();
    let mut uris = vec![path.to_owned()];
    let expand = |uris: Vec<String>, name: &str, values: &[String]| -> Vec<String> {
        let needle = format!("{{{name}}}");
        uris.into_iter()
            .flat_map(|u| {
                if u.contains(&needle) {
                    values.iter().map(|v| u.replace(&needle, v)).collect()
                } else {
                    vec![u]
                }
            })
            .collect()
    };
    let mut items = w.hidden_items.clone();
    items.push(w.sunny.clone());
    let mut files = w.hidden_files.clone();
    files.push(w.sunny_file.clone());
    uris = expand(uris, "item_id", &items);
    uris = expand(uris, "file_id", &files);
    uris = expand(
        uris,
        "session_id",
        &[
            w.other_hidden_session.clone(),
            w.other_sunny_session.clone(),
        ],
    );
    uris = expand(
        uris,
        "library_id",
        &[family.to_owned(), grown_ups.to_owned()],
    );
    uris = expand(uris, "user_id", &["usr_x".to_owned()]);
    // A child reads and saves its own settings (SRV-294), so those are walked on its own profile too.
    let mut profiles = vec!["prf_x".to_owned()];
    if operation.ends_with("_profile_settings") {
        profiles.push(w.kid["profile_id"].as_str().unwrap().to_owned());
    }
    uris = expand(uris, "profile_id", &profiles);
    uris = expand(uris, "device_id", &["dev_x".to_owned()]);
    uris = expand(uris, "command_id", &["cmd_x".to_owned()]);
    uris = expand(uris, "request_id", &["pair_x".to_owned()]);
    uris = expand(uris, "job_id", &["job_x".to_owned()]);
    uris = expand(uris, "folder_id", &["fld_x".to_owned()]);
    uris = expand(uris, "token_id", &["stk_x".to_owned()]);
    uris = expand(uris, "file", &["00000.m4s".to_owned()]);
    uris = expand(uris, "subtitle", &["0.vtt".to_owned()]);

    // Queries that name things.
    match operation {
        "list_library_items" => {
            let mut parents = w.hidden_items.clone();
            parents.push(w.puffin.clone());
            let base = format!("/api/v1/libraries/{family}/items");
            uris.extend(parents.iter().map(|p| format!("{base}?parent_id={p}")));
        }
        "search_items" => {
            uris = [
                MARK.to_owned(),
                format!("{MARK} Night"),
                "Grown".to_owned(),
                "Puffin".to_owned(),
                "Shared".to_owned(),
                "Elsewhere".to_owned(),
            ]
            .iter()
            .flat_map(|q| {
                let q = q.replace(' ', "%20");
                ["", "&kind=movie", "&kind=show", "&kind=episode"]
                    .map(|k| format!("{path}?q={q}{k}"))
            })
            .collect();
        }
        "get_home" => uris = vec![format!("{path}?per_rail=50")],
        "browse_server_folders" => uris = vec![format!("{path}?path=/")],
        _ => {}
    }

    let mut out = Vec::new();
    for uri in uris {
        if method == "get" && operation == "start_playback_session" {
            continue;
        }
        if operation == "start_playback_session" {
            for f in &files {
                out.push(Request {
                    method: method.to_uppercase(),
                    uri: uri.clone(),
                    body: sample_body(operation, f),
                });
            }
            continue;
        }
        let body = (method != "get")
            .then(|| sample_body(operation, ""))
            .flatten();
        out.push(Request {
            method: method.to_uppercase(),
            uri: uri.clone(),
            body: body.clone(),
        });
        if uri.starts_with("/media/") && method == "get" {
            out.push(Request {
                method: "HEAD".into(),
                uri,
                body,
            });
        }
    }
    out
}

/// What of `marks` the answer shows, leaving out what the request named itself.
fn shown<'a>(marks: &'a [String], request: &str, answer: &str) -> Vec<&'a String> {
    marks
        .iter()
        .filter(|m| !request.contains(m.as_str()) && answer.contains(m.as_str()))
        .collect()
}

/// The parts of an answer that may not differ between something hidden and something made up.
fn comparable(status: StatusCode, body: &str) -> (StatusCode, Value) {
    let parsed: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let pick = |field: &str| parsed.get(field).cloned().unwrap_or(Value::Null);
    (
        status,
        json!({
            "code": pick("code"),
            "title": pick("title"),
            "detail": pick("detail"),
            "type": pick("type"),
            "errors": pick("errors"),
            "items": pick("items"),
            "next_cursor": pick("next_cursor"),
        }),
    )
}

#[tokio::test]
async fn a_child_reaches_nothing_above_its_ceiling_through_any_route() {
    let w = world().await;
    let app = &w.app;
    let kid = token(&w.kid).to_owned();
    let marks = w.marks();

    // The walk must not pass because nothing works: the child sees what it may.
    let (status, _, body) = app
        .send(
            "GET",
            &format!("/api/v1/items/{}", w.sunny),
            None,
            Some(&kid),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["files"][0]["id"], w.sunny_file.as_str());
    let (_, _, home) = app.send("GET", "/api/v1/home", None, Some(&kid)).await;
    assert_eq!(
        home["continue_watching"][0]["item"]["id"],
        w.sunny.as_str(),
        "{home}"
    );
    let (_, _, listed) = app
        .send(
            "GET",
            &format!("/api/v1/libraries/{}/items", w.family_id()),
            None,
            Some(&kid),
        )
        .await;
    let mut top: Vec<&str> = listed["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_str().unwrap())
        .collect();
    top.sort_unstable();
    let mut wanted = vec![w.sunny.as_str(), w.puffin.as_str()];
    wanted.sort_unstable();
    assert_eq!(top, wanted, "{listed}");
    let (_, _, found) = app
        .send(
            "GET",
            "/api/v1/search?q=Puffin&kind=episode",
            None,
            Some(&kid),
        )
        .await;
    assert_eq!(
        found["episodes"]["items"].as_array().unwrap().len(),
        3,
        "E1, E2 and E6: {found}"
    );
    let (status, _, body) = app
        .start_session(&kid, start_body(&w.sunny_file, &hdr10_tv()))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let own_session = body["session_id"].as_str().unwrap().to_owned();
    let (status, _, _) = app
        .send(
            "HEAD",
            body["urls"]["play"].as_str().unwrap(),
            None,
            Some(&kid),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    // One stream at a time, so the walk can start sessions of its own.
    let (status, _, _) = app
        .send(
            "DELETE",
            &format!("/api/v1/playback/sessions/{own_session}"),
            None,
            Some(&kid),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    // The walk.
    let spec: Value = serde_json::from_str(&mp_api::openapi_json()).unwrap();
    let mut walked = BTreeSet::new();
    let mut missing = Vec::new();
    let mut requests = 0;
    let mut sign_out = None;
    let mut failures: Vec<String> = Vec::new();
    for (path, item) in spec["paths"].as_object().unwrap() {
        for (method, op) in item.as_object().unwrap() {
            let Some(operation) = op.get("operationId").and_then(Value::as_str) else {
                continue;
            };
            let Some(decision) = decision(operation) else {
                missing.push(operation.to_owned());
                continue;
            };
            walked.insert(operation.to_owned());
            if decision == Decision::Channel {
                continue;
            }
            if operation == "sign_out" {
                sign_out = Some(path.clone());
                continue;
            }
            for request in requests_for(&w, operation, path, method) {
                requests += 1;
                let asked = format!(
                    "{} {} {}",
                    request.method,
                    request.uri,
                    request
                        .body
                        .as_ref()
                        .map(Value::to_string)
                        .unwrap_or_default()
                );
                let (status, _, answer) = call(
                    app,
                    &request.method,
                    &request.uri,
                    request.body.as_ref(),
                    Some(&kid),
                )
                .await;
                // Nothing hidden in the answer. The child's own log may give back what it pushed.
                let allowed: Vec<String> = match decision {
                    Decision::OwnHistory => marks
                        .iter()
                        .filter(|m| !w.pushed.contains(m))
                        .cloned()
                        .collect(),
                    _ => marks.clone(),
                };
                let leaked = shown(&allowed, &asked, &answer);
                if !leaked.is_empty() {
                    failures.push(format!(
                        "{operation}: {asked} shows {leaked:?}: {status} {answer}"
                    ));
                }
                match decision {
                    Decision::Refused => {
                        if status != StatusCode::FORBIDDEN && status != StatusCode::NOT_FOUND {
                            failures.push(format!(
                                "{operation}: a child must be refused: {asked}: {status} {answer}"
                            ));
                        }
                    }
                    Decision::Public | Decision::Account | Decision::OwnHistory => {}
                    Decision::ContentById | Decision::ContentList | Decision::Channel => {}
                }
                // Naming something hidden answers just as naming something made up does.
                let named: Vec<&String> = marks
                    .iter()
                    .filter(|m| asked.contains(m.as_str()))
                    .collect();
                if named.is_empty() {
                    continue;
                }
                if decision == Decision::ContentById && status != StatusCode::NOT_FOUND {
                    failures.push(format!(
                        "{operation}: something hidden must be a 404: {asked}: {status} {answer}"
                    ));
                }
                let mut uri = request.uri.clone();
                let mut body = request.body.as_ref().map(Value::to_string);
                for m in &named {
                    let other = made_up(m);
                    uri = uri.replace(m.as_str(), &other);
                    body = body.map(|b| b.replace(m.as_str(), &other));
                }
                let body: Option<Value> = body.map(|b| serde_json::from_str(&b).unwrap());
                let (other_status, _, other_answer) =
                    call(app, &request.method, &uri, body.as_ref(), Some(&kid)).await;
                if comparable(status, &answer) != comparable(other_status, &other_answer) {
                    failures.push(format!(
                        "{operation}: {asked} answers unlike something made up: \
                         {status} {answer} / {other_status} {other_answer}"
                    ));
                }
            }
        }
    }
    assert!(
        missing.is_empty(),
        "these operations have no policy decision in `decision`: {missing:?}"
    );
    assert!(
        failures.is_empty(),
        "{} leaks:\n{}",
        failures.len(),
        failures.join("\n")
    );
    // Next up carries on past what's hidden, to the next episode the child may see.
    let next: Vec<&str> = home["next_up"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_str().unwrap())
        .collect();
    assert_eq!(next, vec![w.puffin_e6.as_str()], "{home}");
    assert!(walked.len() > 60, "the walk reads the document: {walked:?}");
    assert!(requests > 150, "{requests} requests");

    // Signing out last, so one token lasts the walk.
    let path = sign_out.expect("sign-out is in the document");
    let (status, _, answer) = call(app, "POST", &path, Some(&json!({})), Some(&kid)).await;
    assert!(shown(&marks, "", &answer).is_empty(), "{answer}");
    assert_eq!(status, StatusCode::NO_CONTENT, "{answer}");
}

/// SRV-037: outside its time windows, the same child reaches no content at all, through any route, not
/// even what its ceiling allows. The same walk: every operation in the API document, every thing in play.
/// Each content route an app calls answers `403` with `POLICY.OUTSIDE_TIME_WINDOW`, the same whatever it
/// names; a media route, which players read, answers a plain `404`; stopping or reporting on a session
/// is let through, and finds none of the child's. Its own sync log, sign-in and account still answer.
#[tokio::test]
async fn outside_its_time_window_a_child_reaches_no_content_through_any_route() {
    let w = world().await;
    let app = &w.app;
    let kid = token(&w.kid).to_owned();
    let kid_profile = w.kid["profile_id"].as_str().unwrap();
    let marks = w.marks();
    // Inside an all-week window first, the child plays as before.
    let every_day = json!([{
        "days": ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"],
        "from": "00:00",
        "until": "24:00",
    }]);
    app.set_time_windows(kid_profile, every_day).await;
    let (status, _, body) = app
        .start_session(&kid, start_body(&w.sunny_file, &hdr10_tv()))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let own_play = body["urls"]["play"].as_str().unwrap().to_owned();
    let own_session = body["session_id"].as_str().unwrap().to_owned();
    let (status, _, _) = app.send("HEAD", &own_play, None, Some(&kid)).await;
    assert_eq!(status, StatusCode::OK);

    // An empty list: never.
    app.set_time_windows(kid_profile, json!([])).await;
    let (status, _, _) = app.send("HEAD", &own_play, None, Some(&kid)).await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "its own running session stops answering"
    );

    let spec: Value = serde_json::from_str(&mp_api::openapi_json()).unwrap();
    let mut failures: Vec<String> = Vec::new();
    let mut blocked = BTreeSet::new();
    let mut requests = 0;
    for (path, item) in spec["paths"].as_object().unwrap() {
        for (method, op) in item.as_object().unwrap() {
            let Some(operation) = op.get("operationId").and_then(Value::as_str) else {
                continue;
            };
            let decision = decision(operation)
                .unwrap_or_else(|| panic!("{operation} has no policy decision in `decision`"));
            if matches!(decision, Decision::Channel) || operation == "sign_out" {
                continue;
            }
            let mut walk = requests_for(&w, operation, path, method);
            // The child's own session and the film it may watch are named too.
            if operation == "start_playback_session" {
                walk.push(Request {
                    method: "POST".into(),
                    uri: path.clone(),
                    body: sample_body(operation, &w.sunny_file),
                });
            }
            if path.contains("{item_id}") {
                walk.push(Request {
                    method: method.to_uppercase(),
                    uri: path.replace("{item_id}", &w.sunny),
                    body: None,
                });
            }
            if path.starts_with("/media/sessions/{session_id}") && method == "get" {
                walk.push(Request {
                    method: "GET".into(),
                    uri: path
                        .replace("{session_id}", &own_session)
                        .replace("{file}", "00000.m4s")
                        .replace("{subtitle}", "0.vtt"),
                    body: None,
                });
            }
            for request in walk {
                requests += 1;
                let asked = format!("{} {}", request.method, request.uri);
                let (status, _, answer) = call(
                    app,
                    &request.method,
                    &request.uri,
                    request.body.as_ref(),
                    Some(&kid),
                )
                .await;
                // As in the walk above, its own sync log gives back the IDs it pushed, and no title.
                let allowed: Vec<String> = marks
                    .iter()
                    .filter(|m| decision != Decision::OwnHistory || !w.pushed.contains(m))
                    .cloned()
                    .collect();
                let leaked = shown(&allowed, &asked, &answer);
                if !leaked.is_empty() || answer.contains("Sunny Meadow") {
                    failures.push(format!(
                        "{operation}: {asked} shows content: {status} {answer}"
                    ));
                }
                let content = matches!(decision, Decision::ContentById | Decision::ContentList);
                // Pausing or stopping a device of its own profile from afar is let through too
                // (SRV-023), since it only ends or holds playback; here it finds none to act on.
                let lets_through = matches!(
                    operation,
                    "stop_playback_session" | "report_playback_progress" | "send_playback_command"
                );
                if !content || lets_through {
                    if content && status.is_success() {
                        failures.push(format!("{operation}: {asked}: {status} {answer}"));
                    }
                    continue;
                }
                if request.uri.starts_with("/media/") {
                    if status != StatusCode::NOT_FOUND {
                        failures.push(format!(
                            "{operation}: a plain 404 for a player: {asked}: {status} {answer}"
                        ));
                    }
                    continue;
                }
                let code = serde_json::from_str::<Value>(&answer)
                    .ok()
                    .and_then(|v| v["code"].as_str().map(str::to_owned));
                if status != StatusCode::FORBIDDEN
                    || code.as_deref() != Some("POLICY.OUTSIDE_TIME_WINDOW")
                {
                    failures.push(format!(
                        "{operation}: must say it's outside the time window: {asked}: {status} {answer}"
                    ));
                }
                blocked.insert(operation.to_owned());
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} wrong answers:\n{}",
        failures.len(),
        failures.join("\n")
    );
    for operation in [
        "get_item",
        "get_library",
        "list_libraries",
        "list_library_items",
        "search_items",
        "get_home",
        "start_playback_session",
    ] {
        assert!(blocked.contains(operation), "{operation}: {blocked:?}");
    }
    assert!(requests > 150, "{requests} requests");

    // Its own sync log, account and sign-in still answer.
    for uri in ["/api/v1/sync/events", "/api/v1/auth/session"] {
        let (status, _, body) = app.send("GET", uri, None, Some(&kid)).await;
        assert_eq!(status, StatusCode::OK, "{uri}: {body}");
    }
    // And the window opening again gives everything back, its session included.
    app.set_time_windows(kid_profile, Value::Null).await;
    let (status, _, _) = app.send("HEAD", &own_play, None, Some(&kid)).await;
    assert_eq!(status, StatusCode::OK);
    app.playback.stop_all().await;
}

/// The next text message on the channel, skipping pings.
async fn next_text<S>(ws: &mut S) -> String
where
    S: futures_util::Stream<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
{
    loop {
        let message = tokio::time::timeout(Duration::from_secs(10), ws.next())
            .await
            .expect("an event comes")
            .expect("the channel stays open")
            .unwrap();
        if let Message::Text(text) = message {
            return text.to_string();
        }
    }
}

/// The event channel, over a real socket: an item change names only what the child may see, and
/// someone else's playback of something hidden isn't sent to it at all.
#[tokio::test]
async fn events_carry_nothing_hidden() {
    let w = world().await;
    let app = &w.app;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address: SocketAddr = listener.local_addr().unwrap();
    let router = app.router.clone();
    tokio::spawn(async move {
        axum::serve(
            listener,
            router.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        .unwrap();
    });
    let (status, _, ticket) = app
        .send("POST", "/api/v1/events/tickets", None, Some(token(&w.kid)))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{ticket}");
    let url = format!(
        "ws://{address}/api/v1/events?ticket={}",
        ticket["ticket"].as_str().unwrap()
    );
    let (mut ws, _) = tokio_tungstenite::connect_async(url).await.unwrap();
    let ready = next_text(&mut ws).await;
    assert!(ready.contains("connection.ready"), "{ready}");

    let change = |library: &Value, ids: Vec<String>| Event::ItemsChanged {
        library_id: library["id"].as_str().unwrap().to_owned(),
        items: ids
            .into_iter()
            .map(|item_id| ItemChange {
                item_id,
                kind: "movie".into(),
                parent_id: None,
                added: true,
            })
            .collect(),
    };
    // The member stops watching the hidden film, then items change: first only hidden ones, then
    // hidden ones and one the child may see. The first thing the child hears is that last change,
    // with only that one item in it.
    let (status, _, body) = app
        .send(
            "DELETE",
            &format!("/api/v1/playback/sessions/{}", w.other_hidden_session),
            None,
            Some(&w.watcher),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    app.events
        .bus
        .publish(change(&w.family, w.hidden_items.clone()));
    app.events
        .bus
        .publish(change(&w.grown_ups, w.hidden_items.clone()));
    let mut mixed = w.hidden_items.clone();
    mixed.insert(3, w.sunny.clone());
    app.events.bus.publish(change(&w.family, mixed));
    let heard = next_text(&mut ws).await;
    let event: Value = serde_json::from_str(&heard).unwrap();
    assert_eq!(event["type"], "library.items_changed", "{heard}");
    let ids: Vec<&str> = event["data"]["items"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, vec![w.sunny.as_str()]);
    assert!(shown(&w.marks(), "", &heard).is_empty(), "{heard}");
}

/// An admin whose own profile has a ceiling is held to it in what the admin views show: a library's
/// item count, and what other people's sessions are playing (SRV-036).
#[tokio::test]
async fn an_admin_with_a_ceiling_sees_counts_and_sessions_only_within_it() {
    let w = world().await;
    let app = &w.app;
    let (admin, profile) = app.user("parent", "admin").await;
    sqlx::query("UPDATE profiles SET rating_ceiling_age = $1 WHERE id = $2")
        .bind(CEILING)
        .bind(profile["id"].as_str().unwrap())
        .execute(app.db.pool())
        .await
        .unwrap();
    let admin = token(&admin).to_owned();
    let marks = w.marks();

    // Counts: Sunny Meadow and Puffin Bay in the family library, and the film for everyone in the
    // other, for the admin; the owner, with no ceiling, counts everything.
    let counts = |bearer: String| async move {
        let (status, _, body) = app
            .send("GET", "/api/v1/libraries", None, Some(&bearer))
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| {
                (
                    l["name"].as_str().unwrap().to_owned(),
                    l["item_count"].clone(),
                )
            })
            .collect::<BTreeMap<_, _>>()
    };
    let seen = counts(admin.clone()).await;
    assert_eq!(seen["Family"], 2);
    assert_eq!(seen["Grown-ups"], 1, "an admin reaches every library");
    let all = counts(w.owner.clone()).await;
    assert_eq!(all["Family"], 7, "three films and four shows");
    assert_eq!(all["Grown-ups"], 1);
    let (_, _, one) = app
        .send(
            "GET",
            &format!("/api/v1/libraries/{}", w.family_id()),
            None,
            Some(&admin),
        )
        .await;
    assert_eq!(one["item_count"], 2, "{one}");

    // Sessions: the member's on the hidden film shows no file, item or title; the other shows them.
    let (status, _, body) = app
        .send("GET", "/api/v1/admin/playback-sessions", None, Some(&admin))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let text = body.to_string();
    assert!(shown(&marks, "", &text).is_empty(), "{text}");
    let by_id: BTreeMap<&str, &Value> = body["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| (s["id"].as_str().unwrap(), s))
        .collect();
    let hidden = by_id[w.other_hidden_session.as_str()];
    for field in ["file_id", "item_id", "item_title"] {
        assert!(hidden.get(field).is_none(), "{field}: {hidden}");
    }
    let sunny = by_id[w.other_sunny_session.as_str()];
    assert_eq!(sunny["item_title"], "Sunny Meadow");
    assert_eq!(sunny["file_id"], w.sunny_file.as_str());

    // The owner, with no ceiling, sees what both play.
    let (_, _, body) = app
        .send(
            "GET",
            "/api/v1/admin/playback-sessions",
            None,
            Some(&w.owner),
        )
        .await;
    assert!(body.to_string().contains("Xylarch Grown Film"), "{body}");
}
