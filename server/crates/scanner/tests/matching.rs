//! Scans that match files to items from local sources (SRV-050), keep locks (SRV-054) and keep a
//! moved file's item (SRV-043). The probe is fake. Every name, NFO and number here is made up.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use mp_db::{Db, ItemEdit, ItemField, ItemRow, NewFolder, NewLibrary, NewStream};
use mp_metadata::EmbeddedTags;
use mp_scanner::{
    PlaybackGate, Probe, ProbeError, ProbeReport, ScanEvents, ScanProgress, ScanSettings,
    ScanSummary, scan_library, scan_library_reporting,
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
    scan_reporting(fx, None).await
}

async fn scan_reporting(fx: &Fixture, events: Option<ScanEvents>) -> ScanSummary {
    let settings = ScanSettings {
        probe_workers: 4,
        walk_queue_capacity: 8,
        probe_timeout: Duration::from_secs(10),
        playback_cooldown: Duration::from_millis(1),
    };
    let progress = Arc::new(ScanProgress::default());
    let stop = CancellationToken::new();
    match events {
        None => scan_library(
            &fx.db,
            Arc::new(TagProbe),
            PlaybackGate::default(),
            &settings,
            &fx.library_id,
            &stop,
            progress,
        )
        .await
        .unwrap(),
        Some(events) => scan_library_reporting(
            &fx.db,
            Arc::new(TagProbe),
            PlaybackGate::default(),
            &settings,
            &fx.library_id,
            &stop,
            progress,
            Some(events),
        )
        .await
        .unwrap(),
    }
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

#[tokio::test]
async fn numbers_alone_dates_and_episode_ranges_become_episodes_and_a_hand_edit_holds() {
    let fx = fixture("shows").await;
    let r = &fx.root;
    write(r, "Iron Petal/[Kumo] Iron Petal - 01 [1080p].mkv", "a1");
    write(r, "Iron Petal/[Kumo] Iron Petal - 02v2 [1080p].mkv", "a2");
    write(r, "Evening Ledger/Evening Ledger 2024-03-15.mkv", "d1");
    write(
        r,
        "Harbour Lights/Season 1/Harbour Lights - S01E01-E02 - Pilot.mkv",
        "m1",
    );
    write(r, "Harbour Lights/Season 1/Extras/Gag reel.mkv", "x");
    let summary = scan(&fx).await;
    assert_eq!((summary.matched, summary.unmatched), (4, 0), "{summary:?}");

    let first = item_of(&fx, "Iron Petal/[Kumo] Iron Petal - 01 [1080p].mkv")
        .await
        .unwrap();
    let second = item_of(&fx, "Iron Petal/[Kumo] Iron Petal - 02v2 [1080p].mkv")
        .await
        .unwrap();
    assert_eq!(
        (first.season_number, first.episode_number),
        (Some(1), Some(1))
    );
    assert_eq!(second.episode_number, Some(2));
    assert_eq!(first.parent_id, second.parent_id, "one season");
    assert_eq!(
        first.match_confidence_pct, 50,
        "season 1 was only assumed, so the review queue should see it"
    );

    let daily = item_of(&fx, "Evening Ledger/Evening Ledger 2024-03-15.mkv")
        .await
        .unwrap();
    assert_eq!(
        (
            daily.title.as_str(),
            daily.season_number,
            daily.episode_number,
            daily.air_date.as_deref()
        ),
        ("2024-03-15", None, None, Some("2024-03-15")),
        "a date, not season 2024 episode 315"
    );
    let year = fx
        .db
        .item(daily.parent_id.as_deref().unwrap())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (year.kind.as_str(), year.title.as_str(), year.season_number),
        ("season", "2024", None),
        "grouped by the year it aired"
    );

    // A file holding two episodes gives two items in one season, both reaching the file. The
    // file's own item, where playback starts, is the first.
    let double = item_of(
        &fx,
        "Harbour Lights/Season 1/Harbour Lights - S01E01-E02 - Pilot.mkv",
    )
    .await
    .unwrap();
    assert_eq!(
        (
            double.title.as_str(),
            double.episode_number,
            double.file_episode_first,
            double.file_episode_last
        ),
        ("Pilot", Some(1), Some(1), Some(2))
    );
    let episodes = fx
        .db
        .items_page(&fx.library_id, double.parent_id.as_deref(), None, 10)
        .await
        .unwrap();
    let numbers: Vec<_> = episodes
        .iter()
        .map(|e| (e.episode_number, e.file_episode_first, e.file_episode_last))
        .collect();
    assert_eq!(numbers.len(), 2, "{episodes:?}");
    assert!(
        numbers.contains(&(Some(2), Some(1), Some(2))),
        "{numbers:?}"
    );
    let second_half = episodes
        .iter()
        .find(|e| e.episode_number == Some(2))
        .unwrap();
    let files = fx.db.item_files(&second_half.id, 10).await.unwrap();
    let first_files = fx.db.item_files(&double.id, 10).await.unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].id, first_files[0].id, "the same file");
    assert_eq!(files[0].item_id.as_deref(), Some(double.id.as_str()));
    assert!(
        item_of(&fx, "Harbour Lights/Season 1/Extras/Gag reel.mkv")
            .await
            .is_none()
    );
    let shows = top_level(&fx).await;
    assert_eq!(shows.len(), 3, "{shows:?}");

    // A hand edit is a lock: an NFO that appears later doesn't change it, though it is read.
    assert!(
        fx.db
            .lock_item_field(&first.id, &ItemEdit::Title("Opening".into()))
            .await
            .unwrap()
    );
    write(
        r,
        "Iron Petal/[Kumo] Iron Petal - 01 [1080p].nfo",
        "<episodedetails><title>From the NFO</title><season>1</season><episode>1</episode>\
         <year>2019</year></episodedetails>",
    );
    assert_eq!(scan(&fx).await.matched, 1);
    let after = item_of(&fx, "Iron Petal/[Kumo] Iron Petal - 01 [1080p].mkv")
        .await
        .unwrap();
    assert_eq!(after.id, first.id);
    assert_eq!(after.title, "Opening");
    assert_eq!(after.year, Some(2019), "the NFO's other fields are read");
}

