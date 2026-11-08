//! Runs one suite of migrations and queries on SQLite always, and on Postgres when
//! `MP_TEST_POSTGRES_URL` is set. CI sets it. The Postgres test wipes the `public` schema, so it
//! refuses any database whose name doesn't contain `test`.

use mp_db::{Db, DbError, NewFolder, NewJob, NewLibrary, NewStream, ProbedFile, now_ms};

async fn exercise(db: &Db) {
    db.migrate().await.expect("migrations apply");
    db.migrate().await.expect("migrations are idempotent");

    // Identity is stable.
    let id = db.server_id().await.unwrap();
    assert!(id.starts_with("srv_"));
    assert_eq!(db.server_id().await.unwrap(), id);

    // Config overrides.
    db.apply_config_overrides(&[("a.b".into(), Some("1".into()))])
        .await
        .unwrap();
    db.apply_config_overrides(&[("a.b".into(), Some("2".into()))])
        .await
        .unwrap();
    assert_eq!(
        db.config_overrides().await.unwrap(),
        vec![("a.b".to_string(), "2".to_string())]
    );
    db.apply_config_overrides(&[("a.b".into(), None)])
        .await
        .unwrap();
    assert!(db.config_overrides().await.unwrap().is_empty());

    // Jobs: priority order, dedup, retry, yield and recovery.
    let job = |kind: &str, priority, dedup: Option<&str>| NewJob {
        kind: kind.into(),
        priority,
        payload_json: "{}".into(),
        max_attempts: 2,
        dedup_key: dedup.map(str::to_string),
    };
    let scan = db.insert_job(job("scan", 50, Some("lib1"))).await.unwrap();
    let same = db.insert_job(job("scan", 50, Some("lib1"))).await.unwrap();
    assert_eq!(
        scan.id, same.id,
        "an active job with the same key is reused"
    );
    let playback = db.insert_job(job("playback", 0, None)).await.unwrap();
    assert_eq!(db.next_queued_priority().await.unwrap(), Some(0));

    let first = db.claim_next_job().await.unwrap().unwrap();
    assert_eq!(first.id, playback.id);
    assert_eq!(first.attempts, 1);
    db.complete_job(&first.id, Some("{\"ok\":true}".into()))
        .await
        .unwrap();

    let second = db.claim_next_job().await.unwrap().unwrap();
    assert_eq!(second.id, scan.id);
    db.yield_job(&second.id).await.unwrap();
    assert_eq!(db.job(&scan.id).await.unwrap().unwrap().attempts, 0);

    let third = db.claim_next_job().await.unwrap().unwrap();
    assert_eq!(db.recover_running_jobs("CRASH").await.unwrap(), (1, 0));
    let fourth = db.claim_next_job().await.unwrap().unwrap();
    assert_eq!(fourth.id, third.id);
    assert_eq!(fourth.attempts, 2);
    assert_eq!(db.recover_running_jobs("CRASH").await.unwrap(), (0, 1));
    assert_eq!(db.job(&scan.id).await.unwrap().unwrap().state, "failed");

    let retry = db.insert_job(job("retry", 10, None)).await.unwrap();
    db.claim_next_job().await.unwrap().unwrap();
    db.retry_job(&retry.id, "BOOM", now_ms() + 60_000)
        .await
        .unwrap();
    assert!(
        db.claim_next_job().await.unwrap().is_none(),
        "backoff holds the job"
    );
    db.fail_job(&retry.id, "BOOM").await.unwrap();

    // Libraries, folders and conflict on a reused folder.
    let folder = |path: &str| NewFolder {
        path: path.into(),
        detected_content_type: "movies".into(),
        detected_confidence_pct: 90,
        is_mixed: false,
    };
    let lib = db
        .create_library(NewLibrary {
            name: "Films".into(),
            content_type: "movies".into(),
            folders: vec![folder("/a"), folder("/b")],
        })
        .await
        .unwrap();
    let conflict = db
        .create_library(NewLibrary {
            name: "Again".into(),
            content_type: "movies".into(),
            folders: vec![folder("/a")],
        })
        .await;
    assert!(matches!(conflict, Err(DbError::Conflict)));
    assert_eq!(
        db.libraries_page(mp_db::LibraryFilter::All, None, 10)
            .await
            .unwrap()
            .len(),
        1,
        "failed create rolled back"
    );
    let folders = db.library_folders(&lib.id).await.unwrap();
    assert_eq!(folders.len(), 2);
    assert_eq!(
        db.folders_for_library_range(&lib.id, &lib.id)
            .await
            .unwrap()
            .len(),
        2
    );

    // Files and streams: upsert keeps the ID, missing is a flag, paging works.
    let probed = |rel: &str, scan: &str, size: i64| ProbedFile {
        library_id: lib.id.clone(),
        folder_id: folders[0].id.clone(),
        relative_path: rel.into(),
        size_bytes: size,
        modified_at_ms: 1,
        scan_id: scan.into(),
        probed_at_ms: 1,
        probe_error_code: None,
        fingerprint: Some(format!("fp1:{rel}")),
        container: Some("matroska".into()),
        duration_ms: Some(1000),
        bit_rate_kbps: None,
        streams: vec![NewStream {
            stream_index: 0,
            kind: "video".into(),
            codec: Some("hevc".into()),
            is_default: true,
            ..Default::default()
        }],
    };
    let a = db
        .upsert_probed_file(probed("a.mkv", "s1", 5))
        .await
        .unwrap();
    let a2 = db
        .upsert_probed_file(probed("a.mkv", "s1", 6))
        .await
        .unwrap();
    assert_eq!(a, a2);
    let b = db
        .upsert_probed_file(probed("b.mkv", "s1", 7))
        .await
        .unwrap();
    let state = db
        .file_state(&folders[0].id, "a.mkv")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(state.size_bytes, 6);

    let found = db
        .playable_file(&a, mp_db::LibraryFilter::All)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(found.relative_path, "a.mkv");
    assert_eq!(found.folder_path, folders[0].path);
    assert_eq!(found.library_id, lib.id);
    for hidden in [
        mp_db::LibraryFilter::Nothing,
        mp_db::LibraryFilter::GrantedTo("prf_nobody"),
    ] {
        assert!(db.playable_file(&a, hidden).await.unwrap().is_none());
    }
    assert!(
        db.playable_file("file_made_up", mp_db::LibraryFilter::All)
            .await
            .unwrap()
            .is_none()
    );

    let page = db.files_page(&lib.id, None, 1).await.unwrap();
    assert_eq!(page.len(), 1);
    let rest = db.files_page(&lib.id, Some(&page[0].id), 10).await.unwrap();
    assert_eq!(rest.len(), 1);

    let (lo, hi) = if a < b { (&a, &b) } else { (&b, &a) };
    let streams = db.streams_for_file_range(&lib.id, lo, hi).await.unwrap();
    assert_eq!(
        streams.len(),
        2,
        "re-probing replaces streams, not adds to them"
    );
    assert_eq!(streams[0].is_default, 1);

    db.mark_file_seen(&a, "s2").await.unwrap();
    assert_eq!(
        db.mark_files_missing(&folders[0].id, "s2", 9)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        db.mark_files_missing(&folders[0].id, "s2", 9)
            .await
            .unwrap(),
        0
    );
    assert_eq!(db.library_file_counts(&lib.id).await.unwrap(), (2, 2));

    // Fingerprints (SRV-043): found by fingerprint and size, within the library.
    assert_eq!(state.fingerprint.as_deref(), Some("fp1:a.mkv"));
    let options = db
        .move_candidates(&lib.id, "fp1:a.mkv", 6, 16)
        .await
        .unwrap();
    assert_eq!(options.len(), 1);
    assert_eq!(options[0].id, a);
    assert_eq!(options[0].folder_path, folders[0].path);
    assert!(
        db.move_candidates(&lib.id, "fp1:a.mkv", 5, 16)
            .await
            .unwrap()
            .is_empty(),
        "a different size is a different file"
    );
    assert!(
        db.move_candidates("lib_other", "fp1:a.mkv", 6, 16)
            .await
            .unwrap()
            .is_empty()
    );
    db.set_file_fingerprint(&b, "fp1:b2").await.unwrap();
    assert_eq!(
        db.move_candidates(&lib.id, "fp1:b2", 7, 16).await.unwrap()[0].id,
        b
    );

    // A move keeps the ID, the streams and the probe, and clears the missing flag.
    let change = mp_db::FileMove {
        file_id: &a,
        from_folder_id: &folders[0].id,
        from_relative_path: "a.mkv",
        to_folder_id: &folders[0].id,
        to_relative_path: "renamed/a.mkv",
        modified_at_ms: 42,
        scan_id: "s3",
    };
    assert!(db.relocate_file(change).await.unwrap());
    assert!(
        !db.relocate_file(change).await.unwrap(),
        "a file can only be claimed from where it was"
    );
    let moved = db
        .file_state(&folders[0].id, "renamed/a.mkv")
        .await
        .unwrap()
        .unwrap();
    assert_eq!((moved.id.as_str(), moved.modified_at_ms), (a.as_str(), 42));
    assert!(
        db.file_state(&folders[0].id, "a.mkv")
            .await
            .unwrap()
            .is_none()
    );
    let found = db
        .playable_file(&a, mp_db::LibraryFilter::All)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(found.relative_path, "renamed/a.mkv");
    assert!(found.missing_since_ms.is_none());
    let streams = db.streams_for_file_range(&lib.id, lo, hi).await.unwrap();
    assert_eq!(streams.len(), 2, "streams stay with the moved file");

    // Moving onto a path another file already holds changes nothing.
    let onto_b = mp_db::FileMove {
        file_id: &a,
        from_folder_id: &folders[0].id,
        from_relative_path: "renamed/a.mkv",
        to_folder_id: &folders[0].id,
        to_relative_path: "b.mkv",
        modified_at_ms: 43,
        scan_id: "s3",
    };
    assert!(!db.relocate_file(onto_b).await.unwrap());
    assert_eq!(
        db.file_state(&folders[0].id, "b.mkv")
            .await
            .unwrap()
            .unwrap()
            .id,
        b
    );
}

