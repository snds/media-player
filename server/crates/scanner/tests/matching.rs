//! Scans that match files to items from local sources (SRV-050), keep locks (SRV-054) and keep a
//! moved file's item (SRV-043). The probe is fake. Every name, NFO and number here is made up.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use mp_db::{Db, ItemEdit, ItemField, ItemRow, NewFolder, NewLibrary, NewStream};
use mp_metadata::EmbeddedTags;
use mp_scanner::{
    PlaybackGate, Probe, ProbeError, ProbeReport, ScanProgress, ScanSettings, ScanSummary,
    scan_library,
};
use tokio_util::sync::CancellationToken;

struct Fixture {
    _dir: tempfile::TempDir,
    root: PathBuf,
    db: Db,
    library_id: String,
    folder_id: String,
}

async fn fixture(content_type: &str) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::connect(&mp_db::sqlite_url(&dir.path().join("m.db")), 8)
        .await
        .unwrap();
    db.migrate().await.unwrap();
    let root = dir.path().join("media");
    std::fs::create_dir_all(&root).unwrap();
    let library = db
        .create_library(NewLibrary {
            name: "Test".into(),
            content_type: content_type.into(),
            folders: vec![NewFolder {
                path: root.to_str().unwrap().into(),
                detected_content_type: content_type.into(),
                detected_confidence_pct: 100,
                is_mixed: false,
            }],
        })
        .await
        .unwrap();
    let folder_id = db.library_folders(&library.id).await.unwrap()[0].id.clone();
    Fixture {
        _dir: dir,
        root,
        db,
        library_id: library.id,
        folder_id,
    }
}

/// Answers every file the same, with tags for any file whose name contains `tagged`.
struct TagProbe;

#[async_trait::async_trait]
impl Probe for TagProbe {
    async fn probe(&self, path: &Path) -> Result<ProbeReport, ProbeError> {
        let name = path.file_name().unwrap().to_str().unwrap();
        let tags = if name.contains("tagged") {
            EmbeddedTags::from_pairs([("TITLE", "Tag Title"), ("LAW_RATING", "UK:15")])
        } else {
            EmbeddedTags::default()
        };
        Ok(ProbeReport {
            container: Some("matroska".into()),
            duration_ms: Some(1000),
            bit_rate_kbps: None,
            streams: vec![NewStream {
                stream_index: 0,
                kind: "video".into(),
                ..Default::default()
            }],
            tags,
        })
    }
}

async fn scan(fx: &Fixture) -> ScanSummary {
    let settings = ScanSettings {
        probe_workers: 4,
        walk_queue_capacity: 8,
        probe_timeout: Duration::from_secs(10),
        playback_cooldown: Duration::from_millis(1),
    };
    scan_library(
        &fx.db,
        Arc::new(TagProbe),
        PlaybackGate::default(),
        &settings,
        &fx.library_id,
        &CancellationToken::new(),
        Arc::new(ScanProgress::default()),
    )
    .await
    .unwrap()
}

