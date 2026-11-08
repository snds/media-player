//! API behaviour through the real router, with no socket.

mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use common::{App, assert_problem};
use mp_config::Layers;
use serde_json::{Value, json};
use tower::ServiceExt;

async fn app_with(layers: Layers) -> App {
    common::claimed(layers).await
}

async fn app() -> App {
    app_with(Layers::default()).await
}

#[tokio::test]
async fn discovery_needs_no_auth_and_gives_identity_version_and_auth_methods() {
    let app = app().await;
    let (status, _, body) = app.call("GET", "/.well-known/server", None, false).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["server_id"].as_str().unwrap().starts_with("srv_"));
    assert_eq!(body["name"], "Media server");
    assert_eq!(body["version"], "0.1");
    assert_eq!(body["api_versions"], json!(["v1"]));
    assert_eq!(body["spec_version"], mp_api::SPEC_VERSION);
    assert_eq!(body["auth_methods"], json!(["password", "device_code"]));
    let keys: Vec<_> = body.as_object().unwrap().keys().cloned().collect();
    assert_eq!(
        keys.len(),
        6,
        "discovery must not grow without a look at TOK-14: {keys:?}"
    );
}

#[tokio::test]
async fn the_openapi_document_is_served_at_a_stable_public_url() {
    let app = app().await;
    let (status, _, body) = app.call("GET", "/api/v1/openapi.json", None, false).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["openapi"], "3.1.0");
    assert!(body["paths"]["/.well-known/server"].is_object());
}

#[tokio::test]
async fn everything_else_needs_a_token() {
    let app = app().await;
    let lib = "/api/v1/libraries/lib_x";
    for (method, uri) in [
        ("GET", "/api/v1/libraries"),
        ("POST", "/api/v1/libraries"),
        ("GET", lib),
        ("POST", "/api/v1/libraries/lib_x/scan"),
        ("GET", "/api/v1/libraries/lib_x/files"),
        ("GET", "/api/v1/jobs/job_x"),
        ("GET", "/api/v1/admin/config"),
        ("PATCH", "/api/v1/admin/config"),
    ] {
        let (status, headers, body) = app.call(method, uri, None, false).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {uri}");
        assert_problem(
            &headers,
            &body,
            StatusCode::UNAUTHORIZED,
            "AUTH.TOKEN_INVALID",
        );
    }
    let request = Request::builder()
        .uri("/api/v1/libraries")
        .header(header::HOST, "localhost")
        .header(header::AUTHORIZATION, "Bearer wrong")
        .body(Body::empty())
        .unwrap();
    let response = app.router.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_foreign_host_is_refused_even_on_public_routes() {
    let app = app().await;
    for host in [
        "evil.example",
        "evil.example:8096",
        "localhost.evil.example",
    ] {
        let request = Request::builder()
            .uri("/.well-known/server")
            .header(header::HOST, host)
            .body(Body::empty())
            .unwrap();
        let response = app.router.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{host}");
    }
    let request = Request::builder()
        .uri("/.well-known/server")
        .body(Body::empty())
        .unwrap();
    let response = app.router.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST, "no Host at all");
}

#[tokio::test]
async fn unknown_routes_and_methods_are_problem_documents() {
    let app = app().await;
    let (status, headers, body) = app.get("/api/v1/nope").await;
    assert_problem(&headers, &body, status, "REQUEST.NOT_FOUND");
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, headers, body) = app.call("DELETE", "/.well-known/server", None, true).await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
    assert_problem(&headers, &body, status, "REQUEST.METHOD_NOT_ALLOWED");
}