/// Everything a subscription holds now, without waiting.
fn drain(sub: &mut mp_events::Subscription) -> Vec<mp_events::Event> {
    let mut out = Vec::new();
    loop {
        let next = futures_now(sub.next());
        match next {
            Some(mp_events::Next::Event(event)) => out.push((*event).clone()),
            Some(mp_events::Next::Closed(reason)) => panic!("closed: {reason:?}"),
            None => return out,
        }
    }
}

/// Polls a future once. A subscription with something queued is ready at once.
fn futures_now<F: std::future::Future>(future: F) -> Option<F::Output> {
    let mut future = std::pin::pin!(future);
    let mut context = std::task::Context::from_waker(std::task::Waker::noop());
    match future.as_mut().poll(&mut context) {
        std::task::Poll::Ready(value) => Some(value),
        std::task::Poll::Pending => None,
    }
}

/// SRV-022, SRV-044: a scan tells the bus of every item it adds while it runs, then that it finished,
/// and a rescan that changes one item tells of that one alone, as changed.
#[tokio::test]
async fn a_reporting_scan_tells_the_bus_of_its_items_and_how_it_went() {
    let fx = fixture("shows").await;
    let r = &fx.root;
    write(
        r,
        "Harbour Lights/Season 1/Harbour Lights - S01E01.mkv",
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
    let bus = mp_events::Bus::new(1024);
    let mut sub = bus.subscribe(mp_events::Listener {
        user_id: "u".into(),
        profile_id: "p".into(),
        device_id: "d".into(),
    });
    let events = ScanEvents {
        bus: bus.clone(),
        job_id: Some("job_test".into()),
        every: Duration::from_millis(5),
    };
    let summary = scan_reporting(&fx, Some(events.clone())).await;
    assert_eq!(summary.matched, 3);

    let got = drain(&mut sub);
    let mut added = std::collections::BTreeSet::new();
    for event in &got {
        if let mp_events::Event::ItemsChanged { library_id, items } = event {
            assert_eq!(library_id, &fx.library_id);
            for item in items {
                if item.added {
                    assert!(added.insert(item.item_id.clone()), "added twice: {item:?}");
                }
            }
        }
    }
    // Three episodes, two seasons and a show, each told as added once.
    let show = &top_level(&fx).await[0];
    let seasons = fx
        .db
        .items_page(&fx.library_id, Some(&show.id), None, 10)
        .await
        .unwrap();
    let mut stored = vec![show.id.clone()];
    for season in &seasons {
        stored.push(season.id.clone());
        for episode in fx
            .db
            .items_page(&fx.library_id, Some(&season.id), None, 10)
            .await
            .unwrap()
        {
            stored.push(episode.id);
        }
    }
    assert_eq!(stored.len(), 6);
    assert_eq!(added, stored.into_iter().collect());
    // The last word is that it finished, with every file counted.
    match got.last() {
        Some(mp_events::Event::ScanProgressed(progress)) => {
            assert_eq!(progress.state, mp_events::ScanState::Finished);
            assert_eq!((progress.files_seen, progress.files_done), (3, 3));
            assert_eq!(progress.job_id.as_deref(), Some("job_test"));
            assert_eq!(progress.library_id, fx.library_id);
        }
        other => panic!("expected a finished scan last, got {other:?}"),
    }

    // An NFO beside one episode changes that episode only, and it's not new.
    write(
        r,
        "Harbour Lights/Season 2/Harbour Lights - S02E01.nfo",
        "<episodedetails><title>Return</title></episodedetails>",
    );
    scan_reporting(&fx, Some(events)).await;
    let changed: Vec<mp_events::ItemChange> = drain(&mut sub)
        .into_iter()
        .filter_map(|event| match event {
            mp_events::Event::ItemsChanged { items, .. } => Some(items),
            _ => None,
        })
        .flatten()
        .collect();
    let episode = item_of(&fx, "Harbour Lights/Season 2/Harbour Lights - S02E01.mkv")
        .await
        .unwrap();
    assert!(changed.iter().all(|c| !c.added), "{changed:?}");
    assert!(
        changed
            .iter()
            .any(|c| c.item_id == episode.id && c.kind == "episode")
    );
    // Its season and show come along, as the match updates them too, and nothing else.
    assert_eq!(changed.len(), 3, "{changed:?}");
}

/// Like [`TagProbe`], but each file takes a while, as a real probe does.
struct SlowProbe(Duration);

#[async_trait::async_trait]
impl Probe for SlowProbe {
    async fn probe(&self, path: &Path) -> Result<ProbeReport, ProbeError> {
        tokio::time::sleep(self.0).await;
        TagProbe.probe(path).await
    }
}

/// SRV-044: the first items go out the moment they're stored, without waiting for the next report.
/// Here reports are a minute apart, so only that can tell of an item before the scan ends.
#[tokio::test]
async fn the_first_items_go_out_at_once_not_at_the_next_report() {
    const FILES: u64 = 20;
    let fx = fixture("movies").await;
    for n in 0..FILES {
        write(&fx.root, &format!("Synthetic Film {n:02} (2001).mkv"), "x");
    }
    let bus = mp_events::Bus::new(1024);
    let mut sub = bus.subscribe(mp_events::Listener {
        user_id: "u".into(),
        profile_id: "p".into(),
        device_id: "d".into(),
    });
    let settings = ScanSettings {
        probe_workers: 1,
        walk_queue_capacity: 4,
        probe_timeout: Duration::from_secs(10),
        playback_cooldown: Duration::from_millis(1),
    };
    scan_library_reporting(
        &fx.db,
        Arc::new(SlowProbe(Duration::from_millis(15))),
        PlaybackGate::default(),
        &settings,
        &fx.library_id,
        &CancellationToken::new(),
        Arc::new(ScanProgress::default()),
        Some(ScanEvents {
            bus: bus.clone(),
            job_id: None,
            every: Duration::from_secs(60),
        }),
    )
    .await
    .unwrap();
    let got = drain(&mut sub);
    let first = got
        .iter()
        .position(|e| matches!(e, mp_events::Event::ItemsChanged { .. }))
        .expect("items were told of");
    match &got[first + 1] {
        mp_events::Event::ScanProgressed(p) => {
            assert_eq!(p.state, mp_events::ScanState::Running, "{got:?}");
            assert!(p.files_done < FILES / 2, "{p:?}");
        }
        other => panic!("expected the count after the items, got {other:?}"),
    }
    // Later items wait for the next report, here the last one, so a big scan isn't one event per item.
    let batches = got
        .iter()
        .filter(|e| matches!(e, mp_events::Event::ItemsChanged { .. }))
        .count();
    assert_eq!(batches, 2, "{got:?}");
}

/// SRV-044: a first scan of a few hundred files tells of its first items long before it ends, and
/// says early on about how many files it has to go through, so an app can show "12 of about 300".
#[tokio::test]
async fn a_first_scan_tells_of_its_first_items_early_and_of_how_many_files_are_coming() {
    const FILES: u64 = 300;
    let fx = fixture("movies").await;
    for n in 0..FILES {
        // Made-up names; the bytes don't matter to the fake probe.
        write(
            &fx.root,
            &format!("Shelf {:02}/Synthetic Film {n:03} (2001).mkv", n % 10),
            &n.to_string(),
        );
    }
    // Not counted: an ignored folder and a file that isn't media.
    write(&fx.root, ".hidden/Synthetic Film 999 (2001).mkv", "x");
    write(&fx.root, "Shelf 00/notes.txt", "x");
    let bus = mp_events::Bus::new(4096);
    let mut sub = bus.subscribe(mp_events::Listener {
        user_id: "u".into(),
        profile_id: "p".into(),
        device_id: "d".into(),
    });
    let started = std::time::Instant::now();
    let heard = tokio::spawn(async move {
        let mut heard = Vec::new();
        loop {
            match sub.next().await {
                mp_events::Next::Event(event) => {
                    let event = (*event).clone();
                    let finished = matches!(
                        &event,
                        mp_events::Event::ScanProgressed(p)
                            if p.state != mp_events::ScanState::Running
                    );
                    heard.push((started.elapsed(), event));
                    if finished {
                        return heard;
                    }
                }
                mp_events::Next::Closed(reason) => panic!("closed: {reason:?}"),
            }
        }
    });
    let settings = ScanSettings {
        probe_workers: 2,
        walk_queue_capacity: 8,
        probe_timeout: Duration::from_secs(10),
        playback_cooldown: Duration::from_millis(1),
    };
    let summary = scan_library_reporting(
        &fx.db,
        Arc::new(SlowProbe(Duration::from_millis(4))),
        PlaybackGate::default(),
        &settings,
        &fx.library_id,
        &CancellationToken::new(),
        Arc::new(ScanProgress::default()),
        Some(ScanEvents {
            bus: bus.clone(),
            job_id: Some("job_first".into()),
            every: Duration::from_millis(25),
        }),
    )
    .await
    .unwrap();
    let took = started.elapsed();
    assert_eq!(summary.matched, FILES);
    let heard = heard.await.unwrap();

    let first_items = heard
        .iter()
        .position(|(_, e)| matches!(e, mp_events::Event::ItemsChanged { .. }))
        .expect("items were told of");
    let at = heard[first_items].0;
    // Each batch of items is followed by the count it was sent with: the scan had most of its files
    // still to go when the first items went out.
    let Some((_, mp_events::Event::ScanProgressed(then))) = heard.get(first_items + 1) else {
        panic!("no count after the first items: {heard:?}");
    };
    assert_eq!(then.state, mp_events::ScanState::Running);
    assert!(
        then.files_done < FILES / 2,
        "the first items came only after {} of {FILES} files",
        then.files_done
    );
    // And every item that went out was readable by then: stored first, told of after.
    if let mp_events::Event::ItemsChanged { items, .. } = &heard[first_items].1 {
        for item in items {
            assert!(fx.db.item(&item.item_id).await.unwrap().is_some());
        }
    }

    // The count of files comes early, ahead of the walk, which waits on the probes.
    let early = heard.iter().find_map(|(_, e)| match e {
        mp_events::Event::ScanProgressed(p)
            if p.state == mp_events::ScanState::Running && p.files_expected.is_some() =>
        {
            Some(p.clone())
        }
        _ => None,
    });
    let early = early.expect("a running scan said how many files were coming");
    assert_eq!(early.files_expected, Some(FILES));
    assert!(
        early.files_seen < FILES && early.files_done < FILES / 2,
        "the count came too late to help: {early:?}"
    );
    match &heard.last().unwrap().1 {
        mp_events::Event::ScanProgressed(p) => {
            assert_eq!(p.state, mp_events::ScanState::Finished);
            assert_eq!(
                (p.files_seen, p.files_done, p.files_expected),
                (FILES, FILES, Some(FILES))
            );
        }
        other => panic!("expected a finished scan last, got {other:?}"),
    }
    println!(
        "SRV-044: {FILES} files; first items told of after {} ms, at file {} of {FILES}; scan took {} ms",
        at.as_millis(),
        then.files_done,
        took.as_millis()
    );
}
