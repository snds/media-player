//! Runs one suite of migrations and queries on SQLite always, and on Postgres when
//! `MP_TEST_POSTGRES_URL` is set. CI sets it. The Postgres test wipes the `public` schema, so it
//! refuses any database whose name doesn't contain `test`.

use mp_db::{
    ContentFilter, ContentRating, Db, DbError, FieldSource, FileMatch, FileRating, ItemEdit,
    ItemFacts, ItemField, LanRequest, LibraryFilter, MatchTarget, NewDeviceCode, NewFolder, NewJob,
    NewLibrary, NewPasskey, NewProfile, NewStream, NewUser, PasskeyRemoval, ProbedFile, SearchKind,
    SearchQuery, Sourced, WatchState, now_ms,
};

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
        embedded_tags_json: None,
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

    items(db, &lib.id, &folders[0].id, &a, &b).await;
    search_and_rails(db).await;
    pairing_queue(db).await;
    passkeys(db).await;

    // A scan of part of a folder flags only what's under it (SRV-042): not a sibling folder whose
    // name starts the same, and a `%` or `_` in a name matches only itself.
    for name in [
        "dir/x.mkv",
        "dir/sub/y.mkv",
        "dir2/z.mkv",
        "d%r/w.mkv",
        "d_r/v.mkv",
    ] {
        db.upsert_probed_file(probed(name, "s5", 1)).await.unwrap();
    }
    assert_eq!(
        db.mark_files_missing_under(&folders[0].id, "dir", "s6", 12)
            .await
            .unwrap(),
        (2, vec![])
    );
    assert_eq!(
        db.mark_files_missing_under(&folders[0].id, "d%r", "s6", 12)
            .await
            .unwrap(),
        (1, vec![])
    );
    assert_eq!(
        db.mark_files_missing_under(&folders[0].id, "dir/x.mkv", "s6", 13)
            .await
            .unwrap(),
        (0, vec![]),
        "already flagged"
    );
    let missing: Vec<String> = db
        .files_page(&lib.id, None, 100)
        .await
        .unwrap()
        .into_iter()
        .filter(|f| f.missing_since_ms == Some(12))
        .map(|f| f.relative_path)
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    assert_eq!(missing, ["d%r/w.mkv", "dir/sub/y.mkv", "dir/x.mkv"]);
    assert!(
        db.items_missing_since(&folders[0].id, 12)
            .await
            .unwrap()
            .is_empty(),
        "none of them has an item"
    );
}

fn facts(title: &str, source: FieldSource, keys: &[&str]) -> ItemFacts {
    ItemFacts {
        keys: keys.iter().map(|k| k.to_string()).collect(),
        external_ids: Vec::new(),
        title: Sourced::new(title.to_string(), source),
        sort_title: None,
        original_title: None,
        year: None,
        overview: None,
        content_rating: None,
        season_number: None,
        episode_number: None,
        match_source: source,
        confidence_pct: 80,
    }
}

fn file_match(file_id: &str, library_id: &str, target: MatchTarget) -> FileMatch {
    FileMatch {
        file_id: file_id.into(),
        library_id: library_id.into(),
        signature: "m1;-".into(),
        edition: None,
        target,
    }
}

