//! Fix match (SRV-055) against real scans: a split, a move and values set by hand each hold through
//! rescans, nothing a person split is joined again, and watch history stays with the item ID the
//! person chose. The probe is fake; every name here is made up.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use mp_db::{
    ContentFilter, Db, FixAction, FixMatch, FixMatchError, HandSet, HistoryChoice, ItemOutcome,
    LibraryFilter, NewFolder, NewLibrary, NewStream, WatchState,
};
use mp_metadata::EmbeddedTags;
use mp_scanner::{
    PlaybackGate, Probe, ProbeError, ProbeReport, ScanProgress, ScanSettings, ScanSummary,
    scan_library,
};
use tokio_util::sync::CancellationToken;

const PROFILE: i64 = 5;

struct Fake;

#[async_trait::async_trait]
impl Probe for Fake {
    async fn probe(&self, _: &Path) -> Result<ProbeReport, ProbeError> {
        Ok(ProbeReport {
            container: Some("matroska".into()),
            duration_ms: Some(6_000_000),
            bit_rate_kbps: None,
            streams: vec![NewStream {
                stream_index: 0,
                kind: "video".into(),
                ..Default::default()
            }],
            tags: EmbeddedTags::default(),
        })
    }
}

async fn db_in(dir: &Path) -> Db {
    let db = Db::connect(&mp_db::sqlite_url(&dir.join("m.db")), 8)
        .await
        .unwrap();
    db.migrate().await.unwrap();
    db
}

fn folder(path: &Path) -> NewFolder {
    std::fs::create_dir_all(path).unwrap();
    NewFolder {
        path: path.canonicalize().unwrap().to_str().unwrap().into(),
        detected_content_type: "movies".into(),
        detected_confidence_pct: 100,
        is_mixed: false,
    }
}

async fn library(db: &Db, folders: &[&Path]) -> String {
    db.create_library(NewLibrary {
        name: "Test".into(),
        content_type: "movies".into(),
        folders: folders.iter().map(|f| folder(f)).collect(),
    })
    .await
    .unwrap()
    .id
}

async fn scan(db: &Db, library_id: &str) -> ScanSummary {
    let settings = ScanSettings {
        probe_workers: 2,
        walk_queue_capacity: 8,
        probe_timeout: Duration::from_secs(10),
        playback_cooldown: Duration::from_millis(1),
    };
    scan_library(
        db,
        Arc::new(Fake),
        PlaybackGate::default(),
        &settings,
        library_id,
        &CancellationToken::new(),
        Arc::new(ScanProgress::default()),
    )
    .await
    .unwrap()
}