fn write(root: &Path, relative: &str, text: &str) {
    let path = root.join(relative);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

async fn item_of(fx: &Fixture, relative: &str) -> Option<ItemRow> {
    let state = fx
        .db
        .file_state(&fx.folder_id, relative)
        .await
        .unwrap()
        .unwrap_or_else(|| panic!("no file at {relative}"));
    match state.item_id {
        Some(id) => fx.db.item(&id).await.unwrap(),
        None => None,
    }
}

async fn top_level(fx: &Fixture) -> Vec<ItemRow> {
    fx.db
        .items_page(&fx.library_id, None, None, 100)
        .await
        .unwrap()
}

/// An NFO that changes length each time, so its signature changes even within one millisecond.
fn film_nfo(title: &str, year: i64, rating: &str) -> String {
    format!(
        "<movie><title>{title}</title><year>{year}</year><mpaa>{rating}</mpaa>\
         <uniqueid type=\"tmdb\">900001</uniqueid></movie>"
    )
}

#[tokio::test]
async fn films_match_from_nfo_tags_and_names_and_versions_share_an_item() {
    let fx = fixture("movies").await;
    let r = &fx.root;
    write(r, "Quiet Hill (1998)/Quiet Hill (1998).mkv", "first");
    write(
        r,
        "Quiet Hill (1998)/Quiet Hill (1998).nfo",
        &film_nfo("The Quiet Hill", 1998, "Rated PG-13"),
    );
    // A second version, with no NFO of its own, and an edition.
    write(
        r,
        "Quiet Hill (1998)/Quiet Hill (1998) {edition-Final Cut} - 2160p.mkv",
        "second version",
    );
    write(r, "Owl.Night.2004.1080p.BluRay.mkv", "owl");
    write(r, "tagged one.mkv", "tagged");
    write(r, "Quiet Hill (1998)/Quiet Hill-trailer.mkv", "trailer");
    write(r, "Quiet Hill (1998)/poster.jpg", "not video");

    let summary = scan(&fx).await;
    assert_eq!(summary.files_seen, 6);
    assert_eq!(summary.matched, 4, "{summary:?}");
    assert_eq!(summary.unmatched, 0);

    let films = top_level(&fx).await;
    assert_eq!(films.len(), 3, "{films:?}");
    assert!(films.iter().all(|f| f.kind == "movie"));

    // The NFO wins over the name, and its rating reads as an age.
    let quiet = item_of(&fx, "Quiet Hill (1998)/Quiet Hill (1998).mkv")
        .await
        .unwrap();
    assert_eq!(
        (quiet.title.as_str(), quiet.year),
        ("The Quiet Hill", Some(1998))
    );
    assert_eq!(quiet.content_rating.as_deref(), Some("Rated PG-13"));
    assert_eq!(quiet.rating_min_age, Some(13));
    assert_eq!(quiet.match_source, "nfo");
    let second = item_of(
        &fx,
        "Quiet Hill (1998)/Quiet Hill (1998) {edition-Final Cut} - 2160p.mkv",
    )
    .await
    .unwrap();
    assert_eq!(second.id, quiet.id, "the second version joins the first");
    let versions = fx.db.item_files(&quiet.id, 10).await.unwrap();
    assert_eq!(versions.len(), 2);
    assert!(
        versions
            .iter()
            .any(|v| v.edition.as_deref() == Some("Final Cut"))
    );

    // The name alone.
    let owl = item_of(&fx, "Owl.Night.2004.1080p.BluRay.mkv")
        .await
        .unwrap();
    assert_eq!((owl.title.as_str(), owl.year), ("Owl Night", Some(2004)));
    assert_eq!(
        owl.rating_min_age, None,
        "no rating anywhere means none known"
    );

    // Tags beat the name, and their rating counts too.
    let tagged = item_of(&fx, "tagged one.mkv").await.unwrap();
    assert_eq!(tagged.title, "Tag Title");
    assert_eq!(tagged.rating_min_age, Some(15));
    let state = fx
        .db
        .file_state(&fx.folder_id, "tagged one.mkv")
        .await
        .unwrap()
        .unwrap();
    assert!(state.embedded_tags_json.unwrap().contains("Tag Title"));

    // Extras and pictures get no item.
    assert!(
        item_of(&fx, "Quiet Hill (1998)/Quiet Hill-trailer.mkv")
            .await
            .is_none()
    );
    assert!(item_of(&fx, "Quiet Hill (1998)/poster.jpg").await.is_none());

    // The rating SRV-291 will check, for each version.
    for v in versions {
        assert_eq!(
            fx.db.file_rating(&v.id).await.unwrap().unwrap().min_age,
            Some(13)
        );
    }
}

#[tokio::test]
async fn episodes_build_shows_and_seasons_and_take_the_shows_rating() {
    let fx = fixture("shows").await;
    let r = &fx.root;
    write(
        r,
        "Harbour Lights/tvshow.nfo",
        "<tvshow><title>Harbour Lights</title><mpaa>TV-14</mpaa>\
         <uniqueid type=\"tvdb\">700001</uniqueid></tvshow>",
    );
    write(
        r,
        "Harbour Lights/Season 1/Harbour Lights - S01E01 - Pilot.mkv",
        "1",
    );
    write(
        r,
        "Harbour Lights/Season 1/Harbour Lights - S01E02.mkv",
        "2",
    );
    write(
        r,
        "Harbour Lights/Season 2/Harbour Lights - S02E01.mkv",
        "3",
    );
    write(
        r,
        "Harbour Lights/Season 2/Harbour Lights - S02E01.nfo",
        "<episodedetails><title>Return</title><mpaa>TV-MA</mpaa></episodedetails>",
    );
    write(r, "Harbour Lights/Season 2/Behind it all.mkv", "no number");

    let summary = scan(&fx).await;
    assert_eq!(summary.matched, 3, "{summary:?}");
    assert_eq!(summary.unmatched, 1, "the file with no episode number");

    let shows = top_level(&fx).await;
    assert_eq!(shows.len(), 1);
    let show = &shows[0];
    assert_eq!(
        (show.kind.as_str(), show.title.as_str()),
        ("show", "Harbour Lights")
    );
    let seasons = fx
        .db
        .items_page(&fx.library_id, Some(&show.id), None, 10)
        .await
        .unwrap();
    assert_eq!(seasons.len(), 2);
    let pilot = item_of(
        &fx,
        "Harbour Lights/Season 1/Harbour Lights - S01E01 - Pilot.mkv",
    )
    .await
    .unwrap();
    assert_eq!(pilot.title, "Pilot");
    let second = item_of(&fx, "Harbour Lights/Season 1/Harbour Lights - S01E02.mkv")
        .await
        .unwrap();
    assert_eq!(second.title, "Episode 2");
    assert_eq!(second.parent_id, pilot.parent_id, "same season");

    // An episode with no rating of its own takes the show's. One with its own keeps it.
    let state = |rel: &'static str| {
        let fx = &fx;
        async move {
            let s = fx.db.file_state(&fx.folder_id, rel).await.unwrap().unwrap();
            fx.db.file_rating(&s.id).await.unwrap().unwrap().min_age
        }
    };
    assert_eq!(
        state("Harbour Lights/Season 1/Harbour Lights - S01E02.mkv").await,
        Some(14)
    );
    assert_eq!(
        state("Harbour Lights/Season 2/Harbour Lights - S02E01.mkv").await,
        Some(17)
    );
}

