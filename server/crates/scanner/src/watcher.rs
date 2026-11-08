//! Watches library folders for changes, and walks every library now and then (SRV-042).
//!
//! **Watching.** Each library folder on a local disk is watched with the `notify` crate: inotify on
//! Linux, FSEvents on macOS, ReadDirectoryChangesW on Windows. An event only says that something
//! changed at a path. The watcher waits until that path has stopped changing, its size and time
//! the same for [`WatchSettings::quiet_for`], so a file still being copied is never probed half
//! written. Then it scans just that path with [`crate::scan_paths`]: a new file is probed and
//! matched, a changed one probed again, a gone one flagged as missing, and a file that turns up at
//! a new path keeps its row, its item and so its watch history through its fingerprint (SRV-043).
//! A path whose folder still has something changing waits for it, so a folder being copied in is
//! scanned once, when it's all there.
//!
//! **Reconcile.** Every [`WatchSettings::reconcile_every`], and once at start, each library gets a
//! full scan that leaves files changed in the last [`WatchSettings::reconcile_busy_within`] alone.
//! It finds whatever the watcher missed: changes made while the server was off, an event queue
//! that overflowed, or a watch the system refused.
//!
//! **Network folders.** SMB and NFS don't tell a client about changes other machines make, so a
//! watcher there hears only some of them. Folders on a network filesystem are found by asking the
//! system ([`is_network_folder`]) and aren't watched. Reconcile is their only way in, so a new file
//! there shows up within one reconcile cycle. `scan.watch = false` turns watching off everywhere.
//!
//! **Back-pressure.** Every scan goes through the scanner's bounded walk and probe pool, and gives
//! way to playback the same way a job scan does, through the [`PlaybackGate`]. One scan runs at a
//! time, and one library is never scanned by two scans at once. Events wait in a bounded queue: if
//! it fills, the backlog is dropped and each library gets a full scan instead.
//!
//! **Limits.** Linux's inotify can run out of watches. The watcher reads the limit, counts the
//! folders it has to watch, and records each refusal, and keeps a report for the admin overview's
//! health card ([`crate::watch_limit`], SRV-048). When the limit is raised after a refusal, the
//! folders it refused are watched again within one refresh, with no restart.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime};

use mp_db::Db;
use notify::event::{AccessKind, AccessMode};
use notify::{EventKind, RecursiveMode, Watcher as _};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

pub use crate::netfs::is_network_folder;
use crate::watch_limit::{self, InotifyLimits, LimitSource, Measured, Refusal, WatchHealth};
use crate::{
    PlaybackGate, Probe, SCAN_REPORT_EVERY, ScanEvents, ScanSettings, ScopePath,
    scan_library_settled, scan_paths, stored_relative,
};

/// How many filesystem events can wait. Beyond this, the watcher stops counting paths and scans
/// whole libraries instead.
const EVENT_QUEUE: usize = 4096;

/// How many changed paths the watcher keeps track of before it gives up on them and scans the
/// whole library instead.
const MAX_PENDING_PATHS: usize = 10_000;

/// How long asking the system about a folder may take. A dead network mount can hang.
const FOLDER_CHECK_TIMEOUT: Duration = Duration::from_secs(10);

/// Tunables for watching and reconciling.
#[derive(Debug, Clone)]
pub struct WatchSettings {
    /// Watch local folders for changes. When off, only reconcile finds them.
    pub watch: bool,
    /// How long a changed path must stay the same, size and time, before it's scanned.
    pub quiet_for: Duration,
    /// How often changed paths are checked.
    pub check_every: Duration,
    /// How often every library gets a full scan.
    pub reconcile_every: Duration,
    /// Whether the first reconcile runs at start, which finds changes made while the server was off.
    pub reconcile_at_start: bool,
    /// A reconcile leaves a file changed less than this long ago for the next one.
    pub reconcile_busy_within: Duration,
    /// How often the list of libraries and folders is read again.
    pub refresh_every: Duration,
    /// More changed paths than this in one folder, and the whole folder is scanned instead.
    pub max_paths_per_folder: usize,
}

impl Default for WatchSettings {
    fn default() -> Self {
        Self {
            watch: true,
            quiet_for: Duration::from_secs(2),
            check_every: Duration::from_millis(500),
            reconcile_every: Duration::from_secs(15 * 60),
            reconcile_at_start: true,
            reconcile_busy_within: Duration::from_secs(10),
            refresh_every: Duration::from_secs(30),
            max_paths_per_folder: 64,
        }
    }
}