fn write(path: PathBuf, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// Each film's ID, title, year and how many files it holds, by title then ID.
async fn films(db: &Db, library_id: &str) -> Vec<(String, String, Option<i64>, usize)> {
    let mut out = Vec::new();
    for film in db.items_page(library_id, None, None, 100).await.unwrap() {
        let files = db.item_files(&film.id, 100).await.unwrap().len();
        out.push((film.id, film.title, film.year, files));
    }
    out.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
    out
}

fn titles(films: &[(String, String, Option<i64>, usize)]) -> Vec<(&str, Option<i64>, usize)> {
    films
        .iter()
        .map(|(_, t, y, n)| (t.as_str(), *y, *n))
        .collect()
}

async fn watch(db: &Db, item_id: &str, position_secs: i64) {
    let mut log = db.sync_write(PROFILE).await.unwrap();
    log.put_watch_state(
        item_id,
        &WatchState {
            position_secs,
            is_watched: 0,
            in_continue: 1,
            plays: 0,
            last_progress_ms: Some(10),
            last_activity_ms: 10,
        },
    )
    .await
    .unwrap();
    log.commit().await.unwrap();
}

/// The Continue watching rail, as `(item, position)`.
async fn continuing(db: &Db) -> Vec<(String, i64)> {
    db.continue_watching(PROFILE, ContentFilter::from(LibraryFilter::All), 10)
        .await
        .unwrap()
        .into_iter()
        .map(|r| (r.item.id, r.position_secs))
        .collect()
}

/// Rewrites a file with new bytes and a new time, so the next scan reads it again.
fn touch(path: &Path, text: &str) {
    std::thread::sleep(Duration::from_millis(20));
    std::fs::write(path, text).unwrap();
}

/// Two films wrongly joined as one, as before SRV-050's fixes: `Harbor Light (2001).mkv` in folder
/// A, and the same name in folder B, joined by name. Then an NFO file appears beside B's, naming
/// another film, and the joined film takes its title. Returns the library, the film, and the two
/// files `(a, b)`.
async fn joined(db: &Db, dir: &Path) -> (String, String, String, String, PathBuf) {
    let (a, b) = (dir.join("Films A"), dir.join("Films B"));
    write(a.join("Harbor Light (2001).mkv"), "a's bytes");
    write(b.join("Harbor Light (2001).mkv"), "b's bytes");
    let id = library(db, &[&a, &b]).await;
    scan(db, &id).await;
    let nfo = b.join("Harbor Light (2001).nfo");
    write(
        nfo.clone(),
        "<movie><title>Harbor Night</title><year>2003</year></movie>",
    );
    scan(db, &id).await;
    let all = films(db, &id).await;
    assert_eq!(titles(&all), [("Harbor Night", Some(2003), 2)], "joined");
    let film = all[0].0.clone();
    let files = db.item_files(&film, 10).await.unwrap();
    let folders = db.library_folders(&id).await.unwrap();
    let b_folder = folders
        .iter()
        .find(|f| f.path.ends_with("Films B"))
        .unwrap()
        .id
        .clone();
    let file_b = files.iter().find(|f| f.folder_id == b_folder).unwrap();
    let file_a = files.iter().find(|f| f.folder_id != b_folder).unwrap();
    (id, film, file_a.id.clone(), file_b.id.clone(), nfo)
}

fn split(file: &str, history: HistoryChoice) -> FixMatch {
    FixMatch {
        action: FixAction::Split {
            file_ids: vec![file.to_owned()],
            history,
        },
        set: HandSet::default(),
    }
}

/// A person splits B's file out. The item keeps its ID, its watch history and folder A's file; the
/// split file becomes a film of its own. The next scan reads both again: each takes its own file's
/// title. Rescans, an NFO file that changes, and a new copy of one film don't join them again.
#[tokio::test]
async fn a_split_film_is_two_films_after_every_rescan_and_its_history_stays() {
    let dir = tempfile::tempdir().unwrap();
    let db = db_in(dir.path()).await;
    let (id, film, file_a, file_b, nfo) = joined(&db, dir.path()).await;
    watch(&db, &film, 900).await;

    // A preview changes nothing, and says what applying would do.
    let preview = db
        .fix_match(&film, &split(&file_b, HistoryChoice::Stays), false)
        .await
        .unwrap();
    assert_eq!(preview.items.len(), 2);
    assert_eq!(preview.items[0].id, film);
    assert_eq!(preview.items[0].outcome, ItemOutcome::Updated);
    let kept = preview.items[0].after.as_ref().unwrap();
    assert_eq!(
        (kept.file_ids.as_slice(), kept.watch_history_profiles),
        ([file_a.clone()].as_slice(), 1)
    );
    assert_eq!(preview.items[1].outcome, ItemOutcome::Created);
    let new = preview.items[1].after.as_ref().unwrap();
    assert_eq!(
        (new.file_ids.as_slice(), new.watch_history_profiles),
        ([file_b.clone()].as_slice(), 0)
    );
    assert!(preview.read_again);
    assert_eq!(
        titles(&films(&db, &id).await),
        [("Harbor Night", Some(2003), 2)]
    );

    let done = db
        .fix_match(&film, &split(&file_b, HistoryChoice::Stays), true)
        .await
        .unwrap();
    let new_id = done.items[1].id.clone();
    assert_ne!(new_id, film);
    scan(&db, &id).await;
    let expected = [
        ("Harbor Light", Some(2001), 1),
        ("Harbor Night", Some(2003), 1),
    ];
    let after = films(&db, &id).await;
    assert_eq!(titles(&after), expected, "each reads its own file");
    assert_eq!(after[0].0, film, "the files that stay keep the ID");
    assert_eq!(after[1].0, new_id);
    assert_eq!(continuing(&db).await, [(film.clone(), 900)]);

    // Rescans, and an NFO file that changes, keep them apart.
    scan(&db, &id).await;
    touch(
        &nfo,
        "<movie><title>Harbor Night</title><year>2003</year><plot>Changed.</plot></movie>",
    );
    scan(&db, &id).await;
    assert_eq!(titles(&films(&db, &id).await), expected);
    // Even an NFO file that names B's film as A's: the file keeps the item it was given.
    touch(
        &nfo,
        "<movie><title>Harbor Light</title><year>2001</year></movie>",
    );
    scan(&db, &id).await;
    let after = films(&db, &id).await;
    assert_eq!(after.len(), 2, "never joined again: {after:?}");
    assert_eq!(
        db.item_files(&new_id, 10).await.unwrap()[0].id,
        file_b,
        "the split file is still the new film's"
    );
    assert_eq!(continuing(&db).await, [(film, 900)]);
}

/// The other choice: the split files keep the item's ID, and with it the watch history, because
/// that's the film the person watched. The files that stay become the new item.
#[tokio::test]
async fn a_split_can_take_the_id_and_its_history_with_the_split_files() {
    let dir = tempfile::tempdir().unwrap();
    let db = db_in(dir.path()).await;
    let (id, film, file_a, file_b, _) = joined(&db, dir.path()).await;
    watch(&db, &film, 1200).await;
    let done = db
        .fix_match(&film, &split(&file_b, HistoryChoice::Moves), true)
        .await
        .unwrap();
    let new_id = done.items[1].id.clone();
    scan(&db, &id).await;
    scan(&db, &id).await;
    let after = films(&db, &id).await;
    assert_eq!(
        titles(&after),
        [
            ("Harbor Light", Some(2001), 1),
            ("Harbor Night", Some(2003), 1)
        ]
    );
    let night = after.iter().find(|f| f.1 == "Harbor Night").unwrap();
    assert_eq!(night.0, film, "B's film keeps the ID");
    assert_eq!(db.item_files(&film, 10).await.unwrap()[0].id, file_b);
    assert_eq!(db.item_files(&new_id, 10).await.unwrap()[0].id, file_a);
    assert_eq!(continuing(&db).await, [(film, 1200)]);
}

/// A split names some of the item's own files, once, and leaves it at least one.
#[tokio::test]
async fn a_split_must_name_its_own_files_and_leave_one() {
    let dir = tempfile::tempdir().unwrap();
    let db = db_in(dir.path()).await;
    let (_, film, file_a, file_b, _) = joined(&db, dir.path()).await;
    let both = FixMatch {
        action: FixAction::Split {
            file_ids: vec![file_a.clone(), file_b.clone()],
            history: HistoryChoice::Stays,
        },
        set: HandSet::default(),
    };
    assert!(matches!(
        db.fix_match(&film, &both, true).await,
        Err(FixMatchError::SplitsEverything)
    ));
    for files in [vec!["file_none".to_owned()], vec![file_a.clone(), file_a]] {
        let fix = FixMatch {
            action: FixAction::Split {
                file_ids: files,
                history: HistoryChoice::Stays,
            },
            set: HandSet::default(),
        };
        assert!(matches!(
            db.fix_match(&film, &fix, true).await,
            Err(FixMatchError::FileNotInItem(_))
        ));
    }
    assert!(matches!(
        db.fix_match("itm_none", &split(&file_b, HistoryChoice::Stays), true)
            .await,
        Err(FixMatchError::ItemNotFound)
    ));
}

/// A file matched to a film of its own by a misspelt name is moved to the film it is. The empty
/// film goes, the target's name is locked so the moved file's name can't change it, and rescans
/// keep it there. A film with watch history isn't emptied: that's refused.
#[tokio::test]
async fn a_moved_file_stays_with_its_film_and_history_is_never_hidden() {
    let dir = tempfile::tempdir().unwrap();
    let db = db_in(dir.path()).await;
    let media = dir.path().join("films");
    write(media.join("Quiet Hill (1998).mkv"), "hill");
    write(media.join("Quiet Hil (1998) 4K.mkv"), "hill in 4k");
    write(media.join("Owl Night (2004).mkv"), "owl");
    let id = library(&db, &[&media]).await;
    scan(&db, &id).await;
    let all = films(&db, &id).await;
    assert_eq!(
        titles(&all),
        [
            ("Owl Night", Some(2004), 1),
            ("Quiet Hil", Some(1998), 1),
            ("Quiet Hill", Some(1998), 1)
        ]
    );
    let (typo, hill) = (all[1].0.clone(), all[2].0.clone());
    let typo_file = db.item_files(&typo, 10).await.unwrap()[0].id.clone();
    let to_hill = FixMatch {
        action: FixAction::Move {
            file_ids: vec![typo_file.clone()],
            target_id: hill.clone(),
        },
        set: HandSet::default(),
    };

    // With history on the misspelt film, moving its only file would hide it: refused.
    watch(&db, &typo, 300).await;
    assert!(matches!(
        db.fix_match(&typo, &to_hill, true).await,
        Err(FixMatchError::HistoryWouldBeHidden { profiles: 1 })
    ));
    assert_eq!(films(&db, &id).await.len(), 3, "nothing changed");

    // Another kind, the same item, or another library: refused.
    let elsewhere = dir.path().join("elsewhere");
    write(elsewhere.join("Far Away (2010).mkv"), "far");
    let other = library(&db, &[&elsewhere]).await;
    scan(&db, &other).await;
    let far = films(&db, &other).await[0].0.clone();
    for target in [far, typo.clone()] {
        let fix = FixMatch {
            action: FixAction::Move {
                file_ids: vec![typo_file.clone()],
                target_id: target,
            },
            set: HandSet::default(),
        };
        assert!(matches!(
            db.fix_match(&typo, &fix, true).await,
            Err(FixMatchError::TargetUnfit(_))
        ));
    }

    // Without history, the misspelt film's file moves, and the empty film goes.
    let dir2 = tempfile::tempdir().unwrap();
    let db2 = db_in(dir2.path()).await;
    let media2 = dir2.path().join("films");
    write(media2.join("Quiet Hill (1998).mkv"), "hill");
    write(media2.join("Quiet Hil (1998) 4K.mkv"), "hill in 4k");
    let id2 = library(&db2, &[&media2]).await;
    scan(&db2, &id2).await;
    let all = films(&db2, &id2).await;
    let (typo, hill) = (all[0].0.clone(), all[1].0.clone());
    let typo_file = db2.item_files(&typo, 10).await.unwrap()[0].id.clone();
    watch(&db2, &hill, 600).await;
    let done = db2
        .fix_match(
            &typo,
            &FixMatch {
                action: FixAction::Move {
                    file_ids: vec![typo_file.clone()],
                    target_id: hill.clone(),
                },
                set: HandSet::default(),
            },
            true,
        )
        .await
        .unwrap();
    assert_eq!(done.items[0].outcome, ItemOutcome::Removed);
    assert_eq!(done.items[1].id, hill);
    let locked = &done.items[1].after.as_ref().unwrap().locked_fields;
    assert!(locked.contains(&"title".to_owned()) && locked.contains(&"year".to_owned()));
    let expected = [("Quiet Hill", Some(1998), 2)];
    assert_eq!(titles(&films(&db2, &id2).await), expected);

    // The scan reads the moved file again, and it stays; so does every rescan, and a renamed file.
    scan(&db2, &id2).await;
    scan(&db2, &id2).await;
    std::fs::rename(
        media2.join("Quiet Hil (1998) 4K.mkv"),
        media2.join("Quiet Hilly (1999).mkv"),
    )
    .unwrap();
    scan(&db2, &id2).await;
    let after = films(&db2, &id2).await;
    assert_eq!(titles(&after), expected, "the target's name holds");
    assert_eq!(after[0].0, hill);
    assert_eq!(
        continuing(&db2).await,
        [(hill, 600)],
        "the target's history is its own"
    );
}

/// A title, year and ID set by hand are locked: an NFO file that says otherwise, and every rescan,
/// leave them. The ID becomes a key, so a new file with that ID joins the film.
#[tokio::test]
async fn a_title_year_and_id_set_by_hand_hold_through_rescans() {
    let dir = tempfile::tempdir().unwrap();
    let db = db_in(dir.path()).await;
    let media = dir.path().join("films");
    let nfo = media.join("Harbor Light (2001).nfo");
    write(media.join("Harbor Light (2001).mkv"), "harbor");
    write(
        nfo.clone(),
        "<movie><title>Harbor Light</title><year>2001</year>\
         <uniqueid type=\"tmdb\">900101</uniqueid></movie>",
    );
    // Another film's NFO file wrongly gives the ID the person will set.
    write(media.join("Owl Night (2004).mkv"), "owl");
    write(
        media.join("Owl Night (2004).nfo"),
        "<movie><title>Owl Night</title><year>2004</year>\
         <uniqueid type=\"tmdb\">900555</uniqueid></movie>",
    );
    let id = library(&db, &[&media]).await;
    scan(&db, &id).await;
    let film = films(&db, &id).await[0].0.clone();
    let fix = FixMatch {
        action: FixAction::Edit,
        set: HandSet {
            title: Some("Harbour Lights".into()),
            year: Some(2002),
            external_ids: vec![("tmdb".into(), "900555".into())],
        },
    };
    let done = db.fix_match(&film, &fix, true).await.unwrap();
    assert!(!done.read_again, "an edit reads nothing again");
    let after = done.items[0].after.as_ref().unwrap();
    assert_eq!(
        after.external_ids,
        [("tmdb".to_owned(), "900555".to_owned(), true)]
    );
    assert_eq!(after.locked_fields, ["sort_title", "title", "year"]);

    touch(
        &nfo,
        "<movie><title>Harbor Light Redux</title><year>2005</year>\
         <uniqueid type=\"tmdb\">900101</uniqueid></movie>",
    );
    scan(&db, &id).await;
    scan(&db, &id).await;
    let row = db.item(&film).await.unwrap().unwrap();
    assert_eq!(
        (row.title.as_str(), row.year, row.sort_title.as_str()),
        ("Harbour Lights", Some(2002), "harbour lights")
    );
    let ids = db.item_external_ids(&film).await.unwrap();
    assert_eq!(
        ids.iter()
            .map(|i| (i.provider.as_str(), i.value.as_str(), i.is_locked))
            .collect::<Vec<_>>(),
        [("tmdb", "900555", 1)]
    );

    // A new copy whose NFO file gives the ID set by hand joins it, whatever its name, and not the
    // film whose NFO file gave that ID first: a person's ID wins.
    let more = dir.path().join("more");
    write(more.join("Something Else (1990).mkv"), "another cut");
    write(
        more.join("Something Else (1990).nfo"),
        "<movie><title>Something Else</title><year>1990</year>\
         <uniqueid type=\"tmdb\">900555</uniqueid></movie>",
    );
    db.add_library_folder(&id, &folder(&more)).await.unwrap();
    scan(&db, &id).await;
    assert_eq!(
        titles(&films(&db, &id).await),
        [
            ("Harbour Lights", Some(2002), 2),
            ("Owl Night", Some(2004), 1)
        ]
    );
}
