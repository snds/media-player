//! Managing libraries (SRV-040) over HTTP: renaming, a new type, adding and taking out folders,
//! deleting, the counts and last scan an admin sees, and the admin folder browser with its refusals.

mod common;

use std::path::{Path, PathBuf};

use axum::http::StatusCode;
use common::{App, assert_problem, token};
use mp_config::Layers;
use serde_json::{Value, json};

/// An owner's app whose folder browser starts at `root`.
async fn app_browsing(root: &Path) -> App {
    let root = root.to_str().unwrap().replace('\\', "\\\\");
    let layers = Layers::default()
        .with_file_text(&format!("[library]\nbrowse_roots = \"{root}\"\n"))
        .unwrap();
    common::claimed(layers).await
}

fn real(path: &Path) -> String {
    path.canonicalize().unwrap().to_str().unwrap().to_owned()
}

fn folder(path: &Path) -> PathBuf {
    std::fs::create_dir_all(path).unwrap();
    path.to_path_buf()
}

/// Stores a file in the library's folder as a scan would, matched to nothing yet.
async fn stored_file(app: &App, library: &Value, folder_index: usize, name: &str) -> String {
    let folder = &library["folders"][folder_index];
    app.db
        .upsert_probed_file(mp_db::ProbedFile {
            library_id: library["id"].as_str().unwrap().into(),
            folder_id: folder["id"].as_str().unwrap().into(),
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

#[tokio::test]
async fn an_admin_renames_a_library_and_a_new_type_matches_every_file_again() {
    let app = common::claimed(Layers::default()).await;
    let library = app
        .create_library("Films", &folder(&app.media.join("a")))
        .await;
    let id = library["id"].as_str().unwrap();
    assert_eq!(library["item_count"], 0);
    assert_eq!(
        library["last_scan"]["kind"], "library.scan",
        "creating it queued its first scan"
    );
    let file = stored_file(&app, &library, 0, "Quiet Hill (1998).mkv").await;
    app.db.set_match_signature(&file, "m3;-").await.unwrap();
    let uri = format!("/api/v1/libraries/{id}");

    let (status, _, body) = app
        .call("PATCH", &uri, Some(json!({"name": "  Old films "})), true)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["name"], "Old films");
    assert_eq!(body["content_type"], library["content_type"]);
    let folder_id = library["folders"][0]["id"].as_str().unwrap();
    let state = app
        .db
        .file_state(folder_id, "Quiet Hill (1998).mkv")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        state.match_signature.as_deref(),
        Some("m3;-"),
        "a rename matches nothing again"
    );

    let (status, _, body) = app
        .call("PATCH", &uri, Some(json!({"content_type": "shows"})), true)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["content_type"], "shows");
    assert_eq!(body["last_scan"]["state"], "queued");
    let state = app
        .db
        .file_state(folder_id, "Quiet Hill (1998).mkv")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        state.match_signature, None,
        "the next scan matches it again"
    );

    for (body, field) in [
        (json!({}), "name"),
        (json!({"name": " "}), "name"),
        (json!({"name": "x".repeat(201)}), "name"),
    ] {
        let (status, headers, problem) = app.call("PATCH", &uri, Some(body), true).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{problem}");
        assert_problem(&headers, &problem, status, "REQUEST.INVALID");
        assert_eq!(problem["errors"][0]["field"], field);
    }
    let (status, _, _) = app
        .call(
            "PATCH",
            "/api/v1/libraries/lib_none",
            Some(json!({"name": "x"})),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn folders_are_added_taken_out_and_brought_back() {
    let app = common::claimed(Layers::default()).await;
    let library = app
        .create_library("Films", &folder(&app.media.join("a")))
        .await;
    let id = library["id"].as_str().unwrap();
    let file = stored_file(&app, &library, 0, "film.mkv").await;
    let uri = format!("/api/v1/libraries/{id}/folders");
    let second = folder(&app.media.join("b"));

    let (status, headers, body) = app
        .call(
            "POST",
            &uri,
            Some(json!({"path": second.to_str().unwrap()})),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(headers["location"], format!("/api/v1/libraries/{id}"));
    let folders = body["folders"].as_array().unwrap();
    assert_eq!(folders.len(), 2);
    // Folders are listed by ID, which needn't follow the order they were added in.
    let added = folders
        .iter()
        .find(|f| f["path"] == real(&second))
        .expect("the new folder is listed");
    let second_id = added["id"].as_str().unwrap().to_owned();

    // The same folder again, by any spelling, is in use.
    for path in [
        second.to_str().unwrap().to_owned(),
        format!("{}/", second.to_str().unwrap()),
    ] {
        let (status, headers, body) = app
            .call("POST", &uri, Some(json!({"path": path})), true)
            .await;
        assert_eq!(status, StatusCode::CONFLICT, "{body}");
        assert_problem(&headers, &body, status, "LIBRARY.FOLDER_IN_USE");
    }
    for (path, code) in [
        ("relative/films", "LIBRARY.FOLDER_NOT_ABSOLUTE"),
        (
            app.media.join("missing").to_str().unwrap(),
            "LIBRARY.FOLDER_UNREADABLE",
        ),
    ] {
        let (status, _, body) = app
            .call("POST", &uri, Some(json!({"path": path})), true)
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(body["errors"][0]["field"], "path");
        assert_eq!(body["errors"][0]["code"], code);
    }

    // Taking the first folder out flags its file missing; the second stays.
    let first_id = library["folders"][0]["id"].as_str().unwrap();
    let (status, _, body) = app
        .call("DELETE", &format!("{uri}/{first_id}"), None, true)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["folders"].as_array().unwrap().len(), 1);
    assert_eq!(body["folders"][0]["id"], second_id);
    let (_, _, files) = app.get(&format!("/api/v1/libraries/{id}/files")).await;
    let row = files["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["id"] == file)
        .unwrap();
    assert_eq!(row["is_missing"], true);

    // The last folder stays, and a folder not in the library is a 404.
    let (status, headers, body) = app
        .call("DELETE", &format!("{uri}/{second_id}"), None, true)
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_problem(&headers, &body, status, "REQUEST.NOT_ALLOWED");
    let (status, _, _) = app
        .call("DELETE", &format!("{uri}/{first_id}"), None, true)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "already out");
    let (status, _, _) = app
        .call("DELETE", &format!("{uri}/fld_none"), None, true)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Added back, it's the same folder, and a scan is queued to find its files again.
    let (status, _, body) = app
        .call(
            "POST",
            &uri,
            Some(json!({"path": app.media.join("a").to_str().unwrap()})),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert!(
        body["folders"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["id"] == first_id)
    );
    assert_eq!(body["last_scan"]["state"], "queued");
    let (status, _, _) = app
        .call(
            "POST",
            "/api/v1/libraries/lib_none/folders",
            Some(json!({"path": second.to_str().unwrap()})),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// A scan's probe that says every file is a short Matroska film.
struct FilmProbe;

#[async_trait::async_trait]
impl mp_scanner::Probe for FilmProbe {
    async fn probe(&self, _path: &Path) -> Result<mp_scanner::ProbeReport, mp_scanner::ProbeError> {
        Ok(mp_scanner::ProbeReport {
            container: Some("matroska".into()),
            duration_ms: Some(1000),
            ..Default::default()
        })
    }
}

async fn scan(app: &App, library_id: &str) {
    mp_scanner::scan_library(
        &app.db,
        std::sync::Arc::new(FilmProbe),
        mp_scanner::PlaybackGate::default(),
        &mp_scanner::ScanSettings {
            probe_workers: 2,
            walk_queue_capacity: 4,
            probe_timeout: std::time::Duration::from_secs(10),
            playback_cooldown: std::time::Duration::from_millis(1),
        },
        library_id,
        &tokio_util::sync::CancellationToken::new(),
        std::sync::Arc::new(mp_scanner::ScanProgress::default()),
    )
    .await
    .unwrap();
}

/// What the web app's end-to-end test found: `clip.mkv` and `clip.nfo` in each of two folders, the
/// NFO files naming two films. After the second folder is added and scanned, the library lists two
/// films, each with its own file, and counts two.
#[tokio::test]
async fn the_same_file_names_in_an_added_folder_make_their_own_film() {
    let app = common::claimed(Layers::default()).await;
    for (name, title) in [("a", "Shelf One"), ("b", "Shelf Two")] {
        let dir = folder(&app.media.join(name));
        // The same bytes in both, as two test clips of one length are.
        std::fs::write(dir.join("clip.mkv"), b"clip").unwrap();
        std::fs::write(
            dir.join("clip.nfo"),
            format!("<movie><title>{title}</title><year>2003</year></movie>"),
        )
        .unwrap();
    }
    let library = app.create_library("Films", &app.media.join("a")).await;
    let id = library["id"].as_str().unwrap();
    scan(&app, id).await;
    let (status, _, body) = app
        .call(
            "POST",
            &format!("/api/v1/libraries/{id}/folders"),
            Some(json!({"path": app.media.join("b").to_str().unwrap()})),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    scan(&app, id).await;

    let (status, _, body) = app.get(&format!("/api/v1/libraries/{id}/items")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let mut titles: Vec<&str> = body["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["title"].as_str().unwrap())
        .collect();
    titles.sort_unstable();
    assert_eq!(titles, ["Shelf One", "Shelf Two"]);
    for item in body["items"].as_array().unwrap() {
        let (_, _, detail) = app
            .get(&format!("/api/v1/items/{}", item["id"].as_str().unwrap()))
            .await;
        assert_eq!(detail["files"].as_array().unwrap().len(), 1, "{detail}");
    }
    let (_, _, body) = app.get(&format!("/api/v1/libraries/{id}")).await;
    assert_eq!(body["item_count"], 2, "{body}");
}

#[tokio::test]
async fn deleting_a_library_frees_its_folder_and_its_description_says_history_stays() {
    let app = common::claimed(Layers::default()).await;
    let library = app
        .create_library("Films", &folder(&app.media.join("a")))
        .await;
    let id = library["id"].as_str().unwrap();
    let uri = format!("/api/v1/libraries/{id}");
    let (status, _, body) = app.call("DELETE", &uri, None, true).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let (status, _, _) = app.get(&uri).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = app.call("DELETE", &uri, None, true).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // Its folder is free for a new library.
    app.create_library("Again", &app.media.join("a")).await;

    // What it says happens is in the API description, for the confirmation to quote.
    let spec: Value = serde_json::from_str(&mp_api::openapi_json()).unwrap();
    let text = spec["paths"]["/api/v1/libraries/{library_id}"]["delete"]["description"]
        .as_str()
        .unwrap();
    assert!(text.contains("Watch history is kept"), "{text}");
}

#[tokio::test]
async fn only_admins_see_counts_scans_and_folders() {
    let app = common::claimed(Layers::default()).await;
    let library = app
        .create_library("Films", &folder(&app.media.join("a")))
        .await;
    let id = library["id"].as_str().unwrap();
    let (member, _) = app.user("sam", "member").await;
    let (status, _, body) = app
        .send(
            "GET",
            &format!("/api/v1/libraries/{id}"),
            None,
            Some(token(&member)),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.get("item_count").is_none());
    assert!(body.get("last_scan").is_none());
    assert_eq!(body["folders"], json!([]));
    let (_, _, list) = app
        .send("GET", "/api/v1/libraries", None, Some(token(&member)))
        .await;
    assert!(list["items"][0].get("item_count").is_none());
    let (_, _, list) = app.get("/api/v1/libraries").await;
    assert_eq!(list["items"][0]["item_count"], 0);
    assert_eq!(list["items"][0]["last_scan"]["kind"], "library.scan");
    for (method, uri, body) in [
        (
            "PATCH",
            format!("/api/v1/libraries/{id}"),
            Some(json!({"name": "x"})),
        ),
        ("DELETE", format!("/api/v1/libraries/{id}"), None),
        (
            "POST",
            format!("/api/v1/libraries/{id}/folders"),
            Some(json!({"path": "/x"})),
        ),
        ("GET", "/api/v1/admin/folders".to_owned(), None),
    ] {
        let (status, _, _) = app.send(method, &uri, body, Some(token(&member))).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri}");
    }
}

#[tokio::test]
async fn the_folder_browser_shows_folders_inside_its_roots_and_nothing_else() {
    let outer = tempfile::tempdir().unwrap();
    let root = folder(&outer.path().join("media"));
    folder(&root.join("Films/Classics"));
    folder(&root.join("Shows"));
    folder(&root.join(".hidden"));
    std::fs::write(root.join("note.txt"), "x").unwrap();
    let secret = folder(&outer.path().join("secret"));
    let app = app_browsing(&root).await;
    let library = app.create_library("Shows", &root.join("Shows")).await;

    // The starting places, then into one.
    let (status, _, body) = app.get("/api/v1/admin/folders").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.get("path").is_none());
    assert_eq!(
        body["folders"],
        json!([{"name": real(&root), "path": real(&root)}])
    );
    let start = real(&root);
    let (status, _, body) = app
        .get(&format!("/api/v1/admin/folders?path={}", encode(&start)))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["path"], start);
    assert!(
        body.get("parent").is_none(),
        "up from a starting place is the list"
    );
    let names: Vec<&str> = body["folders"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Films", "Shows"], "folders only, none hidden");
    assert_eq!(body["folders"][1]["library_id"], library["id"]);
    assert!(body["folders"][0].get("library_id").is_none());
    assert_eq!(body["truncated"], false);
    let films = body["folders"][0]["path"].as_str().unwrap().to_owned();
    let (_, _, inner) = app
        .get(&format!("/api/v1/admin/folders?path={}", encode(&films)))
        .await;
    assert_eq!(inner["parent"], start);
    assert_eq!(inner["folders"][0]["name"], "Classics");

    // Refused: outside, as written or by `..`, relative, and not a folder.
    let in_root = |name: &str| Path::new(&start).join(name).to_str().unwrap().to_owned();
    // The top of the disk: on Windows `/` alone isn't a full path, so it's refused as such.
    let (top, top_code) = if cfg!(windows) {
        (r"C:".to_owned(), "REQUEST.NOT_ALLOWED")
    } else {
        ("/".to_owned(), "REQUEST.NOT_ALLOWED")
    };
    let mut refusals = vec![
        (real(&secret), "REQUEST.NOT_ALLOWED"),
        (top, top_code),
        // Written out, not joined: joining onto a Windows `\\?\` path would resolve the `..` first.
        (
            format!("{start}{sep}..{sep}secret", sep = std::path::MAIN_SEPARATOR),
            "LIBRARY.FOLDER_NOT_ABSOLUTE",
        ),
        ("media/Films".to_owned(), "LIBRARY.FOLDER_NOT_ABSOLUTE"),
        (in_root("note.txt"), "LIBRARY.NOT_A_FOLDER"),
        (in_root("missing"), "LIBRARY.FOLDER_UNREADABLE"),
        (
            outer.path().join("nowhere").to_str().unwrap().to_owned(),
            "REQUEST.NOT_ALLOWED",
        ),
    ];
    if cfg!(windows) {
        // Windows spellings: a device path, a drive with no `\`, and `/` alone.
        refusals.push((format!(r"\.\{start}"), "LIBRARY.FOLDER_NOT_ABSOLUTE"));
        refusals.push(("C:Media".to_owned(), "LIBRARY.FOLDER_NOT_ABSOLUTE"));
        refusals.push(("/".to_owned(), "LIBRARY.FOLDER_NOT_ABSOLUTE"));
    }
    for (path, code) in refusals {
        let (status, headers, body) = app
            .get(&format!("/api/v1/admin/folders?path={}", encode(&path)))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{path}: {body}");
        assert_problem(&headers, &body, status, "REQUEST.INVALID");
        assert_eq!(body["errors"][0]["field"], "path", "{path}");
        assert_eq!(body["errors"][0]["code"], code, "{path}");
    }

    // A link inside the root that leads out of it is neither listed nor followed.
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&secret, root.join("escape")).unwrap();
        let (_, _, body) = app
            .get(&format!("/api/v1/admin/folders?path={}", encode(&start)))
            .await;
        assert!(
            body["folders"]
                .as_array()
                .unwrap()
                .iter()
                .all(|f| f["name"] != "escape"),
            "{body}"
        );
        let (status, _, body) = app
            .get(&format!(
                "/api/v1/admin/folders?path={}",
                encode(&format!("{start}/escape"))
            ))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(body["errors"][0]["code"], "REQUEST.NOT_ALLOWED");
    }
}

#[test]
fn the_browse_roots_setting_takes_full_paths_only() {
    let config = mp_config::ConfigHandle::new(Layers::default()).unwrap();
    assert!(
        config.get().browse_roots.is_empty(),
        "empty means the usual places"
    );
    assert!(
        Layers::default()
            .with_file_text("[library]\nbrowse_roots = \"relative/media\"\n")
            .and_then(mp_config::ConfigHandle::new)
            .is_err()
    );
}

#[tokio::test]
async fn the_browse_roots_setting_cant_be_changed_through_the_api() {
    let app = common::claimed(Layers::default()).await;
    let (status, _, body) = app
        .call(
            "PATCH",
            "/api/v1/admin/config",
            Some(json!({"settings": {"library.browse_roots": "/"}})),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["errors"][0]["code"], "CONFIG.NOT_EDITABLE");
}

/// Percent-encodes a path for a query string.
fn encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                out.push(byte as char)
            }
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}