/// Counters that show what the watcher has done. Tests wait on them.
#[derive(Debug, Default)]
pub struct WatchStatus {
    /// Library folders being watched right now.
    pub watched_folders: AtomicU64,
    /// Library folders left to reconcile because they're on a network filesystem.
    pub network_folders: AtomicU64,
    /// Times the library list was read.
    pub refreshes: AtomicU64,
    /// Scans of changed paths that ended.
    pub path_scans: AtomicU64,
    /// Full scans that ended, from reconcile or an overflow.
    pub full_scans: AtomicU64,
}

/// Decides whether a folder is on a network filesystem.
pub type NetworkCheck = Arc<dyn Fn(&Path) -> bool + Send + Sync>;

/// Decides whether the system refuses to watch a folder, standing in for Linux at its watch limit.
pub type RefusalCheck = Arc<dyn Fn(&Path) -> bool + Send + Sync>;

/// Watches every library and reconciles them. Run it with [`LibraryWatcher::run`].
pub struct LibraryWatcher {
    db: Db,
    probe: Arc<dyn Probe>,
    gate: PlaybackGate,
    settings: WatchSettings,
    scan_settings: Arc<dyn Fn() -> ScanSettings + Send + Sync>,
    events: Option<mp_events::Bus>,
    is_network: NetworkCheck,
    status: Arc<WatchStatus>,
    limit_source: LimitSource,
    health: WatchHealth,
    refuses: Option<RefusalCheck>,
}

/// One library folder the watcher knows.
struct Folder {
    library_id: String,
    /// The path as stored, which scans walk.
    root: PathBuf,
    /// The path with links resolved, as events name it.
    resolved: Option<PathBuf>,
    is_watched: bool,
    is_network: bool,
    /// The system refused to watch it, such as when Linux's inotify limit is reached. It isn't
    /// tried again until the limit is raised or the server restarts, so the log doesn't fill with
    /// the same warning.
    watch_refused: bool,
    /// The refusal was a limit being reached, not, say, a folder that can't be read.
    limit_refused: bool,
}

/// What the watcher knows about the system's watch limits (SRV-048).
#[derive(Default)]
struct Limits {
    /// The limits, as last read.
    system: InotifyLimits,
    in_container: bool,
    /// Folders inside the local library folders, as last counted.
    folders: Option<u64>,
    /// Count them again at the next refresh.
    recount: bool,
    /// Refusals not tied to one library folder.
    other_refusals: u64,
    /// The last limit reached.
    refusal: Option<Refusal>,
    /// The watch limit when it was last reached. A higher one means it was raised.
    watches_at_refusal: Option<u64>,
}

/// What a path looked like the last time it was checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Snapshot {
    is_dir: bool,
    len: u64,
    modified: Option<SystemTime>,
}

/// A changed path, waiting to stay the same for long enough.
struct Pending {
    library_id: String,
    /// `None` until it's first checked, or when it's gone.
    snapshot: Option<Option<Snapshot>>,
    changed_at: Instant,
}

/// What a library waits to have scanned.
#[derive(Default)]
struct Queued {
    full: bool,
    paths: BTreeSet<ScopePath>,
}

/// The watcher's working state, owned by its loop.
struct State {
    folders: BTreeMap<String, Folder>,
    /// Keyed by folder ID and stored relative path.
    pending: HashMap<(String, String), Pending>,
    queued: BTreeMap<String, Queued>,
    limits: Limits,
}

impl LibraryWatcher {
    /// A watcher over every library in `db`. `scan_settings` is read at each scan, so a changed
    /// setting counts from the next one.
    pub fn new(
        db: Db,
        probe: Arc<dyn Probe>,
        gate: PlaybackGate,
        settings: WatchSettings,
        scan_settings: Arc<dyn Fn() -> ScanSettings + Send + Sync>,
    ) -> Self {
        Self {
            db,
            probe,
            gate,
            settings,
            scan_settings,
            events: None,
            is_network: Arc::new(is_network_folder),
            status: Arc::default(),
            limit_source: LimitSource::for_this_system(),
            health: WatchHealth::new(),
            refuses: None,
        }
    }

    /// Keeps the file watching health report here, for the API to read (SRV-048).
    pub fn with_health(mut self, health: WatchHealth) -> Self {
        self.health = health;
        self
    }

    /// Replaces where the watch limits are read from. Tests use it to read made-up `/proc` files.
    pub fn with_limit_source(mut self, source: LimitSource) -> Self {
        self.limit_source = source;
        self
    }

