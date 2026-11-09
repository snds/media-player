//! Walks library folders and probes each media file, with back-pressure (SRV-041).
//!
//! The walker can only run ahead of the probe workers by a bounded queue. There is a fixed number
//! of workers, so a slow disk or slow probes slow the walk, and memory stays flat. Rescans skip
//! files whose size and time are unchanged, which also makes it cheap to restart a scan that gave
//! way to other work. A scan logs IDs and counts, never file names.
//!
//! A file at a path the database doesn't know might be a known file, moved or renamed (SRV-043).
//! The scan fingerprints it ([`fingerprint`]) and looks for a stored file in the same library with
//! the same fingerprint and size whose old path is gone. If there is one, that row moves to the new
//! path and keeps its ID, its probe results and its streams, so whatever points at the ID still
//! works. If the old path is still there, the new file is a copy, and gets a row of its own.
//!
//! Each video file in a film or show library is then matched to an item from local sources:
//! NFO files, its own tags and its name (SRV-050, in `mp-metadata`). A file keeps the item it has,
//! so a moved file keeps its item too. Matching runs again when a file is new, changed or moved,
//! or when its NFO files appear, go or change. Otherwise a rescan skips it.
//!
//! A scan given [`ScanEvents`] tells the event bus how it's going (SRV-022, SRV-044): its counts every
//! so often, and the items it added or changed since the last report, in one batch per library. So an
//! app sees items appear while a first scan is still running. Its first items go out the moment
//! they're stored, not at the next report. It also counts the files by name, ahead of the walk, so
//! its reports can say about how many are coming. Who may see each item is the API's business, not
//! the scanner's.
//!
//! A scan can also cover only some paths in a library ([`scan_paths`]): what the file watcher saw
//! change (SRV-042, in [`watcher`]). It walks only those paths, and flags as missing only the files
//! under them that it didn't find. One library is scanned by one scan at a time, whatever started it,
//! so a watcher's scan can't see a full scan's files as missing, or the other way round.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use mp_db::{Db, DbError, FileMatch, FileMove, NewStream, ProbedFile, new_id, now_ms};
use mp_jobs::{JobContext, JobError, JobHandler, Priority, Queue};
use mp_library::ContentType;
use mp_metadata::sidecar;
use mp_metadata::{EmbeddedTags, LocalInput};
use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex, mpsc, watch};
use tokio_util::sync::CancellationToken;

mod ffprobe;
pub mod fingerprint;
mod netfs;
pub mod watch_limit;
pub mod watcher;
pub use ffprobe::FfprobeProbe;

/// The job kind for a library scan.
pub const SCAN_JOB_KIND: &str = "library.scan";

/// How many stored files with one fingerprint a scan checks for a move. More than this are copies
/// of one file, and the rest are treated as new.
const MOVE_CANDIDATE_LIMIT: i64 = 16;

/// Facts about one media file. The shared `mediainfo` crate will replace these types when the
/// core workspace provides it, so that server and apps read tracks the same way.
#[derive(Debug, Clone, Default, PartialEq)]
#[allow(missing_docs)]
pub struct ProbeReport {
    pub container: Option<String>,
    pub duration_ms: Option<i64>,
    pub bit_rate_kbps: Option<i64>,
    pub streams: Vec<NewStream>,
    /// The container tags matching reads.
    pub tags: EmbeddedTags,
}

/// Why a probe failed.
#[derive(Debug, thiserror::Error)]
pub enum ProbeError {
    /// The file was rejected or couldn't be read. The scan records this and carries on.
    /// The code is stored and shown to admins, so it can't hold file names.
    #[error("the file could not be probed: {0}")]
    File(&'static str),
    /// The probe program itself couldn't run. No file is at fault, so the scan stops.
    #[error("the probe program could not run")]
    ToolUnavailable,
}

/// Reads facts from a media file. Files are untrusted input.
#[async_trait::async_trait]
pub trait Probe: Send + Sync {
    /// Probes one file. Must be safe to drop mid-way, which is how timeouts work.
    async fn probe(&self, path: &Path) -> Result<ProbeReport, ProbeError>;
}

/// Shared signal that playback is active, so scans slow right down.
///
/// `mp-api`'s playback holds it from the moment a start is admitted until the session ends
/// (`Playback::with_scan_gate`), and the server gives the same gate to its scans.
#[derive(Clone, Default)]
pub struct PlaybackGate {
    active: Arc<watch::Sender<u32>>,
}

/// Holds a playback session open on the gate until dropped.
pub struct PlaybackSession {
    active: Arc<watch::Sender<u32>>,
}

impl Drop for PlaybackSession {
    fn drop(&mut self) {
        self.active.send_modify(|n| *n = n.saturating_sub(1));
    }
}

impl PlaybackGate {
    /// Marks a session as started until the returned guard is dropped.
    pub fn session_started(&self) -> PlaybackSession {
        self.active.send_modify(|n| *n += 1);
        PlaybackSession {
            active: self.active.clone(),
        }
    }

    fn is_active(&self) -> bool {
        self.holders() > 0
    }