#[tokio::test]
async fn creating_a_library_detects_its_type_and_returns_201_with_location() {
    let app = app().await;
    let season = app.media.join("Show/Season 1");
    std::fs::create_dir_all(&season).unwrap();
    std::fs::write(season.join("Show S01E01.mkv"), "x").unwrap();
    std::fs::write(season.join("Show S01E02.mkv"), "x").unwrap();
    let (status, headers, body) = app
        .call(
            "POST",
            "/api/v1/libraries",
            Some(json!({"name": " Series ", "folders": [app.media]})),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let id = body["id"].as_str().unwrap();
    assert!(id.starts_with("lib_"));
    assert_eq!(
        headers[header::LOCATION].to_str().unwrap(),
        format!("/api/v1/libraries/{id}")
    );
    assert_eq!(body["name"], "Series");
    assert_eq!(body["content_type"], "shows");
    assert_eq!(body["folders"][0]["detected_content_type"], "shows");
    assert_eq!(body["folders"][0]["detected_confidence_pct"], 100);
    assert_eq!(body["folders"][0]["is_mixed"], false);
    assert!(body["created_at"].as_str().unwrap().ends_with('Z'));

    let (status, _, read) = app.get(&format!("/api/v1/libraries/{id}")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(read, body);

    // SRV-044: its first scan is already queued, with nobody asking, so items start to appear at
    // once. Asking again joins that scan rather than starting another.
    let queued = app
        .db
        .claim_next_job()
        .await
        .unwrap()
        .expect("a queued scan");
    assert_eq!(queued.kind, "library.scan");
    let payload: serde_json::Value = serde_json::from_str(&queued.payload_json).unwrap();
    assert_eq!(payload["library_id"], id);
    let (status, _, job) = app
        .call("POST", &format!("/api/v1/libraries/{id}/scan"), None, true)
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(job["id"], queued.id.as_str());
    assert!(app.db.claim_next_job().await.unwrap().is_none());
}

#[tokio::test]
async fn an_admin_choice_of_type_beats_detection() {
    let app = app().await;
    let (_, _, body) = app
        .call(
            "POST",
            "/api/v1/libraries",
            Some(json!({"name": "x", "folders": [app.media], "content_type": "music"})),
            true,
        )
        .await;
    assert_eq!(body["content_type"], "music");
    assert_eq!(body["folders"][0]["detected_content_type"], "unknown");
}

#[tokio::test]
async fn bad_library_requests_name_the_field() {
    let app = app().await;
    let media = app.media.to_str().unwrap().to_string();
    let cases = [
        (json!({"name": "", "folders": [media]}), "name"),
        (json!({"name": "x", "folders": []}), "folders"),
        (
            json!({"name": "x", "folders": ["relative/path"]}),
            "folders[0]",
        ),
        (
            json!({"name": "x", "folders": [media, "/no/such/folder/here"]}),
            "folders[1]",
        ),
    ];
    for (request, field) in cases {
        let (status, headers, body) = app
            .call("POST", "/api/v1/libraries", Some(request), true)
            .await;
        assert_problem(&headers, &body, status, "REQUEST.INVALID");
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["errors"][0]["field"], field);
    }
    let (status, headers, body) = app
        .call("POST", "/api/v1/libraries", Some(json!({"nope": 1})), true)
        .await;
    assert_problem(&headers, &body, status, "REQUEST.INVALID_BODY");
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_folder_can_belong_to_only_one_library() {
    let app = app().await;
    app.create_library("one", &app.media).await;
    let (status, headers, body) = app
        .call(
            "POST",
            "/api/v1/libraries",
            Some(json!({"name": "two", "folders": [app.media]})),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_problem(&headers, &body, status, "LIBRARY.FOLDER_IN_USE");
}

#[tokio::test]
async fn lists_page_with_cursors() {
    let app = app().await;
    let mut created = Vec::new();
    for i in 0..5 {
        let folder = app.media.join(format!("f{i}"));
        std::fs::create_dir_all(&folder).unwrap();
        let library = app.create_library(&format!("L{i}"), &folder).await;
        created.push((library["id"].as_str().unwrap().to_string(), format!("L{i}")));
    }
    // Pages come in ID order, which is what the cursor follows. IDs made in the same millisecond
    // don't sort in the order they were made, so creation order isn't promised, and on a fast
    // machine it often isn't what comes back.
    created.sort();
    let mut seen = Vec::new();
    let mut pages = 0;
    let mut uri = "/api/v1/libraries?limit=2".to_string();
    loop {
        let (status, _, body) = app.get(&uri).await;
        assert_eq!(status, StatusCode::OK);
        pages += 1;
        assert!(body["items"].as_array().unwrap().len() <= 2, "{body}");
        for item in body["items"].as_array().unwrap() {
            seen.push((
                item["id"].as_str().unwrap().to_string(),
                item["name"].as_str().unwrap().to_string(),
            ));
            assert_eq!(
                item["folders"].as_array().unwrap().len(),
                1,
                "folders join the right library"
            );
        }
        match body.get("next_cursor") {
            Some(cursor) => {
                uri = format!(
                    "/api/v1/libraries?limit=2&cursor={}",
                    cursor.as_str().unwrap()
                )
            }
            None => break,
        }
    }
    // Every library once, none twice, in order, over three pages.
    assert_eq!(seen, created);
    assert_eq!(pages, 3);
}

#[tokio::test]
async fn bad_paging_is_an_error_and_never_silently_cut() {
    let app = app().await;
    for limit in ["0", "201", "-1"] {
        let (status, headers, body) = app.get(&format!("/api/v1/libraries?limit={limit}")).await;
        assert_problem(&headers, &body, status, "REQUEST.INVALID");
        assert_eq!(body["errors"][0]["field"], "limit");
    }
    let (status, headers, body) = app.get("/api/v1/libraries?limit=abc").await;
    assert_problem(&headers, &body, status, "REQUEST.INVALID_QUERY");
    let (status, headers, body) = app.get("/api/v1/libraries?cursor=not_a_real_cursor").await;
    assert_problem(&headers, &body, status, "PAGE.CURSOR_INVALID");
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_cursor_from_one_list_is_refused_by_another() {
    let app = app().await;
    let a = app.media.join("a");
    let b = app.media.join("b");
    std::fs::create_dir_all(&a).unwrap();
    std::fs::create_dir_all(&b).unwrap();
    app.create_library("A", &a).await;
    let lib = app.create_library("B", &b).await;
    let (_, _, page) = app.get("/api/v1/libraries?limit=1").await;
    let cursor = page["next_cursor"].as_str().unwrap();
    let id = lib["id"].as_str().unwrap();
    let (status, headers, body) = app
        .get(&format!("/api/v1/libraries/{id}/files?cursor={cursor}"))
        .await;
    assert_problem(&headers, &body, status, "PAGE.CURSOR_INVALID");
}

#[tokio::test]
async fn scan_requests_queue_one_job_and_report_it() {
    let app = app().await;
    let lib = app.create_library("x", &app.media).await;
    let id = lib["id"].as_str().unwrap();
    let uri = format!("/api/v1/libraries/{id}/scan");
    let (status, headers, job) = app.call("POST", &uri, None, true).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(job["state"], "queued");
    assert_eq!(job["kind"], "library.scan");
    let job_id = job["id"].as_str().unwrap();
    assert_eq!(
        headers[header::LOCATION].to_str().unwrap(),
        format!("/api/v1/jobs/{job_id}")
    );
    let (_, _, again) = app.call("POST", &uri, None, true).await;
    assert_eq!(again["id"], job["id"], "a second request joins the first");
    let (status, _, read) = app.get(&format!("/api/v1/jobs/{job_id}")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(read, job);

    let (status, headers, body) = app
        .call("POST", "/api/v1/libraries/lib_nope/scan", None, true)
        .await;
    assert_problem(&headers, &body, status, "LIBRARY.NOT_FOUND");
    let (status, headers, body) = app.get("/api/v1/jobs/job_nope").await;
    assert_problem(&headers, &body, status, "JOB.NOT_FOUND");
    let (status, headers, body) = app.get("/api/v1/libraries/lib_nope").await;
    assert_problem(&headers, &body, status, "LIBRARY.NOT_FOUND");
    let (status, headers, body) = app.get("/api/v1/libraries/lib_nope/files").await;
    assert_problem(&headers, &body, status, "LIBRARY.NOT_FOUND");
}

#[tokio::test]
async fn files_list_shows_what_a_scan_stored() {
    let app = app().await;
    let lib = app.create_library("x", &app.media).await;
    let id = lib["id"].as_str().unwrap();
    let folder_id = lib["folders"][0]["id"].as_str().unwrap();
    for name in ["a.mkv", "b.mkv"] {
        app.db
            .upsert_probed_file(mp_db::ProbedFile {
                library_id: id.into(),
                folder_id: folder_id.into(),
                relative_path: name.into(),
                size_bytes: 5,
                modified_at_ms: 0,
                scan_id: "s".into(),
                probed_at_ms: 0,
                probe_error_code: None,
                fingerprint: None,
                embedded_tags_json: None,
                container: Some("matroska".into()),
                duration_ms: Some(1000),
                bit_rate_kbps: None,
                streams: vec![mp_db::NewStream {
                    stream_index: 0,
                    kind: "video".into(),
                    codec: Some("hevc".into()),
                    dv_profile: Some(8),
                    is_default: true,
                    ..Default::default()
                }],
            })
            .await
            .unwrap();
    }
    let (status, _, body) = app
        .get(&format!("/api/v1/libraries/{id}/files?limit=1"))
        .await;
    assert_eq!(status, StatusCode::OK);
    let file = &body["items"][0];
    assert_eq!(file["probe_status"], "ok");
    assert_eq!(file["is_missing"], false);
    assert_eq!(file["modified_at"], "1970-01-01T00:00:00Z");
    assert_eq!(file["streams"][0]["codec"], "hevc");
    assert_eq!(file["streams"][0]["dv_profile"], 8);
    assert_eq!(file["streams"][0]["is_default"], true);
    assert!(
        file["streams"][0].get("channels").is_none(),
        "absent values are left out"
    );
    assert!(body["next_cursor"].is_string());
}

#[tokio::test]
async fn items_list_and_detail_show_what_matching_stored() {
    use mp_db::{ContentRating, FieldSource, FileMatch, ItemFacts, MatchTarget, Sourced};

    let app = app().await;
    let lib = app.create_library("x", &app.media).await;
    let id = lib["id"].as_str().unwrap();
    let folder_id = lib["folders"][0]["id"].as_str().unwrap();
    let file = |name: &str| mp_db::ProbedFile {
        library_id: id.into(),
        folder_id: folder_id.into(),
        relative_path: name.into(),
        size_bytes: 5,
        modified_at_ms: 0,
        scan_id: "s".into(),
        probed_at_ms: 0,
        probe_error_code: None,
        fingerprint: None,
        embedded_tags_json: None,
        container: Some("matroska".into()),
        duration_ms: Some(1000),
        bit_rate_kbps: None,
        streams: vec![mp_db::NewStream {
            stream_index: 0,
            kind: "video".into(),
            height: Some(2160),
            ..Default::default()
        }],
    };
    let film = |title: &str| ItemFacts {
        keys: vec![format!("t:{title}:")],
        external_ids: vec![("tmdb".into(), "900001".into())],
        title: Sourced::new(title.into(), FieldSource::Nfo),
        sort_title: None,
        original_title: None,
        year: Some(Sourced::new(1998, FieldSource::Filename)),
        overview: None,
        content_rating: Some(Sourced::new(
            ContentRating {
                text: "PG-13".into(),
                min_age: Some(13),
            },
            FieldSource::Nfo,
        )),
        season_number: None,
        episode_number: None,
        air_date: None,
        match_source: FieldSource::Nfo,
        confidence_pct: 95,
    };
    let mut item_ids = Vec::new();
    for (name, title, edition) in [
        ("a.mkv", "Quiet Hill", None),
        ("a-4k.mkv", "Quiet Hill", Some("Final Cut")),
        ("b.mkv", "Owl Night", None),
    ] {
        let file_id = app.db.upsert_probed_file(file(name)).await.unwrap();
        let item = app
            .db
            .apply_file_match(&FileMatch {
                file_id,
                library_id: id.into(),
                signature: "m1;-".into(),
                edition: edition.map(str::to_string),
                target: MatchTarget::Movie(film(title)),
            })
            .await
            .unwrap();
        item_ids.push(item);
    }
    assert_eq!(item_ids[0], item_ids[1], "two versions, one item");

    let (status, _, page) = app
        .get(&format!("/api/v1/libraries/{id}/items?limit=1"))
        .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(page["items"].as_array().unwrap().len(), 1);
    let cursor = page["next_cursor"].as_str().unwrap();
    let (_, _, rest) = app
        .get(&format!("/api/v1/libraries/{id}/items?cursor={cursor}"))
        .await;
    assert_eq!(rest["items"].as_array().unwrap().len(), 1);
    assert!(rest.get("next_cursor").is_none());
    // A cursor belongs to the list that made it.
    let (status, _, body) = app
        .get(&format!(
            "/api/v1/libraries/{id}/items?parent_id=itm_x&cursor={cursor}"
        ))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "PAGE.CURSOR_INVALID");

    let (status, _, item) = app.get(&format!("/api/v1/items/{}", item_ids[0])).await;
    assert_eq!(status, StatusCode::OK, "{item}");
    assert_eq!(item["kind"], "movie");
    assert_eq!(item["title"], "Quiet Hill");
    assert_eq!(item["year"], 1998);
    assert_eq!(item["content_rating"], "PG-13");
    assert_eq!(item["rating_min_age"], 13);
    assert_eq!(item["match_source"], "nfo");
    assert_eq!(item["external_ids"][0]["provider"], "tmdb");
    let files = item["files"].as_array().unwrap();
    assert_eq!(files.len(), 2);
    assert!(files.iter().any(|f| f["edition"] == "Final Cut"));
    assert!(files.iter().all(|f| f["item_id"] == item["id"]));
    assert_eq!(files[0]["streams"][0]["height"], 2160);
    let title = item["fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["field"] == "title")
        .unwrap();
    assert_eq!(
        (&title["source"], &title["is_locked"]),
        (&json!("nfo"), &json!(false))
    );

    // The files list says which item each file holds.
    let (_, _, listed) = app.get(&format!("/api/v1/libraries/{id}/files")).await;
    assert!(
        listed["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|f| f["item_id"].is_string())
    );

    let (status, headers, body) = app.get("/api/v1/items/itm_nope").await;
    assert_problem(&headers, &body, status, "ITEM.NOT_FOUND");
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = app.get("/api/v1/libraries/lib_nope/items").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn items_show_an_air_date_and_the_episodes_a_file_holds() {
    use mp_db::{FieldSource, FileMatch, ItemFacts, MatchTarget, Sourced};

    let app = app().await;
    let lib = app.create_library("x", &app.media).await;
    let id = lib["id"].as_str().unwrap();
    let folder_id = lib["folders"][0]["id"].as_str().unwrap();
    let facts = |key: &str, title: &str, season: Option<i64>, episode: Option<i64>| ItemFacts {
        keys: vec![key.to_string()],
        external_ids: Vec::new(),
        title: Sourced::new(title.into(), FieldSource::Filename),
        sort_title: None,
        original_title: None,
        year: None,
        overview: None,
        content_rating: None,
        season_number: season,
        episode_number: episode,
        air_date: None,
        match_source: FieldSource::Filename,
        confidence_pct: 80,
    };
    let mut ids = Vec::new();
    for (name, target) in [
        (
            "Harbour/Harbour S01E03E04.mkv",
            MatchTarget::Episode {
                show: facts("t:harbour:", "Harbour", None, None),
                season: facts("s:1", "Season 1", Some(1), None),
                episode: facts("e:3", "Gale", Some(1), Some(3)),
                also: vec![facts("e:4", "Gale", Some(1), Some(4))],
            },
        ),
        ("Ledger/Ledger 2024-03-15.mkv", {
            let mut episode = facts("d:2024-03-15", "2024-03-15", None, None);
            episode.air_date = Some("2024-03-15".into());
            MatchTarget::Episode {
                show: facts("t:ledger:", "Ledger", None, None),
                season: facts("y:2024", "2024", None, None),
                episode,
                also: Vec::new(),
            }
        }),
    ] {
        let file_id = app
            .db
            .upsert_probed_file(mp_db::ProbedFile {
                library_id: id.into(),
                folder_id: folder_id.into(),
                relative_path: name.into(),
                size_bytes: 5,
                modified_at_ms: 0,
                scan_id: "s".into(),
                probed_at_ms: 0,
                probe_error_code: None,
                fingerprint: None,
                embedded_tags_json: None,
                container: Some("matroska".into()),
                duration_ms: Some(1000),
                bit_rate_kbps: None,
                streams: Vec::new(),
            })
            .await
            .unwrap();
        let items = app
            .db
            .apply_file_match_items(&FileMatch {
                file_id,
                library_id: id.into(),
                signature: "m3;-".into(),
                edition: None,
                target,
            })
            .await
            .unwrap();
        ids.push(items);
    }

    let (status, _, three) = app.get(&format!("/api/v1/items/{}", ids[0][0].id)).await;
    assert_eq!(status, StatusCode::OK, "{three}");
    assert_eq!(three["episodes_in_file"], json!({"first": 3, "last": 4}));
    let four_id = ids[0].last().unwrap().id.clone();
    let (_, _, four) = app.get(&format!("/api/v1/items/{four_id}")).await;
    assert_eq!(four["episode_number"], 4);
    assert_eq!(four["episodes_in_file"], json!({"first": 3, "last": 4}));
    assert_eq!(
        four["files"][0]["id"], three["files"][0]["id"],
        "both episodes list the one file"
    );
    assert_eq!(
        four["files"][0]["item_id"], three["id"],
        "which starts at 3"
    );
    // The list shows the marker too.
    let season = three["parent_id"].as_str().unwrap();
    let (_, _, listed) = app
        .get(&format!("/api/v1/libraries/{id}/items?parent_id={season}"))
        .await;
    let listed = listed["items"].as_array().unwrap();
    assert_eq!(listed.len(), 2);
    assert!(listed.iter().all(|e| e["episodes_in_file"]["last"] == 4));

    let (_, _, daily) = app.get(&format!("/api/v1/items/{}", ids[1][0].id)).await;
    assert_eq!(daily["air_date"], "2024-03-15");
    assert!(daily.get("season_number").is_none(), "{daily}");
    assert!(daily.get("episode_number").is_none());
    assert!(daily.get("episodes_in_file").is_none());
    let (_, _, year) = app
        .get(&format!(
            "/api/v1/items/{}",
            daily["parent_id"].as_str().unwrap()
        ))
        .await;
    assert_eq!(year["title"], "2024");
    assert!(year.get("season_number").is_none());
}

#[tokio::test]
async fn config_can_be_read_and_changed_and_survives_in_the_database() {
    let app = app().await;
    let (status, _, body) = app.get("/api/v1/admin/config").await;
    assert_eq!(status, StatusCode::OK);
    let row = |body: &Value, key: &str| {
        body["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["key"] == key)
            .unwrap()
            .clone()
    };
    assert_eq!(row(&body, "server.name")["source"], "built_in");
    assert_eq!(row(&body, "database.url")["value"], Value::Null);
    assert_eq!(row(&body, "database.url")["is_secret"], true);

    let change = json!({"settings": {"server.name": "Den", "scan.probe_workers": 2}});
    let (status, _, body) = app
        .call("PATCH", "/api/v1/admin/config", Some(change), true)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(row(&body, "server.name")["value"], "Den");
    assert_eq!(row(&body, "server.name")["source"], "admin");
    let (_, _, discovery) = app.call("GET", "/.well-known/server", None, false).await;
    assert_eq!(discovery["name"], "Den", "the change took effect at once");
    let stored = app.db.config_overrides().await.unwrap();
    assert_eq!(stored.len(), 2);
    assert!(stored.contains(&("server.name".to_string(), "\"Den\"".to_string())));

    let remove = json!({"settings": {"server.name": null}});
    let (_, _, body) = app
        .call("PATCH", "/api/v1/admin/config", Some(remove), true)
        .await;
    assert_eq!(row(&body, "server.name")["source"], "built_in");
}

#[tokio::test]
async fn invalid_config_changes_name_the_setting_in_plain_language_and_change_nothing() {
    let app = app().await;
    let change = json!({"settings": {"server.name": "Den", "scan.probe_workers": 0}});
    let (status, headers, body) = app
        .call("PATCH", "/api/v1/admin/config", Some(change), true)
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_problem(&headers, &body, status, "CONFIG.INVALID");
    assert_eq!(body["errors"][0]["field"], "scan.probe_workers");
    assert_eq!(body["errors"][0]["code"], "CONFIG.OUT_OF_RANGE");
    let title = body["title"].as_str().unwrap();
    assert!(
        title.contains("`scan.probe_workers`") && title.contains("whole number"),
        "{title}"
    );
    let (_, _, discovery) = app.call("GET", "/.well-known/server", None, false).await;
    assert_eq!(discovery["name"], "Media server");
    assert!(app.db.config_overrides().await.unwrap().is_empty());

    let change = json!({"settings": {"scan.ffprobe_path": "/bin/sh"}});
    let (status, _, body) = app
        .call("PATCH", "/api/v1/admin/config", Some(change), true)
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        body["errors"][0]["code"], "CONFIG.NOT_EDITABLE",
        "the API can't choose what the server runs"
    );
}

#[tokio::test]
async fn an_environment_variable_blocks_editing_that_setting() {
    let layers = Layers::default()
        .with_env([("MP_SERVER_SERVER__NAME".to_string(), "Fixed".to_string())])
        .unwrap();
    let app = app_with(layers).await;
    let change = json!({"settings": {"server.name": "Den"}});
    let (status, _, body) = app
        .call("PATCH", "/api/v1/admin/config", Some(change), true)
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["errors"][0]["code"], "CONFIG.SET_BY_ENVIRONMENT");
}

#[tokio::test]
async fn oversize_bodies_are_refused() {
    let app = app().await;
    let name = "x".repeat(2 * 1024 * 1024);
    let (status, headers, body) = app
        .call(
            "POST",
            "/api/v1/libraries",
            Some(json!({"name": name, "folders": []})),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_problem(&headers, &body, status, "REQUEST.TOO_LARGE");
}
