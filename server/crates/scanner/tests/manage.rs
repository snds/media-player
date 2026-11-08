//! Scans after a library is changed (SRV-040): a deleted library's files bring their films and watch
//! history back, a folder taken out isn't read and a file moved out of it keeps its item, and a new
//! type reads every file again. The probe is fake; every name here is made up.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use mp_db::{
    ContentFilter, Db, FolderRemoval, LibraryFilter, NewFolder, NewLibrary, NewStream, WatchState,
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

async fn library(db: &Db, kind: &str, folders: &[&Path]) -> String {
    db.create_library(NewLibrary {
        name: "Test".into(),
        content_type: kind.into(),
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

async fn top_level(db: &Db, library_id: &str) -> Vec<mp_db::ItemRow> {
    db.items_page(library_id, None, None, 100).await.unwrap()
}

#[tokio::test]
async fn a_deleted_librarys_films_come_back_with_their_watch_history() {
    let dir = tempfile::tempdir().unwrap();
    let db = db_in(dir.path()).await;
    let media = dir.path().join("films");
    write(media.join("Quiet Hill (1998).mkv"), "quiet hill's bytes");
    write(media.join("Owl Night (2004).mkv"), "owl night's bytes");
    let first = library(&db, "movies", &[&media]).await;
    scan(&db, &first).await;
    let films = top_level(&db, &first).await;
    let hill = films
        .iter()
        .find(|f| f.title == "Quiet Hill")
        .unwrap()
        .id
        .clone();
    let mut write_log = db.sync_write(PROFILE).await.unwrap();
    write_log
        .put_watch_state(
            &hill,
            &WatchState {
                position_secs: 1200,
                is_watched: 0,
                in_continue: 1,
                plays: 0,
                last_progress_ms: Some(10),
                last_activity_ms: 10,
            },
        )
        .await
        .unwrap();
    write_log.commit().await.unwrap();

    db.delete_library(&first).await.unwrap().unwrap();
    let all = ContentFilter::from(LibraryFilter::All);
    assert!(
        db.continue_watching(PROFILE, all, 10)
            .await
            .unwrap()
            .is_empty()
    );

    // The same folder, in a new library: the film is back under its old ID, mid-way as it was.
    let second = library(&db, "movies", &[&media]).await;
    scan(&db, &second).await;
    let films = top_level(&db, &second).await;
    assert_eq!(films.len(), 2);
    let again = films.iter().find(|f| f.title == "Quiet Hill").unwrap();
    assert_eq!(again.id, hill);
    let rail = db.continue_watching(PROFILE, all, 10).await.unwrap();
    assert_eq!(rail.len(), 1);
    assert_eq!(
        (rail[0].item.id.as_str(), rail[0].position_secs),
        (hill.as_str(), 1200)
    );
}

#[tokio::test]
async fn a_folder_taken_out_isnt_read_and_a_file_moved_out_of_it_keeps_its_item() {
    let dir = tempfile::tempdir().unwrap();
    let db = db_in(dir.path()).await;
    let (a, b) = (dir.path().join("a"), dir.path().join("b"));
    write(a.join("Quiet Hill (1998).mkv"), "quiet hill's bytes");
    write(b.join("Owl Night (2004).mkv"), "owl night's bytes");
    let id = library(&db, "movies", &[&a, &b]).await;
    scan(&db, &id).await;
    let hill = top_level(&db, &id)
        .await
        .into_iter()
        .find(|f| f.title == "Quiet Hill")
        .unwrap();
    let a_path = a.canonicalize().unwrap();
    let folder_a = db
        .library_folders(&id)
        .await
        .unwrap()
        .into_iter()
        .find(|f| Path::new(&f.path) == a_path)
        .unwrap();
    assert!(matches!(
        db.remove_library_folder(&id, &folder_a.id).await.unwrap(),
        FolderRemoval::Removed { .. }
    ));

    // A new file in the folder taken out isn't found.
    write(a.join("Glasswater (1987).mkv"), "glasswater's bytes");
    let summary = scan(&db, &id).await;
    assert_eq!(
        summary.files_seen, 1,
        "only the folder still in: {summary:?}"
    );
    assert!(
        top_level(&db, &id)
            .await
            .iter()
            .all(|f| f.title != "Glasswater")
    );

    // The film moved into the folder still in keeps its item, though its old copy is still on disk.
    std::fs::copy(
        a.join("Quiet Hill (1998).mkv"),
        b.join("Quiet Hill (1998).mkv"),
    )
    .unwrap();
    scan(&db, &id).await;
    let films = top_level(&db, &id).await;
    let moved = films
        .iter()
        .filter(|f| f.title == "Quiet Hill")
        .collect::<Vec<_>>();
    assert_eq!(moved.len(), 1);
    assert_eq!(moved[0].id, hill.id);
    let files = db.item_files(&hill.id, 10).await.unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].missing_since_ms, None, "found at its new path");
    assert_ne!(files[0].folder_id, folder_a.id);
}

#[tokio::test]
async fn a_new_type_reads_every_file_again_and_leaves_nothing_empty() {
    let dir = tempfile::tempdir().unwrap();
    let db = db_in(dir.path()).await;
    let media = dir.path().join("media");
    write(media.join("Harbour Lights/Harbour Lights - 03.mkv"), "e3");
    write(media.join("Harbour Lights/Harbour Lights - 04.mkv"), "e4");
    let id = library(&db, "movies", &[&media]).await;
    scan(&db, &id).await;
    let before = top_level(&db, &id).await;
    assert_eq!(before.len(), 2);
    assert!(before.iter().all(|f| f.kind == "movie"), "{before:?}");

    assert!(db.change_library_type(&id, "shows").await.unwrap());
    let summary = scan(&db, &id).await;
    assert_eq!(summary.matched, 2, "{summary:?}");
    let after = top_level(&db, &id).await;
    assert_eq!(
        after.len(),
        1,
        "one show, and the films are gone: {after:?}"
    );
    assert_eq!(after[0].kind, "show");
    for film in before {
        assert!(db.item(&film.id).await.unwrap().is_none());
    }
}

fn nfo(title: &str) -> String {
    format!("<movie><title>{title}</title><year>2003</year></movie>")
}

/// The titles of a library's films, sorted, with how many files each has.
async fn films_and_files(db: &Db, library_id: &str) -> Vec<(String, usize)> {
    let mut out = Vec::new();
    for film in top_level(db, library_id).await {
        let files = db.item_files(&film.id, 10).await.unwrap().len();
        out.push((film.title, files));
    }
    out.sort();
    out
}

/// Found by the web app's end-to-end test: `clip.mkv` and `clip.nfo` in two folders, the NFO files
/// naming two films. Adding the second folder left one film, named by the second NFO, holding both
/// files, because both files' names read as the film "clip" and that name was a key to join by.
/// With the same bytes in both (as FFmpeg makes two clips of one length) and with different ones.
#[tokio::test]
async fn the_same_file_name_in_two_folders_whose_nfo_files_differ_is_two_films() {
    for same_bytes in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let db = db_in(dir.path()).await;
        let (a, b) = (dir.path().join("Films A"), dir.path().join("Films B"));
        let bytes = |which: &str| {
            if same_bytes {
                "clip".to_string()
            } else {
                format!("clip {which}")
            }
        };
        write(a.join("clip.mkv"), &bytes("a"));
        write(a.join("clip.nfo"), &nfo("Shelf One"));
        write(b.join("clip.mkv"), &bytes("b"));
        write(b.join("clip.nfo"), &nfo("Shelf Two"));
        let id = library(&db, "movies", &[&a]).await;
        scan(&db, &id).await;
        let one = top_level(&db, &id).await.remove(0);
        assert_eq!(one.title, "Shelf One");
        let mut write_log = db.sync_write(PROFILE).await.unwrap();
        write_log
            .put_watch_state(
                &one.id,
                &WatchState {
                    position_secs: 600,
                    is_watched: 0,
                    in_continue: 1,
                    plays: 0,
                    last_progress_ms: Some(10),
                    last_activity_ms: 10,
                },
            )
            .await
            .unwrap();
        write_log.commit().await.unwrap();

        db.add_library_folder(&id, &folder(&b)).await.unwrap();
        let summary = scan(&db, &id).await;
        assert_eq!(summary.moved, 0, "a copy that's still there isn't a move");
        let expected = vec![("Shelf One".to_string(), 1), ("Shelf Two".to_string(), 1)];
        assert_eq!(
            films_and_files(&db, &id).await,
            expected,
            "same bytes: {same_bytes}"
        );
        // The first film keeps its ID and its place in Continue watching; the second has none.
        let films = top_level(&db, &id).await;
        let kept = films.iter().find(|f| f.title == "Shelf One").unwrap();
        assert_eq!(kept.id, one.id);
        let rail = db
            .continue_watching(PROFILE, ContentFilter::from(LibraryFilter::All), 10)
            .await
            .unwrap();
        assert_eq!(rail.len(), 1);
        assert_eq!(
            (rail[0].item.id.as_str(), rail[0].position_secs),
            (one.id.as_str(), 600)
        );

        // Another scan of the same library changes nothing.
        scan(&db, &id).await;
        assert_eq!(films_and_files(&db, &id).await, expected);
    }
}

/// The same, inside one folder, scanned in one go: two `clip.mkv` files in their own subfolders,
/// with NFO files naming two films, read by two workers in whichever order.
#[tokio::test]
async fn the_same_file_name_twice_in_one_folder_whose_nfo_files_differ_is_two_films() {
    let dir = tempfile::tempdir().unwrap();
    let db = db_in(dir.path()).await;
    let media = dir.path().join("films");
    write(media.join("one/clip.mkv"), "clip one");
    write(media.join("one/clip.nfo"), &nfo("Shelf One"));
    write(media.join("two/clip.mkv"), "clip two");
    write(media.join("two/clip.nfo"), &nfo("Shelf Two"));
    let id = library(&db, "movies", &[&media]).await;
    scan(&db, &id).await;
    assert_eq!(
        films_and_files(&db, &id).await,
        vec![("Shelf One".to_string(), 1), ("Shelf Two".to_string(), 1)]
    );
}
