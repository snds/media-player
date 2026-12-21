//! Fix match over HTTP (SRV-055): candidates, preview and apply, admins only. Splits, moves and
//! values set by hand through rescans are in `crates/scanner/tests/fix_match.rs`; here are the
//! routes' answers, their checks, their refusals and the event they send.

mod common;

use std::time::Duration;

use axum::http::StatusCode;
use common::{App, assert_problem, token};
use mp_config::Layers;
use mp_db::{FieldSource, FileMatch, ItemFacts, MatchTarget, ProbedFile, Sourced, WatchState};
use mp_events::{Event, Listener, Next};
use serde_json::{Value, json};

/// Stores a file in the library's folder as a scan would.
async fn stored_file(app: &App, library: &Value, name: &str) -> String {
    app.db
        .upsert_probed_file(ProbedFile {
            library_id: library["id"].as_str().unwrap().into(),
            folder_id: library["folders"][0]["id"].as_str().unwrap().into(),
            relative_path: name.into(),
            size_bytes: 5,
            modified_at_ms: 0,
            scan_id: "s".into(),
            probed_at_ms: 0,
            probe_error_code: None,
            fingerprint: Some(format!("fp1:{name}")),
            embedded_tags_json: None,
            container: Some("matroska".into()),
            duration_ms: Some(1000),
            bit_rate_kbps: None,
            streams: Vec::new(),
        })
        .await
        .unwrap()
}