    /// Makes the system seem to refuse watching the folders `check` picks, as Linux does at its
    /// watch limit. Tests use it, since a real refusal needs Linux and a lowered limit.
    pub fn with_refusal_check(mut self, check: RefusalCheck) -> Self {
        self.refuses = Some(check);
        self
    }

    /// Scans report to this bus, so apps see items appear, change and lose files as it happens.
    pub fn with_events(mut self, bus: mp_events::Bus) -> Self {
        self.events = Some(bus);
        self
    }

    /// Replaces the network filesystem check. Tests use it to treat a local folder as a share.
    pub fn with_network_check(mut self, check: NetworkCheck) -> Self {
        self.is_network = check;
        self
    }

    /// What the watcher has done so far.
    pub fn status(&self) -> Arc<WatchStatus> {
        self.status.clone()
    }

    /// Watches and reconciles until `stop` fires. A scan running then is stopped too.
    pub async fn run(self, stop: CancellationToken) {
        let (sender, mut receiver) = mpsc::channel::<notify::Result<notify::Event>>(EVENT_QUEUE);
        let overflowed = Arc::new(AtomicBool::new(false));
        let mut state = State {
            folders: BTreeMap::new(),
            pending: HashMap::new(),
            queued: BTreeMap::new(),
            limits: Limits::default(),
        };
        let mut watcher = if self.settings.watch {
            let overflow = overflowed.clone();
            let made = notify::recommended_watcher(move |event| {
                // Never blocks the system's thread. A full queue means some paths were lost, so
                // every library gets a full scan instead.
                if sender.try_send(event).is_err() {
                    overflow.store(true, Ordering::Relaxed);
                }
            });
            match made {
                Ok(watcher) => Some(watcher),
                Err(error) => {
                    tracing::warn!(%error, "file watching isn't available, so only reconcile finds changes");
                    if let Some(refusal) = Refusal::of(&error) {
                        state.limits.other_refusals += 1;
                        state.limits.refusal = Some(refusal);
                    }
                    None
                }
            }
        } else {
            None
        };
        watcher = self.refresh(&mut state, watcher).await;
        if self.settings.reconcile_at_start {
            self.queue_full_for_all(&mut state);
        }

        let mut check = tokio::time::interval(self.settings.check_every);
        check.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let start = tokio::time::Instant::now();
        let mut reconcile = tokio::time::interval_at(
            start + self.settings.reconcile_every,
            self.settings.reconcile_every,
        );
        reconcile.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut refresh = tokio::time::interval_at(
            start + self.settings.refresh_every,
            self.settings.refresh_every,
        );
        refresh.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut running: Option<JoinHandle<Retry>> = None;

        loop {
            if running.is_none()
                && let Some((library_id, queued)) = state.queued.pop_first()
            {
                running = Some(self.start_scan(library_id, queued, &state, &stop));
            }
            tokio::select! {
                () = stop.cancelled() => break,
                Some(event) = receiver.recv() => self.note_event(&mut state, event),
                _ = check.tick() => {
                    if overflowed.swap(false, Ordering::Relaxed) {
                        tracing::warn!("too many file changes at once, so every library gets a full scan");
                        state.pending.clear();
                        while receiver.try_recv().is_ok() {}
                        self.queue_full_for_all(&mut state);
                    }
                    self.check_pending(&mut state).await;
                }
                _ = reconcile.tick() => {
                    self.queue_full_for_all(&mut state);
                    // Libraries grow, so the folders are counted again for the limit check.
                    state.limits.recount = true;
                }
                _ = refresh.tick() => watcher = self.refresh(&mut state, watcher).await,
                ended = async { running.as_mut().expect("guarded").await }, if running.is_some() => {
                    running = None;
                    if let Ok(Some(retry)) = ended {
                        retry_later(&mut state, retry);
                    }
                }
            }
        }
        drop(watcher);
        if let Some(scan) = running {
            let _ = scan.await;
        }
    }