    /// How many starts and sessions hold the gate now.
    pub fn holders(&self) -> u32 {
        *self.active.borrow()
    }
}

/// Tunables for one scan.
#[derive(Debug, Clone)]
pub struct ScanSettings {
    /// How many probes run at once, when nothing is playing.
    pub probe_workers: usize,
    /// How many found files can wait for a worker before the walk pauses.
    pub walk_queue_capacity: usize,
    /// How long one probe may take.
    pub probe_timeout: Duration,
    /// The pause after each file while playback is active.
    pub playback_cooldown: Duration,
}

/// Live counters. Readable during a scan.
#[derive(Debug, Default)]
pub struct ScanProgress {
    /// Media files the walker found.
    pub walked: AtomicU64,
    /// Files a worker finished with, whatever the result.
    pub finished: AtomicU64,
    /// How many media files the scan covers in all, once a reporting scan has counted them by name.
    /// The count runs ahead of the walk, which waits on the probes, so it's known long before
    /// `walked` gets there.
    pub expected: std::sync::OnceLock<u64>,
}

/// What a scan did. Stored as the job's result, so it holds only counts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanSummary {
    /// Media files found on disk.
    pub files_seen: u64,
    /// Files probed successfully.
    pub probed: u64,
    /// Files skipped because they hadn't changed.
    pub unchanged: u64,
    /// Known files found at a new path, moved or renamed, that kept their ID. Not counted as
    /// unchanged. One that also needed probing again is counted as probed too.
    #[serde(default)]
    pub moved: u64,
    /// Files whose probe failed. They are recorded with a code.
    pub probe_failures: u64,
    /// Files in the database no longer on disk, flagged and not deleted.
    pub newly_missing: u64,
    /// Files skipped because their name isn't valid Unicode.
    pub unsupported_names: u64,
    /// Entries the walk couldn't read, such as a folder without permission.
    pub walk_errors: u64,
    /// Library folders that couldn't be reached at all.
    pub folders_unreachable: u64,
    /// Files matched to an item this scan, new or brought up to date. Files whose match was still
    /// good aren't counted.
    #[serde(default)]
    pub matched: u64,
    /// Video files that couldn't be placed, such as an episode with no number in its name.
    #[serde(default)]
    pub unmatched: u64,
    /// Files left for later because they changed moments ago, so they may still be being written.
    /// A stored one keeps its old facts and isn't flagged as missing.
    #[serde(default)]
    pub busy: u64,
}

/// A path to scan inside one library folder: a file, or a folder and everything below it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ScopePath {
    /// The library folder.
    pub folder_id: String,
    /// The path inside it as stored, joined with `/`. Empty for the whole folder.
    pub relative: String,
}

/// What one scan covers, and how it treats files that are still changing.
#[derive(Debug, Clone, Default)]
struct ScanPlan {
    /// `None` for every folder of the library.
    scope: Option<Vec<ScopePath>>,
    /// A file changed less than this long ago is left for later. Zero leaves none.
    busy_within: Duration,
}

type LockMap = std::collections::HashMap<String, Arc<Mutex<()>>>;

/// One scan per library at a time, across job scans and the watcher.
fn library_lock(library_id: &str) -> Arc<Mutex<()>> {
    static LOCKS: std::sync::OnceLock<std::sync::Mutex<LockMap>> = std::sync::OnceLock::new();
    let mut locks = LOCKS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    // Drops locks nobody holds or waits on, so the map stays as small as the libraries in use.
    locks.retain(|_, lock| Arc::strong_count(lock) > 1);
    locks.entry(library_id.to_string()).or_default().clone()
}

/// How a scan ended, other than finishing.
#[derive(Debug, thiserror::Error)]
pub enum ScanError {
    /// The library doesn't exist.
    #[error("library not found")]
    LibraryNotFound,
    /// The stop signal fired, so the scan ended early. Safe to run again.
    #[error("scan stopped early")]
    Stopped,
    /// The probe program couldn't run.
    #[error("the probe program could not run")]
    ProbeUnavailable,
    /// The database failed.
    #[error(transparent)]
    Db(#[from] DbError),
}

struct Candidate {
    folder_id: String,
    /// The library folder it was found in.
    root: Arc<PathBuf>,
    absolute: PathBuf,
    relative: String,
    size_bytes: i64,
    modified_at_ms: i64,
}

struct FolderWalk {
    folder_id: String,
    /// The path inside the folder this walk covered, or `None` for all of it.
    under: Option<String>,
    is_complete: bool,
}

#[derive(Default)]
struct Counters {
    probed: AtomicU64,
    unchanged: AtomicU64,
    moved: AtomicU64,
    probe_failures: AtomicU64,
    unsupported_names: AtomicU64,
    walk_errors: AtomicU64,
    folders_unreachable: AtomicU64,
    matched: AtomicU64,
    unmatched: AtomicU64,
    busy: AtomicU64,
}

/// Where a scan reports how it's going, and how often.
#[derive(Clone)]
pub struct ScanEvents {
    /// The bus.
    pub bus: mp_events::Bus,
    /// The scan's job, if it runs as one.
    pub job_id: Option<String>,
    /// How often counts and new items go out while the scan runs.
    pub every: Duration,
}

/// The most items one event carries. A bigger batch goes out as several.
const ITEMS_PER_EVENT: usize = 200;

/// Items matched since the last report, each once.
#[derive(Default)]
struct PendingItems {
    items: std::sync::Mutex<Vec<mp_events::ItemChange>>,
    /// Wakes the reporter when items arrive, so the first of them needn't wait for a report.
    arrived: tokio::sync::Notify,
}

impl PendingItems {
    fn add(&self, items: Vec<mp_db::MatchedItem>) {
        let mut pending = self.items.lock().unwrap_or_else(|e| e.into_inner());
        if !items.is_empty() {
            self.arrived.notify_one();
        }
        for item in items {
            match pending.iter_mut().find(|p| p.item_id == item.id) {
                Some(seen) => seen.added |= item.created,
                None => pending.push(mp_events::ItemChange {
                    item_id: item.id,
                    kind: item.kind.as_str().to_string(),
                    parent_id: item.parent_id,
                    added: item.created,
                }),
            }
        }
    }

    fn add_changed(&self, changes: Vec<mp_events::ItemChange>) {
        let mut pending = self.items.lock().unwrap_or_else(|e| e.into_inner());
        for change in changes {
            if !pending.iter().any(|p| p.item_id == change.item_id) {
                pending.push(change);
            }
        }
    }

