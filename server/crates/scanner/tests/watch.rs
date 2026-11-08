//! File watching and reconcile (SRV-042), on real temporary folders with a fake probe. Nothing
//! here sleeps for a fixed time and then checks: each test waits for what it expects, up to a
//! deadline, so a slow machine only makes it slower. Every name here is made up.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use mp_db::{Db, NewFolder, NewLibrary, NewStream, WatchState};
use mp_scanner::watch_limit::{LimitSource, LimitStatus, WatchHealth};
use mp_scanner::watcher::{LibraryWatcher, WatchSettings, WatchStatus};
use mp_scanner::{
    PlaybackGate, Probe, ProbeError, ProbeReport, ScanProgress, ScanSettings, ScopePath,
    scan_library, scan_paths,
};
use tokio_util::sync::CancellationToken;

/// Long enough for a slow CI machine. A test that passes takes far less.
const DEADLINE: Duration = Duration::from_secs(60);

struct Fixture {
    _dir: tempfile::TempDir,
    root: PathBuf,
    db: Db,
    library_id: String,
    folder_id: String,
}

async fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::connect(&mp_db::sqlite_url(&dir.path().join("w.db")), 8)
        .await
        .unwrap();
    db.migrate().await.unwrap();
    let root = dir.path().join("media");
    std::fs::create_dir_all(&root).unwrap();
    let library = db
        .create_library(NewLibrary {
            name: "Films".into(),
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
    let folder_id = db.library_folders(&library.id).await.unwrap()[0].id.clone();
    Fixture {
        _dir: dir,
        root,
        db,
        library_id: library.id,
        folder_id,
    }
}

/// Records the size of each file when it was probed.
#[derive(Default)]
struct SizeProbe {
    seen: Mutex<Vec<(String, u64)>>,
}

#[async_trait::async_trait]
impl Probe for SizeProbe {
    async fn probe(&self, path: &Path) -> Result<ProbeReport, ProbeError> {
        let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        let name = path.file_name().unwrap().to_str().unwrap().to_string();
        self.seen.lock().unwrap().push((name, size));
        Ok(ProbeReport {
            container: Some("matroska".into()),
            duration_ms: Some(1000),
            bit_rate_kbps: None,
            streams: vec![NewStream {
                stream_index: 0,
                kind: "video".into(),
                ..Default::default()
            }],
            tags: Default::default(),
        })
    }
}

fn scan_settings() -> ScanSettings {
    ScanSettings {
        probe_workers: 2,
        walk_queue_capacity: 8,
        probe_timeout: Duration::from_secs(10),
        playback_cooldown: Duration::from_millis(1),
    }
}

/// Watching with a short wait for paths to settle, and no reconcile to muddy what's measured.
fn quick() -> WatchSettings {
    WatchSettings {
        quiet_for: Duration::from_millis(800),
        check_every: Duration::from_millis(100),
        reconcile_every: Duration::from_secs(3600),
        reconcile_at_start: false,
        refresh_every: Duration::from_secs(3600),
        ..WatchSettings::default()
    }
}

struct Running {
    status: Arc<WatchStatus>,
    stop: CancellationToken,
    task: tokio::task::JoinHandle<()>,
}

impl Running {
    async fn stop(self) {
        self.stop.cancel();
        self.task.await.unwrap();
    }
}

async fn start(
    fx: &Fixture,
    probe: Arc<dyn Probe>,
    settings: WatchSettings,
    bus: Option<mp_events::Bus>,
    network: bool,
) -> Running {
    let mut watcher = LibraryWatcher::new(
        fx.db.clone(),
        probe,
        PlaybackGate::default(),
        settings,
        Arc::new(scan_settings),
    )
    .with_network_check(Arc::new(move |_| network));
    if let Some(bus) = bus {
        watcher = watcher.with_events(bus);
    }
    let status = watcher.status();
    let stop = CancellationToken::new();
    let task = tokio::spawn(watcher.run(stop.clone()));
    // The folder is watched, or left to reconcile, before the test changes anything.
    let ready = status.clone();
    wait_for("the watcher to start", || {
        let ready = ready.clone();
        async move { ready.refreshes.load(Ordering::SeqCst) > 0 }
    })
    .await;
    Running { status, stop, task }
}

/// Waits until `check` holds, checking often, and fails the test at the deadline.
async fn wait_for<F, Fut>(what: &str, mut check: F) -> Duration
where
    F: FnMut() -> Fut,
    Fut: Future<Output = bool>,
{
    let started = Instant::now();
    loop {
        if check().await {
            return started.elapsed();
        }
        assert!(started.elapsed() < DEADLINE, "gave up waiting for {what}");
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

async fn is_stored(fx: &Fixture, relative: &str) -> bool {
    fx.db
        .file_state(&fx.folder_id, relative)
        .await
        .unwrap()
        .is_some()
}

async fn is_missing(fx: &Fixture, relative: &str) -> bool {
    let page = fx.db.files_page(&fx.library_id, None, 100).await.unwrap();
    page.iter()
        .any(|f| f.relative_path == relative && f.missing_since_ms.is_some())
}

fn write(root: &Path, relative: &str, body: &str) -> PathBuf {
    let path = root.join(relative);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, body).unwrap();
    path
}

/// Makes a file look as if it was last written a while ago, as a finished copy would.
fn age(path: &Path) {
    let file = std::fs::File::options().write(true).open(path).unwrap();
    file.set_modified(SystemTime::now() - Duration::from_secs(600))
        .unwrap();
}

fn drain(sub: &mut mp_events::Subscription) -> Vec<mp_events::ItemChange> {
    let mut out = Vec::new();
    while let Some(Some(next)) = futures_now(sub) {
        if let mp_events::Next::Event(event) = next
            && let mp_events::Event::ItemsChanged { items, .. } = &*event
        {
            out.extend(items.iter().cloned());
        }
    }
    out
}

/// The subscription's next event if one is already queued.
fn futures_now(sub: &mut mp_events::Subscription) -> Option<Option<mp_events::Next>> {
    let waker = std::task::Waker::noop();
    let mut cx = std::task::Context::from_waker(waker);
    let mut next = std::pin::pin!(sub.next());
    match next.as_mut().poll(&mut cx) {
        std::task::Poll::Ready(next) => Some(Some(next)),
        std::task::Poll::Pending => None,
    }
}

fn listen(bus: &mp_events::Bus) -> mp_events::Subscription {
    bus.subscribe(mp_events::Listener {
        user_id: "u".into(),
        profile_id: "p".into(),
        device_id: "d".into(),
    })
}

/// A new file on a local disk is stored, matched and told to apps well inside 10 s, with the
/// default wait for paths to settle.
#[tokio::test]
async fn a_new_file_on_a_local_disk_is_stored_within_seconds_and_apps_hear_of_it() {
    let fx = fixture().await;
    let bus = mp_events::Bus::new(1024);
    let mut sub = listen(&bus);
    let settings = WatchSettings {
        reconcile_at_start: false,
        ..WatchSettings::default()
    };
    let probe = Arc::new(SizeProbe::default());
    let running = start(&fx, probe.clone(), settings, Some(bus), false).await;
    assert_eq!(running.status.watched_folders.load(Ordering::SeqCst), 1);

    let path = "Quiet Hill (1998)/Quiet Hill (1998).mkv";
    write(&fx.root, path, "film");
    // Visible means stored and matched to an item, which is what an app lists.
    let took = wait_for("the new file to be stored and matched", || async {
        let state = fx.db.file_state(&fx.folder_id, path).await.unwrap();
        state.is_some_and(|s| s.item_id.is_some())
    })
    .await;
    assert!(took < Duration::from_secs(10), "took {took:?}");
    let item_id = fx
        .db
        .file_state(&fx.folder_id, path)
        .await
        .unwrap()
        .unwrap()
        .item_id
        .unwrap();
    // The scan's last report comes as it ends, just after the file is stored.
    let mut heard = Vec::new();
    wait_for("apps to hear of the new item", || {
        heard.extend(drain(&mut sub));
        let found = heard.iter().any(|c| c.item_id == item_id && c.added);
        async move { found }
    })
    .await;
    running.stop().await;
}

/// A file being copied in isn't probed until it stops growing, and then once, whole.
#[tokio::test]
async fn a_file_still_being_written_is_probed_only_once_it_stops_changing() {
    let fx = fixture().await;
    let probe = Arc::new(SizeProbe::default());
    let settings = WatchSettings {
        quiet_for: Duration::from_millis(1500),
        ..quick()
    };
    let running = start(&fx, probe.clone(), settings, None, false).await;

    let path = fx.root.join("Long Copy (2001).mkv");
    {
        use std::io::Write;
        let mut file = std::fs::File::create(&path).unwrap();
        // A slow copy: a chunk every 100 ms for 2 s, far more often than the 1.5 s the watcher
        // waits for a path to settle.
        for _ in 0..20 {
            file.write_all(&[7u8; 4096]).unwrap();
            file.flush().unwrap();
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
    let full = std::fs::metadata(&path).unwrap().len();
    wait_for("the copied file to be stored", || {
        is_stored(&fx, "Long Copy (2001).mkv")
    })
    .await;
    let stored = fx
        .db
        .file_state(&fx.folder_id, "Long Copy (2001).mkv")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.size_bytes as u64, full);
    let seen = probe.seen.lock().unwrap().clone();
    assert_eq!(
        seen,
        vec![("Long Copy (2001).mkv".to_string(), full)],
        "probed before the copy finished"
    );
    running.stop().await;
}

/// A deleted file is flagged as missing. Its item stays, with its other version and its watch
/// history, and apps hear that the item changed, not that it went.
#[tokio::test]
async fn a_deleted_file_is_flagged_and_its_item_keeps_its_other_file_and_watch_history() {
    let fx = fixture().await;
    let first = "Quiet Hill (1998)/Quiet Hill (1998).mkv";
    let second = "Quiet Hill (1998)/Quiet Hill (1998) {edition-Final Cut} - 2160p.mkv";
    write(&fx.root, first, "one");
    write(&fx.root, second, "two");
    let probe = Arc::new(SizeProbe::default());
    scan_library(
        &fx.db,
        probe.clone(),
        PlaybackGate::default(),
        &scan_settings(),
        &fx.library_id,
        &CancellationToken::new(),
        Arc::new(ScanProgress::default()),
    )
    .await
    .unwrap();
    let item_id = fx
        .db
        .file_state(&fx.folder_id, first)
        .await
        .unwrap()
        .unwrap()
        .item_id
        .unwrap();
    let other = fx
        .db
        .file_state(&fx.folder_id, second)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(other.item_id.as_deref(), Some(item_id.as_str()));
    let history = WatchState {
        position_secs: 1200,
        is_watched: 0,
        in_continue: 1,
        plays: 0,
        last_progress_ms: Some(1),
        last_activity_ms: 1,
    };
    let mut log = fx.db.sync_write(1).await.unwrap();
    log.put_watch_state(&item_id, &history).await.unwrap();
    log.commit().await.unwrap();

    let bus = mp_events::Bus::new(1024);
    let mut sub = listen(&bus);
    let running = start(&fx, probe, quick(), Some(bus), false).await;
    std::fs::remove_file(fx.root.join(second)).unwrap();
    wait_for("the deleted file to be flagged", || is_missing(&fx, second)).await;

    assert!(!is_missing(&fx, first).await);
    let item = fx.db.item(&item_id).await.unwrap().expect("the item stays");
    assert_eq!(item.id, item_id);
    assert_eq!(fx.db.watch_state(1, &item_id).await.unwrap(), Some(history));
    let mut heard = Vec::new();
    wait_for("apps to hear the item changed", || {
        heard.extend(drain(&mut sub));
        let found = heard.iter().any(|c| c.item_id == item_id && !c.added);
        async move { found }
    })
    .await;
    running.stop().await;
}

/// A file moved into a new subfolder keeps its row, its item and its probe, found by its
/// fingerprint, and nothing is left behind as missing.
#[tokio::test]
async fn a_file_renamed_into_a_subfolder_keeps_its_id_and_item() {
    let fx = fixture().await;
    let before = "Quiet Hill (1998).mkv";
    let after = "Quiet Hill (1998)/Quiet Hill (1998).mkv";
    write(&fx.root, before, "a film with enough bytes to fingerprint");
    let probe = Arc::new(SizeProbe::default());
    scan_library(
        &fx.db,
        probe.clone(),
        PlaybackGate::default(),
        &scan_settings(),
        &fx.library_id,
        &CancellationToken::new(),
        Arc::new(ScanProgress::default()),
    )
    .await
    .unwrap();
    let old = fx
        .db
        .file_state(&fx.folder_id, before)
        .await
        .unwrap()
        .unwrap();
    let probes_before = probe.seen.lock().unwrap().len();

    let running = start(&fx, probe.clone(), quick(), None, false).await;
    std::fs::create_dir_all(fx.root.join("Quiet Hill (1998)")).unwrap();
    std::fs::rename(fx.root.join(before), fx.root.join(after)).unwrap();
    wait_for("the file at its new path", || is_stored(&fx, after)).await;
    // The old path's own scan may come a moment later. It must find nothing to flag.
    wait_for("both paths to be scanned", || {
        let done = running.status.path_scans.load(Ordering::SeqCst);
        async move { done >= 1 }
    })
    .await;
    running.stop().await;

    let new = fx
        .db
        .file_state(&fx.folder_id, after)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(new.id, old.id);
    assert_eq!(new.item_id, old.item_id);
    assert!(!is_stored(&fx, before).await);
    assert!(!is_missing(&fx, after).await);
    assert_eq!(
        probe.seen.lock().unwrap().len(),
        probes_before,
        "probed again"
    );
}

/// A folder the watcher can't trust, such as a network share, isn't watched. Reconcile finds a
/// file added there, and leaves one that changed moments ago, as it may still be being copied.
#[tokio::test]
async fn a_missed_change_is_found_by_reconcile_and_a_busy_file_is_left_for_later() {
    let fx = fixture().await;
    let probe = Arc::new(SizeProbe::default());
    let settings = WatchSettings {
        reconcile_every: Duration::from_millis(300),
        // Five minutes: the earlier copy is ten minutes old, and the slowest test machine won't
        // take five minutes to get from writing the busy file to the end of this test.
        reconcile_busy_within: Duration::from_secs(300),
        ..quick()
    };
    let running = start(&fx, probe.clone(), settings, None, true).await;
    assert_eq!(running.status.watched_folders.load(Ordering::SeqCst), 0);
    assert_eq!(running.status.network_folders.load(Ordering::SeqCst), 1);

    age(&write(&fx.root, "Copied Earlier (2005).mkv", "done"));
    write(&fx.root, "Still Copying (2006).mkv", "half");
    wait_for("reconcile to find the new file", || {
        is_stored(&fx, "Copied Earlier (2005).mkv")
    })
    .await;
    // At least one more full pass, and the busy file is still left alone.
    let passes = running.status.full_scans.load(Ordering::SeqCst);
    wait_for("another reconcile", || {
        let now = running.status.full_scans.load(Ordering::SeqCst);
        async move { now > passes }
    })
    .await;
    assert!(!is_stored(&fx, "Still Copying (2006).mkv").await);
    let probed: Vec<String> = probe
        .seen
        .lock()
        .unwrap()
        .iter()
        .map(|(name, _)| name.clone())
        .collect();
    assert_eq!(probed, vec!["Copied Earlier (2005).mkv".to_string()]);
    running.stop().await;
}

/// A full scan, as reconcile runs, also tells apps which items lost a file, as changed.
#[tokio::test]
async fn a_full_scan_tells_apps_which_items_lost_a_file() {
    let fx = fixture().await;
    let kept = "Quiet Hill (1998)/Quiet Hill (1998).mkv";
    let gone = "Harbour Lights (2003)/Harbour Lights (2003).mkv";
    write(&fx.root, kept, "one");
    write(&fx.root, gone, "two");
    let probe: Arc<dyn Probe> = Arc::new(SizeProbe::default());
    let (settings, stop) = (scan_settings(), CancellationToken::new());
    let full = |events| {
        mp_scanner::scan_library_reporting(
            &fx.db,
            probe.clone(),
            PlaybackGate::default(),
            &settings,
            &fx.library_id,
            &stop,
            Arc::new(ScanProgress::default()),
            events,
        )
    };
    full(None).await.unwrap();
    let item_of = |relative: &'static str| {
        let db = fx.db.clone();
        let folder_id = fx.folder_id.clone();
        async move {
            db.file_state(&folder_id, relative)
                .await
                .unwrap()
                .unwrap()
                .item_id
                .unwrap()
        }
    };
    let lost = item_of(gone).await;
    std::fs::remove_file(fx.root.join(gone)).unwrap();

    let bus = mp_events::Bus::new(1024);
    let mut sub = listen(&bus);
    let events = mp_scanner::ScanEvents {
        bus,
        job_id: None,
        every: Duration::from_secs(60),
    };
    let summary = full(Some(events)).await.unwrap();
    assert_eq!(summary.newly_missing, 1);
    let heard = drain(&mut sub);
    assert_eq!(heard.len(), 1, "{heard:?}");
    assert_eq!(
        (heard[0].item_id.as_str(), heard[0].added),
        (lost.as_str(), false)
    );
    assert!(fx.db.item(&lost).await.unwrap().is_some());
}

/// A scan of some paths flags only what's missing under them: a gone file elsewhere, a sibling
/// folder whose name starts the same, and names with `%` and `_` are left alone.
#[tokio::test]
async fn a_scan_of_some_paths_flags_only_files_missing_under_them() {
    let fx = fixture().await;
    let names = [
        "Films/a.mkv",
        "Films/b.mkv",
        "Films2/c.mkv",
        "100% Wolf (2020).mkv",
        "100_ Wolf (2020).mkv",
    ];
    for name in names {
        write(&fx.root, name, name);
    }
    let probe: Arc<dyn Probe> = Arc::new(SizeProbe::default());
    scan_library(
        &fx.db,
        probe.clone(),
        PlaybackGate::default(),
        &scan_settings(),
        &fx.library_id,
        &CancellationToken::new(),
        Arc::new(ScanProgress::default()),
    )
    .await
    .unwrap();
    for name in names {
        std::fs::remove_file(fx.root.join(name)).unwrap();
    }
    let scope = |relative: &str| ScopePath {
        folder_id: fx.folder_id.clone(),
        relative: relative.into(),
    };
    let summary = scan_paths(
        &fx.db,
        probe,
        PlaybackGate::default(),
        &scan_settings(),
        &fx.library_id,
        vec![scope("Films"), scope("100% Wolf (2020).mkv")],
        Duration::ZERO,
        &CancellationToken::new(),
        None,
    )
    .await
    .unwrap();
    assert_eq!(summary.newly_missing, 3);
    for name in ["Films/a.mkv", "Films/b.mkv", "100% Wolf (2020).mkv"] {
        assert!(is_missing(&fx, name).await, "{name}");
    }
    for name in ["Films2/c.mkv", "100_ Wolf (2020).mkv"] {
        assert!(!is_missing(&fx, name).await, "{name}");
    }
}

/// Made-up `/proc/sys/fs/inotify` files, so the limit check runs on any system.
fn fake_limits(dir: &Path, watches: u64) {
    let inotify = dir.join("proc/sys/fs/inotify");
    std::fs::create_dir_all(&inotify).unwrap();
    std::fs::write(inotify.join("max_user_watches"), format!("{watches}\n")).unwrap();
    std::fs::write(inotify.join("max_user_instances"), "128\n").unwrap();
}

/// Health events heard so far, by status.
fn health_heard(sub: &mut mp_events::Subscription) -> Vec<&'static str> {
    let mut out = Vec::new();
    while let Some(Some(next)) = futures_now(sub) {
        if let mp_events::Next::Event(event) = next
            && let mp_events::Event::HealthChanged { check, status } = &*event
        {
            assert_eq!(*check, mp_events::HealthCheck::FileWatching);
            out.push(*status);
        }
    }
    out
}

/// A watcher that reads its limits from `proc_root`, with a short refresh.
fn limited_watcher(
    fx: &Fixture,
    proc_root: &Path,
    health: &WatchHealth,
    bus: mp_events::Bus,
) -> LibraryWatcher {
    LibraryWatcher::new(
        fx.db.clone(),
        Arc::new(SizeProbe::default()),
        PlaybackGate::default(),
        WatchSettings {
            refresh_every: Duration::from_millis(200),
            ..quick()
        },
        Arc::new(scan_settings),
    )
    .with_network_check(Arc::new(|_| false))
    .with_limit_source(LimitSource::Inotify {
        root: proc_root.to_path_buf(),
    })
    .with_health(health.clone())
    .with_events(bus)
}

/// When Linux refuses a watch at its limit, the folder is left to reconcile, the health report
/// says so with the fix, and admins hear of it. Once the limit is raised, the folder is watched
/// again with no restart, and they hear that too (SRV-048).
#[tokio::test]
async fn a_refused_watch_shows_on_the_health_report_and_a_raised_limit_clears_it() {
    let fx = fixture().await;
    std::fs::create_dir_all(fx.root.join("Films/One")).unwrap();
    let proc_root = tempfile::tempdir().unwrap();
    fake_limits(proc_root.path(), 100);
    let bus = mp_events::Bus::new(1024);
    let mut sub = listen(&bus);
    let health = WatchHealth::new();
    let refusing = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let watcher =
        limited_watcher(&fx, proc_root.path(), &health, bus).with_refusal_check(Arc::new({
            let refusing = refusing.clone();
            move |_| refusing.load(Ordering::SeqCst)
        }));
    let status = watcher.status();
    let stop = CancellationToken::new();
    let task = tokio::spawn(watcher.run(stop.clone()));

    wait_for("the refusal to show", || async {
        health.report().status == LimitStatus::Refused
    })
    .await;
    let report = health.report();
    assert_eq!(status.watched_folders.load(Ordering::SeqCst), 0);
    assert_eq!(report.refused_folders, 1);
    assert_eq!(report.limits.max_user_watches, Some(100));
    // The library folder, Films and One.
    assert_eq!(report.folders, Some(3));
    assert!(report.reconcile_covering);
    assert_eq!(report.reconcile_every, Some(Duration::from_secs(3600)));
    assert!(
        report.summary.contains("every 60 minutes"),
        "{}",
        report.summary
    );
    let fix = report.fix.expect("a fix");
    assert!(!fix.on_host);
    assert!(fix.file_lines[0].starts_with("fs.inotify.max_user_watches = "));
    assert_eq!(health_heard(&mut sub), vec!["refused"]);

    // The admin raises the limit, and the system would now take the watch.
    refusing.store(false, Ordering::SeqCst);
    fake_limits(proc_root.path(), 524_288);
    wait_for("the folder to be watched again", || async {
        health.report().status == LimitStatus::Ok
            && status.watched_folders.load(Ordering::SeqCst) == 1
    })
    .await;
    let report = health.report();
    assert_eq!(report.refused_folders, 0);
    assert!(!report.reconcile_covering);
    assert_eq!(report.fix, None);
    assert_eq!(health_heard(&mut sub), vec!["ok"]);

    stop.cancel();
    task.await.unwrap();
}

/// A limit below what the folders need, with headroom, is low before anything is refused.
#[tokio::test]
async fn a_limit_below_what_the_folders_need_is_low() {
    let fx = fixture().await;
    for n in 0..10 {
        std::fs::create_dir_all(fx.root.join(format!("Show/Season {n}"))).unwrap();
    }
    let proc_root = tempfile::tempdir().unwrap();
    // 12 folders need 12 + 1,024.
    fake_limits(proc_root.path(), 1035);
    let bus = mp_events::Bus::new(1024);
    let mut sub = listen(&bus);
    let health = WatchHealth::new();
    let watcher = limited_watcher(&fx, proc_root.path(), &health, bus);
    let status = watcher.status();
    let stop = CancellationToken::new();
    let task = tokio::spawn(watcher.run(stop.clone()));
    wait_for("the watcher to start", || async {
        status.refreshes.load(Ordering::SeqCst) > 0
    })
    .await;
    let report = health.report();
    assert_eq!(report.status, LimitStatus::Low);
    assert_eq!(report.folders, Some(12));
    assert_eq!(report.watches_needed, Some(1036));
    assert!(report.fix.is_some());
    assert!(!report.reconcile_covering);
    assert_eq!(health_heard(&mut sub), vec!["low"]);
    stop.cancel();
    task.await.unwrap();
}
