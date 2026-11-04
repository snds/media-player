//! Scan behaviour with a fake probe, plus one real ffprobe test against the reference clips.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use mp_db::{Db, NewFolder, NewLibrary, NewStream};
use mp_jobs::{JobContext, JobError, JobHandler, Priority, Queue, Runner};
use mp_scanner::{
    FfprobeProbe, PlaybackGate, Probe, ProbeError, ProbeReport, ScanError, ScanProgress,
    ScanSettings, ScanSummary, enqueue_scan, scan_library,
};
use tokio_util::sync::CancellationToken;

struct Fixture {
    _dir: tempfile::TempDir,
    root: PathBuf,
    db: Db,
    library_id: String,
}

async fn fixture_at(root: Option<&Path>) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let url = format!("sqlite://{}/scan.db?mode=rwc", dir.path().display());
    let db = Db::connect(&url, 8).await.unwrap();
    db.migrate().await.unwrap();
    let root = match root {
        Some(r) => r.to_path_buf(),
        None => {
            let r = dir.path().join("media");
            std::fs::create_dir_all(&r).unwrap();
            r
        }
    };
    let library = db
        .create_library(NewLibrary {
            name: "Test".into(),
            content_type: "movies".into(),
            folders: vec![NewFolder {
                path: root.to_str().unwrap().into(),
                detected_content_type: "movies".into(),
                detected_confidence_pct: 100,
                is_mixed: false,
            }],
        })
        .await
        .unwrap();
    Fixture {
        _dir: dir,
        root,
        db,
        library_id: library.id,
    }
}

fn make_files(root: &Path, count: usize) {
    for i in 0..count {
        let sub = root.join(format!("sub{}", i % 5));
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(sub.join(format!("file{i}.mkv")), "x").unwrap();
    }
}

fn settings(workers: usize, capacity: usize) -> ScanSettings {
    ScanSettings {
        probe_workers: workers,
        walk_queue_capacity: capacity,
        probe_timeout: Duration::from_secs(10),
        playback_cooldown: Duration::from_millis(1),
    }
}

/// A probe that takes a set time and tracks how many calls overlap.
#[derive(Default)]
struct FakeProbe {
    delay: Duration,
    calls: AtomicUsize,
    current: AtomicUsize,
    peak: AtomicUsize,
    fail_names: Vec<&'static str>,
    tool_down: AtomicBool,
    hang_names: Vec<&'static str>,
    progress: Mutex<Option<Arc<ScanProgress>>>,
    worst_gap: AtomicUsize,
}

impl FakeProbe {
    fn with_delay(delay: Duration) -> Self {
        Self {
            delay,
            ..Default::default()
        }
    }
}

#[async_trait::async_trait]
impl Probe for FakeProbe {
    async fn probe(&self, path: &Path) -> Result<ProbeReport, ProbeError> {
        if self.tool_down.load(Ordering::SeqCst) {
            return Err(ProbeError::ToolUnavailable);
        }
        self.calls.fetch_add(1, Ordering::SeqCst);
        let now = self.current.fetch_add(1, Ordering::SeqCst) + 1;
        self.peak.fetch_max(now, Ordering::SeqCst);
        if let Some(progress) = self.progress.lock().unwrap().as_ref() {
            let walked = progress.walked.load(Ordering::SeqCst);
            let finished = progress.finished.load(Ordering::SeqCst);
            self.worst_gap
                .fetch_max((walked - finished) as usize, Ordering::SeqCst);
        }
        let name = path.file_name().unwrap().to_str().unwrap();
        if self.hang_names.contains(&name) {
            tokio::time::sleep(Duration::from_secs(3600)).await;
        }
        tokio::time::sleep(self.delay).await;
        self.current.fetch_sub(1, Ordering::SeqCst);
        if self.fail_names.contains(&name) {
            return Err(ProbeError::File("unreadable"));
        }
        Ok(ProbeReport {
            container: Some("matroska".into()),
            duration_ms: Some(1000),
            bit_rate_kbps: None,
            streams: vec![NewStream {
                stream_index: 0,
                kind: "video".into(),
                codec: Some("hevc".into()),
                ..Default::default()
            }],
        })
    }
}

async fn run(
    fx: &Fixture,
    probe: Arc<dyn Probe>,
    s: &ScanSettings,
) -> Result<ScanSummary, ScanError> {
    scan_library(
        &fx.db,
        probe,
        PlaybackGate::default(),
        s,
        &fx.library_id,
        &CancellationToken::new(),
        Arc::new(ScanProgress::default()),
    )
    .await
}