    /// Starts one library's queued scan.
    fn start_scan(
        &self,
        library_id: String,
        queued: Queued,
        state: &State,
        stop: &CancellationToken,
    ) -> JoinHandle<Retry> {
        let db = self.db.clone();
        let probe = self.probe.clone();
        let gate = self.gate.clone();
        let settings = (self.scan_settings)();
        let status = self.status.clone();
        let stop = stop.child_token();
        let events = self.events.clone().map(|bus| ScanEvents {
            bus,
            job_id: None,
            every: SCAN_REPORT_EVERY,
        });
        let paths = (!queued.full).then(|| {
            collapse(
                queued.paths,
                self.settings.max_paths_per_folder,
                |folder_id| state.folders.contains_key(folder_id),
            )
        });
        let reconcile_busy = self.settings.reconcile_busy_within;
        // The watcher waited for these paths to settle, so only a file written to since then, whose
        // event is still on its way, is left for later.
        let paths_busy = self.settings.quiet_for / 2;
        tokio::spawn(async move {
            let mut retry = None;
            let outcome = match paths {
                None => {
                    let outcome = scan_library_settled(
                        &db,
                        probe,
                        gate,
                        &settings,
                        &library_id,
                        reconcile_busy,
                        &stop,
                        events,
                    )
                    .await;
                    status.full_scans.fetch_add(1, Ordering::Relaxed);
                    outcome
                }
                Some(paths) if paths.is_empty() => return None,
                Some(paths) => {
                    let outcome = scan_paths(
                        &db,
                        probe,
                        gate,
                        &settings,
                        &library_id,
                        paths.clone(),
                        paths_busy,
                        &stop,
                        events,
                    )
                    .await;
                    status.path_scans.fetch_add(1, Ordering::Relaxed);
                    // A file was written to again after it settled. Its paths wait to settle once
                    // more, rather than for the next reconcile.
                    if outcome.as_ref().is_ok_and(|s| s.busy > 0) {
                        retry = Some((library_id.clone(), paths));
                    }
                    outcome
                }
            };
            match outcome {
                Ok(summary) => tracing::debug!(
                    library_id = %library_id,
                    probed = summary.probed,
                    moved = summary.moved,
                    newly_missing = summary.newly_missing,
                    busy = summary.busy,
                    "watcher scan finished"
                ),
                Err(crate::ScanError::Stopped) => {}
                Err(error) => {
                    tracing::warn!(library_id = %library_id, %error, "watcher scan failed");
                }
            }
            retry
        })
    }

    fn queue_full_for_all(&self, state: &mut State) {
        let libraries: BTreeSet<String> = state
            .folders
            .values()
            .map(|f| f.library_id.clone())
            .collect();
        for library_id in libraries {
            self.queue_full(state, &library_id);
        }
    }

    fn queue_full(&self, state: &mut State, library_id: &str) {
        state.pending.retain(|_, p| p.library_id != library_id);
        let queued = state.queued.entry(library_id.to_string()).or_default();
        queued.full = true;
        queued.paths.clear();
    }