    fn take(&self) -> Vec<mp_events::ItemChange> {
        std::mem::take(&mut *self.items.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

/// Sends what a running scan has to report.
struct Reporter {
    events: ScanEvents,
    library_id: String,
    progress: Arc<ScanProgress>,
    pending: Arc<PendingItems>,
}

impl Reporter {
    /// Sends the items waiting and the counts. Returns whether there were items.
    fn report(&self, state: mp_events::ScanState) -> bool {
        let walked = self.progress.walked.load(Ordering::Relaxed);
        // Never fewer than the walk found, if files came while it ran. A finished scan found them all.
        let expected = match (self.progress.expected.get(), state) {
            (Some(&counted), _) => Some(counted.max(walked)),
            (None, mp_events::ScanState::Finished) => Some(walked),
            (None, _) => None,
        };
        // Items first, so the last count comes after the last of them.
        let items = self.pending.take();
        for batch in items.chunks(ITEMS_PER_EVENT) {
            self.events.bus.publish(mp_events::Event::ItemsChanged {
                library_id: self.library_id.clone(),
                items: batch.to_vec(),
            });
        }
        self.events
            .bus
            .publish(mp_events::Event::ScanProgressed(mp_events::ScanProgress {
                library_id: self.library_id.clone(),
                job_id: self.events.job_id.clone(),
                state,
                files_seen: walked,
                files_done: self.progress.finished.load(Ordering::Relaxed),
                files_expected: expected,
            }));
        !items.is_empty()
    }

    /// Reports every `every` until `done`. The scan's first items go out the moment they're stored,
    /// not at the next report: on a first scan they're what the person is waiting for (SRV-044).
    async fn run_until(self, done: CancellationToken) -> Self {
        let mut told_items = false;
        let mut next = tokio::time::Instant::now() + self.events.every;
        loop {
            tokio::select! {
                () = done.cancelled() => return self,
                () = tokio::time::sleep_until(next) => {
                    told_items |= self.report(mp_events::ScanState::Running);
                    next = tokio::time::Instant::now() + self.events.every;
                }
                () = self.pending.arrived.notified(), if !told_items => {
                    told_items |= self.report(mp_events::ScanState::Running);
                    next = tokio::time::Instant::now() + self.events.every;
                }
            }
        }
    }
}

/// Scans one library until done or until `stop` fires.
pub async fn scan_library(
    db: &Db,
    probe: Arc<dyn Probe>,
    gate: PlaybackGate,
    settings: &ScanSettings,
    library_id: &str,
    stop: &CancellationToken,
    progress: Arc<ScanProgress>,
) -> Result<ScanSummary, ScanError> {
    scan_library_reporting(db, probe, gate, settings, library_id, stop, progress, None).await
}

/// [`scan_library`], telling the event bus how it's going when `events` is given: counts and new items
/// every so often while it runs, and once more when it ends, however it ends.
#[allow(clippy::too_many_arguments)]
pub async fn scan_library_reporting(
    db: &Db,
    probe: Arc<dyn Probe>,
    gate: PlaybackGate,
    settings: &ScanSettings,
    library_id: &str,
    stop: &CancellationToken,
    progress: Arc<ScanProgress>,
    events: Option<ScanEvents>,
) -> Result<ScanSummary, ScanError> {
    let plan = ScanPlan::default();
    scan_planned(
        db, probe, gate, settings, library_id, &plan, stop, progress, events,
    )
    .await
}

/// Scans only `paths` in a library: each a file, or a folder and all below it. A path that's gone
/// flags the files stored at or below it as missing; files elsewhere are left alone. A file changed
/// less than `busy_within` ago is left for later, as it may still be being written. Reports like
/// [`scan_library_reporting`] when `events` is given.
#[allow(clippy::too_many_arguments)]
pub async fn scan_paths(
    db: &Db,
    probe: Arc<dyn Probe>,
    gate: PlaybackGate,
    settings: &ScanSettings,
    library_id: &str,
    paths: Vec<ScopePath>,
    busy_within: Duration,
    stop: &CancellationToken,
    events: Option<ScanEvents>,
) -> Result<ScanSummary, ScanError> {
    let plan = ScanPlan {
        scope: Some(paths),
        busy_within,
    };
    let progress = Arc::new(ScanProgress::default());
    scan_planned(
        db, probe, gate, settings, library_id, &plan, stop, progress, events,
    )
    .await
}

/// A full scan of a library that leaves files changed less than `busy_within` ago for later. The
/// periodic reconcile uses it: on a network share, where no event says a copy is still going, it
/// mustn't probe a half-written file.
#[allow(clippy::too_many_arguments)]
pub async fn scan_library_settled(
    db: &Db,
    probe: Arc<dyn Probe>,
    gate: PlaybackGate,
    settings: &ScanSettings,
    library_id: &str,
    busy_within: Duration,
    stop: &CancellationToken,
    events: Option<ScanEvents>,
) -> Result<ScanSummary, ScanError> {
    let plan = ScanPlan {
        scope: None,
        busy_within,
    };
    let progress = Arc::new(ScanProgress::default());
    scan_planned(
        db, probe, gate, settings, library_id, &plan, stop, progress, events,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn scan_planned(
    db: &Db,
    probe: Arc<dyn Probe>,
    gate: PlaybackGate,
    settings: &ScanSettings,
    library_id: &str,
    plan: &ScanPlan,
    stop: &CancellationToken,
    progress: Arc<ScanProgress>,
    events: Option<ScanEvents>,
) -> Result<ScanSummary, ScanError> {
    // Waits for any other scan of this library to end first.
    let lock = library_lock(library_id);
    let _held = tokio::select! {
        held = lock.lock() => held,
        () = stop.cancelled() => return Err(ScanError::Stopped),
    };
    let Some(events) = events else {
        return scan_inner(
            db, probe, gate, settings, library_id, plan, stop, progress, None,
        )
        .await;
    };
    let pending = Arc::new(PendingItems::default());
    let reporter = Reporter {
        events,
        library_id: library_id.to_string(),
        progress: progress.clone(),
        pending: pending.clone(),
    };
    let done = CancellationToken::new();
    let reporting = tokio::spawn(reporter.run_until(done.clone()));
    let outcome = scan_inner(
        db,
        probe,
        gate,
        settings,
        library_id,
        plan,
        stop,
        progress,
        Some(pending),
    )
    .await;
    done.cancel();
    if let Ok(reporter) = reporting.await {
        reporter.report(match outcome {
            Ok(_) => mp_events::ScanState::Finished,
            Err(_) => mp_events::ScanState::Ended,
        });
    }
    outcome
}

#[allow(clippy::too_many_arguments)]
async fn scan_inner(
    db: &Db,
    probe: Arc<dyn Probe>,
    gate: PlaybackGate,
    settings: &ScanSettings,
    library_id: &str,
    plan: &ScanPlan,
    stop: &CancellationToken,
    progress: Arc<ScanProgress>,
    pending: Option<Arc<PendingItems>>,
) -> Result<ScanSummary, ScanError> {
    let Some(library) = db.library(library_id).await? else {
        return Err(ScanError::LibraryNotFound);
    };
    let content_type = ContentType::from_stored(&library.content_type);
    let folders = db.library_folders(library_id).await?;
    let scan_id = new_id("scan");
    let counters = Arc::new(Counters::default());
    // An inner token, so a worker hitting a fatal error can stop the others and the walk
    // without pretending the caller asked for it.
    let halt = stop.child_token();
    let count_stop = halt.child_token();
    let _count_ends = count_stop.clone().drop_guard();

    let (sender, receiver) = mpsc::channel::<Candidate>(settings.walk_queue_capacity.max(1));
    let walk = {
        let roots: Vec<WalkRoot> = folders
            .iter()
            .filter_map(|f| {
                let scopes = match &plan.scope {
                    None => None,
                    Some(paths) => {
                        let mine: Vec<String> = paths
                            .iter()
                            .filter(|p| p.folder_id == f.id)
                            .map(|p| p.relative.clone())
                            .collect();
                        if mine.is_empty() {
                            return None;
                        }
                        Some(mine)
                    }
                };
                Some(WalkRoot {
                    folder_id: f.id.clone(),
                    root: PathBuf::from(&f.path),
                    scopes,
                })
            })
            .collect();
        // A reporting scan also counts the files by name, ahead of the walk, so an app can say how
        // far it has to go (SRV-044). It stops when the scan does.
        if pending.is_some() {
            let (roots, progress, stop) = (roots.clone(), progress.clone(), count_stop.clone());
            tokio::task::spawn_blocking(move || {
                if let Some(total) = count_media_files(&roots, &stop) {
                    let _ = progress.expected.set(total);
                }
            });
        }
        let (progress, counters, halt) = (progress.clone(), counters.clone(), halt.clone());
        tokio::task::spawn_blocking(move || {
            walk_folders(roots, sender, &progress, &counters, &halt)
        })
    };

    let receiver = Arc::new(Mutex::new(receiver));
    let slow_lane = Arc::new(Mutex::new(()));
    let mut workers = tokio::task::JoinSet::new();
    for _ in 0..settings.probe_workers.max(1) {
        let context = WorkerContext {
            db: db.clone(),
            probe: probe.clone(),
            gate: gate.clone(),
            library_id: library_id.to_string(),
            content_type,
            scan_id: scan_id.clone(),
            receiver: receiver.clone(),
            slow_lane: slow_lane.clone(),
            halt: halt.clone(),
            counters: counters.clone(),
            progress: progress.clone(),
            pending: pending.clone(),
            probe_timeout: settings.probe_timeout,
            cooldown: settings.playback_cooldown,
            busy_within: plan.busy_within,
        };
        workers.spawn(context.run());
    }

    let mut failure = None;
    while let Some(joined) = workers.join_next().await {
        let outcome = match joined {
            Ok(outcome) => outcome,
            Err(_) => Err(ScanError::ProbeUnavailable),
        };
        if let Err(error) = outcome {
            halt.cancel();
            failure.get_or_insert(error);
        }
    }
    // Workers are done, so close the queue. A walk blocked on a full queue then ends.
    drop(receiver);
    let walks = walk.await.map_err(|_| ScanError::Stopped)?;

    if let Some(error) = failure {
        return Err(error);
    }
    if stop.is_cancelled() {
        return Err(ScanError::Stopped);
    }

    // Only a walk that saw everything can say a file has gone. An unplugged disk or a folder
    // without permission must not flag a whole library as missing.
    let mut newly_missing = 0;
    let mut lost_items = Vec::new();
    for folder in walks.iter().filter(|w| w.is_complete) {
        let now = now_ms();
        match folder.under.as_deref() {
            None | Some("") => {
                let flagged = db
                    .mark_files_missing(&folder.folder_id, &scan_id, now)
                    .await?;
                newly_missing += flagged;
                if flagged > 0 {
                    lost_items.extend(db.items_missing_since(&folder.folder_id, now).await?);
                }
            }
            Some(under) => {
                let (flagged, items) = db
                    .mark_files_missing_under(&folder.folder_id, under, &scan_id, now)
                    .await?;
                newly_missing += flagged;
                lost_items.extend(items);
            }
        }
    }
    // An item that lost a file is changed, not gone: it keeps its other files, its metadata and
    // its watch history. Apps hear of it so they can show it again.
    if let Some(pending) = &pending
        && !lost_items.is_empty()
    {
        lost_items.sort();
        lost_items.dedup();
        let mut changes = Vec::new();
        for item_id in lost_items {
            if let Some(item) = db.item(&item_id).await? {
                changes.push(mp_events::ItemChange {
                    item_id: item.id,
                    kind: item.kind,
                    parent_id: item.parent_id,
                    added: false,
                });
            }
        }
        pending.add_changed(changes);
    }
    Ok(ScanSummary {
        files_seen: progress.walked.load(Ordering::Relaxed),
        probed: counters.probed.load(Ordering::Relaxed),
        unchanged: counters.unchanged.load(Ordering::Relaxed),
        moved: counters.moved.load(Ordering::Relaxed),
        probe_failures: counters.probe_failures.load(Ordering::Relaxed),
        newly_missing,
        unsupported_names: counters.unsupported_names.load(Ordering::Relaxed),
        walk_errors: counters.walk_errors.load(Ordering::Relaxed),
        folders_unreachable: counters.folders_unreachable.load(Ordering::Relaxed),
        matched: counters.matched.load(Ordering::Relaxed),
        unmatched: counters.unmatched.load(Ordering::Relaxed),
        busy: counters.busy.load(Ordering::Relaxed),
    })
}

/// One library folder to walk, whole or in part.
#[derive(Clone)]
struct WalkRoot {
    folder_id: String,
    root: PathBuf,
    /// `None` for the whole folder; otherwise the paths inside it, as stored.
    scopes: Option<Vec<String>>,
}

fn walk_folders(
    roots: Vec<WalkRoot>,
    sender: mpsc::Sender<Candidate>,
    progress: &ScanProgress,
    counters: &Counters,
    halt: &CancellationToken,
) -> Vec<FolderWalk> {
    let mut results = Vec::new();
    for WalkRoot {
        folder_id,
        root,
        scopes,
    } in roots
    {
        let shared_root = Arc::new(root.clone());
        if !root.is_dir() {
            counters.folders_unreachable.fetch_add(1, Ordering::Relaxed);
            results.push(FolderWalk {
                folder_id,
                under: None,
                is_complete: false,
            });
            continue;
        }
        let walk = FolderWalker {
            folder_id: &folder_id,
            root: &root,
            shared_root: &shared_root,
            sender: &sender,
            progress,
            counters,
            halt,
        };
        match scopes {
            None => {
                let is_complete = walk.walk_from(&root);
                results.push(FolderWalk {
                    folder_id: folder_id.clone(),
                    under: None,
                    is_complete,
                });
            }
            Some(scopes) => {
                for under in scopes {
                    let is_complete = match scope_start(&root, &under) {
                        ScopeStart::Walk(start) => walk.walk_from(&start),
                        ScopeStart::Gone => true,
                        ScopeStart::Unknown => false,
                    };
                    results.push(FolderWalk {
                        folder_id: folder_id.clone(),
                        under: Some(under),
                        is_complete,
                    });
                }
            }
        }
    }
    results
}

/// How many media files a walk of `roots` would find, from their names alone: no file is opened
/// or read. `None` if `stop` fired first.
fn count_media_files(roots: &[WalkRoot], stop: &CancellationToken) -> Option<u64> {
    let mut total = 0u64;
    for WalkRoot { root, scopes, .. } in roots {
        if !root.is_dir() {
            continue;
        }
        let starts = match scopes {
            None => vec![root.clone()],
            Some(scopes) => scopes
                .iter()
                .filter_map(|under| match scope_start(root, under) {
                    ScopeStart::Walk(start) => Some(start),
                    ScopeStart::Gone | ScopeStart::Unknown => None,
                })
                .collect(),
        };
        for start in starts {
            for entry in media_walk(&start, root).flatten() {
                if stop.is_cancelled() {
                    return None;
                }
                if is_media_entry(&entry, root) {
                    total += 1;
                }
            }
        }
    }
    Some(total)
}

type MediaWalk = walkdir::FilterEntry<walkdir::IntoIter, fn(&walkdir::DirEntry) -> bool>;

/// Every entry under `start`, a path inside the library folder `root`, as a scan walks them: links
/// not followed, ignored names skipped.
fn media_walk(start: &Path, root: &Path) -> MediaWalk {
    fn is_kept(e: &walkdir::DirEntry) -> bool {
        e.depth() == 0
            || !e
                .file_name()
                .to_str()
                .is_some_and(mp_library::is_ignored_name)
    }
    // Symlinks aren't followed, so a link can't lead a scan outside the folder the admin chose
    // (threat model section 8, path traversal). A path inside the folder is checked for links on
    // the way by `scope_start`, and a link at the path itself isn't followed.
    walkdir::WalkDir::new(start)
        .follow_links(false)
        .follow_root_links(start == root)
        .into_iter()
        .filter_entry(is_kept as fn(&walkdir::DirEntry) -> bool)
}

/// Whether the walk takes this entry as a media file with a name it can store.
fn is_media_entry(entry: &walkdir::DirEntry, root: &Path) -> bool {
    entry.file_type().is_file()
        && mp_library::file_kind(entry.path()).is_some()
        && entry
            .path()
            .strip_prefix(root)
            .ok()
            .and_then(stored_relative)
            .is_some()
}

/// Where a walk of one path inside a library folder starts.
enum ScopeStart {
    /// The path is there and plainly inside the folder.
    Walk(PathBuf),
    /// Nothing is at the path that a full walk would find: it's gone, or a symlink or a file is
    /// where a folder was. Files stored under it are missing.
    Gone,
    /// It can't be read, or isn't a path a scan may visit. Nothing is concluded.
    Unknown,
}

/// Checks a stored relative path before a walk of it: each part a plain name that isn't ignored,
/// and each folder on the way a real folder, not a symlink, just as a full walk would go.
fn scope_start(root: &Path, under: &str) -> ScopeStart {
    if under.is_empty() {
        return ScopeStart::Walk(root.to_path_buf());
    }
    let parts: Vec<&str> = under.split('/').collect();
    if parts
        .iter()
        .any(|p| p.is_empty() || *p == "." || *p == ".." || mp_library::is_ignored_name(p))
    {
        return ScopeStart::Unknown;
    }
    let mut path = root.to_path_buf();
    for (index, part) in parts.iter().enumerate() {
        path.push(part);
        let is_last = index + 1 == parts.len();
        match std::fs::symlink_metadata(&path) {
            Ok(meta) if meta.file_type().is_symlink() => return ScopeStart::Gone,
            Ok(meta) if !is_last && !meta.is_dir() => return ScopeStart::Gone,
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return ScopeStart::Gone;
            }
            Err(_) => return ScopeStart::Unknown,
        }
    }
    ScopeStart::Walk(path)
}

struct FolderWalker<'a> {
    folder_id: &'a str,
    root: &'a Path,
    shared_root: &'a Arc<PathBuf>,
    sender: &'a mpsc::Sender<Candidate>,
    progress: &'a ScanProgress,
    counters: &'a Counters,
    halt: &'a CancellationToken,
}

impl FolderWalker<'_> {
    /// Walks `start`, the folder itself or a path inside it. Returns whether the walk saw
    /// everything there.
    fn walk_from(&self, start: &Path) -> bool {
        let mut is_complete = true;
        for entry in media_walk(start, self.root) {
            if self.halt.is_cancelled() {
                is_complete = false;
                break;
            }
            let entry = match entry {
                Ok(entry) => entry,
                Err(_) => {
                    self.counters.walk_errors.fetch_add(1, Ordering::Relaxed);
                    is_complete = false;
                    continue;
                }
            };
            if !entry.file_type().is_file() || mp_library::file_kind(entry.path()).is_none() {
                continue;
            }
            let Some(relative) = entry
                .path()
                .strip_prefix(self.root)
                .ok()
                .and_then(stored_relative)
            else {
                self.counters
                    .unsupported_names
                    .fetch_add(1, Ordering::Relaxed);
                continue;
            };
            let Ok(metadata) = entry.metadata() else {
                self.counters.walk_errors.fetch_add(1, Ordering::Relaxed);
                is_complete = false;
                continue;
            };
            let candidate = Candidate {
                folder_id: self.folder_id.to_string(),
                root: self.shared_root.clone(),
                absolute: entry.path().to_path_buf(),
                relative,
                size_bytes: i64::try_from(metadata.len()).unwrap_or(i64::MAX),
                modified_at_ms: metadata
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_millis() as i64),
            };
            self.progress.walked.fetch_add(1, Ordering::Relaxed);
            // This is the back-pressure: the walk waits here while the queue is full.
            if self.sender.blocking_send(candidate).is_err() {
                is_complete = false;
                break;
            }
        }
        is_complete
    }
}

struct WorkerContext {
    db: Db,
    probe: Arc<dyn Probe>,
    gate: PlaybackGate,
    library_id: String,
    content_type: ContentType,
    scan_id: String,
    receiver: Arc<Mutex<mpsc::Receiver<Candidate>>>,
    slow_lane: Arc<Mutex<()>>,
    halt: CancellationToken,
    counters: Arc<Counters>,
    progress: Arc<ScanProgress>,
    /// Where matched items wait for the next report, when the scan reports.
    pending: Option<Arc<PendingItems>>,
    probe_timeout: Duration,
    cooldown: Duration,
    /// See [`ScanPlan::busy_within`].
    busy_within: Duration,
}

impl WorkerContext {
    async fn run(self) -> Result<(), ScanError> {
        loop {
            // While playback runs, one worker at a time goes through the slow lane. A full stop
            // would leave a first scan frozen for the length of a film.
            let lane = if self.gate.is_active() {
                tokio::select! {
                    guard = self.slow_lane.lock() => Some(guard),
                    () = self.halt.cancelled() => return Ok(()),
                }
            } else {
                None
            };
            let next = {
                let mut receiver = tokio::select! {
                    guard = self.receiver.lock() => guard,
                    () = self.halt.cancelled() => return Ok(()),
                };
                tokio::select! {
                    item = receiver.recv() => item,
                    () = self.halt.cancelled() => None,
                }
            };
            let Some(candidate) = next else { return Ok(()) };
            let outcome = self.handle(candidate).await;
            self.progress.finished.fetch_add(1, Ordering::Relaxed);
            outcome?;
            if lane.is_some() {
                tokio::select! {
                    () = tokio::time::sleep(self.cooldown) => {}
                    () = self.halt.cancelled() => {}
                }
            }
        }
    }

