//! Runs one suite of migrations and queries on SQLite always, and on Postgres when
//! `MP_TEST_POSTGRES_URL` is set. CI sets it. The Postgres test wipes the `public` schema, so it
//! refuses any database whose name doesn't contain `test`.

use mp_db::{
    CandidateSearch, ContentFilter, ContentRating, Db, DbError, FieldSource, FileMatch, FileRating,
    FixAction, FixMatch, FixMatchError, FolderRemoval, HandSet, HistoryChoice, ItemEdit, ItemFacts,
    ItemField, ItemOutcome, LanRequest, LibraryFilter, MatchTarget, NewDeviceCode, NewFolder,
    NewJob, NewLibrary, NewPasskey, NewProfile, NewStream, NewUser, PasskeyRemoval, ProbedFile,
    SearchKind, SearchQuery, Sourced, WatchState, now_ms,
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
    dated_episodes_and_shared_files(db).await;
    library_management(db).await;
    names_alone_dont_join_films_named_apart(db).await;
    ids_part_films_of_one_title(db).await;
    fixed_by_hand(db).await;
    pairing_queue(db).await;
    one_ceiling_rule(db).await;
    scoped_tokens(db).await;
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
        air_date: None,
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
        also: Vec::new(),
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
        also: Vec::new(),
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
const DAILY_PROFILE: i64 = 78;

async fn set_daily_watch(db: &Db, item_id: &str, state: WatchState) {
    let mut write = db.sync_write(DAILY_PROFILE).await.unwrap();
    write.put_watch_state(item_id, &state).await.unwrap();
    write.commit().await.unwrap();
}

/// An episode of The Ledger, a daily show, as match version `m2` stored it: season = year,
/// episode = month x 100 + day.
fn ledger_m2(year: i64, month: i64, day: i64) -> MatchTarget {
    let show = facts("The Ledger", FieldSource::Filename, &["t:the ledger:"]);
    let mut season = facts(
        &format!("Season {year}"),
        FieldSource::Filename,
        &[&format!("s:{year}")],
    );
    season.sort_title = Some(Sourced::new(format!("{year:05}"), FieldSource::Filename));
    season.season_number = Some(year);
    let number = month * 100 + day;
    let date = format!("{year:04}-{month:02}-{day:02}");
    let mut episode = facts(&date, FieldSource::Filename, &[&format!("e:{number}")]);
    episode.sort_title = Some(Sourced::new(format!("{number:05}"), FieldSource::Filename));
    episode.season_number = Some(year);
    episode.episode_number = Some(number);
    MatchTarget::Episode {
        show,
        season,
        episode,
        also: Vec::new(),
    }
}

/// The same episode as match version `m3` reads it: an air date, no numbers, a year group.
fn ledger_m3(date: &str) -> MatchTarget {
    let show = facts("The Ledger", FieldSource::Filename, &["t:the ledger:"]);
    let year = &date[..4];
    let mut season = facts(year, FieldSource::Filename, &[&format!("y:{year}")]);
    season.sort_title = Some(Sourced::new(year.to_string(), FieldSource::Filename));
    let mut episode = facts(date, FieldSource::Filename, &[&format!("d:{date}")]);
    episode.sort_title = Some(Sourced::new(date.to_string(), FieldSource::Filename));
    episode.air_date = Some(date.to_string());
    MatchTarget::Episode {
        show,
        season,
        episode,
        also: Vec::new(),
    }
}

/// An episode of Harbour, season 1, and the episodes after it in the same file.
fn harbour(first: i64, more: &[i64]) -> MatchTarget {
    let show = facts("Harbour", FieldSource::Filename, &["t:harbour:"]);
    let mut season = facts("Season 1", FieldSource::Filename, &["s:1"]);
    season.season_number = Some(1);
    let episode_of = |n: i64| {
        let mut e = facts(
            &format!("Episode {n}"),
            FieldSource::Filename,
            &[&format!("e:{n}")],
        );
        e.season_number = Some(1);
        e.episode_number = Some(n);
        e
    };
    MatchTarget::Episode {
        show,
        season,
        episode: episode_of(first),
        also: more.iter().map(|n| episode_of(*n)).collect(),
    }
}

/// Daily shows by air date and files holding several episodes (SRV-050, match version `m3`):
/// moving `m2`'s made-up numbers over without losing watch history or locks, next up in air date
/// order, and the watched rule for a shared file.
async fn dated_episodes_and_shared_files(db: &Db) {
    let lib = db
        .create_library(NewLibrary {
            name: "Daily".into(),
            content_type: "shows".into(),
            folders: vec![NewFolder {
                path: "/daily".into(),
                detected_content_type: "shows".into(),
                detected_confidence_pct: 90,
                is_mixed: false,
            }],
        })
        .await
        .unwrap();
    let folder = db.library_folders(&lib.id).await.unwrap()[0].id.clone();
    let (l, f) = (lib.id.as_str(), folder.as_str());
    let all = ContentFilter::from(LibraryFilter::All);

    // Two episodes stored the old way, one with a locked title and both with watch history.
    let first = add(
        db,
        l,
        f,
        "Ledger/The Ledger 2024-03-15.mkv",
        ledger_m2(2024, 3, 15),
    )
    .await;
    let second = add(
        db,
        l,
        f,
        "Ledger/The.Ledger.2024.03.16.mkv",
        ledger_m2(2024, 3, 16),
    )
    .await;
    let season = db.item(&first).await.unwrap().unwrap().parent_id.unwrap();
    assert_eq!(
        db.item(&season).await.unwrap().unwrap().season_number,
        Some(2024)
    );
    assert!(
        db.lock_item_field(&first, &ItemEdit::Title("Opening night".into()))
            .await
            .unwrap()
    );
    set_daily_watch(db, &first, watch(0, true, false, 1_000)).await;
    set_daily_watch(db, &second, watch(700, false, true, 1_100)).await;
    // A season 2024 an NFO gave, whose name holds no date, isn't a made-up number.
    let mut real = harbour(316, &[]);
    if let MatchTarget::Episode {
        season, episode, ..
    } = &mut real
    {
        season.keys = vec!["s:2024".into()];
        season.season_number = Some(2024);
        episode.season_number = Some(2024);
    }
    let real = add(db, l, f, "Harbour/Harbour S2024E316.mkv", real).await;

    // The server starts: the old rows move over, and only once.
    assert_eq!(db.move_dated_episodes_to_air_dates().await.unwrap(), 2);
    assert_eq!(db.move_dated_episodes_to_air_dates().await.unwrap(), 0);
    db.migrate().await.unwrap();
    let moved = db.item(&first).await.unwrap().unwrap();
    assert_eq!(
        (
            moved.season_number,
            moved.episode_number,
            moved.air_date.as_deref(),
            moved.sort_title.as_str(),
            moved.title.as_str()
        ),
        (
            None,
            None,
            Some("2024-03-15"),
            "2024-03-15",
            "Opening night"
        ),
        "same item, the date in place of the numbers, the lock kept"
    );
    let group = db.item(&season).await.unwrap().unwrap();
    assert_eq!(
        (
            group.title.as_str(),
            group.sort_title.as_str(),
            group.season_number
        ),
        ("2024", "2024", None)
    );
    let untouched = db.item(&real).await.unwrap().unwrap();
    assert_eq!(
        (
            untouched.season_number,
            untouched.episode_number,
            untouched.air_date
        ),
        (Some(2024), Some(316), None)
    );
    assert_eq!(
        db.watch_state(DAILY_PROFILE, &first)
            .await
            .unwrap()
            .unwrap()
            .is_watched,
        1,
        "watch history stays with the item"
    );

    // The next scan reads them the new way. New files, even ones matched before the old ones are
    // read again, join the same year group; the old ones keep their items and the lock holds.
    // Added out of date order, so their IDs don't sort the way their dates do.
    let later = add(
        db,
        l,
        f,
        "Ledger/The Ledger 2024-03-20.mkv",
        ledger_m3("2024-03-20"),
    )
    .await;
    let sooner = add(
        db,
        l,
        f,
        "Ledger/The Ledger 2024-03-17.mkv",
        ledger_m3("2024-03-17"),
    )
    .await;
    for id in [&later, &sooner] {
        assert_eq!(
            db.item(id).await.unwrap().unwrap().parent_id.unwrap(),
            season
        );
    }
    let copy = add(
        db,
        l,
        f,
        "Ledger/HD/The Ledger 2024-03-15.mkv",
        ledger_m3("2024-03-15"),
    )
    .await;
    assert_eq!(copy, first, "a second version joins the moved episode");
    let file_of =
        |item: String| async move { db.item_files(&item, 1).await.unwrap()[0].id.clone() };
    let first_file = file_of(first.clone()).await;
    let again = db
        .apply_file_match(&file_match(&first_file, l, ledger_m3("2024-03-15")))
        .await
        .unwrap();
    assert_eq!(again, first);
    assert_eq!(
        db.item(&first).await.unwrap().unwrap().title,
        "Opening night"
    );
    let seasons = db
        .items_page(l, group.parent_id.as_deref(), None, 10)
        .await
        .unwrap();
    assert_eq!(seasons.len(), 1, "one year group, not a second 2024");

    // Next up goes by air date. The second is in progress, so it's in continue watching instead.
    assert!(db.next_up(DAILY_PROFILE, all, 20).await.unwrap().is_empty());
    set_daily_watch(db, &second, watch(0, true, false, 1_200)).await;
    assert_eq!(
        titles(&db.next_up(DAILY_PROFILE, all, 20).await.unwrap()),
        ["2024-03-17"]
    );
    set_daily_watch(db, &sooner, watch(0, true, false, 1_300)).await;
    assert_eq!(
        titles(&db.next_up(DAILY_PROFILE, all, 20).await.unwrap()),
        ["2024-03-20"]
    );
    // Sorting a year's episodes by sort title sorts them by air date.
    let mut episodes = db.items_page(l, Some(&season), None, 10).await.unwrap();
    episodes.sort_by(|a, b| a.sort_title.cmp(&b.sort_title));
    assert_eq!(
        episodes
            .iter()
            .map(|e| e.air_date.as_deref().unwrap())
            .collect::<Vec<_>>(),
        ["2024-03-15", "2024-03-16", "2024-03-17", "2024-03-20"]
    );

    // A file holding episodes 3 and 4: two items, one file, playback starting at 3.
    // Match version `m2` stored only the first; read again, the file keeps that item and its
    // history, and gains the second.
    add(db, l, f, "Harbour/Harbour S01E02.mkv", harbour(2, &[])).await;
    let three = add(db, l, f, "Harbour/Harbour S01E03E04.mkv", harbour(3, &[])).await;
    set_daily_watch(db, &three, watch(300, false, true, 1_500)).await;
    let shared_file = db.item_files(&three, 1).await.unwrap()[0].id.clone();
    let touched = db
        .apply_file_match_items(&file_match(&shared_file, l, harbour(3, &[4])))
        .await
        .unwrap();
    assert_eq!(touched[0].id, three, "the file keeps its item");
    assert_eq!(
        touched.iter().filter(|t| t.created).count(),
        1,
        "only episode 4 is new: {touched:?}"
    );
    assert_eq!(
        db.watch_state(DAILY_PROFILE, &three)
            .await
            .unwrap()
            .unwrap()
            .position_secs,
        300
    );
    let five = add(db, l, f, "Harbour/Harbour S01E05.mkv", harbour(5, &[])).await;
    let harbour_season = db.item(&three).await.unwrap().unwrap().parent_id.unwrap();
    let in_season = db
        .items_page(l, Some(&harbour_season), None, 10)
        .await
        .unwrap();
    let four = in_season
        .iter()
        .find(|e| e.episode_number == Some(4))
        .expect("episode 4 has an item")
        .clone();
    for e in [db.item(&three).await.unwrap().unwrap(), four.clone()] {
        assert_eq!(
            (e.file_episode_first, e.file_episode_last),
            (Some(3), Some(4)),
            "episode {:?}",
            e.episode_number
        );
    }
    let shared = db.item_files(&three, 10).await.unwrap();
    assert_eq!(
        db.item_files(&four.id, 10).await.unwrap()[0].id,
        shared[0].id
    );
    assert_eq!(shared[0].item_id.as_deref(), Some(three.as_str()));
    assert!(
        db.streams_for_item(&four.id).await.unwrap().is_empty(),
        "no tracks stored, but the query runs"
    );
    let two_id = in_season
        .iter()
        .find(|e| e.episode_number == Some(2))
        .unwrap()
        .id
        .clone();
    assert_eq!(
        (
            db.item(&two_id).await.unwrap().unwrap().file_episode_first,
            db.item(&five).await.unwrap().unwrap().file_episode_first
        ),
        (None, None),
        "a file of its own has no marker"
    );

    // The watched rule: the file finishing, played as episode 3 to 90% of its length, finishes
    // episode 4 too. Next up skips to 5, and 4's own progress leaves continue watching.
    set_daily_watch(db, &two_id, watch(0, true, false, 2_000)).await;
    set_daily_watch(db, &four.id, watch(900, false, true, 2_100)).await;
    let continuing = db.continue_watching(DAILY_PROFILE, all, 20).await.unwrap();
    assert!(continuing.iter().any(|r| r.item.id == four.id));
    set_daily_watch(db, &three, watch(5_500, false, true, 2_200)).await;
    let up = db.next_up(DAILY_PROFILE, all, 20).await.unwrap();
    assert!(up.iter().any(|r| r.id == five), "{:?}", titles(&up));
    assert!(up.iter().all(|r| r.id != four.id), "{:?}", titles(&up));
    let continuing = db.continue_watching(DAILY_PROFILE, all, 20).await.unwrap();
    assert!(
        continuing
            .iter()
            .all(|r| r.item.id != four.id && r.item.id != three),
        "finished with its file"
    );
    // The other way round: episode 2 rewatched since, so next up would go back to 3, but 3 and 4
    // share a file that's finished, so it's 5 still.
    set_daily_watch(db, &two_id, watch(0, true, false, 2_300)).await;
    let up = db.next_up(DAILY_PROFILE, all, 20).await.unwrap();
    assert!(up.iter().any(|r| r.id == five), "{:?}", titles(&up));

    // Read again as one episode, the file lets go of episode 4 and both markers clear.
    db.apply_file_match(&file_match(&shared_file, l, harbour(3, &[])))
        .await
        .unwrap();
    assert!(db.item_files(&four.id, 10).await.unwrap().is_empty());
    for id in [&three, &four.id] {
        let e = db.item(id).await.unwrap().unwrap();
        assert_eq!((e.file_episode_first, e.file_episode_last), (None, None));
    }
}

fn new_folder(path: &str) -> NewFolder {
    NewFolder {
        path: path.into(),
        detected_content_type: "movies".into(),
        detected_confidence_pct: 90,
        is_mixed: false,
    }
}

/// Stores a fingerprinted file in a folder and matches it. Returns the file and its item.
async fn add_printed(
    db: &Db,
    library_id: &str,
    folder_id: &str,
    path: &str,
    print: &str,
    target: MatchTarget,
) -> (String, String) {
    let file = db
        .upsert_probed_file(ProbedFile {
            library_id: library_id.into(),
            folder_id: folder_id.into(),
            relative_path: path.into(),
            size_bytes: 77,
            modified_at_ms: 1,
            scan_id: "m1".into(),
            probed_at_ms: 1,
            probe_error_code: None,
            fingerprint: Some(print.into()),
            embedded_tags_json: None,
            container: None,
            duration_ms: Some(6_000_000),
            bit_rate_kbps: None,
            streams: Vec::new(),
        })
        .await
        .unwrap();
    let item = db
        .apply_file_match(&file_match(&file, library_id, target))
        .await
        .unwrap();
    (file, item)
}

const MANAGE_PROFILE: i64 = 79;

/// Managing libraries (SRV-040): rename, a new type, folders added, taken out and brought back,
/// deleting, and watch history coming back with the same files.
async fn library_management(db: &Db) {
    let lib = db
        .create_library(NewLibrary {
            name: "Manage".into(),
            content_type: "unknown".into(),
            folders: vec![new_folder("/manage/a"), new_folder("/manage/b")],
        })
        .await
        .unwrap();
    let l = lib.id.as_str();
    let folders = db.library_folders(l).await.unwrap();
    // IDs made in the same millisecond don't sort in the order they were made, so go by path.
    let by_path = |path: &str| folders.iter().find(|f| f.path == path).unwrap().id.clone();
    let (a, b) = (by_path("/manage/a"), by_path("/manage/b"));
    let (_, hill) = add_printed(
        db,
        l,
        &a,
        "Quiet Hill.mkv",
        "fp1:hill",
        film("Hill Film", Some(7)),
    )
    .await;
    let (_, other) = add_printed(db, l, &b, "Owl.mkv", "fp1:owl", film("Owl Film", Some(7))).await;
    let mut write = db.sync_write(MANAGE_PROFILE).await.unwrap();
    write
        .put_watch_state(&hill, &watch(900, false, true, 5_000))
        .await
        .unwrap();
    write.commit().await.unwrap();

    // Counts and the last scan.
    assert_eq!(
        db.library_item_counts(l, l).await.unwrap(),
        [(l.to_string(), 2)]
    );
    assert!(db.last_scan(l).await.unwrap().is_none());
    let first = db
        .insert_job(NewJob {
            kind: "library.scan".into(),
            priority: 50,
            payload_json: "{}".into(),
            max_attempts: 1,
            dedup_key: Some(format!("scan:{l}")),
        })
        .await
        .unwrap();
    assert_eq!(db.last_scan(l).await.unwrap().unwrap().id, first.id);

    // Rename, and a new type marks every file to be matched again.
    assert!(db.rename_library(l, "Managed").await.unwrap());
    assert!(!db.rename_library("lib_none", "x").await.unwrap());
    assert!(db.change_library_type(l, "movies").await.unwrap());
    let row = db.library(l).await.unwrap().unwrap();
    assert_eq!(
        (row.name.as_str(), row.content_type.as_str()),
        ("Managed", "movies")
    );
    let state = db.file_state(&a, "Quiet Hill.mkv").await.unwrap().unwrap();
    assert_eq!(
        state.match_signature, None,
        "matched again by the next scan"
    );

    // A file the new type reads as another kind leaves its old item, which goes once empty.
    let owl_file = db.item_files(&other, 1).await.unwrap()[0].id.clone();
    let as_episode = harbour(9, &[]);
    let episode = db
        .apply_file_match(&file_match(&owl_file, l, as_episode))
        .await
        .unwrap();
    assert_ne!(episode, other);
    assert!(
        db.item(&other).await.unwrap().is_none(),
        "the empty hill went"
    );
    // And when that episode leaves too, its empty season and show go with it.
    db.apply_file_match(&file_match(&owl_file, l, film("Owl Film", Some(7))))
        .await
        .unwrap();
    assert!(db.item(&episode).await.unwrap().is_none());
    assert_eq!(
        db.library_item_counts(l, l).await.unwrap()[0].1,
        2,
        "two films"
    );

    // Taking a folder out flags its files missing; the items stay.
    assert_eq!(
        db.remove_library_folder(l, "fld_none").await.unwrap(),
        FolderRemoval::NotFound
    );
    assert_eq!(
        db.remove_library_folder(l, &a).await.unwrap(),
        FolderRemoval::Removed {
            items: vec![hill.clone()]
        }
    );
    assert_eq!(
        db.remove_library_folder(l, &a).await.unwrap(),
        FolderRemoval::NotFound,
        "already out"
    );
    assert_eq!(
        db.remove_library_folder(l, &b).await.unwrap(),
        FolderRemoval::LastFolder
    );
    assert_eq!(db.library_folders(l).await.unwrap().len(), 1);
    let gone = &db.item_files(&hill, 1).await.unwrap()[0];
    assert!(gone.missing_since_ms.is_some());
    assert!(db.item(&hill).await.unwrap().is_some());
    assert!(
        db.folders_in_use()
            .await
            .unwrap()
            .iter()
            .all(|(path, _)| path != "/manage/a")
    );
    // A file found elsewhere with its fingerprint counts as moved, its old folder being out.
    let moves = db.move_candidates(l, "fp1:hill", 77, 5).await.unwrap();
    assert_eq!(moves.len(), 1);
    assert_ne!(moves[0].folder_removed_at_ms, 0);

    // Adding it back brings back the same folder; adding a path in use is refused.
    let (back, revived) = db
        .add_library_folder(l, &new_folder("/manage/a"))
        .await
        .unwrap();
    assert!(revived);
    assert_eq!(back.id, a);
    assert!(matches!(
        db.add_library_folder(l, &new_folder("/manage/b")).await,
        Err(DbError::Conflict)
    ));
    let (c, revived) = db
        .add_library_folder(l, &new_folder("/manage/c"))
        .await
        .unwrap();
    assert!(!revived);
    assert_eq!(db.library_folders(l).await.unwrap().len(), 3);
    assert_eq!(c.library_id, l);

    // Another library taking a folder this one took out clears it from here first.
    assert!(matches!(
        db.remove_library_folder(l, &a).await.unwrap(),
        FolderRemoval::Removed { .. }
    ));
    let other_lib = db
        .create_library(NewLibrary {
            name: "Other".into(),
            content_type: "movies".into(),
            folders: vec![new_folder("/manage/other")],
        })
        .await
        .unwrap();
    let (moved_folder, revived) = db
        .add_library_folder(&other_lib.id, &new_folder("/manage/a"))
        .await
        .unwrap();
    assert!(!revived);
    assert_ne!(moved_folder.id, a);
    assert!(
        db.item(&hill).await.unwrap().is_none(),
        "the hill lost its only file"
    );
    // Found there again, the hill comes back under its old ID, history and all.
    let (_, again) = add_printed(
        db,
        &other_lib.id,
        &moved_folder.id,
        "Quiet Hill.mkv",
        "fp1:hill",
        film("Hill Film", Some(7)),
    )
    .await;
    assert_eq!(
        again, hill,
        "the old ID, so the watch history is its own again"
    );
    let all = ContentFilter::from(LibraryFilter::All);
    let rail = db.continue_watching(MANAGE_PROFILE, all, 20).await.unwrap();
    assert_eq!(rail.len(), 1);
    assert_eq!(rail[0].item.id, hill);

    // Deleting a library: everything of it goes but the history, which comes back with its files.
    let profile = db
        .create_user(
            mp_db::NewUser {
                username: "manage-viewer".into(),
                display_name: "Viewer".into(),
                role: "member".into(),
                password_hash: None,
                parent_user_id: None,
            },
            mp_db::NewProfile {
                name: "Viewer".into(),
                ..Default::default()
            },
            None,
        )
        .await
        .unwrap()
        .profile;
    // A profile's settings document (SRV-294): none until saved, then the text as written.
    assert_eq!(db.profile_settings(&profile.id).await.unwrap(), None);
    assert_eq!(db.profile_settings("prf_none").await.unwrap(), None);
    let doc = r#"{"version":1,"later":{"kept":true}}"#;
    db.set_profile_settings(&profile.id, doc).await.unwrap();
    assert_eq!(
        db.profile_settings(&profile.id).await.unwrap().as_deref(),
        Some(doc)
    );
    db.set_library_access(&profile.id, false, std::slice::from_ref(&other_lib.id))
        .await
        .unwrap();
    db.insert_job(NewJob {
        kind: "library.scan".into(),
        priority: 50,
        payload_json: "{}".into(),
        max_attempts: 1,
        dedup_key: Some(format!("scan:{}", other_lib.id)),
    })
    .await
    .unwrap();
    let deleted = db.delete_library(&other_lib.id).await.unwrap().unwrap();
    assert_eq!(deleted.granted_profiles, std::slice::from_ref(&profile.id));
    assert_eq!(deleted.retired_files, 1);
    assert!(db.delete_library(&other_lib.id).await.unwrap().is_none());
    assert!(db.library(&other_lib.id).await.unwrap().is_none());
    assert!(db.item(&hill).await.unwrap().is_none());
    assert!(
        db.last_scan(&other_lib.id).await.unwrap().is_none(),
        "queued scan dropped"
    );
    assert!(db.library_access(&profile.id).await.unwrap().is_empty());
    assert_eq!(
        db.watch_state(MANAGE_PROFILE, &hill)
            .await
            .unwrap()
            .unwrap()
            .position_secs,
        900,
        "watch history is never deleted with a library"
    );
    assert!(
        db.continue_watching(MANAGE_PROFILE, all, 20)
            .await
            .unwrap()
            .is_empty(),
        "nothing to show it with meanwhile"
    );
    // A new library with the same file: the same ID, and Continue watching has it again. A file
    // with another fingerprint is new.
    let (_, back_again) = add_printed(
        db,
        l,
        &c.id,
        "Quiet Hill (copy).mkv",
        "fp1:hill",
        film("Hill Film", Some(7)),
    )
    .await;
    assert_eq!(back_again, hill);
    assert_eq!(
        db.continue_watching(MANAGE_PROFILE, all, 20).await.unwrap()[0]
            .item
            .id,
        hill
    );
    let (_, fresh) = add_printed(
        db,
        l,
        &c.id,
        "Another.mkv",
        "fp1:another",
        film("Another Film", Some(7)),
    )
    .await;
    assert_ne!(fresh, hill);
    // An ID comes back once only: a second copy joins by its keys instead.
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM retired_files WHERE item_id = $1")
        .bind(hill.as_str())
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert_eq!(count, 0);
}

/// A film read from an NFO file, whose name alone reads as `name`.
fn nfo_film(title: &str, year: i64, name: &str) -> MatchTarget {
    let mut f = facts(
        title,
        FieldSource::Nfo,
        &[&format!("t:{}:{year}", title.to_lowercase()), name],
    );
    f.year = Some(Sourced::new(year, FieldSource::Nfo));
    MatchTarget::Movie(f)
}

/// The name's own title key joins two files only when nothing stronger named them apart (found
/// with `clip.mkv` and `clip.nfo` in two folders of one library, SRV-040). A version found by its
/// name alone still joins an item an NFO named, in either order.
async fn names_alone_dont_join_films_named_apart(db: &Db) {
    let lib = db
        .create_library(NewLibrary {
            name: "Same names".into(),
            content_type: "movies".into(),
            folders: vec![new_folder("/same/a"), new_folder("/same/b")],
        })
        .await
        .unwrap();
    let l = lib.id.as_str();
    let folders = db.library_folders(l).await.unwrap();
    let by_path = |path: &str| folders.iter().find(|f| f.path == path).unwrap().id.clone();
    let (a, b) = (by_path("/same/a"), by_path("/same/b"));

    // Two NFO files naming two films, both files called clip.mkv: two films.
    let (_, one) = add_printed(
        db,
        l,
        &a,
        "clip.mkv",
        "fp1:clip",
        nfo_film("Shelf One", 2003, "t:clip:"),
    )
    .await;
    let (_, two) = add_printed(
        db,
        l,
        &b,
        "clip.mkv",
        "fp1:clip",
        nfo_film("Shelf Two", 2003, "t:clip:"),
    )
    .await;
    assert_ne!(one, two);
    assert_eq!(db.item(&one).await.unwrap().unwrap().title, "Shelf One");
    assert_eq!(db.item(&two).await.unwrap().unwrap().title, "Shelf Two");
    // The same title, a different year in the NFO: two films too.
    let (_, later) = add_printed(
        db,
        l,
        &a,
        "sub/clip.mkv",
        "fp1:c3",
        nfo_film("Shelf One", 2010, "t:clip:"),
    )
    .await;
    assert!(![one.as_str(), two.as_str()].contains(&later.as_str()));

    // A name alone, first, then a file whose NFO renames it: one film, in that order...
    let (_, plain) = add_printed(
        db,
        l,
        &a,
        "Owl Night (2004).mkv",
        "fp1:owl",
        MatchTarget::Movie(facts(
            "Owl Night",
            FieldSource::Filename,
            &["t:owl night:2004"],
        )),
    )
    .await;
    let (_, named) = add_printed(
        db,
        l,
        &b,
        "Owl Night (2004).mkv",
        "fp1:owl2",
        nfo_film("The Owl Night", 2004, "t:owl night:2004"),
    )
    .await;
    assert_eq!(named, plain, "a version joins the item its name finds");
    assert_eq!(
        db.item(&plain).await.unwrap().unwrap().title,
        "The Owl Night"
    );
    // ... and the other: a third version, by its name alone, joins the item the NFO renamed.
    let (_, third) = add_printed(
        db,
        l,
        &b,
        "extra/Owl Night (2004).mkv",
        "fp1:owl3",
        MatchTarget::Movie(facts(
            "Owl Night",
            FieldSource::Filename,
            &["t:owl night:2004"],
        )),
    )
    .await;
    assert_eq!(third, plain);

    // A title a person set counts as more than a name, too.
    let (_, kept) = add_printed(
        db,
        l,
        &a,
        "glass.mkv",
        "fp1:glass",
        MatchTarget::Movie(facts("glass", FieldSource::Filename, &["t:glass:"])),
    )
    .await;
    assert!(
        db.lock_item_field(&kept, &ItemEdit::Title("Glasswater".into()))
            .await
            .unwrap()
    );
    let (_, other) = add_printed(
        db,
        l,
        &b,
        "glass.mkv",
        "fp1:glass2",
        nfo_film("Mirror Lake", 1987, "t:glass:"),
    )
    .await;
    assert_ne!(other, kept);
}

/// "Harbor Light" (2001) from an NFO file, with these IDs, read from a name of the same title.
fn harbor(ids: &[(&str, &str)]) -> MatchTarget {
    let mut keys: Vec<String> = ids.iter().map(|(p, v)| format!("id:{p}:{v}")).collect();
    keys.push("t:harbor light:2001".into());
    let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
    let mut f = facts("Harbor Light", FieldSource::Nfo, &keys);
    f.year = Some(Sourced::new(2001, FieldSource::Nfo));
    f.external_ids = ids
        .iter()
        .map(|(p, v)| (p.to_string(), v.to_string()))
        .collect();
    MatchTarget::Movie(f)
}

/// Two films can share a title and a year. A file whose ID differs from an item's, in the same
/// catalogue, never joins it; the same ID, or no ID on either side, still does (SRV-050).
async fn ids_part_films_of_one_title(db: &Db) {
    let lib = db
        .create_library(NewLibrary {
            name: "Remakes".into(),
            content_type: "movies".into(),
            folders: vec![new_folder("/remakes")],
        })
        .await
        .unwrap();
    let l = lib.id.as_str();
    let f = db.library_folders(l).await.unwrap().remove(0).id;
    let path = |n: &str| format!("Harbor Light (2001) {n}.mkv");

    let (_, one) = add_printed(db, l, &f, &path("1"), "fp:h1", harbor(&[("tmdb", "1")])).await;
    let (_, two) = add_printed(db, l, &f, &path("2"), "fp:h2", harbor(&[("tmdb", "2")])).await;
    assert_ne!(one, two, "two TMDB IDs, two films");
    let (_, imdb) = add_printed(
        db,
        l,
        &f,
        &path("3"),
        "fp:h3",
        harbor(&[("tmdb", "1"), ("imdb", "tt3")]),
    )
    .await;
    assert_eq!(imdb, one, "the same TMDB ID joins, and adds its IMDb ID");
    let (_, other_imdb) =
        add_printed(db, l, &f, &path("4"), "fp:h4", harbor(&[("imdb", "tt4")])).await;
    assert!(
        ![one.as_str(), two.as_str()].contains(&other_imdb.as_str()),
        "an IMDb ID that differs from the first film's parts it, and the title finds no other"
    );
    let (_, bare) = add_printed(db, l, &f, &path("5"), "fp:h5", harbor(&[])).await;
    assert_eq!(
        bare, one,
        "a file with no ID joins whichever film the title finds"
    );
    let ids = db.item_external_ids(&one).await.unwrap();
    let ids: Vec<_> = ids
        .iter()
        .map(|i| (i.provider.as_str(), i.value.as_str()))
        .collect();
    assert_eq!(ids, [("imdb", "tt3"), ("tmdb", "1")]);
    let ids = db.item_external_ids(&two).await.unwrap();
    assert_eq!(ids.len(), 1);
    assert_eq!(
        (ids[0].provider.as_str(), ids[0].value.as_str()),
        ("tmdb", "2")
    );
}

/// Fix match by hand (SRV-055), its SQL on both databases: a preview that changes nothing, a split
/// with each history choice, a move that empties and removes an item, the refusal that keeps
/// history from being hidden, locked IDs a scan's match can't change, and candidates.
async fn fixed_by_hand(db: &Db) {
    let lib = db
        .create_library(NewLibrary {
            name: "Fixes".into(),
            content_type: "movies".into(),
            folders: vec![new_folder("/fixes")],
        })
        .await
        .unwrap();
    let l = lib.id.as_str();
    let f = db.library_folders(l).await.unwrap().remove(0).id;
    let path = |n: &str| format!("Harbor Light (2001) {n}.mkv");
    let (a, film) = add_printed(db, l, &f, &path("a"), "fp:fa", harbor(&[])).await;
    let (b, same) = add_printed(db, l, &f, &path("b"), "fp:fb", harbor(&[])).await;
    let (c, also) = add_printed(db, l, &f, &path("c"), "fp:fc", harbor(&[])).await;
    assert_eq!(
        (same.as_str(), also.as_str()),
        (film.as_str(), film.as_str())
    );
    let mut log = db.sync_write(MANAGE_PROFILE + 1).await.unwrap();
    log.put_watch_state(
        &film,
        &WatchState {
            position_secs: 300,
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
    let split = |files: &[&str], history| FixMatch {
        action: FixAction::Split {
            file_ids: files.iter().map(|f| f.to_string()).collect(),
            history,
        },
        set: HandSet {
            title: Some("Harbor Night".into()),
            year: Some(2003),
            external_ids: vec![("tmdb".into(), "77".into())],
        },
    };

    let preview = db
        .fix_match(&film, &split(&[&c], HistoryChoice::Stays), false)
        .await
        .unwrap();
    assert_eq!(preview.items[1].outcome, ItemOutcome::Created);
    assert_eq!(
        db.item_files(&film, 10).await.unwrap().len(),
        3,
        "rolled back"
    );
    assert_eq!(db.library_item_count(l).await.unwrap(), 1);

    let done = db
        .fix_match(&film, &split(&[&c], HistoryChoice::Stays), true)
        .await
        .unwrap();
    let night = done.items[1].id.clone();
    let row = db.item(&night).await.unwrap().unwrap();
    assert_eq!((row.title.as_str(), row.year), ("Harbor Night", Some(2003)));
    assert_eq!(row.match_source, "manual");
    let kept = done.items[0].after.as_ref().unwrap();
    assert_eq!(kept.file_ids.len(), 2);
    assert_eq!(kept.watch_history_profiles, 1);
    let state_of = |file: &str| {
        let file = file.to_owned();
        async move {
            sqlx::query_scalar::<_, Option<String>>(
                "SELECT match_signature FROM media_files WHERE id = $1",
            )
            .bind(file)
            .fetch_one(db.pool())
            .await
            .unwrap()
        }
    };
    assert_eq!(state_of(&a).await, None, "read again by the next scan");

    // A scan's match can't change the locked ID; a file it joins keeps the item it has.
    let mut wrong = match harbor(&[("tmdb", "99")]) {
        MatchTarget::Movie(f) => f,
        _ => unreachable!(),
    };
    wrong.title = Sourced::new("Harbor Light".into(), FieldSource::Nfo);
    db.apply_file_match(&file_match(&c, l, MatchTarget::Movie(wrong)))
        .await
        .unwrap();
    let ids = db.item_external_ids(&night).await.unwrap();
    assert_eq!(
        ids.iter()
            .map(|i| (i.provider.as_str(), i.value.as_str(), i.is_locked))
            .collect::<Vec<_>>(),
        [("tmdb", "77", 1)]
    );
    let row = db.item(&night).await.unwrap().unwrap();
    assert_eq!(row.title, "Harbor Night", "locked");

    // The other choice: the split file keeps the ID, and the history with it.
    let moves = db
        .fix_match(&film, &split(&[&b], HistoryChoice::Moves), true)
        .await
        .unwrap();
    let other = moves.items[1].id.clone();
    assert_eq!(db.item_files(&film, 10).await.unwrap()[0].id, b);
    assert_eq!(db.item_files(&other, 10).await.unwrap()[0].id, a);

    // A move that would hide the history is refused; one that empties an item with none removes it.
    let to_night = |file: &str| FixMatch {
        action: FixAction::Move {
            file_ids: vec![file.to_owned()],
            target_id: night.clone(),
        },
        set: HandSet::default(),
    };
    assert!(matches!(
        db.fix_match(&film, &to_night(&b), true).await,
        Err(FixMatchError::HistoryWouldBeHidden { profiles: 1 })
    ));
    let moved = db.fix_match(&other, &to_night(&a), true).await.unwrap();
    assert_eq!(moved.items[0].outcome, ItemOutcome::Removed);
    assert!(db.item(&other).await.unwrap().is_none());
    assert_eq!(db.item_files(&night, 10).await.unwrap().len(), 2);

    // Candidates: by ID, and by title words and year, never the item itself.
    let film_row = db.item(&film).await.unwrap().unwrap();
    let all = ContentFilter::from(LibraryFilter::All);
    let by_id = CandidateSearch {
        external_ids: vec![("tmdb".into(), "77".into())],
        ..Default::default()
    };
    let found = db
        .match_candidates(&film_row, &by_id, all, 20)
        .await
        .unwrap();
    assert_eq!(found.len(), 1);
    assert!(found[0].same_id && found[0].item.id == night && found[0].file_count == 2);
    let by_words = CandidateSearch {
        words: SearchQuery::parse("harbor night"),
        year: Some(2003),
        ..Default::default()
    };
    let found = db
        .match_candidates(&film_row, &by_words, all, 20)
        .await
        .unwrap();
    assert_eq!(found[0].item.id, night);
    assert!(found[0].same_year && found[0].title_score > 0.9);
    assert!(found.iter().all(|c| c.item.id != film));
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

/// An episode of a show with this rating, holding these episodes, each with its own rating or none.
fn rated_episodes(show: &str, show_age: Option<i64>, held: &[(i64, Option<i64>)]) -> MatchTarget {
    let mut s = facts(show, FieldSource::Nfo, &[&format!("t:{show}")]);
    s.content_rating = show_age.and_then(rated);
    let mut season = facts("Season 1", FieldSource::Nfo, &["s1"]);
    season.season_number = Some(1);
    let episode_of = |(n, age): (i64, Option<i64>)| {
        let mut e = facts(
            &format!("{show} {n}"),
            FieldSource::Nfo,
            &[&format!("e{n}")],
        );
        e.season_number = Some(1);
        e.episode_number = Some(n);
        e.content_rating = age.and_then(rated);
        e
    };
    MatchTarget::Episode {
        show: s,
        season,
        episode: episode_of(held[0]),
        also: held[1..].iter().copied().map(episode_of).collect(),
    }
}

/// SRV-036: the one ceiling rule, the same on both databases, in every query that applies it. An
/// item needs a known rating that fits, and so do its season and show; an episode is seen only
/// with every episode it shares a file with; and a file only when everything it holds is seen.
async fn one_ceiling_rule(db: &Db) {
    let lib = db
        .create_library(NewLibrary {
            name: "Ceiling".into(),
            content_type: "shows".into(),
            folders: vec![new_folder("/ceiling")],
        })
        .await
        .unwrap();
    let folder = db.library_folders(&lib.id).await.unwrap()[0].id.clone();
    let (l, f) = (lib.id.as_str(), folder.as_str());
    let film_for_all = add(db, l, f, "film0.mkv", film("Film 0", Some(0))).await;
    add(db, l, f, "film-nr.mkv", film("Film NR", None)).await;
    // A show above the ceiling, whose episode is rated for everyone.
    let gale = add(
        db,
        l,
        f,
        "gale1.mkv",
        rated_episodes("Gale", Some(16), &[(1, Some(0))]),
    )
    .await;
    // A show with no rating, whose episode is rated for everyone.
    let mist = add(
        db,
        l,
        f,
        "mist1.mkv",
        rated_episodes("Mist", None, &[(1, Some(0))]),
    )
    .await;
    // A show that fits: one file with a mild and a strong episode, and one more episode.
    let shared = add(
        db,
        l,
        f,
        "brook1-2.mkv",
        rated_episodes("Brook", Some(7), &[(1, None), (2, Some(13))]),
    )
    .await;
    let brook3 = add(
        db,
        l,
        f,
        "brook3.mkv",
        rated_episodes("Brook", Some(7), &[(3, None)]),
    )
    .await;
    let season = db.item(&brook3).await.unwrap().unwrap().parent_id.unwrap();
    let brook = db.item(&season).await.unwrap().unwrap().parent_id.unwrap();

    let ceiling = ContentFilter {
        libraries: LibraryFilter::All,
        max_age: Some(10),
    };
    let file_of =
        |item: String| async move { db.item_files(&item, 1).await.unwrap()[0].id.clone() };
    for (item, fits) in [
        (&film_for_all, true),
        (&brook, true),
        (&season, true),
        (&brook3, true),
        (&gale, false),
        (&mist, false),
        (&shared, false),
    ] {
        assert_eq!(
            db.item_filtered(item, ceiling).await.unwrap().is_some(),
            fits,
            "{}",
            db.item(item).await.unwrap().unwrap().title
        );
    }
    for (item, fits) in [
        (&brook3, true),
        (&gale, false),
        (&mist, false),
        (&shared, false),
    ] {
        let file = file_of(item.clone()).await;
        assert_eq!(
            db.playable_file(&file, ceiling).await.unwrap().is_some(),
            fits
        );
        assert_eq!(
            db.item_files_rated(item, 10, Some(10)).await.unwrap().len(),
            usize::from(fits)
        );
        assert_eq!(db.item_files_rated(item, 10, None).await.unwrap().len(), 1);
    }
    let top = db
        .items_page_rated(l, None, None, 50, Some(10))
        .await
        .unwrap();
    let mut top = titles(&top);
    top.sort_unstable();
    assert_eq!(top, vec!["Brook", "Film 0"]);
    let episodes = db
        .items_page_rated(l, Some(&season), None, 50, Some(10))
        .await
        .unwrap();
    assert_eq!(titles(&episodes), vec!["Brook 3"]);
    assert_eq!(
        db.library_item_counts_rated(l, l, Some(10)).await.unwrap(),
        vec![(l.to_owned(), 2)]
    );
    assert_eq!(
        db.library_item_counts_rated(l, l, None).await.unwrap(),
        vec![(l.to_owned(), 5)]
    );
    let files = db.files_page_rated(l, None, 50, Some(10)).await.unwrap();
    let ids: Vec<&str> = files.iter().map(|f| f.id.as_str()).collect();
    assert_eq!(ids.len(), 2, "Film 0 and Brook 3: {ids:?}");
    assert_eq!(
        search(db, "Brook", SearchKind::Episode, ceiling).await,
        vec!["Brook 3"]
    );
    assert!(
        search(db, "Gale", SearchKind::Episode, ceiling)
            .await
            .is_empty()
    );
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
            credential: "s0",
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
        (used.credential.as_str(), used.last_used_at_ms),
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

/// SRV-221: a scoped token is found by its hash with its account and profile, pages by ID, keeps its
/// row when revoked, and is touched at most once a minute.
async fn scoped_tokens(db: &Db) {
    let created = db
        .create_user(
            mp_db::NewUser {
                username: "token-maker".into(),
                display_name: "Maker".into(),
                role: "admin".into(),
                password_hash: None,
                parent_user_id: None,
            },
            mp_db::NewProfile {
                name: "Maker".into(),
                all_libraries: true,
                ..Default::default()
            },
            None,
        )
        .await
        .unwrap();
    let new = |n: u32| mp_db::NewScopedToken {
        token_hash: format!("scopedhash{n}"),
        name: format!("Tool {n}"),
        scopes: "library_read library_scan".into(),
        user_id: created.user.id.clone(),
        profile_id: created.profile.id.clone(),
        expires_at_ms: now_ms() + 60_000,
    };
    let first = db.create_scoped_token(&new(1)).await.unwrap();
    let second = db.create_scoped_token(&new(2)).await.unwrap();
    assert!(first.id.starts_with("stk_"));
    assert!(matches!(
        db.create_scoped_token(&new(1)).await,
        Err(DbError::Conflict)
    ));
    let session = db
        .session_for_scoped_token("scopedhash1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(session.token_id, first.id);
    assert_eq!(session.role, "admin");
    assert_eq!(session.profile_id, created.profile.id);
    assert_eq!(session.all_libraries, 1);
    assert_eq!(session.last_used_at_ms, None);
    let as_session = session.as_session();
    assert_eq!(as_session.kind, "scoped");
    assert_eq!(as_session.device_id, first.id);
    assert_eq!(as_session.fresh_auth_at_ms, None);
    assert!(
        db.session_for_scoped_token("nothing")
            .await
            .unwrap()
            .is_none()
    );

    let page = db
        .scoped_tokens_page(&created.user.id, None, 1)
        .await
        .unwrap();
    assert_eq!(page.len(), 1);
    let rest = db
        .scoped_tokens_page(&created.user.id, Some(&page[0].id), 10)
        .await
        .unwrap();
    assert_eq!(rest.len(), 1);
    let mut ids = vec![first.id.clone(), second.id.clone()];
    ids.sort();
    assert_eq!(vec![page[0].id.clone(), rest[0].id.clone()], ids);
    assert!(
        db.scoped_tokens_page("usr_none", None, 10)
            .await
            .unwrap()
            .is_empty()
    );

    let now = now_ms();
    db.touch_scoped_token(&first.id, now).await.unwrap();
    db.touch_scoped_token(&first.id, now + 1_000).await.unwrap();
    let row = db.scoped_token(&first.id).await.unwrap().unwrap();
    assert_eq!(row.last_used_at_ms, Some(now), "at most once a minute");

    assert!(db.revoke_scoped_token(&first.id).await.unwrap());
    assert!(!db.revoke_scoped_token(&first.id).await.unwrap());
    assert!(!db.revoke_scoped_token("stk_none").await.unwrap());
    let session = db
        .session_for_scoped_token("scopedhash1")
        .await
        .unwrap()
        .unwrap();
    assert!(session.revoked_at_ms.is_some());
    assert!(
        db.scoped_token(&first.id)
            .await
            .unwrap()
            .unwrap()
            .revoked_at_ms
            .is_some()
    );
}