#[tokio::test]
async fn sqlite_runs_the_full_suite() {
    let dir = tempfile::tempdir().unwrap();
    let url = mp_db::sqlite_url(&dir.path().join("test.db"));
    let db = Db::connect(&url, 4).await.unwrap();
    exercise(&db).await;
    db.close().await;
}

#[tokio::test]
async fn sqlite_connection_uses_wal_and_foreign_keys() {
    let dir = tempfile::tempdir().unwrap();
    let url = mp_db::sqlite_url(&dir.path().join("test.db"));
    let db = Db::connect(&url, 1).await.unwrap();
    let mode: String = sqlx::query_scalar("PRAGMA journal_mode")
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert_eq!(mode, "wal");
    let fk: i64 = sqlx::query_scalar("PRAGMA foreign_keys")
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert_eq!(fk, 1);
    db.close().await;
}

#[tokio::test]
async fn postgres_runs_the_same_suite_when_available() {
    let Ok(url) = std::env::var("MP_TEST_POSTGRES_URL") else {
        eprintln!("SKIPPED: MP_TEST_POSTGRES_URL is not set, so Postgres was not tested");
        return;
    };
    let db_name = url.rsplit('/').next().unwrap_or_default();
    assert!(
        db_name.contains("test"),
        "refusing to wipe a database not named for tests"
    );
    let db = Db::connect(&url, 4).await.unwrap();
    sqlx::query("DROP SCHEMA public CASCADE")
        .execute(db.pool())
        .await
        .unwrap();
    sqlx::query("CREATE SCHEMA public")
        .execute(db.pool())
        .await
        .unwrap();
    exercise(&db).await;
    db.close().await;
}