    /// Whether the file changed so recently that it may still be being written. A time in the
    /// future, from a clock that's off on a network share, doesn't count, or the file would wait
    /// until that clock caught up.
    fn is_busy(&self, candidate: &Candidate) -> bool {
        let age_ms = now_ms() - candidate.modified_at_ms;
        !self.busy_within.is_zero()
            && (0..i64::try_from(self.busy_within.as_millis()).unwrap_or(i64::MAX))
                .contains(&age_ms)
    }

    async fn handle(&self, candidate: Candidate) -> Result<(), ScanError> {
        let mut known = self
            .db
            .file_state(&candidate.folder_id, &candidate.relative)
            .await?;
        if self.is_busy(&candidate) {
            // Left for later, as it is. A stored file is still there, so it isn't flagged.
            if let Some(known) = &known {
                self.db.mark_file_seen(&known.id, &self.scan_id).await?;
            }
            self.counters.busy.fetch_add(1, Ordering::Relaxed);
            return Ok(());
        }
        let mut fingerprint = None;
        let mut moved = false;
        if known.is_none() {
            // A path we haven't seen. It might be a known file that moved or was renamed.
            fingerprint = self.fingerprint_of(&candidate.absolute).await;
            if let Some(fp) = fingerprint.as_deref()
                && self.claim_move(&candidate, fp).await?
            {
                moved = true;
                self.counters.moved.fetch_add(1, Ordering::Relaxed);
                known = self
                    .db
                    .file_state(&candidate.folder_id, &candidate.relative)
                    .await?;
            }
        }
        if let Some(known) = &known {
            let is_same = known.size_bytes == candidate.size_bytes
                && known.modified_at_ms == candidate.modified_at_ms;
            // A timeout might be the machine being busy, so that one earns another try.
            let is_settled = known.probe_error_code.as_deref() != Some(ffprobe::TIMEOUT_CODE);
            if is_same && is_settled {
                // Files scanned before fingerprints existed get one, so a later move is caught.
                if known.fingerprint.is_none()
                    && let Some(fp) = self.fingerprint_of(&candidate.absolute).await
                {
                    self.db.set_file_fingerprint(&known.id, &fp).await?;
                }
                self.db.mark_file_seen(&known.id, &self.scan_id).await?;
                if !moved {
                    self.counters.unchanged.fetch_add(1, Ordering::Relaxed);
                }
                let tags = known
                    .embedded_tags_json
                    .as_deref()
                    .and_then(|json| serde_json::from_str(json).ok())
                    .unwrap_or_default();
                // A moved file is matched again, because its name changed. It keeps its item.
                let last = (!moved)
                    .then_some(known.match_signature.as_deref())
                    .flatten();
                self.keep_subtitles(&candidate, &known.id).await?;
                return self.match_file(&candidate, &known.id, &tags, last).await;
            }
            if fingerprint.is_none() {
                fingerprint = self.fingerprint_of(&candidate.absolute).await;
            }
        }
        let probed =
            tokio::time::timeout(self.probe_timeout, self.probe.probe(&candidate.absolute)).await;
        let (report, error_code) = match probed {
            Ok(Ok(report)) => (report, None),
            Ok(Err(ProbeError::File(code))) => (ProbeReport::default(), Some(code.to_string())),
            Ok(Err(ProbeError::ToolUnavailable)) => return Err(ScanError::ProbeUnavailable),
            Err(_) => (
                ProbeReport::default(),
                Some(ffprobe::TIMEOUT_CODE.to_string()),
            ),
        };
        let failed = error_code.is_some();
        let tags_json = (!report.tags.is_empty())
            .then(|| serde_json::to_string(&report.tags).ok())
            .flatten();
        let file_id = self
            .db
            .upsert_probed_file(ProbedFile {
                library_id: self.library_id.clone(),
                folder_id: candidate.folder_id.clone(),
                relative_path: candidate.relative.clone(),
                size_bytes: candidate.size_bytes,
                modified_at_ms: candidate.modified_at_ms,
                scan_id: self.scan_id.clone(),
                probed_at_ms: now_ms(),
                probe_error_code: error_code,
                fingerprint,
                embedded_tags_json: tags_json,
                container: report.container,
                duration_ms: report.duration_ms,
                bit_rate_kbps: report.bit_rate_kbps,
                streams: report.streams,
            })
            .await?;
        if failed {
            self.counters.probe_failures.fetch_add(1, Ordering::Relaxed);
            tracing::warn!(file_id = %file_id, "probe failed");
        } else {
            self.counters.probed.fetch_add(1, Ordering::Relaxed);
            tracing::debug!(file_id = %file_id, "probed");
        }
        self.keep_subtitles(&candidate, &file_id).await?;
        // New or changed, so always matched again. A file that can't be probed still gets an
        // item from its name and NFO, so it shows up, and says why it won't play.
        self.match_file(&candidate, &file_id, &report.tags, None)
            .await
    }