#[tokio::test]
async fn scan_fills_the_database_and_ignores_non_media_and_hidden_files() {
    let fx = fixture_at(None).await;
    make_files(&fx.root, 12);
    std::fs::write(fx.root.join("notes.txt"), "x").unwrap();
    std::fs::create_dir_all(fx.root.join(".hidden")).unwrap();
    std::fs::write(fx.root.join(".hidden/secret.mkv"), "x").unwrap();
    std::fs::create_dir_all(fx.root.join("@eaDir")).unwrap();
    std::fs::write(fx.root.join("@eaDir/thumb.jpg"), "x").unwrap();

    let summary = run(&fx, Arc::new(FakeProbe::default()), &settings(3, 4))
        .await
        .unwrap();
    assert_eq!(summary.files_seen, 12);
    assert_eq!(summary.probed, 12);
    assert_eq!(
        fx.db.library_file_counts(&fx.library_id).await.unwrap(),
        (12, 12)
    );
    let page = fx.db.files_page(&fx.library_id, None, 50).await.unwrap();
    let stream_rows = fx
        .db
        .streams_for_file_range(
            &fx.library_id,
            &page.first().unwrap().id,
            &page.last().unwrap().id,
        )
        .await
        .unwrap();
    assert_eq!(stream_rows.len(), 12);
}

#[tokio::test]
async fn back_pressure_bounds_the_walk_and_the_probe_pool() {
    let fx = fixture_at(None).await;
    make_files(&fx.root, 200);
    let progress = Arc::new(ScanProgress::default());
    let probe = Arc::new(FakeProbe::with_delay(Duration::from_millis(5)));
    *probe.progress.lock().unwrap() = Some(progress.clone());
    let (workers, capacity) = (3, 5);
    let summary = scan_library(
        &fx.db,
        probe.clone(),
        PlaybackGate::default(),
        &settings(workers, capacity),
        &fx.library_id,
        &CancellationToken::new(),
        progress,
    )
    .await
    .unwrap();
    assert_eq!(summary.probed, 200);
    assert_eq!(
        probe.peak.load(Ordering::SeqCst),
        workers,
        "pool used fully and never exceeded"
    );
    // Found but unfinished can be: all workers busy, the queue full, and one the walk holds.
    // Without back-pressure this would reach about 200 in the first moments.
    let gap = probe.worst_gap.load(Ordering::SeqCst);
    assert!(
        gap <= workers + capacity + 1,
        "the walk ran {gap} files ahead"
    );
}

#[tokio::test]
async fn rescan_skips_unchanged_probes_changed_and_flags_missing() {
    let fx = fixture_at(None).await;
    make_files(&fx.root, 6);
    run(&fx, Arc::new(FakeProbe::default()), &settings(2, 2))
        .await
        .unwrap();

    let probe = Arc::new(FakeProbe::default());
    let summary = run(&fx, probe.clone(), &settings(2, 2)).await.unwrap();
    assert_eq!((summary.unchanged, summary.probed), (6, 0));
    assert_eq!(probe.calls.load(Ordering::SeqCst), 0);

    std::fs::write(fx.root.join("sub0/file0.mkv"), "changed size").unwrap();
    std::fs::remove_file(fx.root.join("sub1/file1.mkv")).unwrap();
    let summary = run(&fx, Arc::new(FakeProbe::default()), &settings(2, 2))
        .await
        .unwrap();
    assert_eq!(
        (summary.probed, summary.unchanged, summary.newly_missing),
        (1, 4, 1)
    );

    let row_count = fx.db.library_file_counts(&fx.library_id).await.unwrap().0;
    assert_eq!(row_count, 6, "a missing file is flagged, and its row stays");

    // The file comes back: the flag clears.
    std::fs::write(fx.root.join("sub1/file1.mkv"), "x").unwrap();
    run(&fx, Arc::new(FakeProbe::default()), &settings(2, 2))
        .await
        .unwrap();
    let page = fx.db.files_page(&fx.library_id, None, 50).await.unwrap();
    assert!(page.iter().all(|f| f.missing_since_ms.is_none()));
}