    /// Reads the libraries and their folders again, and watches the ones that are new.
    async fn refresh(
        &self,
        state: &mut State,
        mut watcher: Option<notify::RecommendedWatcher>,
    ) -> Option<notify::RecommendedWatcher> {
        let listed = match list_folders(&self.db).await {
            Ok(listed) => listed,
            Err(error) => {
                tracing::warn!(%error, "couldn't read the libraries to watch");
                return watcher;
            }
        };
        self.read_limits(state).await;
        let raised = self.retry_if_limit_raised(state, watcher.as_mut());
        let mut changed = raised;
        // Folders that went away stop being watched.
        let gone: Vec<String> = state
            .folders
            .keys()
            .filter(|id| !listed.iter().any(|(_, folder_id, _)| folder_id == *id))
            .cloned()
            .collect();
        for folder_id in gone {
            if let Some(folder) = state.folders.remove(&folder_id)
                && folder.is_watched
                && let (Some(watcher), Some(resolved)) = (watcher.as_mut(), &folder.resolved)
            {
                let _ = watcher.unwatch(resolved);
            }
            state.pending.retain(|(id, _), _| *id != folder_id);
            changed = true;
        }
        for (library_id, folder_id, path) in listed {
            let known = state.folders.get(&folder_id);
            changed |= known.is_none();
            // A folder already watched, on a share, or refused by the system is settled. One that
            // wasn't there, such as an unplugged disk, is tried again each time.
            if known.is_some_and(|f| f.is_watched || f.is_network || f.watch_refused) {
                continue;
            }
            let root = PathBuf::from(&path);
            let check = self.is_network.clone();
            let asked = {
                let root = root.clone();
                tokio::time::timeout(
                    FOLDER_CHECK_TIMEOUT,
                    tokio::task::spawn_blocking(move || {
                        let is_network = check(&root);
                        let resolved = std::fs::canonicalize(&root).ok().filter(|p| p.is_dir());
                        (is_network, resolved)
                    }),
                )
                .await
            };
            let (is_network, resolved) = match asked {
                Ok(Ok(answer)) => answer,
                _ => (false, None),
            };
            let mut folder = Folder {
                library_id,
                root,
                resolved,
                is_watched: false,
                is_network,
                watch_refused: false,
                limit_refused: false,
            };
            if is_network {
                tracing::info!(folder_id = %folder_id, "folder is on a network filesystem, so reconcile finds its changes");
            } else if let (Some(w), Some(resolved)) = (watcher.take(), folder.resolved.clone()) {
                let refused = self.refuses.as_ref().is_some_and(|check| check(&resolved)); // Watching a big tree can take a while on Linux, which watches each folder in it.
                let watched = tokio::task::spawn_blocking(move || {
                    let mut w = w;
                    let outcome = if refused {
                        Err(notify::Error::new(notify::ErrorKind::MaxFilesWatch))
                    } else {
                        w.watch(&resolved, RecursiveMode::Recursive)
                    };
                    if outcome.is_err() {
                        // Linux may have watched part of the tree before it ran out.
                        let _ = w.unwatch(&resolved);
                    }
                    (w, outcome)
                })
                .await;
                match watched {
                    Ok((w, outcome)) => {
                        watcher = Some(w);
                        match outcome {
                            Ok(()) => folder.is_watched = true,
                            Err(error) => {
                                folder.watch_refused = true;
                                if let Some(refusal) = Refusal::of(&error) {
                                    folder.limit_refused = true;
                                    state.limits.refusal = Some(refusal);
                                    state.limits.watches_at_refusal =
                                        state.limits.system.max_user_watches;
                                }
                                tracing::warn!(
                                    folder_id = %folder_id,
                                    %error,
                                    "couldn't watch a library folder, so reconcile finds its changes"
                                );
                            }
                        }
                    }
                    // The watcher went with the failed task. Reconcile still runs.
                    Err(_) => {
                        tracing::warn!("file watching stopped, so only reconcile finds changes")
                    }
                }
            }
            state.folders.insert(folder_id, folder);
        }
        let count = |f: fn(&Folder) -> bool| state.folders.values().filter(|x| f(x)).count() as u64;
        self.status
            .watched_folders
            .store(count(|f| f.is_watched), Ordering::Relaxed);
        self.status
            .network_folders
            .store(count(|f| f.is_network), Ordering::Relaxed);
        if raised {
            // Changes made while the folders weren't watched are found by a full scan.
            self.queue_full_for_all(state);
        }
        if changed {
            state.limits.recount = true;
        }
        self.count_folders(state).await;
        self.publish_health(state);
        self.status.refreshes.fetch_add(1, Ordering::Relaxed);
        watcher
    }

    /// Reads the system's watch limits, where it has any.
    async fn read_limits(&self, state: &mut State) {
        let LimitSource::Inotify { root } = &self.limit_source else {
            return;
        };
        let root = root.clone();
        let read = tokio::task::spawn_blocking(move || {
            (
                watch_limit::read_limits(&root),
                watch_limit::in_container(&root),
            )
        })
        .await;
        if let Ok((system, in_container)) = read {
            state.limits.system = system;
            state.limits.in_container = in_container;
        }
    }

    /// When the watch limit is higher than when it was reached, forgets the refusals so the next
    /// pass watches those folders again. A folder that was watched but missed some of its folders
    /// later is watched afresh. Returns whether it did.
    fn retry_if_limit_raised(
        &self,
        state: &mut State,
        mut watcher: Option<&mut notify::RecommendedWatcher>,
    ) -> bool {
        let limits = &mut state.limits;
        let raised = matches!(
            (limits.watches_at_refusal, limits.system.max_user_watches),
            (Some(then), Some(now)) if now > then
        );
        // A watcher that never opened needs a restart, which the fix says.
        if !raised || limits.refusal == Some(Refusal::Instances) {
            return false;
        }
        tracing::info!(
            watches = limits.system.max_user_watches,
            "Linux's watch limit was raised, so the folders it refused are watched again"
        );
        let rewatch_all = limits.other_refusals > 0;
        limits.other_refusals = 0;
        limits.refusal = None;
        limits.watches_at_refusal = None;
        for folder in state.folders.values_mut() {
            if rewatch_all
                && folder.is_watched
                && let (Some(w), Some(resolved)) = (watcher.as_deref_mut(), &folder.resolved)
            {
                let _ = w.unwatch(resolved);
                folder.is_watched = false;
            }
            if folder.limit_refused {
                folder.watch_refused = false;
                folder.limit_refused = false;
            }
        }
        true
    }