/// Matches a file to a film by a title key, with these IDs, as an NFO file would. Returns the film.
async fn film(
    app: &App,
    library: &Value,
    file: &str,
    title: &str,
    year: i64,
    ids: &[(&str, &str)],
) -> String {
    let external_ids: Vec<(String, String)> = ids
        .iter()
        .map(|(p, v)| ((*p).into(), (*v).into()))
        .collect();
    let mut keys: Vec<String> = external_ids
        .iter()
        .map(|(p, v)| format!("id:{p}:{v}"))
        .collect();
    keys.push(format!("t:{}:{year}", title.to_lowercase()));
    app.db
        .apply_file_match(&FileMatch {
            file_id: file.into(),
            library_id: library["id"].as_str().unwrap().into(),
            signature: format!("sig-{file}"),
            edition: None,
            target: MatchTarget::Movie(ItemFacts {
                keys,
                external_ids,
                title: Sourced::new(title.into(), FieldSource::Nfo),
                sort_title: None,
                original_title: None,
                year: Some(Sourced::new(year, FieldSource::Nfo)),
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
        .unwrap()
}

async fn watched(app: &App, profile: i64, item: &str) {
    let mut log = app.db.sync_write(profile).await.unwrap();
    log.put_watch_state(
        item,
        &WatchState {
            position_secs: 600,
            is_watched: 0,
            in_continue: 1,
            plays: 0,
            last_progress_ms: Some(1),
            last_activity_ms: 1,
        },
    )
    .await
    .unwrap();
    log.commit().await.unwrap();
}

async fn setup() -> (App, Value) {
    let app = common::claimed(Layers::default()).await;
    let films = app.media.join("films");
    std::fs::create_dir_all(&films).unwrap();
    let library = app.create_library("Films", &films).await;
    (app, library)
}

fn ids(list: &Value) -> Vec<&str> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect()
}

/// An admin previews a split, which changes nothing and hides the new item's placeholder ID, then
/// applies it: two films, the history with the ID the admin chose, a scan queued, and
/// `library.items_changed` sent. Bad requests are refused by name.
#[tokio::test]
async fn an_admin_previews_then_splits_two_films_joined_as_one() {
    let (app, library) = setup().await;
    let (a, b) = (
        stored_file(&app, &library, "a/Harbor Light (2001).mkv").await,
        stored_file(&app, &library, "b/Harbor Light (2001).mkv").await,
    );
    let joined = film(&app, &library, &a, "Harbor Light", 2001, &[]).await;
    assert_eq!(
        film(&app, &library, &b, "Harbor Light", 2001, &[]).await,
        joined
    );
    watched(&app, 41, &joined).await;
    let (admin, _) = app.user("helper", "admin").await;
    let admin = token(&admin).to_owned();
    let uri = format!("/api/v1/items/{joined}/fix-match");
    let request = json!({"action": "split", "file_ids": [b], "watch_history": "stays",
        "title": "Harbor Night", "year": 2003});

    let (status, _, preview) = app
        .send(
            "POST",
            &format!("{uri}/preview"),
            Some(request.clone()),
            Some(&admin),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    assert_eq!(preview["applied"], false);
    assert_eq!(preview["read_again"], true);
    assert_eq!(preview["items"][0]["id"], joined.as_str());
    assert_eq!(preview["items"][0]["outcome"], "updated");
    assert_eq!(ids(&preview["items"][0]["before"]["file_ids"]).len(), 2);
    assert_eq!(ids(&preview["items"][0]["after"]["file_ids"]), [a.as_str()]);
    assert_eq!(preview["items"][0]["after"]["watch_history_profiles"], 1);
    let new = &preview["items"][1];
    assert_eq!(new["outcome"], "created");
    assert!(new.get("id").is_none(), "a placeholder isn't shown: {new}");
    assert!(new.get("before").is_none());
    assert_eq!(new["after"]["title"], "Harbor Night");
    assert_eq!(new["after"]["year"], 2003);
    assert_eq!(new["after"]["watch_history_profiles"], 0);
    assert_eq!(
        ids(&new["after"]["locked_fields"]),
        ["sort_title", "title", "year"]
    );
    assert_eq!(preview["moved_files"][0]["file_id"], b.as_str());
    assert_eq!(preview["moved_files"][0]["from_item_id"], joined.as_str());
    assert!(preview["moved_files"][0].get("to_item_id").is_none());
    assert!(preview.get("scan_job_id").is_none());
    assert_eq!(
        app.db.item_files(&joined, 10).await.unwrap().len(),
        2,
        "a preview changes nothing"
    );

    let mut heard = app.events.bus.subscribe(Listener {
        user_id: "usr_watch".into(),
        profile_id: "prf_watch".into(),
        device_id: "dev_watch".into(),
    });
    let (status, _, done) = app.send("POST", &uri, Some(request), Some(&admin)).await;
    assert_eq!(status, StatusCode::OK, "{done}");
    assert_eq!(done["applied"], true);
    let new_id = done["items"][1]["id"].as_str().unwrap().to_owned();
    assert_eq!(done["moved_files"][0]["to_item_id"], new_id.as_str());
    let job = done["scan_job_id"].as_str().unwrap();
    let (status, _, job) = app.get(&format!("/api/v1/jobs/{job}")).await;
    assert_eq!(status, StatusCode::OK, "{job}");
    assert_eq!(job["kind"], "library.scan");
    let event = tokio::time::timeout(Duration::from_secs(5), heard.next())
        .await
        .unwrap();
    let Next::Event(event) = event else {
        panic!("closed")
    };
    let Event::ItemsChanged { library_id, items } = &*event else {
        panic!("{event:?}")
    };
    assert_eq!(library_id, library["id"].as_str().unwrap());
    let changed: Vec<(&str, bool)> = items
        .iter()
        .map(|i| (i.item_id.as_str(), i.added))
        .collect();
    assert_eq!(changed, [(joined.as_str(), false), (new_id.as_str(), true)]);

    let (_, _, kept) = app.get(&format!("/api/v1/items/{joined}")).await;
    assert_eq!(kept["files"].as_array().unwrap().len(), 1);
    assert_eq!(kept["files"][0]["id"], a.as_str());
    let (_, _, split) = app.get(&format!("/api/v1/items/{new_id}")).await;
    assert_eq!(split["title"], "Harbor Night");
    assert_eq!(split["match_source"], "manual");
    assert_eq!(split["files"][0]["id"], b.as_str());

    // Bad requests, refused by name.
    for (body, status, code, field) in [
        (
            json!({"action": "split", "file_ids": [a]}),
            StatusCode::BAD_REQUEST,
            "REQUEST.INVALID",
            Some("watch_history"),
        ),
        (
            json!({"action": "split", "file_ids": [], "watch_history": "stays"}),
            StatusCode::BAD_REQUEST,
            "REQUEST.INVALID",
            Some("file_ids"),
        ),
        (
            json!({"action": "split", "file_ids": [b], "watch_history": "stays"}),
            StatusCode::BAD_REQUEST,
            "REQUEST.INVALID",
            Some("file_ids"),
        ),
        (
            json!({"action": "split", "file_ids": [a], "watch_history": "stays"}),
            StatusCode::CONFLICT,
            "ITEM.SPLIT_LEAVES_NO_FILES",
            None,
        ),
        (
            json!({"action": "move", "file_ids": [a]}),
            StatusCode::BAD_REQUEST,
            "REQUEST.INVALID",
            Some("target_item_id"),
        ),
        (
            json!({"action": "move", "file_ids": [a], "target_item_id": "itm_none"}),
            StatusCode::BAD_REQUEST,
            "REQUEST.INVALID",
            Some("target_item_id"),
        ),
        (
            json!({"action": "edit"}),
            StatusCode::BAD_REQUEST,
            "REQUEST.INVALID",
            Some("title"),
        ),
        (
            json!({"action": "edit", "title": " "}),
            StatusCode::BAD_REQUEST,
            "REQUEST.INVALID",
            Some("title"),
        ),
        (
            json!({"action": "edit", "year": 99}),
            StatusCode::BAD_REQUEST,
            "REQUEST.INVALID",
            Some("year"),
        ),
        (
            json!({"action": "edit", "external_ids": [{"provider": "elsewhere", "value": "1"}]}),
            StatusCode::BAD_REQUEST,
            "REQUEST.INVALID",
            Some("external_ids"),
        ),
        (
            json!({"action": "edit", "external_ids": [{"provider": "imdb", "value": "123"}]}),
            StatusCode::BAD_REQUEST,
            "REQUEST.INVALID",
            Some("external_ids"),
        ),
        (
            json!({"action": "rename"}),
            StatusCode::BAD_REQUEST,
            "REQUEST.INVALID_BODY",
            None,
        ),
    ] {
        let (got, headers, problem) = app
            .send("POST", &uri, Some(body.clone()), Some(&admin))
            .await;
        assert_eq!(got, status, "{body}: {problem}");
        assert_problem(&headers, &problem, status, code);
        if let Some(field) = field {
            assert_eq!(problem["errors"][0]["field"], field, "{body}: {problem}");
        }
    }
    let (status, _, _) = app
        .send(
            "POST",
            "/api/v1/items/itm_none/fix-match",
            Some(json!({"action": "edit", "title": "x"})),
            Some(&admin),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// Only an account that manages libraries may look for candidates, preview or apply. A curator,
/// who edits metadata, a member and a guest are refused, and nothing changes.
#[tokio::test]
async fn only_admins_may_fix_a_match() {
    let (app, library) = setup().await;
    let (a, b) = (
        stored_file(&app, &library, "a.mkv").await,
        stored_file(&app, &library, "b.mkv").await,
    );
    let joined = film(&app, &library, &a, "Harbor Light", 2001, &[]).await;
    film(&app, &library, &b, "Harbor Light", 2001, &[]).await;
    let split = json!({"action": "split", "file_ids": [b], "watch_history": "stays"});
    for role in ["curator", "member", "guest"] {
        let (tokens, _) = app.user(role, role).await;
        let bearer = token(&tokens);
        for (method, uri, body) in [
            (
                "GET",
                format!("/api/v1/items/{joined}/match-candidates"),
                None,
            ),
            (
                "POST",
                format!("/api/v1/items/{joined}/fix-match/preview"),
                Some(split.clone()),
            ),
            (
                "POST",
                format!("/api/v1/items/{joined}/fix-match"),
                Some(split.clone()),
            ),
        ] {
            let (status, headers, problem) = app.send(method, &uri, body, Some(bearer)).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{role} {uri}: {problem}");
            assert_problem(&headers, &problem, status, "AUTH.FORBIDDEN");
        }
    }
    let (status, _, _) = app
        .send(
            "POST",
            &format!("/api/v1/items/{joined}/fix-match"),
            Some(split),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(app.db.item_files(&joined, 10).await.unwrap().len(), 2);
}

/// Candidates for a file come from its name; for an item, from its title, year and IDs; and from a
/// typed ID. Then the file moves to the film it is: the target keeps its name, locked, with its ID
/// locked too, and the emptied film goes. A film with history isn't emptied.
#[tokio::test]
async fn a_file_finds_its_film_and_moves_there() {
    let (app, library) = setup().await;
    let hill_file = stored_file(&app, &library, "Quiet Hill (1998).mkv").await;
    let owl_file = stored_file(&app, &library, "Owl Night (2004).mkv").await;
    let stray = stored_file(&app, &library, "extras/Quiet Hill (1998) 4K.mkv").await;
    let hill = film(
        &app,
        &library,
        &hill_file,
        "Quiet Hill",
        1998,
        &[("tmdb", "900101")],
    )
    .await;
    let owl = film(&app, &library, &owl_file, "Owl Night", 2004, &[]).await;
    // The stray file was matched to the wrong film, a misspelling of the owl's.
    let wrong = film(&app, &library, &stray, "Owl Nigh", 2004, &[]).await;
    assert_ne!(wrong, owl);
    let base = format!("/api/v1/items/{wrong}/match-candidates");

    let (status, _, by_file) = app.get(&format!("{base}?file_id={stray}")).await;
    assert_eq!(status, StatusCode::OK, "{by_file}");
    assert_eq!(by_file["searched"]["title"], "Quiet Hill");
    assert_eq!(by_file["searched"]["year"], 1998);
    assert_eq!(by_file["candidates"][0]["item"]["id"], hill.as_str());
    assert_eq!(
        ids(&by_file["candidates"][0]["reasons"]),
        ["title_words", "same_year"]
    );
    assert_eq!(by_file["candidates"][0]["title_score_pct"], 100);
    assert_eq!(by_file["candidates"][0]["file_count"], 1);

    let (_, _, by_item) = app.get(&base).await;
    assert_eq!(by_item["searched"]["title"], "Owl Nigh");
    let first = &by_item["candidates"][0];
    assert_eq!(first["item"]["id"], owl.as_str(), "{by_item}");
    assert!(ids(&first["reasons"]).contains(&"same_year"));
    for item in by_item["candidates"].as_array().unwrap() {
        assert_ne!(item["item"]["id"], wrong.as_str(), "never itself");
    }

    let (_, _, by_id) = app.get(&format!("{base}?id=tmdb:900101")).await;
    assert_eq!(by_id["candidates"][0]["item"]["id"], hill.as_str());
    assert_eq!(ids(&by_id["candidates"][0]["reasons"]), ["same_id"]);
    let (_, _, typed) = app.get(&format!("{base}?title=quiet%20hil")).await;
    assert_eq!(typed["candidates"][0]["item"]["id"], hill.as_str());
    for query in [
        "id=tmdb:abc",
        "id=www",
        "year=20000",
        "file_id=file_none",
        "title=",
    ] {
        let (status, headers, problem) = app.get(&format!("{base}?{query}")).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{query}: {problem}");
        assert_problem(&headers, &problem, status, "REQUEST.INVALID");
    }

    // With history on the wrong film, moving its only file is refused, and says why.
    let uri = format!("/api/v1/items/{wrong}/fix-match");
    let to_hill = json!({"action": "move", "file_ids": [stray], "target_item_id": hill});
    watched(&app, 42, &wrong).await;
    let (status, headers, problem) = app.call("POST", &uri, Some(to_hill.clone()), true).await;
    assert_eq!(status, StatusCode::CONFLICT, "{problem}");
    assert_problem(
        &headers,
        &problem,
        status,
        "ITEM.MOVE_WOULD_HIDE_WATCH_HISTORY",
    );
    assert_eq!(problem["params"]["profiles"], "1", "{problem}");
    sqlx::query("DELETE FROM watch_states WHERE item_id = $1")
        .bind(wrong.as_str())
        .execute(app.db.pool())
        .await
        .unwrap();

    let (status, _, done) = app.call("POST", &uri, Some(to_hill), true).await;
    assert_eq!(status, StatusCode::OK, "{done}");
    assert_eq!(done["items"][0]["outcome"], "removed");
    assert!(done["items"][0].get("after").is_none());
    assert_eq!(done["items"][1]["id"], hill.as_str());
    let (status, _, _) = app.get(&format!("/api/v1/items/{wrong}")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, _, target) = app.get(&format!("/api/v1/items/{hill}")).await;
    assert_eq!(target["title"], "Quiet Hill");
    assert_eq!(target["files"].as_array().unwrap().len(), 2);
    assert_eq!(
        target["external_ids"],
        json!([{"provider": "tmdb", "value": "900101", "is_locked": true}])
    );
    let locked: Vec<&str> = target["fields"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["is_locked"] == true)
        .map(|f| f["field"].as_str().unwrap())
        .collect();
    assert_eq!(locked, ["sort_title", "title", "year"]);
}

/// Each refusal of fix match has its own code, so a screen can tell them apart without reading the
/// text: a split of every file, a file holding several episodes, and a move that would hide watch
/// history, which says how many profiles have it in `params`, not only in the text. All are 409,
/// in a preview as in an apply, and none changes anything.
#[tokio::test]
async fn each_refusal_has_its_own_code() {
    let (app, library) = setup().await;
    let (a, b, c) = (
        stored_file(&app, &library, "a/Harbor Light (2001).mkv").await,
        stored_file(&app, &library, "b/Harbor Light (2001).mkv").await,
        stored_file(&app, &library, "Owl Night (2004).mkv").await,
    );
    let joined = film(&app, &library, &a, "Harbor Light", 2001, &[]).await;
    film(&app, &library, &b, "Harbor Light", 2001, &[]).await;
    let owl = film(&app, &library, &c, "Owl Night", 2004, &[]).await;
    watched(&app, 41, &owl).await;
    watched(&app, 42, &owl).await;
    // File b holds two episodes' worth, as `S01E03-E04` would.
    sqlx::query("INSERT INTO file_episodes (file_id, item_id) VALUES ($1, $2)")
        .bind(b.as_str())
        .bind(joined.as_str())
        .execute(app.db.pool())
        .await
        .unwrap();
    for (item, body, code) in [
        (
            &owl,
            json!({"action": "split", "file_ids": [c], "watch_history": "stays"}),
            "ITEM.SPLIT_LEAVES_NO_FILES",
        ),
        (
            &joined,
            json!({"action": "split", "file_ids": [b], "watch_history": "stays"}),
            "ITEM.FILE_HOLDS_SEVERAL_EPISODES",
        ),
        (
            &owl,
            json!({"action": "move", "file_ids": [c], "target_item_id": joined}),
            "ITEM.MOVE_WOULD_HIDE_WATCH_HISTORY",
        ),
    ] {
        for uri in [
            format!("/api/v1/items/{item}/fix-match/preview"),
            format!("/api/v1/items/{item}/fix-match"),
        ] {
            let (status, headers, problem) = app.call("POST", &uri, Some(body.clone()), true).await;
            assert_eq!(status, StatusCode::CONFLICT, "{uri} {body}: {problem}");
            assert_problem(&headers, &problem, status, code);
            if code == "ITEM.MOVE_WOULD_HIDE_WATCH_HISTORY" {
                assert_eq!(problem["params"], json!({"profiles": "2"}), "{problem}");
            } else {
                assert!(problem.get("params").is_none(), "{problem}");
            }
        }
    }
    assert_eq!(app.db.item_files(&joined, 10).await.unwrap().len(), 2);
    assert_eq!(app.db.item_files(&owl, 10).await.unwrap().len(), 1);
}
