//! SRV-038: every admin change lands in the audit log with who, when and what, and never with a
//! secret. Sign-in, device and user changes have their own tests next to their routes; here are
//! settings, libraries, scans, fix match, compaction, PINs, viewing hours and another account's
//! profile settings.

mod common;

use axum::http::StatusCode;
use common::{App, OWNER_PASSWORD, PASSWORD, token};
use mp_config::Layers;
use mp_db::{FieldSource, FileMatch, ItemFacts, MatchTarget, ProbedFile, Sourced};
use serde_json::{Value, json};

/// The whole log, newest first.
async fn log(app: &App) -> Vec<Value> {
    let (status, _, body) = app.get("/api/v1/admin/audit-events?limit=200").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body["items"].as_array().unwrap().clone()
}

/// The events with this action, newest first.
async fn events(app: &App, action: &str) -> Vec<Value> {
    log(app)
        .await
        .into_iter()
        .filter(|e| e["action"] == action)
        .collect()
}

/// The one event with this action.
async fn only(app: &App, action: &str) -> Value {
    let found = events(app, action).await;
    assert_eq!(found.len(), 1, "{action}: {found:?}");
    found.into_iter().next().unwrap()
}

/// The owner's account and device.
async fn owner(app: &App) -> (String, String) {
    let principal = app.principal(app.owner.as_ref().unwrap()).await;
    (principal.user_id, principal.device_id)
}

/// Checks the event was done by the owner from the owner's device, just now.
async fn by_owner(app: &App, event: &Value) {
    let (user, device) = owner(app).await;
    assert_eq!(event["actor_user_id"], user.as_str(), "{event}");
    assert_eq!(event["actor_device_id"], device.as_str(), "{event}");
    let at: jiff::Timestamp = event["occurred_at"].as_str().unwrap().parse().unwrap();
    let age = jiff::Timestamp::now().duration_since(at);
    assert!(age.as_secs() < 60, "{event}");
}