    /// Counts the folders inside the local library folders, which Linux watches one by one, when
    /// they changed or reconcile asked. Elsewhere nothing needs counting.
    async fn count_folders(&self, state: &mut State) {
        let counts =
            matches!(self.limit_source, LimitSource::Inotify { .. }) && self.settings.watch;
        if !counts || !(state.limits.recount || state.limits.folders.is_none()) {
            return;
        }
        let roots: Vec<PathBuf> = state
            .folders
            .values()
            .filter(|f| !f.is_network)
            .filter_map(|f| f.resolved.clone())
            .collect();
        if let Ok(counted) =
            tokio::task::spawn_blocking(move || watch_limit::count_folders(&roots)).await
        {
            state.limits.folders = Some(counted);
            state.limits.recount = false;
        }
    }

    /// Works out the health report from what's known now, and keeps it. A changed status goes out
    /// on the event bus.
    fn publish_health(&self, state: &State) {
        let limits = &state.limits;
        let measured = Measured {
            watching: self.settings.watch,
            limits: limits.system,
            folders: limits.folders,
            refused_folders: state.folders.values().filter(|f| f.limit_refused).count() as u64,
            other_refusals: limits.other_refusals,
            refusal: limits.refusal,
            in_container: limits.in_container,
        };
        let report =
            watch_limit::assess(&self.limit_source, &measured, self.settings.reconcile_every);
        if self.health.update(report.clone(), self.events.as_ref()) {
            tracing::info!(
                status = report.status.as_str(),
                summary = %report.summary,
                "file watching health changed"
            );
        }
    }

    /// Notes the paths one event names.
    fn note_event(&self, state: &mut State, event: notify::Result<notify::Event>) {
        let event = match event {
            Ok(event) => event,
            Err(error) => {
                tracing::warn!(%error, "file watching reported an error");
                // Linux ran out of watches for a folder made since: reconcile covers it.
                if let Some(refusal) = Refusal::of(&error) {
                    state.limits.other_refusals += 1;
                    state.limits.refusal = Some(refusal);
                    state.limits.watches_at_refusal = state.limits.system.max_user_watches;
                    self.publish_health(state);
                }
                return;
            }
        };
        match event.kind {
            // Reading a file, which scans themselves do, changes nothing. Closing a file that
            // was written to does.
            EventKind::Access(AccessKind::Close(AccessMode::Write)) => {}
            EventKind::Access(_) => return,
            _ => {}
        }
        if event.need_rescan() {
            let libraries: BTreeSet<String> = event
                .paths
                .iter()
                .filter_map(|p| locate(state, p).map(|(_, folder, _)| folder.library_id.clone()))
                .collect();
            if libraries.is_empty() {
                self.queue_full_for_all(state);
            }
            for library_id in libraries {
                self.queue_full(state, &library_id);
            }
            return;
        }
        let now = Instant::now();
        for path in &event.paths {
            let Some((folder_id, folder, relative)) = locate(state, path) else {
                continue;
            };
            let (folder_id, library_id) = (folder_id.to_string(), folder.library_id.clone());
            let Some(relative) = relative else {
                // The folder itself: only its removal says anything about the files in it.
                if matches!(event.kind, EventKind::Remove(_)) {
                    self.queue_full(state, &library_id);
                }
                continue;
            };
            if state.queued.get(&library_id).is_some_and(|q| q.full) {
                continue;
            }
            if state.pending.len() >= MAX_PENDING_PATHS {
                self.queue_full(state, &library_id);
                continue;
            }
            let entry = state
                .pending
                .entry((folder_id, relative))
                .or_insert(Pending {
                    library_id,
                    snapshot: None,
                    changed_at: now,
                });
            entry.changed_at = now;
        }
    }