/// Items (SRV-045, SRV-050, SRV-054): keys, the source and lock rules, sticky files, ratings.
async fn items(db: &Db, library_id: &str, folder_id: &str, a: &str, b: &str) {
    let mut first = facts(
        "Quiet Hill",
        FieldSource::Filename,
        &["id:tmdb:900001", "t:quiet hill:1998"],
    );
    first.year = Some(Sourced::new(1998, FieldSource::Filename));
    first.external_ids = vec![("tmdb".into(), "900001".into())];
    first.content_rating = Some(Sourced::new(
        ContentRating {
            text: "PG-13".into(),
            min_age: Some(13),
        },
        FieldSource::Nfo,
    ));
    let mut found = file_match(a, library_id, MatchTarget::Movie(first.clone()));
    found.edition = Some("Final Cut".into());
    let film = db.apply_file_match(&found).await.unwrap();
    assert!(film.starts_with("itm_"));
    let row = db.item(&film).await.unwrap().unwrap();
    assert_eq!(
        (row.kind.as_str(), row.title.as_str(), row.year),
        ("movie", "Quiet Hill", Some(1998))
    );
    assert_eq!(row.sort_title, "quiet hill");
    assert_eq!(
        (row.content_rating.as_deref(), row.rating_min_age),
        (Some("PG-13"), Some(13))
    );
    let ids = db.item_external_ids(&film).await.unwrap();
    assert_eq!(
        (ids[0].provider.as_str(), ids[0].value.as_str()),
        ("tmdb", "900001")
    );
    let state = db
        .file_state(folder_id, "renamed/a.mkv")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(state.item_id.as_deref(), Some(film.as_str()));
    assert_eq!(state.match_signature.as_deref(), Some("m1;-"));

    // A second file that shares any key joins the item, as its second version. Tags beat the
    // name, so its title wins.
    let second = facts("QH", FieldSource::Tags, &["t:quiet hill:1998"]);
    let joined = db
        .apply_file_match(&file_match(b, library_id, MatchTarget::Movie(second)))
        .await
        .unwrap();
    assert_eq!(joined, film);
    assert_eq!(db.item(&film).await.unwrap().unwrap().title, "QH");
    let files = db.item_files(&film, 10).await.unwrap();
    assert_eq!(files.len(), 2);
    assert!(
        files
            .iter()
            .any(|f| f.edition.as_deref() == Some("Final Cut"))
    );
    assert!(
        files
            .iter()
            .all(|f| f.item_id.as_deref() == Some(film.as_str()))
    );

    // A weaker source never replaces a stronger one.
    db.apply_file_match(&file_match(
        a,
        library_id,
        MatchTarget::Movie(first.clone()),
    ))
    .await
    .unwrap();
    assert_eq!(db.item(&film).await.unwrap().unwrap().title, "QH");

    // A locked field holds against any source, and unlocking lets the next match in.
    assert!(
        db.lock_item_field(&film, &ItemEdit::Title("Mine".into()))
            .await
            .unwrap()
    );
    assert!(
        !db.lock_item_field("itm_none", &ItemEdit::Year(None))
            .await
            .unwrap()
    );
    let strong = facts("From NFO", FieldSource::Nfo, &["t:quiet hill:1998"]);
    db.apply_file_match(&file_match(a, library_id, MatchTarget::Movie(strong)))
        .await
        .unwrap();
    assert_eq!(db.item(&film).await.unwrap().unwrap().title, "Mine");
    let fields = db.item_field_states(&film).await.unwrap();
    let title = fields.iter().find(|f| f.field == "title").unwrap();
    assert_eq!((title.source.as_str(), title.is_locked), ("manual", 1));
    db.unlock_item_field(&film, ItemField::Title).await.unwrap();
    db.apply_file_match(&file_match(
        a,
        library_id,
        MatchTarget::Movie(first.clone()),
    ))
    .await
    .unwrap();
    assert_eq!(db.item(&film).await.unwrap().unwrap().title, "Quiet Hill");

    // A file keeps its item even when nothing it says now points there.
    let elsewhere = facts("Another Film", FieldSource::Nfo, &["t:another film:"]);
    let kept = db
        .apply_file_match(&file_match(a, library_id, MatchTarget::Movie(elsewhere)))
        .await
        .unwrap();
    assert_eq!(kept, film);

    // Episodes sit in a season, in a show. A rating on the show reaches the episode.
    let c = db
        .upsert_probed_file(ProbedFile {
            library_id: library_id.into(),
            folder_id: folder_id.into(),
            relative_path: "Harbour/Season 1/Harbour S01E01.mkv".into(),
            size_bytes: 9,
            modified_at_ms: 1,
            scan_id: "s4".into(),
            probed_at_ms: 1,
            probe_error_code: None,
            fingerprint: None,
            embedded_tags_json: Some(r#"{"title":"Pilot"}"#.into()),
            container: None,
            duration_ms: None,
            bit_rate_kbps: None,
            streams: Vec::new(),
        })
        .await
        .unwrap();
    let mut show = facts("Harbour", FieldSource::Filename, &["t:harbour:"]);
    show.content_rating = Some(Sourced::new(
        ContentRating {
            text: "TV-14".into(),
            min_age: Some(14),
        },
        FieldSource::Nfo,
    ));
    let mut season = facts("Season 1", FieldSource::Filename, &["s:1"]);
    season.season_number = Some(1);
    let mut episode = facts("Pilot", FieldSource::Tags, &["e:1"]);
    episode.season_number = Some(1);
    episode.episode_number = Some(1);
    let target = MatchTarget::Episode {
        show,
        season,
        episode,
    };
    let episode_id = db
        .apply_file_match(&file_match(&c, library_id, target.clone()))
        .await
        .unwrap();
    let episode_row = db.item(&episode_id).await.unwrap().unwrap();
    assert_eq!(episode_row.kind, "episode");
    assert_eq!(
        (episode_row.season_number, episode_row.episode_number),
        (Some(1), Some(1))
    );
    let season_row = db
        .item(episode_row.parent_id.as_deref().unwrap())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(season_row.kind, "season");
    let show_id = season_row.parent_id.clone().unwrap();
    assert_eq!(db.item(&show_id).await.unwrap().unwrap().kind, "show");
    assert_eq!(
        db.file_rating(&c).await.unwrap().unwrap(),
        FileRating {
            item_id: Some(episode_id.clone()),
            min_age: Some(14),
        }
    );
    assert_eq!(db.file_rating(a).await.unwrap().unwrap().min_age, Some(13));
    assert!(db.file_rating("file_none").await.unwrap().is_none());
    // Matching the same episode again makes nothing new.
    assert_eq!(
        db.apply_file_match(&file_match(&c, library_id, target))
            .await
            .unwrap(),
        episode_id
    );
    assert_eq!(db.library_item_count(library_id).await.unwrap(), 4);

    // The top level holds films and shows. A parent's children are listed under it.
    let top = db.items_page(library_id, None, None, 10).await.unwrap();
    assert_eq!(top.len(), 2);
    let page = db.items_page(library_id, None, None, 1).await.unwrap();
    let rest = db
        .items_page(library_id, None, Some(&page[0].id), 10)
        .await
        .unwrap();
    assert_eq!(rest.len(), 1);
    let seasons = db
        .items_page(library_id, Some(&show_id), None, 10)
        .await
        .unwrap();
    assert_eq!(seasons.len(), 1);
    assert!(
        db.items_page("lib_other", None, None, 10)
            .await
            .unwrap()
            .is_empty()
    );

    // A file with no item records that it was looked at.
    db.set_match_signature(b, "m1;x").await.unwrap();
    let b_state = db.file_state(folder_id, "b.mkv").await.unwrap().unwrap();
    assert_eq!(b_state.match_signature.as_deref(), Some("m1;x"));
}

fn rated(age: i64) -> Option<Sourced<ContentRating>> {
    Some(Sourced::new(
        ContentRating {
            text: format!("age {age}"),
            min_age: Some(age),
        },
        FieldSource::Nfo,
    ))
}

const PROFILE: i64 = 77;

fn watch(position_secs: i64, is_watched: bool, in_continue: bool, at: i64) -> WatchState {
    WatchState {
        position_secs,
        is_watched: i64::from(is_watched),
        in_continue: i64::from(in_continue),
        plays: 0,
        last_progress_ms: Some(at),
        last_activity_ms: at,
    }
}

async fn set_watch(db: &Db, item_id: &str, state: WatchState) {
    let mut write = db.sync_write(PROFILE).await.unwrap();
    write.put_watch_state(item_id, &state).await.unwrap();
    write.commit().await.unwrap();
}

fn titles(rows: &[mp_db::ItemRow]) -> Vec<&str> {
    rows.iter().map(|r| r.title.as_str()).collect()
}

fn film(title: &str, age: Option<i64>) -> MatchTarget {
    let mut f = facts(title, FieldSource::Nfo, &[&format!("t:{title}")]);
    f.content_rating = age.and_then(rated);
    MatchTarget::Movie(f)
}

/// An episode of Lantern Bay, a show rated 12.
fn episode(season: i64, number: i64, title: &str, age: Option<i64>) -> MatchTarget {
    let mut show = facts("Lantern Bay", FieldSource::Nfo, &["t:lantern bay"]);
    show.content_rating = rated(12);
    let season_title = format!("Season {season}");
    let mut s = facts(&season_title, FieldSource::Nfo, &[&format!("s{season}")]);
    s.season_number = Some(season);
    let mut e = facts(title, FieldSource::Nfo, &[&format!("e{season}x{number}")]);
    e.season_number = Some(season);
    e.episode_number = Some(number);
    e.content_rating = age.and_then(rated);
    MatchTarget::Episode {
        show,
        season: s,
        episode: e,
    }
}

/// Stores a 100-minute file in the library and matches it. Returns its item.
async fn add(
    db: &Db,
    library_id: &str,
    folder_id: &str,
    path: &str,
    target: MatchTarget,
) -> String {
    let file = db
        .upsert_probed_file(ProbedFile {
            library_id: library_id.into(),
            folder_id: folder_id.into(),
            relative_path: path.into(),
            size_bytes: 9,
            modified_at_ms: 1,
            scan_id: "r1".into(),
            probed_at_ms: 1,
            probe_error_code: None,
            fingerprint: None,
            embedded_tags_json: None,
            container: None,
            duration_ms: Some(6_000_000),
            bit_rate_kbps: None,
            streams: Vec::new(),
        })
        .await
        .unwrap();
    db.apply_file_match(&file_match(&file, library_id, target))
        .await
        .unwrap()
}

async fn search(db: &Db, text: &str, kind: SearchKind, filter: ContentFilter<'_>) -> Vec<String> {
    db.search_items(&SearchQuery::parse(text).unwrap(), kind, filter)
        .await
        .unwrap()
        .into_iter()
        .map(|r| r.title)
        .collect()
}

/// Search (SRV-046) and home rails (SRV-047), with and without a rating ceiling.
async fn search_and_rails(db: &Db) {
    use SearchKind::{Episode, Movie, Show};
    let lib = db
        .create_library(NewLibrary {
            name: "Rails".into(),
            content_type: "movies".into(),
            folders: vec![NewFolder {
                path: "/rails".into(),
                detected_content_type: "movies".into(),
                detected_confidence_pct: 90,
                is_mixed: false,
            }],
        })
        .await
        .unwrap();
    let folder = db.library_folders(&lib.id).await.unwrap()[0].id.clone();
    let (l, f) = (lib.id.as_str(), folder.as_str());
    let hill = add(db, l, f, "f1.mkv", film("The Quiet Hill", Some(7))).await;
    let harbour = add(db, l, f, "f2.mkv", film("Quiet Harbour", Some(18))).await;
    let owl = add(db, l, f, "f3.mkv", film("Owl Night", None)).await;
    let done = add(db, l, f, "f4.mkv", film("Finished Film", Some(0))).await;
    let removed = add(db, l, f, "f5.mkv", film("Removed Film", Some(0))).await;
    let special = add(db, l, f, "e0.mkv", episode(0, 1, "Behind the Bay", None)).await;
    add(db, l, f, "e00.mkv", episode(0, 2, "Making the Bay", None)).await;
    let e1 = add(db, l, f, "e1.mkv", episode(1, 1, "Arrival", None)).await;
    let e2 = add(db, l, f, "e2.mkv", episode(1, 2, "Departure", None)).await;
    let e3 = add(db, l, f, "e3.mkv", episode(1, 3, "Storm", Some(16))).await;
    let show_id = {
        let season = db.item(&e1).await.unwrap().unwrap().parent_id.unwrap();
        db.item(&season).await.unwrap().unwrap().parent_id.unwrap()
    };
    let all = ContentFilter::from(LibraryFilter::All);
    let ceiling = |age| ContentFilter {
        libraries: LibraryFilter::All,
        max_age: Some(age),
    };
    let nobody = ContentFilter::from(LibraryFilter::GrantedTo("prof_nobody"));
    let nothing = ContentFilter::from(LibraryFilter::Nothing);

    // Search: whole words, a typo, a prefix while typing, kinds kept apart, ceilings in the SQL.
    let quiet = search(db, "quiet", Movie, all).await;
    assert_eq!(quiet.len(), 2, "{quiet:?}");
    assert_eq!(
        search(db, "quiet", Movie, ceiling(10)).await,
        ["The Quiet Hill"]
    );
    assert_eq!(
        search(db, "qiuet hill", Movie, all).await,
        ["The Quiet Hill"]
    );
    // A typo in the only word: a swapped pair, a missing letter, an extra one.
    for typo in ["qiuet", "quet", "quiett"] {
        assert_eq!(search(db, typo, Movie, all).await.len(), 2, "{typo}");
    }
    assert_eq!(
        search(db, "quiet harb", Movie, all).await[0],
        "Quiet Harbour"
    );
    assert_eq!(search(db, "lant", Show, all).await, ["Lantern Bay"]);
    assert!(search(db, "lant", Movie, all).await.is_empty());
    assert_eq!(search(db, "storm", Episode, ceiling(18)).await, ["Storm"]);
    // The episode's own 16 is over 13, though its show's 12 isn't.
    assert!(search(db, "storm", Episode, ceiling(13)).await.is_empty());
    assert_eq!(
        search(db, "departure", Episode, ceiling(13)).await,
        ["Departure"]
    );
    // An unknown rating never gets past a ceiling, and a library nobody granted shows nothing.
    assert!(search(db, "owl", Movie, ceiling(21)).await.is_empty());
    assert_eq!(search(db, "owl", Movie, all).await.len(), 1);
    assert!(search(db, "owl", Movie, nobody).await.is_empty());
    assert!(search(db, "owl", Movie, nothing).await.is_empty());
    // Seasons have no document.
    assert!(search(db, "season", Show, all).await.is_empty());

    // The index follows edits, and catches up on items that have no document.
    db.lock_item_field(&owl, &ItemEdit::Title("Owl Morning".into()))
        .await
        .unwrap();
    assert_eq!(search(db, "morning", Movie, all).await.len(), 1);
    assert!(search(db, "night", Movie, all).await.is_empty());
    sqlx::query("DELETE FROM item_search WHERE item_id = $1")
        .bind(hill.as_str())
        .execute(db.pool())
        .await
        .unwrap();
    assert!(search(db, "hill", Movie, all).await.is_empty());
    db.migrate().await.unwrap();
    assert_eq!(search(db, "hill", Movie, all).await.len(), 1);
    assert_eq!(db.index_unsearchable_items().await.unwrap(), 0);

    // Continue watching: started, not finished, not removed, newest first, under the ceiling.
    set_watch(db, &hill, watch(600, false, true, 5_000)).await;
    set_watch(db, &harbour, watch(600, false, true, 6_000)).await;
    set_watch(db, &owl, watch(30, false, true, 7_000)).await;
    set_watch(db, &done, watch(5_500, false, true, 8_000)).await;
    set_watch(db, &removed, watch(900, false, false, 9_000)).await;
    let rail = db.continue_watching(PROFILE, all, 20).await.unwrap();
    let names: Vec<&str> = rail.iter().map(|r| r.item.title.as_str()).collect();
    assert_eq!(names, ["Quiet Harbour", "The Quiet Hill"]);
    assert_eq!(rail[1].position_secs, 600);
    assert_eq!(rail[1].duration_ms, Some(6_000_000));
    let rail = db
        .continue_watching(PROFILE, ceiling(10), 20)
        .await
        .unwrap();
    assert_eq!(rail.len(), 1);
    assert_eq!(rail[0].item.id, hill);
    assert_eq!(
        db.continue_watching(PROFILE, all, 1).await.unwrap().len(),
        1
    );
    assert!(
        db.continue_watching(PROFILE + 1, all, 20)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        db.continue_watching(PROFILE, nothing, 20)
            .await
            .unwrap()
            .is_empty()
    );

    // Next up: the episode after the last one finished, skipping specials, under the ceiling.
    assert!(db.next_up(PROFILE, all, 20).await.unwrap().is_empty());
    // After a special, it's the first real episode, not the next special.
    set_watch(db, &special, watch(0, true, false, 9_500)).await;
    assert_eq!(
        titles(&db.next_up(PROFILE, all, 20).await.unwrap()),
        ["Arrival"]
    );
    set_watch(db, &e1, watch(0, true, false, 10_000)).await;
    assert_eq!(
        titles(&db.next_up(PROFILE, all, 20).await.unwrap()),
        ["Departure"]
    );
    assert_eq!(
        titles(&db.next_up(PROFILE, ceiling(12), 20).await.unwrap()),
        ["Departure"]
    );
    assert!(
        db.next_up(PROFILE, ceiling(10), 20)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(db.next_up(PROFILE, nobody, 20).await.unwrap().is_empty());
    // In progress, it's in continue watching instead.
    set_watch(db, &e2, watch(120, false, true, 11_000)).await;
    assert!(db.next_up(PROFILE, all, 20).await.unwrap().is_empty());
    let rail = db.continue_watching(PROFILE, all, 20).await.unwrap();
    assert_eq!(rail[0].item.id, e2);
    // Finished by position, the next is the one rated over 13.
    set_watch(db, &e2, watch(5_900, false, true, 12_000)).await;
    assert_eq!(
        titles(&db.next_up(PROFILE, all, 20).await.unwrap()),
        ["Storm"]
    );
    assert!(
        db.next_up(PROFILE, ceiling(13), 20)
            .await
            .unwrap()
            .is_empty()
    );
    set_watch(db, &e3, watch(0, true, false, 13_000)).await;
    assert!(db.next_up(PROFILE, all, 20).await.unwrap().is_empty());
    let state = db.watch_state(PROFILE, &e3).await.unwrap().unwrap();
    assert_eq!(state.is_watched, 1);

    // Recently added: films and shows, and a new episode brings its show back to the front.
    sqlx::query("UPDATE items SET added_at_ms = 1000 WHERE library_id = $1")
        .bind(l)
        .execute(db.pool())
        .await
        .unwrap();
    add(db, l, f, "e4.mkv", episode(1, 4, "Calm", None)).await;
    let recent = db.recently_added(all, 50).await.unwrap();
    assert_eq!(recent[0].id, show_id);
    assert!(recent.iter().all(|r| r.parent_id.is_none()));
    assert!(recent.iter().any(|r| r.id == harbour));
    let recent = db.recently_added(ceiling(10), 50).await.unwrap();
    assert!(
        recent
            .iter()
            .all(|r| r.id != harbour && r.id != owl && r.id != show_id)
    );
    assert!(recent.iter().any(|r| r.id == hill));
    assert_eq!(db.recently_added(all, 2).await.unwrap().len(), 2);
    assert!(db.recently_added(nothing, 50).await.unwrap().is_empty());
}
/// The admin queue of devices asking to pair from the local network (SRV-039).
async fn pairing_queue(db: &Db) {
    let now = now_ms();
    let code = |n: u32, lan: Option<(&str, &str)>| NewDeviceCode {
        device_code_hash: format!("hash{n}"),
        user_code: format!("CODE{n}"),
        device_name: "Living Room TV".into(),
        platform: "tvos".into(),
        poll_interval_secs: 5,
        expires_at_ms: now + 60_000,
        lan: lan.map(|(id, address)| LanRequest {
            request_id: id.into(),
            model: Some("TV 4K".into()),
            requester_address: address.into(),
            requester_group: address.into(),
        }),
    };
    db.insert_device_code(&code(1, None)).await.unwrap();
    db.insert_device_code(&code(2, Some(("pair_a", "192.168.1.2"))))
        .await
        .unwrap();
    db.insert_device_code(&code(3, Some(("pair_b", "192.168.1.2"))))
        .await
        .unwrap();
    db.insert_device_code(&code(4, Some(("pair_c", "192.168.1.3"))))
        .await
        .unwrap();
    assert_eq!(db.pending_lan_request_count(None, now).await.unwrap(), 3);
    assert_eq!(
        db.pending_lan_request_count(Some("192.168.1.2"), now)
            .await
            .unwrap(),
        2
    );

    // Only queued codes, in ID order, a page at a time.
    let page = db.pending_lan_requests_page(None, 2, now).await.unwrap();
    let ids: Vec<_> = page.iter().map(|r| r.request_id.clone().unwrap()).collect();
    assert_eq!(ids, ["pair_a", "pair_b"]);
    assert_eq!(page[0].origin, "lan");
    assert_eq!(page[0].model.as_deref(), Some("TV 4K"));
    assert_eq!(page[0].requester_address.as_deref(), Some("192.168.1.2"));
    let rest = db
        .pending_lan_requests_page(Some("pair_b"), 2, now)
        .await
        .unwrap();
    assert_eq!(rest.len(), 1);
    assert_eq!(rest[0].request_id.as_deref(), Some("pair_c"));
    let typed = db.device_code("hash1").await.unwrap().unwrap();
    assert_eq!(typed.origin, "code");
    assert_eq!(typed.request_id, None);

    // The two other queued requests share the name, and no device has it yet.
    assert_eq!(
        db.devices_named("Living Room TV", "pair_a", now)
            .await
            .unwrap(),
        2
    );
    assert_eq!(db.devices_named("Kitchen", "pair_a", now).await.unwrap(), 0);

    // Answered or expired requests leave the queue.
    assert!(db.deny_device_code("CODE2", now).await.unwrap());
    assert!(
        db.pending_lan_request("pair_a", now)
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        db.pending_lan_request("pair_b", now)
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        db.pending_lan_request("pair_b", now + 60_000)
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(
        db.pending_lan_request_count(None, now + 60_000)
            .await
            .unwrap(),
        0
    );
    db.delete_expired_device_codes(now + 60_000).await.unwrap();
}

/// Passkeys (SRV-031): one user handle per account, credential IDs unique across the server, a
/// counter written only over the state it was read with, and never removing the last way in.
async fn passkeys(db: &Db) {
    let user = |name: &str, password: Option<&str>| NewUser {
        username: name.into(),
        display_name: name.into(),
        role: "member".into(),
        password_hash: password.map(str::to_string),
        parent_user_id: None,
    };
    let profile = || NewProfile {
        name: "p".into(),
        all_libraries: true,
        ..Default::default()
    };
    let keyless = db
        .create_user(user("keyless", None), profile(), None)
        .await
        .unwrap()
        .user;
    let with_password = db
        .create_user(user("withpass", Some("hash")), profile(), None)
        .await
        .unwrap()
        .user;

    assert_eq!(db.passkey_user_handle(&keyless.id).await.unwrap(), None);
    let handle = db
        .ensure_passkey_user_handle(&keyless.id, "aa11")
        .await
        .unwrap();
    assert_eq!(handle, "aa11");
    assert_eq!(
        db.ensure_passkey_user_handle(&keyless.id, "bb22")
            .await
            .unwrap(),
        "aa11",
        "an account keeps its first handle"
    );
    assert_eq!(
        db.user_for_passkey_handle("aa11").await.unwrap().as_deref(),
        Some(keyless.id.as_str())
    );

    fn key<'a>(user_id: &'a str, credential_id: &'a str) -> NewPasskey<'a> {
        NewPasskey {
            user_id,
            credential_id,
            public_key: "pk",
            sign_state: "s0",
            transports: 3,
            name: "Phone",
        }
    }
    let keyless_id = keyless.id.as_str();
    let with_password_id = with_password.id.as_str();
    let first = db.insert_passkey(key(keyless_id, "c1")).await.unwrap();
    let second = db.insert_passkey(key(keyless_id, "c2")).await.unwrap();
    assert!(matches!(
        db.insert_passkey(key(with_password_id, "c1")).await,
        Err(DbError::Conflict)
    ));
    let only = db
        .insert_passkey(key(with_password_id, "c3"))
        .await
        .unwrap();
    assert_eq!(db.passkeys_of(keyless_id).await.unwrap().len(), 2);
    let found = db.passkey_by_credential("c2").await.unwrap().unwrap();
    assert_eq!(found.id, second.id);
    assert_eq!(found.transports, 3);
    assert_eq!(found.last_used_at_ms, None);

    assert!(
        db.record_passkey_use(&first.id, "s0", "s1", 42)
            .await
            .unwrap()
    );
    assert!(
        !db.record_passkey_use(&first.id, "s0", "s9", 43)
            .await
            .unwrap(),
        "a write over a state that's gone doesn't count"
    );
    let used = db.passkey_by_credential("c1").await.unwrap().unwrap();
    assert_eq!(
        (used.sign_state.as_str(), used.last_used_at_ms),
        ("s1", Some(42))
    );

    // No password: one passkey must stay. With a password, the last passkey may go.
    assert_eq!(
        db.remove_passkey_keeping_a_sign_in(with_password_id, &first.id)
            .await
            .unwrap(),
        PasskeyRemoval::NotFound,
        "only the account's own"
    );
    assert_eq!(
        db.remove_passkey_keeping_a_sign_in(keyless_id, &first.id)
            .await
            .unwrap(),
        PasskeyRemoval::Removed
    );
    assert_eq!(
        db.remove_passkey_keeping_a_sign_in(keyless_id, &second.id)
            .await
            .unwrap(),
        PasskeyRemoval::LastSignInMethod
    );
    assert_eq!(db.passkeys_of(keyless_id).await.unwrap().len(), 1);
    assert_eq!(
        db.remove_passkey_keeping_a_sign_in(with_password_id, &only.id)
            .await
            .unwrap(),
        PasskeyRemoval::Removed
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