    /// Stores the subtitle files beside a video as they are now (SRV-100), on every scan that sees the
    /// video, changed or not. So a subtitle file added, changed or taken away beside an unchanged film
    /// is caught by the next scan of that film, and a film that moved takes the ones beside its new
    /// path. A folder that's slow to list leaves what's stored, for the next scan.
    async fn keep_subtitles(&self, candidate: &Candidate, file_id: &str) -> Result<(), ScanError> {
        if mp_library::file_kind(&candidate.absolute) != Some(mp_library::FileKind::Video) {
            return Ok(());
        }
        let root = candidate.root.clone();
        let relative = candidate.relative.clone();
        let Some(found) = self
            .off_thread(move || sidecar::subtitle_sidecars(&root, &relative))
            .await
        else {
            return Ok(());
        };
        self.db.replace_subtitle_sidecars(file_id, &found).await?;
        Ok(())
    }

    /// Matches one file to an item, unless `last`, the signature of its last match, shows that
    /// nothing it reads has changed.
    async fn match_file(
        &self,
        candidate: &Candidate,
        file_id: &str,
        tags: &EmbeddedTags,
        last: Option<&str>,
    ) -> Result<(), ScanError> {
        let Some(layout) = mp_metadata::layout_for(self.content_type, &candidate.relative) else {
            return Ok(());
        };
        let paths = sidecar::sidecar_paths(&candidate.root, &candidate.relative, layout);
        // The disk might be slow or gone. Then the match waits for the next scan.
        let Some((signature, paths)) = self
            .off_thread(move || (sidecar::signature(&paths), paths))
            .await
        else {
            return Ok(());
        };
        if last == Some(signature.as_str()) {
            return Ok(());
        }
        let Some(sidecars) = self.off_thread(move || sidecar::read(&paths)).await else {
            return Ok(());
        };
        let input = LocalInput {
            layout,
            relative_path: &candidate.relative,
            own_nfo: sidecars.own.as_ref(),
            show_nfo: sidecars.show.as_ref(),
            tags,
        };
        match mp_metadata::match_local(&input) {
            Some(found) => {
                let items = self
                    .db
                    .apply_file_match_items(&FileMatch {
                        file_id: file_id.to_string(),
                        library_id: self.library_id.clone(),
                        signature,
                        edition: found.edition,
                        target: found.target,
                    })
                    .await?;
                self.counters.matched.fetch_add(1, Ordering::Relaxed);
                tracing::debug!(file_id = %file_id, item_id = %items[0].id, "matched");
                if let Some(pending) = &self.pending {
                    pending.add(items);
                }
            }
            None => {
                self.db.set_match_signature(file_id, &signature).await?;
                self.counters.unmatched.fetch_add(1, Ordering::Relaxed);
                tracing::debug!(file_id = %file_id, "not matched to an item");
            }
        }
        Ok(())
    }