    /// Checks each changed path, and queues those that stayed the same for long enough.
    async fn check_pending(&self, state: &mut State) {
        if state.pending.is_empty() {
            return;
        }
        let paths: Vec<((String, String), PathBuf)> = state
            .pending
            .keys()
            .filter_map(|key| {
                let folder = state.folders.get(&key.0)?;
                Some((key.clone(), absolute(&folder.root, &key.1)))
            })
            .collect();
        let looked = tokio::task::spawn_blocking(move || {
            paths
                .into_iter()
                .map(|(key, path)| (key, snapshot_of(&path)))
                .collect::<Vec<_>>()
        })
        .await
        .unwrap_or_default();
        let now = Instant::now();
        for (key, snapshot) in looked {
            if let Some(pending) = state.pending.get_mut(&key)
                && pending.snapshot != Some(snapshot)
            {
                pending.snapshot = Some(snapshot);
                pending.changed_at = now;
            }
        }
        // Folders are dropped from the map on refresh, so a path whose folder went is dropped too.
        state
            .pending
            .retain(|(folder_id, _), _| state.folders.contains_key(folder_id));

        let quiet_for = self.settings.quiet_for;
        let is_settled =
            |p: &Pending| p.snapshot.is_some() && now.duration_since(p.changed_at) >= quiet_for;
        let unsettled: Vec<(String, String)> = state
            .pending
            .iter()
            .filter(|(_, p)| !is_settled(p))
            .map(|(key, _)| key.clone())
            .collect();
        let mut ready = Vec::new();
        for ((folder_id, relative), pending) in &state.pending {
            if !is_settled(pending) {
                continue;
            }
            let snapshot = pending.snapshot.flatten();
            let scope = scope_for(relative, snapshot);
            // Something under this scope is still changing, such as the rest of a folder being
            // copied in. The scope waits for it, so nothing half-written is probed.
            if unsettled
                .iter()
                .any(|(f, r)| f == folder_id && is_within(r, &scope))
            {
                continue;
            }
            ready.push((
                (folder_id.clone(), relative.clone()),
                pending.library_id.clone(),
                scope,
            ));
        }
        for (key, library_id, scope) in ready {
            state.pending.remove(&key);
            let queued = state.queued.entry(library_id).or_default();
            if !queued.full {
                queued.paths.insert(ScopePath {
                    folder_id: key.0,
                    relative: scope,
                });
            }
        }
    }
}

/// Paths a scan of changed paths left because a file in them was still being written, with their
/// library.
type Retry = Option<(String, Vec<ScopePath>)>;

/// Puts paths back to wait until they settle again.
fn retry_later(state: &mut State, (library_id, paths): (String, Vec<ScopePath>)) {
    if state.queued.get(&library_id).is_some_and(|q| q.full) {
        return;
    }
    let now = Instant::now();
    for path in paths {
        state
            .pending
            .entry((path.folder_id, path.relative))
            .or_insert(Pending {
                library_id: library_id.clone(),
                snapshot: None,
                changed_at: now,
            });
    }
}

/// Every folder of every library, as (library ID, folder ID, path).
async fn list_folders(db: &Db) -> Result<Vec<(String, String, String)>, mp_db::DbError> {
    let mut out = Vec::new();
    let mut after: Option<String> = None;
    loop {
        let page = db
            .libraries_page(mp_db::LibraryFilter::All, after.as_deref(), 100)
            .await?;
        let Some(last) = page.last() else { break };
        after = Some(last.id.clone());
        for library in &page {
            for folder in db.library_folders(&library.id).await? {
                out.push((library.id.clone(), folder.id, folder.path));
            }
        }
        if page.len() < 100 {
            break;
        }
    }
    Ok(out)
}

/// The watched folder an event path is in, and the path inside it as stored: `None` for the
/// folder itself. Nothing for a path outside every folder, or one a scan would skip.
fn locate<'a>(state: &'a State, path: &Path) -> Option<(&'a str, &'a Folder, Option<String>)> {
    let (folder_id, folder, resolved) = state
        .folders
        .iter()
        .filter(|(_, f)| f.is_watched)
        .filter_map(|(id, f)| Some((id, f, f.resolved.as_ref()?)))
        .filter(|(_, _, resolved)| path.starts_with(resolved))
        .max_by_key(|(_, _, resolved)| resolved.components().count())?;
    let inside = path.strip_prefix(resolved).ok()?;
    if inside.as_os_str().is_empty() {
        return Some((folder_id, folder, None));
    }
    let relative = stored_relative(inside)?;
    if relative.split('/').any(mp_library::is_ignored_name) {
        return None;
    }
    Some((folder_id, folder, Some(relative)))
}

fn absolute(root: &Path, relative: &str) -> PathBuf {
    let mut path = root.to_path_buf();
    path.extend(relative.split('/'));
    path
}

