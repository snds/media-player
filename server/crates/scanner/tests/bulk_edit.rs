//! Bulk metadata edit (SRV-056) against real scans: the sort title, year and content rating set on
//! many films at once are locked, so they hold through rescans that read new NFO files, while the
//! fields nobody set still follow the files. The probe is fake; every name here is made up.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use mp_db::{BulkEdit, ContentFilter, Db, LibraryFilter, NewFolder, NewLibrary, NewStream};
use mp_metadata::EmbeddedTags;
use mp_scanner::{
    PlaybackGate, Probe, ProbeError, ProbeReport, ScanProgress, ScanSettings, ScanSummary,
    scan_library,
};
use tokio_util::sync::CancellationToken;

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

fn nfo(title: &str, year: i64, rating: &str) -> String {
    format!(
        "<movie><title>{title}</title><sorttitle>{title}</sorttitle><year>{year}</year>\
         <mpaa>{rating}</mpaa></movie>"
    )
}

/// Each film's title, sort title, year and rating, by title.
async fn films(db: &Db, library_id: &str) -> Vec<(String, String, Option<i64>, Option<String>)> {
    let mut out: Vec<_> = db
        .items_page(library_id, None, None, 100)
        .await
        .unwrap()
        .into_iter()
        .map(|f| (f.title, f.sort_title, f.year, f.content_rating))
        .collect();
    out.sort();
    out
}

fn row(
    title: &str,
    sort: &str,
    year: i64,
    rating: &str,
) -> (String, String, Option<i64>, Option<String>) {
    (title.into(), sort.into(), Some(year), Some(rating.into()))
}

/// Two films' sort title, year and rating are set in one bulk edit. Their NFO files then change
/// all four fields, and two rescans read them: the title, which nobody set, follows the NFO file;
/// the three set by hand hold.
#[tokio::test]
async fn fields_set_in_bulk_hold_through_rescans_and_the_rest_still_update() {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::connect(&mp_db::sqlite_url(&dir.path().join("m.db")), 8)
        .await
        .unwrap();
    db.migrate().await.unwrap();
    let media = dir.path().join("films");
    write(media.join("Quiet Hill (1998).mkv"), "hill");
    write(
        media.join("Quiet Hill (1998).nfo"),
        &nfo("Quiet Hill", 1998, "R"),
    );
    write(media.join("Owl Night (2004).mkv"), "owl");
    write(
        media.join("Owl Night (2004).nfo"),
        &nfo("Owl Night", 2004, "PG-13"),
    );
    std::fs::create_dir_all(&media).unwrap();
    let library_id = db
        .create_library(NewLibrary {
            name: "Test".into(),
            content_type: "movies".into(),
            folders: vec![NewFolder {
                path: media.canonicalize().unwrap().to_str().unwrap().into(),
                detected_content_type: "movies".into(),
                detected_confidence_pct: 100,
                is_mixed: false,
            }],
        })
        .await
        .unwrap()
        .id;
    scan(&db, &library_id).await;
    let ids: Vec<String> = db
        .items_page(&library_id, None, None, 100)
        .await
        .unwrap()
        .into_iter()
        .map(|f| f.id)
        .collect();
    assert_eq!(ids.len(), 2);

    let edit = BulkEdit {
        sort_title: Some("collection".into()),
        year: Some(2010),
        content_rating: mp_metadata::rating::parse("PG"),
    };
    let done = db
        .bulk_edit(&ids, &edit, ContentFilter::from(LibraryFilter::All), true)
        .await
        .unwrap();
    for item in &done {
        assert_eq!(
            item.after.locked_fields,
            ["content_rating", "sort_title", "year"]
        );
    }
    let set = vec![
        row("Owl Night", "collection", 2010, "PG"),
        row("Quiet Hill", "collection", 2010, "PG"),
    ];
    assert_eq!(films(&db, &library_id).await, set);

    std::thread::sleep(Duration::from_millis(20));
    write(
        media.join("Quiet Hill (1998).nfo"),
        &nfo("Quiet Hill Redux", 1999, "G"),
    );
    write(
        media.join("Owl Night (2004).nfo"),
        &nfo("Owl Night Returns", 2005, "R"),
    );
    scan(&db, &library_id).await;
    scan(&db, &library_id).await;
    assert_eq!(
        films(&db, &library_id).await,
        [
            row("Owl Night Returns", "collection", 2010, "PG"),
            row("Quiet Hill Redux", "collection", 2010, "PG"),
        ],
        "the title follows the files; what was set holds"
    );
    for id in &ids {
        let row = db.item(id).await.unwrap().unwrap();
        assert_eq!(
            row.rating_min_age,
            Some(10),
            "the age holds with the rating"
        );
    }
}