    /// Runs blocking file work with the probe's time limit. `None` if it didn't finish in time.
    async fn off_thread<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Option<T> {
        match tokio::time::timeout(self.probe_timeout, tokio::task::spawn_blocking(work)).await {
            Ok(Ok(value)) => Some(value),
            _ => None,
        }
    }

    /// The file's fingerprint, or `None` if it couldn't be read in time. A file without one is
    /// still scanned, it just can't be recognised after a move.
    async fn fingerprint_of(&self, path: &Path) -> Option<String> {
        let path = path.to_path_buf();
        let read = tokio::task::spawn_blocking(move || fingerprint::of_file(&path));
        match tokio::time::timeout(self.probe_timeout, read).await {
            Ok(Ok(Ok(value))) => Some(value),
            _ => None,
        }
    }

    /// Moves a stored file with this fingerprint to the candidate's path, if its old path is gone.
    /// Returns whether one moved.
    async fn claim_move(
        &self,
        candidate: &Candidate,
        fingerprint: &str,
    ) -> Result<bool, ScanError> {
        let options = self
            .db
            .move_candidates(
                &self.library_id,
                fingerprint,
                candidate.size_bytes,
                MOVE_CANDIDATE_LIMIT,
            )
            .await?;
        for old in options {
            let (folder, relative) = (PathBuf::from(&old.folder_path), old.relative_path.clone());
            // A folder taken out of the library is gone from it, whatever is still on disk there.
            let gone = old.folder_removed_at_ms != 0
                || tokio::task::spawn_blocking(move || is_gone(&folder, &relative))
                    .await
                    .unwrap_or(false);
            if !gone {
                continue;
            }
            let change = FileMove {
                file_id: &old.id,
                from_folder_id: &old.folder_id,
                from_relative_path: &old.relative_path,
                to_folder_id: &candidate.folder_id,
                to_relative_path: &candidate.relative,
                modified_at_ms: candidate.modified_at_ms,
                scan_id: &self.scan_id,
            };
            // Another worker may have claimed it first. Then the next option is tried.
            if self.db.relocate_file(change).await? {
                tracing::info!(file_id = %old.id, "known file found at a new path");
                return Ok(true);
            }
        }
        Ok(false)
    }
}

/// A path inside a library folder in the one form the database stores on every system: its parts
/// joined with `/`. Windows would otherwise give `sub\file.mkv`, which matches no row written as
/// `sub/file.mkv`, shows a different path in the API, and doesn't survive moving the database to
/// another system. Parts are joined, not characters replaced, because on Linux and macOS `\` is an
/// ordinary character in a name. `None` for a name that isn't valid Unicode, or a path that isn't
/// plainly inside the folder.
pub fn stored_relative(relative: &Path) -> Option<String> {
    let mut parts = Vec::new();
    for component in relative.components() {
        match component {
            std::path::Component::Normal(part) => parts.push(part.to_str()?),
            std::path::Component::CurDir => {}
            _ => return None,
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// True only when the file's folder is there and the file isn't. An unplugged disk or a folder
/// that can't be read says nothing, so its files can't be handed to another path. Any error other
/// than "not found" counts as still there.
fn is_gone(folder: &Path, relative: &str) -> bool {
    if !folder.is_dir() {
        return false;
    }
    matches!(
        std::fs::symlink_metadata(folder.join(relative)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound
    )
}

#[derive(Serialize, Deserialize)]
struct ScanPayload {
    library_id: String,
}

/// Queues a scan of a library. If one is already queued or running, returns that job.
pub async fn enqueue_scan(queue: &Queue, library_id: &str) -> Result<mp_db::JobRow, DbError> {
    let payload = serde_json::json!(ScanPayload {
        library_id: library_id.to_string()
    });
    queue
        .enqueue(
            SCAN_JOB_KIND,
            Priority::Scan,
            payload,
            Some(format!("scan:{library_id}")),
        )
        .await
}

/// Runs scan jobs from the queue.
pub struct ScanJobHandler {
    db: Db,
    config: mp_config::ConfigHandle,
    probe: Option<Arc<dyn Probe>>,
    gate: PlaybackGate,
    events: Option<mp_events::Bus>,
}

/// How often a scan job reports, while it runs. Well inside SRV-022's target of 1 s from a scan
/// storing an item to an app hearing of it.
pub const SCAN_REPORT_EVERY: Duration = Duration::from_millis(500);

impl ScanJobHandler {
    /// `probe` is `None` when no probe program is configured, and scans then fail with a code
    /// that says so.
    pub fn new(
        db: Db,
        config: mp_config::ConfigHandle,
        probe: Option<Arc<dyn Probe>>,
        gate: PlaybackGate,
    ) -> Self {
        Self {
            db,
            config,
            probe,
            gate,
            events: None,
        }
    }

    /// Scans report to this bus: counts and new items every [`SCAN_REPORT_EVERY`], and once at the end.
    pub fn with_events(mut self, bus: mp_events::Bus) -> Self {
        self.events = Some(bus);
        self
    }

    /// A scan's tunables from the server's settings. The watcher's scans use the same ones.
    pub fn settings_from(config: &mp_config::Config) -> ScanSettings {
        ScanSettings {
            probe_workers: config.probe_workers,
            walk_queue_capacity: config.walk_queue_capacity,
            probe_timeout: Duration::from_secs(config.probe_timeout_secs),
            playback_cooldown: Duration::from_millis(250),
        }
    }
}

#[async_trait::async_trait]
impl JobHandler for ScanJobHandler {
    async fn run(&self, job: &mp_db::JobRow, ctx: &JobContext) -> Result<Option<String>, JobError> {
        let payload: ScanPayload = serde_json::from_str(&job.payload_json)
            .map_err(|_| JobError::Permanent("SCAN.BAD_PAYLOAD".into()))?;
        let Some(probe) = self.probe.clone() else {
            return Err(JobError::Permanent("SCAN.PROBE_NOT_CONFIGURED".into()));
        };
        let settings = Self::settings_from(&self.config.get());
        let events = self.events.clone().map(|bus| ScanEvents {
            bus,
            job_id: Some(job.id.clone()),
            every: SCAN_REPORT_EVERY,
        });
        let summary = scan_library_reporting(
            &self.db,
            probe,
            self.gate.clone(),
            &settings,
            &payload.library_id,
            &ctx.stop_token(),
            Arc::new(ScanProgress::default()),
            events,
        )
        .await
        .map_err(|error| match error {
            ScanError::Stopped => JobError::Yielded,
            ScanError::LibraryNotFound => JobError::Permanent("LIBRARY.NOT_FOUND".into()),
            ScanError::ProbeUnavailable => JobError::Retryable("SCAN.PROBE_UNAVAILABLE".into()),
            ScanError::Db(error) => {
                tracing::error!(%error, "scan database error");
                JobError::Retryable("SCAN.DATABASE_ERROR".into())
            }
        })?;
        tracing::info!(
            job_id = %job.id,
            files_seen = summary.files_seen,
            probed = summary.probed,
            unchanged = summary.unchanged,
            moved = summary.moved,
            probe_failures = summary.probe_failures,
            newly_missing = summary.newly_missing,
            matched = summary.matched,
            unmatched = summary.unmatched,
            "scan finished"
        );
        Ok(serde_json::to_string(&summary).ok())
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::stored_relative;

    /// Built from parts with `join`, so the path uses whatever separator this system does. The
    /// stored form must come out the same on every system.
    #[test]
    fn paths_are_stored_with_forward_slashes_on_every_system() {
        let nested = Path::new("Films").join("Quiet Hill (1998)").join("a.mkv");
        assert_eq!(
            stored_relative(&nested).as_deref(),
            Some("Films/Quiet Hill (1998)/a.mkv")
        );
        assert_eq!(
            stored_relative(Path::new("a.mkv")).as_deref(),
            Some("a.mkv")
        );
        assert_eq!(
            stored_relative(&Path::new(".").join("b").join("a.mkv")).as_deref(),
            Some("b/a.mkv")
        );
        assert_eq!(stored_relative(&Path::new("..").join("a.mkv")), None);
        assert_eq!(stored_relative(Path::new("")), None);
    }

    /// On Windows `\` divides parts. Elsewhere it's an ordinary character, and a name holding one
    /// keeps it, so the fix can't be a plain character swap.
    #[test]
    fn a_backslash_is_a_separator_only_where_the_system_says_so() {
        let stored = stored_relative(Path::new(r"dir\a.mkv")).unwrap();
        if cfg!(windows) {
            assert_eq!(stored, "dir/a.mkv");
        } else {
            assert_eq!(stored, r"dir\a.mkv");
        }
    }
}