fn snapshot_of(path: &Path) -> Option<Snapshot> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    Some(Snapshot {
        is_dir: meta.is_dir(),
        len: meta.len(),
        modified: meta.modified().ok(),
    })
}

/// What to scan for a changed path. A folder, or a media file, is scanned itself. Anything else,
/// such as an NFO file or a copy tool's temporary file, is scanned through its folder, since it
/// may change how the media beside it is matched, or become media when it's renamed.
fn scope_for(relative: &str, snapshot: Option<Snapshot>) -> String {
    let is_media = mp_library::file_kind(Path::new(relative)).is_some();
    match snapshot {
        Some(s) if s.is_dir => relative.to_string(),
        _ if is_media => relative.to_string(),
        _ => relative
            .rsplit_once('/')
            .map_or(String::new(), |(parent, _)| parent.to_string()),
    }
}

/// Whether `path` is `scope` or under it. The empty scope is the whole folder.
fn is_within(path: &str, scope: &str) -> bool {
    scope.is_empty()
        || path == scope
        || path
            .strip_prefix(scope)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// One library's queued paths, with each path inside another left out, and a folder with too
/// many paths scanned whole. Paths in folders the watcher no longer knows are dropped.
fn collapse(
    paths: BTreeSet<ScopePath>,
    max_per_folder: usize,
    is_known: impl Fn(&str) -> bool,
) -> Vec<ScopePath> {
    let mut by_folder: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for path in paths {
        if is_known(&path.folder_id) {
            by_folder
                .entry(path.folder_id)
                .or_default()
                .push(path.relative);
        }
    }
    let mut out = Vec::new();
    for (folder_id, mut relatives) in by_folder {
        // Sorted, a folder comes before what's inside it.
        relatives.sort();
        let mut kept: Vec<String> = Vec::new();
        for relative in relatives {
            if !kept.iter().any(|k| is_within(&relative, k)) {
                kept.push(relative);
            }
        }
        if kept.len() > max_per_folder {
            kept = vec![String::new()];
        }
        out.extend(kept.into_iter().map(|relative| ScopePath {
            folder_id: folder_id.clone(),
            relative,
        }));
    }
    out
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{ScopePath, Snapshot, collapse, is_within, scope_for};

    fn sp(folder: &str, relative: &str) -> ScopePath {
        ScopePath {
            folder_id: folder.into(),
            relative: relative.into(),
        }
    }

    #[test]
    fn a_path_is_within_itself_its_folders_and_the_whole_folder_only() {
        assert!(is_within("a/b.mkv", "a"));
        assert!(is_within("a/b.mkv", "a/b.mkv"));
        assert!(is_within("a/b.mkv", ""));
        assert!(!is_within("ab/c.mkv", "a"));
        assert!(!is_within("a", "a/b.mkv"));
    }

    #[test]
    fn media_and_folders_are_scanned_themselves_and_other_files_through_their_folder() {
        let dir = Some(Snapshot {
            is_dir: true,
            len: 0,
            modified: None,
        });
        let file = Some(Snapshot {
            is_dir: false,
            len: 1,
            modified: None,
        });
        assert_eq!(scope_for("Films/a.mkv", file), "Films/a.mkv");
        assert_eq!(scope_for("Films/a.mkv", None), "Films/a.mkv");
        assert_eq!(scope_for("Films/New", dir), "Films/New");
        assert_eq!(scope_for("Films/a.nfo", file), "Films");
        assert_eq!(scope_for("Films/a.mkv.part", file), "Films");
        assert_eq!(scope_for("movie.nfo", file), "");
        // A folder that's gone is scanned through its parent, which flags what was in it.
        assert_eq!(scope_for("Shows/Season 1", None), "Shows");
    }

    #[test]
    fn nested_paths_collapse_and_too_many_become_the_whole_folder() {
        let paths: BTreeSet<ScopePath> = [
            sp("f1", "Films/New"),
            sp("f1", "Films/New/a.mkv"),
            sp("f1", "Films/Newer/b.mkv"),
            sp("f2", "x.mkv"),
            sp("gone", "y.mkv"),
        ]
        .into();
        assert_eq!(
            collapse(paths.clone(), 10, |f| f != "gone"),
            vec![
                sp("f1", "Films/New"),
                sp("f1", "Films/Newer/b.mkv"),
                sp("f2", "x.mkv")
            ]
        );
        assert_eq!(
            collapse(paths, 1, |f| f != "gone"),
            vec![sp("f1", ""), sp("f2", "x.mkv")]
        );
    }
}
