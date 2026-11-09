//! Bulk metadata edit over HTTP (SRV-056): preview and apply, admins only. Locks holding through
//! real rescans are in `crates/scanner/tests/bulk_edit.rs`; here are the routes' answers, their
//! checks and refusals, the rating ceiling, the events and the audit log.

mod common;

use std::time::{Duration, Instant};

use axum::http::StatusCode;
use common::{App, assert_problem, token};
use mp_config::Layers;
use mp_db::{ContentRating, FieldSource, FileMatch, ItemFacts, MatchTarget, ProbedFile, Sourced};
use mp_events::{Event, Listener, Next};
use serde_json::{Value, json};

const PREVIEW: &str = "/api/v1/items/bulk-edit/preview";
const APPLY: &str = "/api/v1/items/bulk-edit";

/// A film in the library, as a scan would store it, with a year and a rating of this age.
async fn film(app: &App, library: &Value, name: &str, year: i64, min_age: i64) -> String {
    let library_id = library["id"].as_str().unwrap();
    let file_id = app
        .db
        .upsert_probed_file(ProbedFile {
            library_id: library_id.into(),
            folder_id: library["folders"][0]["id"].as_str().unwrap().into(),
            relative_path: format!("{name}.mkv"),
            size_bytes: 1,
            modified_at_ms: 0,
            scan_id: "s".into(),
            probed_at_ms: 0,
            probe_error_code: None,
            fingerprint: None,
            embedded_tags_json: None,
            container: None,
            duration_ms: None,
            bit_rate_kbps: None,
            streams: Vec::new(),
        })
        .await
        .unwrap();
    app.db
        .apply_file_match(&FileMatch {
            file_id,
            library_id: library_id.into(),
            signature: format!("m-{name}"),
            edition: None,
            target: MatchTarget::Movie(ItemFacts {
                keys: vec![format!("t:{}:{year}", name.to_lowercase())],
                external_ids: Vec::new(),
                title: Sourced::new(name.into(), FieldSource::Nfo),
                sort_title: None,
                original_title: None,
                year: Some(Sourced::new(year, FieldSource::Nfo)),
                overview: None,
                content_rating: Some(Sourced::new(
                    ContentRating {
                        text: format!("age {min_age}"),
                        min_age: Some(min_age),
                    },
                    FieldSource::Nfo,
                )),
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

async fn library(app: &App, name: &str) -> Value {
    let folder = app.media.join(name);
    std::fs::create_dir_all(&folder).unwrap();
    app.create_library(name, &folder).await
}

/// An item's year, rating and locked fields, read back from the item route.
async fn stored(app: &App, item: &str) -> (Value, Value, Vec<String>) {
    let (status, _, body) = app.get(&format!("/api/v1/items/{item}")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let locked = body["fields"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["is_locked"] == true)
        .map(|f| f["field"].as_str().unwrap().to_owned())
        .collect();
    (body["year"].clone(), body["content_rating"].clone(), locked)
}

/// The audit log's entries with this action, newest first.
async fn audit(app: &App, action: &str) -> Vec<Value> {
    let (status, _, body) = app.get("/api/v1/admin/audit-events?limit=200").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["action"] == action)
        .cloned()
        .collect()
}

/// An admin previews an edit of films in two libraries, which changes nothing, then applies it:
/// the apply does exactly what the preview said, each field set is locked, one
/// `library.items_changed` goes to each library naming the films that changed, and the audit log
/// has one entry per library.
#[tokio::test]
async fn the_preview_is_what_the_apply_does_with_one_event_and_one_entry_per_library() {
    let app = common::claimed(Layers::default()).await;
    let (films_a, films_b) = (
        library(&app, "Films A").await,
        library(&app, "Films B").await,
    );
    let hill = film(&app, &films_a, "Quiet Hill", 1998, 12).await;
    let owl = film(&app, &films_b, "Owl Night", 2004, 15).await;
    // Already 2001 and PG: set and locked, but nothing changes, so no event names it.
    let harbor = film(&app, &films_a, "Harbor Light", 2001, 10).await;
    sqlx::query("UPDATE items SET content_rating = 'PG' WHERE id = $1")
        .bind(harbor.as_str())
        .execute(app.db.pool())
        .await
        .unwrap();
    let (admin_tokens, _) = app.user("helper", "admin").await;
    let admin = token(&admin_tokens).to_owned();
    let request =
        json!({"item_ids": [hill, owl, harbor], "set": {"year": 2001, "content_rating": "PG"}});

    let (status, _, preview) = app
        .send("POST", PREVIEW, Some(request.clone()), Some(&admin))
        .await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    assert_eq!(preview["applied"], false);
    assert_eq!(preview["changed_items"], 2);
    let first = &preview["items"][0];
    assert_eq!(first["id"], hill.as_str());
    assert_eq!(first["title"], "Quiet Hill");
    assert_eq!(first["library_id"], films_a["id"]);
    assert_eq!(first["before"]["year"], 1998);
    assert_eq!(first["before"]["locked_fields"], json!([]));
    assert_eq!(first["after"]["year"], 2001);
    assert_eq!(first["after"]["content_rating"], "PG");
    assert_eq!(first["after"]["rating_min_age"], 10);
    assert_eq!(
        first["after"]["locked_fields"],
        json!(["content_rating", "year"])
    );
    assert_eq!(first["changed_fields"], json!(["year", "content_rating"]));
    assert_eq!(preview["items"][1]["id"], owl.as_str());
    assert_eq!(preview["items"][2]["changed_fields"], json!([]));
    assert_eq!(
        stored(&app, &hill).await,
        (json!(1998), json!("age 12"), vec![]),
        "a preview changes nothing"
    );
    assert!(audit(&app, "item.bulk_edited").await.is_empty(), "nor logs");

    let mut heard = app.events.bus.subscribe(Listener {
        user_id: "usr_watch".into(),
        profile_id: "prf_watch".into(),
        device_id: "dev_watch".into(),
    });
    let (status, _, done) = app.send("POST", APPLY, Some(request), Some(&admin)).await;
    assert_eq!(status, StatusCode::OK, "{done}");
    assert_eq!(done["applied"], true);
    assert_eq!(done["items"], preview["items"], "the apply is the preview");
    assert_eq!(done["changed_items"], preview["changed_items"]);
    for item in [&hill, &owl, &harbor] {
        assert_eq!(
            stored(&app, item).await,
            (
                json!(2001),
                json!("PG"),
                vec!["content_rating".to_owned(), "year".to_owned()]
            )
        );
    }

    let mut events = Vec::new();
    while let Ok(Next::Event(event)) =
        tokio::time::timeout(Duration::from_millis(500), heard.next()).await
    {
        if let Event::ItemsChanged { library_id, items } = &*event {
            let ids: Vec<String> = items.iter().map(|i| i.item_id.clone()).collect();
            assert!(items.iter().all(|i| !i.added));
            events.push((library_id.clone(), ids));
        }
    }
    let lib = |l: &Value| l["id"].as_str().unwrap().to_owned();
    assert_eq!(
        events,
        [
            (lib(&films_a), vec![hill.clone()]),
            (lib(&films_b), vec![owl.clone()])
        ],
        "one event per library, naming what changed"
    );

    // Both are written in the same millisecond, so the log's order between them isn't fixed.
    let entries = audit(&app, "item.bulk_edited").await;
    assert_eq!(entries.len(), 2, "{entries:?}");
    let helper = app.principal(&admin_tokens).await;
    for (library, items, changed) in [
        (&films_a, json!([hill, harbor]), json!([hill])),
        (&films_b, json!([owl]), json!([owl])),
    ] {
        let entry = entries
            .iter()
            .find(|e| e["target_id"] == library["id"])
            .unwrap_or_else(|| panic!("no entry for {library}: {entries:?}"));
        assert_eq!(entry["actor_user_id"], helper.user_id.as_str());
        assert_eq!(entry["detail"]["fields"], json!(["year", "content_rating"]));
        assert_eq!(entry["detail"]["set"]["year"], 2001);
        assert_eq!(entry["detail"]["set"]["content_rating"], "PG");
        assert_eq!(entry["detail"]["item_ids"], items);
        assert_eq!(entry["detail"]["changed_item_ids"], changed);
    }
}

/// More than 500 items, none, one named twice, nothing to set, or a value out of range: refused by
/// name. One item that doesn't exist refuses the whole call, and nothing changes.
#[tokio::test]
async fn bad_requests_are_refused_and_change_nothing() {
    let app = common::claimed(Layers::default()).await;
    let films = library(&app, "Films").await;
    let hill = film(&app, &films, "Quiet Hill", 1998, 12).await;
    let many: Vec<String> = (0..501).map(|n| format!("itm_{n:04}")).collect();
    let mut just_enough = many.clone();
    just_enough.truncate(500);
    for (body, status, code, field) in [
        (
            json!({"item_ids": many, "set": {"year": 2001}}),
            StatusCode::BAD_REQUEST,
            "REQUEST.OUT_OF_RANGE",
            Some("item_ids"),
        ),
        (
            json!({"item_ids": [], "set": {"year": 2001}}),
            StatusCode::BAD_REQUEST,
            "REQUEST.MISSING",
            Some("item_ids"),
        ),
        (
            json!({"item_ids": [hill, hill], "set": {"year": 2001}}),
            StatusCode::BAD_REQUEST,
            "REQUEST.INVALID",
            Some("item_ids"),
        ),
        (
            json!({"item_ids": [hill]}),
            StatusCode::BAD_REQUEST,
            "REQUEST.MISSING",
            Some("set"),
        ),
        (
            json!({"item_ids": [hill], "set": {"year": 99}}),
            StatusCode::BAD_REQUEST,
            "REQUEST.OUT_OF_RANGE",
            Some("set.year"),
        ),
        (
            json!({"item_ids": [hill], "set": {"sort_title": "  "}}),
            StatusCode::BAD_REQUEST,
            "REQUEST.OUT_OF_RANGE",
            Some("set.sort_title"),
        ),
        (
            json!({"item_ids": [hill], "set": {"content_rating": "x".repeat(41)}}),
            StatusCode::BAD_REQUEST,
            "REQUEST.INVALID",
            Some("set.content_rating"),
        ),
        // Genres aren't stored, so asking to set one is refused rather than ignored.
        (
            json!({"item_ids": [hill], "set": {"genres": ["Drama"]}}),
            StatusCode::BAD_REQUEST,
            "REQUEST.INVALID_BODY",
            None,
        ),
        (
            json!({"item_ids": [hill, "itm_none"], "set": {"year": 2001}}),
            StatusCode::BAD_REQUEST,
            "ITEM.NOT_FOUND",
            Some("item_ids"),
        ),
        // 500 is allowed: these don't exist, so it's the lookup that refuses, not the cap.
        (
            json!({"item_ids": just_enough, "set": {"year": 2001}}),
            StatusCode::BAD_REQUEST,
            "ITEM.NOT_FOUND",
            Some("item_ids"),
        ),
    ] {
        for uri in [PREVIEW, APPLY] {
            let (got, headers, problem) = app.call("POST", uri, Some(body.clone()), true).await;
            assert_eq!(got, status, "{uri} {body}: {problem}");
            match field {
                Some(field) => {
                    assert_problem(&headers, &problem, status, "REQUEST.INVALID");
                    assert_eq!(problem["errors"][0]["field"], field, "{body}: {problem}");
                    assert_eq!(problem["errors"][0]["code"], code, "{body}: {problem}");
                }
                None => assert_problem(&headers, &problem, status, code),
            }
        }
    }
    assert_eq!(
        stored(&app, &hill).await,
        (json!(1998), json!("age 12"), vec![])
    );
    assert!(audit(&app, "item.bulk_edited").await.is_empty());
}

/// An admin whose own profile has a rating ceiling is held to it: an item above it is refused as
/// one that doesn't exist, in a preview and an apply, and nothing else in the call changes; a
/// rating above the ceiling, or one with no known age, can't be set either.
#[tokio::test]
async fn an_admins_own_ceiling_holds_on_bulk_edit() {
    let app = common::claimed(Layers::default()).await;
    let films = library(&app, "Films").await;
    let for_all = film(&app, &films, "Quiet Hill", 1998, 0).await;
    let for_adults = film(&app, &films, "Owl Night", 2004, 18).await;
    let (admin, profile) = app.user("helper", "admin").await;
    let admin = token(&admin).to_owned();
    sqlx::query("UPDATE profiles SET rating_ceiling_age = 10 WHERE id = $1")
        .bind(profile["id"].as_str().unwrap())
        .execute(app.db.pool())
        .await
        .unwrap();

    for uri in [PREVIEW, APPLY] {
        for body in [
            json!({"item_ids": [for_all, for_adults], "set": {"year": 2001}}),
            json!({"item_ids": [for_adults], "set": {"content_rating": "G"}}),
        ] {
            let (status, headers, problem) = app
                .send("POST", uri, Some(body.clone()), Some(&admin))
                .await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{uri} {body}: {problem}");
            assert_problem(&headers, &problem, status, "REQUEST.INVALID");
            assert_eq!(problem["errors"][0]["code"], "ITEM.NOT_FOUND");
        }
        for rating in ["R", "NR"] {
            let body = json!({"item_ids": [for_all], "set": {"content_rating": rating}});
            let (status, _, problem) = app.send("POST", uri, Some(body), Some(&admin)).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{rating}: {problem}");
            assert_eq!(problem["errors"][0]["field"], "set.content_rating");
        }
    }
    assert_eq!(
        stored(&app, &for_all).await,
        (json!(1998), json!("age 0"), vec![])
    );
    assert_eq!(
        stored(&app, &for_adults).await,
        (json!(2004), json!("age 18"), vec![])
    );

    // Within the ceiling, it goes through.
    let body = json!({"item_ids": [for_all], "set": {"content_rating": "PG"}});
    let (status, _, done) = app.send("POST", APPLY, Some(body), Some(&admin)).await;
    assert_eq!(status, StatusCode::OK, "{done}");
    assert_eq!(stored(&app, &for_all).await.1, json!("PG"));
}

/// Only an account that manages libraries may preview or apply. A curator, a member and a guest are
/// refused, as is no sign-in, and nothing changes.
#[tokio::test]
async fn only_admins_may_bulk_edit() {
    let app = common::claimed(Layers::default()).await;
    let films = library(&app, "Films").await;
    let hill = film(&app, &films, "Quiet Hill", 1998, 0).await;
    let body = json!({"item_ids": [hill], "set": {"year": 2001}});
    for role in ["curator", "member", "guest"] {
        let (tokens, _) = app.user(role, role).await;
        for uri in [PREVIEW, APPLY] {
            let (status, headers, problem) = app
                .send("POST", uri, Some(body.clone()), Some(token(&tokens)))
                .await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{role} {uri}: {problem}");
            assert_problem(&headers, &problem, status, "AUTH.FORBIDDEN");
        }
    }
    let (status, _, _) = app.send("POST", APPLY, Some(body), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(
        stored(&app, &hill).await,
        (json!(1998), json!("age 0"), vec![])
    );
    assert!(audit(&app, "item.bulk_edited").await.is_empty());
}

/// The backlog's bar: 200 items' metadata edited in one request in under 2 s.
#[tokio::test]
async fn two_hundred_items_change_in_one_request_in_under_two_seconds() {
    let app = common::claimed(Layers::default()).await;
    let films = library(&app, "Films").await;
    let mut ids = Vec::new();
    for n in 0..200 {
        ids.push(film(&app, &films, &format!("Film {n:03}"), 1990, 12).await);
    }
    let body = json!({"item_ids": ids, "set": {"content_rating": "PG", "sort_title": "Collected"}});
    let started = Instant::now();
    let (status, _, done) = app.call("POST", APPLY, Some(body), true).await;
    let took = started.elapsed();
    assert_eq!(status, StatusCode::OK, "{done}");
    assert_eq!(done["changed_items"], 200);
    println!("200 items edited in {took:?}");
    assert!(took < Duration::from_secs(2), "took {took:?}");
    let (_, rating, locked) = stored(&app, &ids[199]).await;
    assert_eq!(rating, "PG");
    assert_eq!(locked, ["content_rating", "sort_title"]);
}