#[tokio::test]
async fn a_locked_field_survives_rescans_and_other_fields_still_update() {
    let fx = fixture("movies").await;
    let film = "Quiet Hill (1998)/Quiet Hill (1998).mkv";
    let nfo = "Quiet Hill (1998)/Quiet Hill (1998).nfo";
    write(&fx.root, film, "film");
    write(&fx.root, nfo, &film_nfo("Quiet Hill", 1998, "PG"));
    scan(&fx).await;
    let item = item_of(&fx, film).await.unwrap();
    assert!(
        fx.db
            .lock_item_field(&item.id, &ItemEdit::Title("My Title".into()))
            .await
            .unwrap()
    );

    // The NFO changes everything. The title is locked, so only the rest moves.
    write(&fx.root, nfo, &film_nfo("A New Title", 1999, "UK:18"));
    let summary = scan(&fx).await;
    assert_eq!(summary.matched, 1, "a changed NFO means a new match");
    let after = item_of(&fx, film).await.unwrap();
    assert_eq!(after.id, item.id);
    assert_eq!(after.title, "My Title");
    assert_eq!(after.year, Some(1999));
    assert_eq!(after.rating_min_age, Some(18));

    // Unlocked, the next change to the NFO is read.
    fx.db
        .unlock_item_field(&item.id, ItemField::Title)
        .await
        .unwrap();
    write(&fx.root, nfo, &film_nfo("Newest Title", 1999, "UK:18"));
    scan(&fx).await;
    assert_eq!(item_of(&fx, film).await.unwrap().title, "Newest Title");
}

#[tokio::test]
async fn a_rescan_with_nothing_changed_matches_nothing() {
    let fx = fixture("movies").await;
    write(&fx.root, "Owl Night (2004).mkv", "owl");
    write(&fx.root, "Quiet Hill (1998).mkv", "hill");
    assert_eq!(scan(&fx).await.matched, 2);
    let again = scan(&fx).await;
    assert_eq!((again.unchanged, again.matched), (2, 0), "{again:?}");

    // An NFO appearing beside one file is a change to that file's match alone.
    write(
        &fx.root,
        "Owl Night (2004).nfo",
        &film_nfo("Owl Night", 2004, "G"),
    );
    let third = scan(&fx).await;
    assert_eq!(third.matched, 1, "{third:?}");
    assert_eq!(
        item_of(&fx, "Owl Night (2004).mkv")
            .await
            .unwrap()
            .rating_min_age,
        Some(0)
    );
}

#[tokio::test]
async fn a_moved_or_renamed_file_keeps_its_item() {
    let fx = fixture("movies").await;
    write(
        &fx.root,
        "Quiet Hill (1998)/Quiet Hill (1998).mkv",
        "the film itself",
    );
    scan(&fx).await;
    let before = item_of(&fx, "Quiet Hill (1998)/Quiet Hill (1998).mkv")
        .await
        .unwrap();

    std::fs::create_dir_all(fx.root.join("elsewhere")).unwrap();
    std::fs::rename(
        fx.root.join("Quiet Hill (1998)/Quiet Hill (1998).mkv"),
        fx.root.join("elsewhere/renamed beyond recognition.mkv"),
    )
    .unwrap();
    let summary = scan(&fx).await;
    assert_eq!(summary.moved, 1, "{summary:?}");
    let after = item_of(&fx, "elsewhere/renamed beyond recognition.mkv")
        .await
        .unwrap();
    assert_eq!(after.id, before.id, "same item, so its watch history stays");
    assert_eq!(top_level(&fx).await.len(), 1, "no second item");
}