#[tokio::test]
async fn an_unplugged_folder_does_not_flag_the_library_as_missing() {
    let fx = fixture_at(None).await;
    make_files(&fx.root, 4);
    run(&fx, Arc::new(FakeProbe::default()), &settings(2, 2))
        .await
        .unwrap();

    let moved = fx.root.with_extension("gone");
    std::fs::rename(&fx.root, &moved).unwrap();
    let summary = run(&fx, Arc::new(FakeProbe::default()), &settings(2, 2))
        .await
        .unwrap();
    assert_eq!(summary.folders_unreachable, 1);
    assert_eq!(summary.newly_missing, 0);
    let page = fx.db.files_page(&fx.library_id, None, 50).await.unwrap();
    assert!(page.iter().all(|f| f.missing_since_ms.is_none()));
}

#[tokio::test]
async fn a_bad_file_is_recorded_and_the_scan_carries_on() {
    let fx = fixture_at(None).await;
    make_files(&fx.root, 5);
    let probe = FakeProbe {
        fail_names: vec!["file2.mkv"],
        ..Default::default()
    };
    let summary = run(&fx, Arc::new(probe), &settings(2, 2)).await.unwrap();
    assert_eq!((summary.probed, summary.probe_failures), (4, 1));
    let page = fx.db.files_page(&fx.library_id, None, 50).await.unwrap();
    let bad = page
        .iter()
        .find(|f| f.relative_path.ends_with("file2.mkv"))
        .unwrap();
    assert_eq!(bad.probe_status, "failed");
    assert_eq!(bad.probe_error_code.as_deref(), Some("unreadable"));

    // An unchanged bad file isn't probed again.
    let probe = Arc::new(FakeProbe::default());
    run(&fx, probe.clone(), &settings(2, 2)).await.unwrap();
    assert_eq!(probe.calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_hanging_probe_times_out_and_is_tried_again_next_time() {
    let fx = fixture_at(None).await;
    make_files(&fx.root, 3);
    let probe = FakeProbe {
        hang_names: vec!["file1.mkv"],
        ..Default::default()
    };
    let mut s = settings(2, 2);
    s.probe_timeout = Duration::from_millis(100);
    let summary = run(&fx, Arc::new(probe), &s).await.unwrap();
    assert_eq!((summary.probed, summary.probe_failures), (2, 1));
    let page = fx.db.files_page(&fx.library_id, None, 50).await.unwrap();
    assert_eq!(
        page.iter()
            .filter(|f| f.probe_error_code.as_deref() == Some("timeout"))
            .count(),
        1
    );

    let summary = run(&fx, Arc::new(FakeProbe::default()), &settings(2, 2))
        .await
        .unwrap();
    assert_eq!((summary.probed, summary.unchanged), (1, 2));
}

#[tokio::test]
async fn a_broken_probe_program_stops_the_scan_without_blaming_files() {
    let fx = fixture_at(None).await;
    make_files(&fx.root, 50);
    let probe = FakeProbe::default();
    probe.tool_down.store(true, Ordering::SeqCst);
    let result = run(&fx, Arc::new(probe), &settings(2, 2)).await;
    assert!(matches!(result, Err(ScanError::ProbeUnavailable)));
    assert_eq!(
        fx.db.library_file_counts(&fx.library_id).await.unwrap().0,
        0
    );
}

#[tokio::test]
async fn active_playback_narrows_the_scan_to_one_probe_at_a_time_but_it_still_finishes() {
    let fx = fixture_at(None).await;
    make_files(&fx.root, 30);
    let probe = Arc::new(FakeProbe::with_delay(Duration::from_millis(2)));
    let gate = PlaybackGate::default();
    let session = gate.session_started();
    let summary = scan_library(
        &fx.db,
        probe.clone(),
        gate.clone(),
        &settings(4, 4),
        &fx.library_id,
        &CancellationToken::new(),
        Arc::new(ScanProgress::default()),
    )
    .await
    .unwrap();
    assert_eq!(summary.probed, 30);
    assert_eq!(probe.peak.load(Ordering::SeqCst), 1);
    drop(session);
}

#[tokio::test]
async fn stop_ends_the_scan_early_and_a_rerun_picks_up_where_it_left_off() {
    let fx = fixture_at(None).await;
    make_files(&fx.root, 100);
    let stop = CancellationToken::new();
    let probe = Arc::new(FakeProbe::with_delay(Duration::from_millis(5)));
    let scan = {
        let (db, probe, stop, id) = (
            fx.db.clone(),
            probe.clone(),
            stop.clone(),
            fx.library_id.clone(),
        );
        tokio::spawn(async move {
            let s = settings(2, 2);
            scan_library(
                &db,
                probe,
                PlaybackGate::default(),
                &s,
                &id,
                &stop,
                Arc::new(ScanProgress::default()),
            )
            .await
        })
    };
    while probe.calls.load(Ordering::SeqCst) < 10 {
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    stop.cancel();
    let result = tokio::time::timeout(Duration::from_secs(5), scan)
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(result, Err(ScanError::Stopped)));

    let done = fx.db.library_file_counts(&fx.library_id).await.unwrap().0 as u64;
    assert!(done < 100);
    let page = fx.db.files_page(&fx.library_id, None, 200).await.unwrap();
    assert!(
        page.iter().all(|f| f.missing_since_ms.is_none()),
        "an early stop flags nothing"
    );

    let summary = run(&fx, Arc::new(FakeProbe::default()), &settings(4, 4))
        .await
        .unwrap();
    assert_eq!(summary.unchanged, done);
    assert_eq!(summary.probed, 100 - done);
    assert_eq!(summary.newly_missing, 0);
}

#[cfg(unix)]
#[tokio::test]
async fn symlinks_are_not_followed() {
    let fx = fixture_at(None).await;
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("outside.mkv"), "x").unwrap();
    std::os::unix::fs::symlink(outside.path(), fx.root.join("linked_dir")).unwrap();
    std::os::unix::fs::symlink(
        outside.path().join("outside.mkv"),
        fx.root.join("linked.mkv"),
    )
    .unwrap();
    std::fs::write(fx.root.join("real.mkv"), "x").unwrap();
    let summary = run(&fx, Arc::new(FakeProbe::default()), &settings(1, 1))
        .await
        .unwrap();
    assert_eq!(summary.files_seen, 1);
}

/// A scan run through the job queue yields to a playback job, then finishes.
struct PlaybackJob;
#[async_trait::async_trait]
impl JobHandler for PlaybackJob {
    async fn run(&self, _: &mp_db::JobRow, _: &JobContext) -> Result<Option<String>, JobError> {
        Ok(None)
    }
}

#[tokio::test]
async fn a_queued_scan_gives_way_to_a_playback_job_and_then_completes() {
    let fx = fixture_at(None).await;
    make_files(&fx.root, 60);
    let queue = Queue::new(fx.db.clone());
    let config = mp_config::ConfigHandle::new(mp_config::Layers::default()).unwrap();
    let probe = Arc::new(FakeProbe::with_delay(Duration::from_millis(10)));
    let handler = mp_scanner::ScanJobHandler::new(
        fx.db.clone(),
        config,
        Some(probe.clone()),
        PlaybackGate::default(),
    );
    let runner = Runner::new(queue.clone(), 1)
        .timings(
            Duration::from_millis(10),
            Duration::from_millis(10),
            Duration::from_secs(5),
        )
        .handler(mp_scanner::SCAN_JOB_KIND, Arc::new(handler))
        .handler("playback.prepare", Arc::new(PlaybackJob));
    let stop = CancellationToken::new();
    let task = tokio::spawn(runner.run(stop.clone()));

    let scan = enqueue_scan(&queue, &fx.library_id).await.unwrap();
    let again = enqueue_scan(&queue, &fx.library_id).await.unwrap();
    assert_eq!(scan.id, again.id, "a second scan request joins the first");
    while probe.calls.load(Ordering::SeqCst) < 4 {
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    let play = queue
        .enqueue(
            "playback.prepare",
            Priority::Playback,
            serde_json::json!({}),
            None,
        )
        .await
        .unwrap();
    let play_done = async {
        loop {
            if queue.get(&play.id).await.unwrap().unwrap().state == "succeeded" {
                break;
            }
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(5), play_done)
        .await
        .expect("playback job ran");
    let scan_still_open = fx.db.library_file_counts(&fx.library_id).await.unwrap().0 < 60;
    assert!(
        scan_still_open,
        "the playback job should have run before the scan finished"
    );

    let finished = async {
        loop {
            let job = queue.get(&scan.id).await.unwrap().unwrap();
            if job.state == "succeeded" {
                return job;
            }
            assert_ne!(job.state, "failed");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    let job = tokio::time::timeout(Duration::from_secs(20), finished)
        .await
        .unwrap();
    assert_eq!(job.attempts, 1);
    let summary: ScanSummary = serde_json::from_str(job.result_json.as_deref().unwrap()).unwrap();
    assert_eq!(summary.files_seen, 60, "the rerun covers the whole library");
    assert_eq!(
        fx.db.library_file_counts(&fx.library_id).await.unwrap(),
        (60, 60)
    );
    stop.cancel();
    task.await.unwrap();
}

#[tokio::test]
async fn a_scan_job_with_no_probe_configured_fails_with_a_clear_code() {
    let fx = fixture_at(None).await;
    let queue = Queue::new(fx.db.clone());
    let config = mp_config::ConfigHandle::new(mp_config::Layers::default()).unwrap();
    let handler =
        mp_scanner::ScanJobHandler::new(fx.db.clone(), config, None, PlaybackGate::default());
    let job = enqueue_scan(&queue, &fx.library_id).await.unwrap();
    let result = handler
        .run(&job, &JobContext::detached(CancellationToken::new()))
        .await;
    assert!(
        matches!(result, Err(JobError::Permanent(code)) if code == "SCAN.PROBE_NOT_CONFIGURED")
    );
}

/// The real thing. Needs the LGPL ffprobe from the server-media spike and the clips from the
/// reference-media spike, both local build output and never committed. Without them it says so
/// and passes, as on CI today. `MP_TEST_FFPROBE` and `MP_TEST_MEDIA_DIR` override the locations.
#[tokio::test]
async fn real_ffprobe_reads_the_reference_clips() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let ffprobe = std::env::var_os("MP_TEST_FFPROBE")
        .map(PathBuf::from)
        .unwrap_or_else(|| repo.join("spikes/server-media/build/ffmpeg/bin/ffprobe"));
    let media = std::env::var_os("MP_TEST_MEDIA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| repo.join("spikes/reference-media/build"));
    if !ffprobe.is_file() || !media.join("dv/p81.mkv").is_file() {
        eprintln!("SKIPPED: no ffprobe or reference clips here, so the real probe was not tested");
        return;
    }
    let media = media.canonicalize().unwrap();
    let fx = fixture_at(Some(&media)).await;
    let mut s = settings(4, 16);
    s.probe_timeout = Duration::from_secs(60);
    let summary = run(
        &fx,
        Arc::new(FfprobeProbe::new(ffprobe.canonicalize().unwrap())),
        &s,
    )
    .await
    .unwrap();
    println!("reference clips: {summary:?}");
    assert!(summary.files_seen >= 50, "{summary:?}");
    assert_eq!(summary.probed + summary.probe_failures, summary.files_seen);

    let mut rows = Vec::new();
    let mut after = None;
    loop {
        let page = fx
            .db
            .files_page(&fx.library_id, after.as_deref(), 200)
            .await
            .unwrap();
        let Some(last) = page.last() else { break };
        after = Some(last.id.clone());
        rows.extend(page);
    }
    assert_eq!(rows.len() as u64, summary.files_seen);
    let by_path = |suffix: &str| {
        rows.iter()
            .find(|r| r.relative_path.ends_with(suffix))
            .unwrap()
    };

    // Spot checks against what the clips are known to be.
    let dv = by_path("dv/p81.mkv");
    assert_eq!(dv.probe_status, "ok");
    assert!(dv.container.as_deref().unwrap().contains("matroska"));
    assert!(dv.duration_ms.unwrap() > 0);
    let streams = fx
        .db
        .streams_for_file_range(&fx.library_id, &dv.id, &dv.id)
        .await
        .unwrap();
    let video = streams.iter().find(|s| s.kind == "video").unwrap();
    assert_eq!(video.codec.as_deref(), Some("hevc"));
    assert_eq!(video.dv_profile, Some(8));
    assert_eq!(video.bit_depth, Some(10));

    let audio = by_path("audio/truehd.mkv");
    let streams = fx
        .db
        .streams_for_file_range(&fx.library_id, &audio.id, &audio.id)
        .await
        .unwrap();
    assert!(streams.iter().any(|s| s.codec.as_deref() == Some("truehd")));

    let hdr = by_path("hdr/hdr10.mkv");
    let streams = fx
        .db
        .streams_for_file_range(&fx.library_id, &hdr.id, &hdr.id)
        .await
        .unwrap();
    assert!(
        streams
            .iter()
            .any(|s| s.color_transfer.as_deref() == Some("smpte2084"))
    );

    // Deliberately damaged clips must be handled, not stall or abort the scan.
    assert!(rows.iter().any(|r| r.relative_path.contains("broken_moov")));
    assert!(rows.iter().any(|r| r.relative_path.contains("truncated")));

    // A second pass does no probing.
    let again = run(&fx, Arc::new(FakeProbe::default()), &settings(4, 16))
        .await
        .unwrap();
    assert_eq!(again.probed, 0, "{again:?}");
}