#[tokio::test]
async fn a_settings_change_is_logged_with_each_value_and_a_refused_one_is_not() {
    let app = common::claimed(Layers::default()).await;
    let (status, _, body) = app
        .call(
            "PATCH",
            "/api/v1/admin/config",
            Some(json!({"settings": {"server.name": "Den", "scan.probe_workers": null}})),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let event = only(&app, "config.changed").await;
    by_owner(&app, &event).await;
    assert_eq!(
        event["detail"]["settings"],
        json!([
            {"key": "scan.probe_workers", "value": null},
            {"key": "server.name", "value": "Den"},
        ])
    );

    // A setting that can't be changed here changes nothing, so nothing is logged.
    let (status, _, _) = app
        .call(
            "PATCH",
            "/api/v1/admin/config",
            Some(json!({"settings": {"database.url": "postgres://u:hunter2@db/mp"}})),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(events(&app, "config.changed").await.len(), 1);
    assert!(
        !serde_json::to_string(&log(&app).await)
            .unwrap()
            .contains("hunter2")
    );
}

#[tokio::test]
async fn each_library_change_and_scan_request_is_logged() {
    let app = common::claimed(Layers::default()).await;
    let first = app.media.join("films");
    let second = app.media.join("more films");
    std::fs::create_dir_all(&first).unwrap();
    std::fs::create_dir_all(&second).unwrap();

    let library = app.create_library("Films", &first).await;
    let id = library["id"].as_str().unwrap();
    let created = only(&app, "library.created").await;
    by_owner(&app, &created).await;
    assert_eq!(created["target_id"], id);
    assert_eq!(created["detail"]["name"], "Films");
    assert_eq!(created["detail"]["content_type"], library["content_type"]);
    assert_eq!(
        created["detail"]["folders"],
        json!([library["folders"][0]["path"]])
    );
    assert_eq!(created["detail"]["scan_job_id"], library["last_scan"]["id"]);

    let (status, _, job) = app
        .call("POST", &format!("/api/v1/libraries/{id}/scan"), None, true)
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{job}");
    let scan = only(&app, "library.scan_requested").await;
    by_owner(&app, &scan).await;
    assert_eq!(scan["target_id"], id);
    assert_eq!(scan["detail"]["job_id"], job["id"]);

    let uri = format!("/api/v1/libraries/{id}");
    let (status, _, body) = app
        .call(
            "PATCH",
            &uri,
            Some(json!({"name": "Old films", "content_type": "shows"})),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let changed = only(&app, "library.changed").await;
    by_owner(&app, &changed).await;
    assert_eq!(changed["target_id"], id);
    assert_eq!(
        changed["detail"]["name"],
        json!({"from": "Films", "to": "Old films"})
    );
    assert_eq!(changed["detail"]["content_type"]["to"], "shows");
    assert!(changed["detail"]["scan_job_id"].is_string(), "{changed}");

    let (status, _, body) = app
        .call(
            "POST",
            &format!("{uri}/folders"),
            Some(json!({"path": second.to_str().unwrap()})),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let added = only(&app, "library.folder_added").await;
    by_owner(&app, &added).await;
    let folder = body["folders"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["path"].as_str().unwrap().ends_with("more films"))
        .unwrap()
        .clone();
    assert_eq!(added["target_id"], id);
    assert_eq!(added["detail"]["folder_id"], folder["id"]);
    assert_eq!(added["detail"]["path"], folder["path"]);

    let folder_id = folder["id"].as_str().unwrap();
    let (status, _, body) = app
        .call("DELETE", &format!("{uri}/folders/{folder_id}"), None, true)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let removed = only(&app, "library.folder_removed").await;
    by_owner(&app, &removed).await;
    assert_eq!(removed["detail"]["folder_id"], folder_id);
    assert_eq!(removed["detail"]["path"], folder["path"]);

    let (status, _, _) = app.call("DELETE", &uri, None, true).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let deleted = only(&app, "library.deleted").await;
    by_owner(&app, &deleted).await;
    assert_eq!(deleted["target_id"], id);
    assert_eq!(deleted["detail"]["name"], "Old films");

    // A library that isn't there is refused before anything is logged.
    let (status, _, _) = app
        .call("POST", &format!("/api/v1/libraries/{id}/scan"), None, true)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(events(&app, "library.scan_requested").await.len(), 1);
}

/// Stores a file and matches it to a film, as a scan with an NFO file would. Returns (file, film).
async fn film(app: &App, library: &Value, name: &str, title: &str) -> (String, String) {
    let library_id = library["id"].as_str().unwrap();
    let file = app
        .db
        .upsert_probed_file(ProbedFile {
            library_id: library_id.into(),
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
        .unwrap();
    let item = app
        .db
        .apply_file_match(&FileMatch {
            file_id: file.clone(),
            library_id: library_id.into(),
            signature: format!("sig-{file}"),
            edition: None,
            target: MatchTarget::Movie(ItemFacts {
                keys: vec![format!("t:{}:2001", title.to_lowercase())],
                external_ids: Vec::new(),
                title: Sourced::new(title.into(), FieldSource::Nfo),
                sort_title: None,
                original_title: None,
                year: Some(Sourced::new(2001, FieldSource::Nfo)),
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
        .unwrap();
    (file, item)
}

#[tokio::test]
async fn a_fix_match_is_logged_with_what_it_did_and_a_preview_is_not() {
    let app = common::claimed(Layers::default()).await;
    let folder = app.media.join("films");
    std::fs::create_dir_all(&folder).unwrap();
    let library = app.create_library("Films", &folder).await;
    let (_, item) = film(&app, &library, "Harbor Light (2001).mkv", "Harbor Light").await;
    let (b, same) = film(&app, &library, "Harbor Light (2001) b.mkv", "Harbor Light").await;
    assert_eq!(item, same, "both files joined one film");

    let request = json!({"action": "split", "file_ids": [b], "watch_history": "stays",
        "title": "Harbor Night", "year": 2003, "external_ids": [{"provider": "tmdb", "value": "900102"}]});
    let preview = format!("/api/v1/items/{item}/fix-match/preview");
    let (status, _, body) = app
        .call("POST", &preview, Some(request.clone()), true)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(events(&app, "item.match_fixed").await.is_empty());

    let (status, _, result) = app
        .call(
            "POST",
            &format!("/api/v1/items/{item}/fix-match"),
            Some(request),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{result}");
    let event = only(&app, "item.match_fixed").await;
    by_owner(&app, &event).await;
    let detail = &event["detail"];
    assert_eq!(event["target_id"], item.as_str());
    assert_eq!(detail["action"], "split");
    assert_eq!(detail["watch_history"], "stays");
    assert_eq!(detail["file_ids"], json!([b]));
    assert_eq!(detail["library_id"], library["id"]);
    assert_eq!(
        detail["set"],
        json!({"title": "Harbor Night", "year": 2003,
            "external_ids": [{"provider": "tmdb", "value": "900102"}]})
    );
    let moved = &detail["moved_files"][0];
    assert_eq!(moved["file_id"], b.as_str());
    assert_eq!(moved["from_item_id"], item.as_str());
    let new_item = moved["to_item_id"].as_str().unwrap();
    assert_ne!(new_item, item);
    assert!(
        detail["items"]
            .as_array()
            .unwrap()
            .contains(&json!({"id": new_item, "outcome": "created"})),
        "{detail}"
    );
    assert!(detail["scan_job_id"].is_string(), "{detail}");
}

#[tokio::test]
async fn asking_for_a_compaction_is_logged() {
    let app = common::claimed(Layers::default()).await;
    let (status, _, job) = app
        .call("POST", "/api/v1/admin/sync/compaction", None, true)
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{job}");
    let event = only(&app, "sync.compaction_requested").await;
    by_owner(&app, &event).await;
    assert_eq!(event["detail"]["job_id"], job["id"]);
}

/// The owner sets a PIN, viewing hours and settings on someone else's profiles. Each is logged,
/// and no PIN, password or token is anywhere in the log.
#[tokio::test]
async fn pins_hours_and_another_accounts_settings_are_logged_without_a_secret() {
    let app = common::claimed(Layers::default()).await;
    let (sam, sam_profile) = app.user("sam", "member").await;
    let sam_profile = sam_profile["id"].as_str().unwrap();
    let (status, _, mia) = app
        .call(
            "POST",
            &format!(
                "/api/v1/users/{}/profiles",
                app.principal(&sam).await.user_id
            ),
            Some(json!({"name": "Mia", "is_child": true, "rating_ceiling_age": 7})),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{mia}");
    let mia = mia["id"].as_str().unwrap();

    let (status, _, body) = app
        .call(
            "PUT",
            &format!("/api/v1/profiles/{mia}/pin"),
            Some(json!({"pin": "40719"})),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let pin = only(&app, "profile.pin_changed").await;
    by_owner(&app, &pin).await;
    assert_eq!(pin["target_id"], mia);
    assert_eq!(pin["detail"], json!({"has_pin": true}));

    let (status, _, body) = app
        .call(
            "PUT",
            &format!("/api/v1/profiles/{mia}/time-windows"),
            Some(json!({"time_windows": [
                {"days": ["saturday", "sunday"], "from": "08:00", "until": "19:00"}
            ]})),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let hours = only(&app, "profile.time_windows_changed").await;
    by_owner(&app, &hours).await;
    assert_eq!(hours["target_id"], mia);
    assert_eq!(hours["detail"], json!({"windows": 1}));

    let settings = json!({"version": 1, "quality_cap_kbps": 4000,
        "subtitles": {"size": "large", "colour": "yellow", "background": "solid", "edge": "outline"}});
    let (status, _, body) = app
        .call(
            "PUT",
            &format!("/api/v1/profiles/{sam_profile}/settings"),
            Some(settings.clone()),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let changed = only(&app, "profile.settings_changed").await;
    by_owner(&app, &changed).await;
    assert_eq!(changed["target_id"], sam_profile);
    assert_eq!(
        changed["detail"],
        json!({"settings": ["quality_cap_kbps", "subtitles", "version"]})
    );
    // Sam's own change to Sam's own settings is Sam's business, not an admin's.
    let (status, _, _) = app
        .send(
            "PUT",
            &format!("/api/v1/profiles/{sam_profile}/settings"),
            Some(settings),
            Some(token(&sam)),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(events(&app, "profile.settings_changed").await.len(), 1);

    // A password change too, to have one more secret that could leak.
    let (status, _, body) = app
        .send(
            "POST",
            "/api/v1/auth/change-password",
            Some(json!({"current_password": PASSWORD, "new_password": "a brand new passphrase"})),
            Some(token(&sam)),
        )
        .await;
    assert!(status.is_success(), "{body}");
    assert_eq!(events(&app, "auth.password_changed").await.len(), 1);
    let everything = serde_json::to_string(&log(&app).await).unwrap();
    let owner_tokens = app.owner.as_ref().unwrap();
    let mut secrets = vec![
        "40719",
        PASSWORD,
        OWNER_PASSWORD,
        "a brand new passphrase",
        token(&sam),
        token(owner_tokens),
    ];
    for tokens in [&sam, owner_tokens] {
        if let Some(refresh) = tokens["refresh_token"].as_str() {
            secrets.push(refresh);
        }
    }
    for secret in secrets {
        assert!(
            !everything.contains(secret),
            "{secret} is in the log: {everything}"
        );
    }
}
