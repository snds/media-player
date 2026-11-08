//! Whether the system lets the watcher watch every library folder, and how to fix it when it
//! doesn't (SRV-048).
//!
//! **Only Linux has this limit.** Linux's inotify needs one watch for every folder in a watched
//! tree, and a user may hold only `fs.inotify.max_user_watches` of them, shared with every other
//! program that user runs. A big library can pass it, and then the system refuses the watch. macOS
//! (FSEvents) and Windows (ReadDirectoryChangesW) watch a whole tree with one handle, so there's
//! nothing to check there. Which one is used is `notify`'s choice for the platform.
//!
//! **What's measured.** On Linux the two limits are read from `/proc/sys/fs/inotify`. The folders
//! inside every watched library folder are counted, and [`watches_needed`] adds headroom for other
//! programs and for the library growing. A refusal by the system, at start or later when a new
//! folder appears, is recorded. [`assess`] turns that into one [`WatchLimitReport`], with the fix
//! in plain words when the limit is too low.
//!
//! **Containers.** The limit belongs to the kernel, which a container shares with its host, so it
//! can only be raised on the host. The report says so when the server looks to be in one.
//!
//! **Meanwhile**, reconcile still walks every library on its interval, so a folder that isn't
//! watched still gets its changes, only later. The report says how often.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use notify::{Watcher as _, WatcherKind};

/// The file the fix asks for. `sysctl.d` files are read at every start, in name order.
pub const SYSCTL_FILE: &str = "/etc/sysctl.d/60-media-server-inotify.conf";

/// The watch limit the fix suggests at least. It's what most guides give, and costs at most about
/// 1 KiB of kernel memory per watch actually used.
pub const SUGGESTED_WATCHES: u64 = 524_288;

/// The instance limit the fix suggests at least, when instances are what ran out.
pub const SUGGESTED_INSTANCES: u64 = 512;

/// Below this many instances, the limit counts as low: other programs of the same user need some too.
pub const LOW_INSTANCES: u64 = 128;

/// The least headroom over the folders counted, for other programs and new folders.
pub const MIN_HEADROOM: u64 = 1024;

/// Where the limits come from.
#[derive(Debug, Clone)]
pub enum LimitSource {
    /// Linux's inotify. The limits are read under `root`, which is `/` but for tests.
    Inotify {
        /// The filesystem root that holds `proc/sys/fs/inotify`, `.dockerenv` and so on.
        root: PathBuf,
    },
    /// A system with no per-user watch limit to check.
    NoLimit {
        /// How it watches, as [`WatchLimitReport::backend`] names it.
        backend: &'static str,
    },
}

impl LimitSource {
    /// What this build watches with: `notify`'s choice for the platform.
    pub fn for_this_system() -> Self {
        match notify::RecommendedWatcher::kind() {
            WatcherKind::Inotify => LimitSource::Inotify {
                root: PathBuf::from("/"),
            },
            other => LimitSource::NoLimit {
                backend: backend_name(&other),
            },
        }
    }

    fn backend(&self) -> &'static str {
        match self {
            LimitSource::Inotify { .. } => "inotify",
            LimitSource::NoLimit { backend } => backend,
        }
    }
}

fn backend_name(kind: &WatcherKind) -> &'static str {
    match kind {
        WatcherKind::Inotify => "inotify",
        WatcherKind::Fsevent => "fsevents",
        WatcherKind::Kqueue => "kqueue",
        WatcherKind::ReadDirectoryChangesWatcher => "read_directory_changes",
        WatcherKind::PollWatcher => "poll",
        _ => "other",
    }
}

/// Linux's two inotify limits, each `None` when it can't be read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct InotifyLimits {
    /// `fs.inotify.max_user_watches`: folders one user may watch, across all their programs.
    pub max_user_watches: Option<u64>,
    /// `fs.inotify.max_user_instances`: watchers one user may open, across all their programs.
    pub max_user_instances: Option<u64>,
}

/// One number from a `/proc/sys` file, which holds it and a newline.
pub fn parse_limit(text: &str) -> Option<u64> {
    text.trim().parse().ok()
}

/// Reads the limits under `root`.
pub fn read_limits(root: &Path) -> InotifyLimits {
    let dir = root.join("proc/sys/fs/inotify");
    let read = |name: &str| {
        std::fs::read_to_string(dir.join(name))
            .ok()
            .as_deref()
            .and_then(parse_limit)
    };
    InotifyLimits {
        max_user_watches: read("max_user_watches"),
        max_user_instances: read("max_user_instances"),
    }
}

/// Whether the server looks to be running in a container: Docker's or Podman's marker file, or a
/// container named in the first process's control groups or mounts.
pub fn in_container(root: &Path) -> bool {
    if root.join(".dockerenv").exists() || root.join("run/.containerenv").exists() {
        return true;
    }
    let mentions = |file: &str, words: &[&str]| {
        std::fs::read_to_string(root.join(file))
            .is_ok_and(|text| words.iter().any(|word| text.contains(word)))
    };
    mentions(
        "proc/1/cgroup",
        &["docker", "kubepods", "containerd", "libpod", "lxc"],
    ) || mentions(
        "proc/1/mountinfo",
        &["/docker/containers/", "/containers/storage/"],
    )
}

/// Watches needed for this many folders, with headroom: a quarter more, and at least
/// [`MIN_HEADROOM`].
pub fn watches_needed(folders: u64) -> u64 {
    folders.saturating_add((folders / 4).max(MIN_HEADROOM))
}

/// Folders inside `roots`, each root counted too: what inotify watches one by one. Links to
/// folders are followed, as the watcher follows them.
pub fn count_folders(roots: &[PathBuf]) -> u64 {
    roots
        .iter()
        .map(|root| {
            walkdir::WalkDir::new(root)
                .follow_links(true)
                .into_iter()
                .filter_map(Result::ok)
                .filter(|entry| entry.file_type().is_dir())
                .count() as u64
        })
        .sum()
}

/// Which limit the system said was reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// `max_user_watches`: a folder couldn't be watched.
    Watches,
    /// `max_user_instances`: the watcher couldn't be opened at all.
    Instances,
}

impl Refusal {
    /// The refusal a `notify` error stands for, if it's a limit at all. Other errors, such as a
    /// folder that can't be read, aren't a limit and get no card.
    pub fn of(error: &notify::Error) -> Option<Refusal> {
        match &error.kind {
            notify::ErrorKind::MaxFilesWatch => Some(Refusal::Watches),
            // inotify_init1 says EMFILE when the user's instances run out.
            notify::ErrorKind::Io(io)
                if cfg!(target_os = "linux") && io.raw_os_error() == Some(24) =>
            {
                Some(Refusal::Instances)
            }
            _ => None,
        }
    }
}

/// How the file watching check stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitStatus {
    /// The watcher hasn't looked yet, or isn't running.
    NotChecked,
    /// The limit is enough for the libraries, with headroom.
    Ok,
    /// The limit is below what the libraries need. Nothing has been refused yet, or the folders
    /// that would be came after the count.
    Low,
    /// The system refused a watch because a limit was reached. Reconcile covers those folders.
    Refused,
    /// This system has no such limit.
    NotApplicable,
    /// Watching is turned off (`scan.watch = false`), so there's nothing to check.
    Off,
}

impl LimitStatus {
    /// The API and event form.
    pub fn as_str(self) -> &'static str {
        match self {
            LimitStatus::NotChecked => "not_checked",
            LimitStatus::Ok => "ok",
            LimitStatus::Low => "low",
            LimitStatus::Refused => "refused",
            LimitStatus::NotApplicable => "not_applicable",
            LimitStatus::Off => "off",
        }
    }
}

/// What the watcher has seen, for [`assess`].
#[derive(Debug, Clone, Default)]
pub struct Measured {
    /// Whether watching is on.
    pub watching: bool,
    /// The limits, as read now. Default on a system with none.
    pub limits: InotifyLimits,
    /// Folders inside the local library folders, counted. `None` until counted.
    pub folders: Option<u64>,
    /// Library folders the system refused to watch.
    pub refused_folders: u64,
    /// Refusals not tied to one library folder: a folder made inside one after it was watched,
    /// or the watcher itself not opening.
    pub other_refusals: u64,
    /// The last limit the system said was reached.
    pub refusal: Option<Refusal>,
    /// Whether the server looks to be in a container.
    pub in_container: bool,
}

/// The fix, in steps a person can follow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LimitFix {
    /// The steps are for the host, the machine that runs the container, not inside it.
    pub on_host: bool,
    /// The file to create, so the limit stays after a restart.
    pub file_path: &'static str,
    /// What goes in it, one setting a line.
    pub file_lines: Vec<String>,
    /// Applies the file now, with no restart.
    pub apply_command: String,
    /// Each step in plain words, in order.
    pub steps: Vec<String>,
}

/// Everything the health card shows about file watching.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchLimitReport {
    /// Where it stands.
    pub status: LimitStatus,
    /// One plain sentence that says so.
    pub summary: String,
    /// How the system watches: `inotify`, `fsevents`, `read_directory_changes`, `kqueue` or `poll`.
    pub backend: &'static str,
    /// The limits, on Linux.
    pub limits: InotifyLimits,
    /// Folders inside the local library folders, on Linux once counted.
    pub folders: Option<u64>,
    /// Watches those need with headroom, on Linux once counted.
    pub watches_needed: Option<u64>,
    /// Library folders the system refused to watch.
    pub refused_folders: u64,
    /// The last limit the system said was reached.
    pub refusal: Option<Refusal>,
    /// Whether the server looks to be in a container, whose limit is the host's.
    pub in_container: bool,
    /// How often reconcile walks every library, when the watcher runs.
    pub reconcile_every: Option<Duration>,
    /// Whether reconcile is finding changes in folders that aren't watched because of a refusal.
    pub reconcile_covering: bool,
    /// The fix, when the limit is low or was reached.
    pub fix: Option<LimitFix>,
    /// When this was worked out, in milliseconds since 1970. `None` before the first check.
    pub checked_at_ms: Option<i64>,
}

impl Default for WatchLimitReport {
    fn default() -> Self {
        Self {
            status: LimitStatus::NotChecked,
            summary: "File watching hasn't been checked yet: the watcher isn't running, which it \
                      needs scan.ffprobe_path for."
                .into(),
            backend: LimitSource::for_this_system().backend(),
            limits: InotifyLimits::default(),
            folders: None,
            watches_needed: None,
            refused_folders: 0,
            refusal: None,
            in_container: false,
            reconcile_every: None,
            reconcile_covering: false,
            fix: None,
            checked_at_ms: None,
        }
    }
}

/// Works out the report from what was measured.
pub fn assess(
    source: &LimitSource,
    measured: &Measured,
    reconcile_every: Duration,
) -> WatchLimitReport {
    let minutes = reconcile_every.as_secs().div_ceil(60).max(1);
    let every = if minutes == 1 {
        "minute".to_string()
    } else {
        format!("{minutes} minutes")
    };
    let is_linux = matches!(source, LimitSource::Inotify { .. });
    let needed = if is_linux {
        measured.folders.map(watches_needed)
    } else {
        None
    };
    let refused = measured.refused_folders > 0 || measured.other_refusals > 0;
    let refusal = refused.then_some(measured.refusal).flatten();
    let limits = measured.limits;
    let watches = limits.max_user_watches;
    let low_watches = matches!((watches, needed), (Some(w), Some(n)) if w < n);
    let low_instances = limits.max_user_instances.is_some_and(|i| i < LOW_INSTANCES);
    let status = if !measured.watching {
        LimitStatus::Off
    } else if refused {
        LimitStatus::Refused
    } else if !is_linux {
        LimitStatus::NotApplicable
    } else if watches.is_none() || needed.is_none() {
        LimitStatus::NotChecked
    } else if low_watches || low_instances {
        LimitStatus::Low
    } else {
        LimitStatus::Ok
    };
    let number = |n: u64| group_thousands(n);
    let summary = match status {
        LimitStatus::Off => format!(
            "File watching is off (scan.watch = false), so changes are found by the full scan \
             every {every}."
        ),
        LimitStatus::NotApplicable => format!(
            "This system watches folders with {}, which has no limit to check.",
            match source.backend() {
                "fsevents" => "FSEvents",
                "read_directory_changes" => "ReadDirectoryChangesW",
                other => other,
            }
        ),
        LimitStatus::NotChecked => {
            "Linux's watch limit couldn't be read from /proc/sys/fs/inotify, or the library \
             folders haven't been counted yet."
                .to_string()
        }
        LimitStatus::Ok => format!(
            "Linux allows {} folder watches, and the libraries need about {}.",
            number(watches.unwrap_or_default()),
            number(needed.unwrap_or_default())
        ),
        LimitStatus::Low if low_watches => format!(
            "Linux allows {} folder watches, but the libraries need about {}, so some folders \
             may not be watched.",
            number(watches.unwrap_or_default()),
            number(needed.unwrap_or_default())
        ),
        LimitStatus::Low => format!(
            "Linux allows only {} file watchers for this user, which other programs may use up.",
            number(limits.max_user_instances.unwrap_or_default())
        ),
        LimitStatus::Refused => match refusal {
            Some(Refusal::Instances) => format!(
                "Linux refused to open a file watcher, because this user's limit of watchers was \
                 reached. Changes are found by the full scan every {every} until it's raised."
            ),
            _ => {
                let what = match measured.refused_folders {
                    0 => "some new folders".to_string(),
                    1 => "1 library folder".to_string(),
                    n => format!("{n} library folders"),
                };
                format!(
                    "Linux refused to watch {what}, because its watch limit was reached. \
                     Changes there are found by the full scan every {every} until it's raised."
                )
            }
        },
    };
    let fix = (is_linux && matches!(status, LimitStatus::Low | LimitStatus::Refused)).then(|| {
        fix_for(
            &limits,
            needed,
            refusal,
            low_instances,
            measured.in_container,
        )
    });
    WatchLimitReport {
        status,
        summary,
        backend: source.backend(),
        limits,
        folders: if is_linux { measured.folders } else { None },
        watches_needed: needed,
        refused_folders: measured.refused_folders,
        refusal,
        in_container: measured.in_container,
        reconcile_every: Some(reconcile_every),
        reconcile_covering: measured.watching && refused,
        fix,
        checked_at_ms: Some(mp_db::now_ms()),
    }
}

fn fix_for(
    limits: &InotifyLimits,
    needed: Option<u64>,
    refusal: Option<Refusal>,
    low_instances: bool,
    on_host: bool,
) -> LimitFix {
    // Twice what's needed, as a power of two, and never less than what most guides give.
    let watches = needed
        .map_or(0, |n| n.saturating_mul(2).next_power_of_two())
        .max(SUGGESTED_WATCHES)
        .max(limits.max_user_watches.unwrap_or(0));
    let mut file_lines = vec![format!("fs.inotify.max_user_watches = {watches}")];
    if low_instances || refusal == Some(Refusal::Instances) {
        let instances = limits
            .max_user_instances
            .map_or(0, |i| i.saturating_mul(2))
            .max(SUGGESTED_INSTANCES);
        file_lines.push(format!("fs.inotify.max_user_instances = {instances}"));
    }
    let apply_command = format!("sudo sysctl -p {SYSCTL_FILE}");
    let mut steps = Vec::new();
    if on_host {
        steps.push(
            "This server runs in a container. The limit belongs to the host, the machine that \
             runs Docker, and can't be changed from inside the container. Do these steps on \
             the host."
                .to_string(),
        );
    }
    steps.push(format!(
        "Create the file {SYSCTL_FILE} with this text: {}",
        file_lines.join("; ")
    ));
    steps.push(format!(
        "Apply it now, with no restart, by running: {apply_command}. The file keeps it after a \
         restart."
    ));
    steps.push(if refusal == Some(Refusal::Instances) {
        "Then restart this server, so it opens its watcher again. Until then, the full scan finds \
         changes."
            .to_string()
    } else {
        "The server sees the new limit within a minute and watches the folders it couldn't. \
         Until then, the full scan finds their changes."
            .to_string()
    });
    LimitFix {
        on_host,
        file_path: SYSCTL_FILE,
        file_lines,
        apply_command,
        steps,
    }
}

/// 524288 as "524,288".
fn group_thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// The latest report, shared between the watcher, which writes it, and the API, which reads it.
/// Clones share it.
#[derive(Clone, Default)]
pub struct WatchHealth {
    report: Arc<Mutex<WatchLimitReport>>,
}

impl WatchHealth {
    /// A report that says nothing was checked yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// The latest report.
    pub fn report(&self) -> WatchLimitReport {
        self.lock().clone()
    }

    /// Keeps a new report. When its status differs from the last one, `bus` hears of it, so the
    /// admin overview updates live. Returns whether the status changed.
    pub fn update(&self, report: WatchLimitReport, bus: Option<&mp_events::Bus>) -> bool {
        let status = report.status;
        let changed = {
            let mut kept = self.lock();
            let changed = kept.status != status;
            *kept = report;
            changed
        };
        if changed && let Some(bus) = bus {
            bus.publish(mp_events::Event::HealthChanged {
                check: mp_events::HealthCheck::FileWatching,
                status: status.as_str(),
            });
        }
        changed
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, WatchLimitReport> {
        self.report.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn linux(root: &Path) -> LimitSource {
        LimitSource::Inotify {
            root: root.to_path_buf(),
        }
    }

    fn fake_proc(watches: &str, instances: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let inotify = dir.path().join("proc/sys/fs/inotify");
        std::fs::create_dir_all(&inotify).unwrap();
        std::fs::write(inotify.join("max_user_watches"), watches).unwrap();
        std::fs::write(inotify.join("max_user_instances"), instances).unwrap();
        dir
    }

    fn measured(limits: InotifyLimits, folders: u64) -> Measured {
        Measured {
            watching: true,
            limits,
            folders: Some(folders),
            ..Measured::default()
        }
    }

    const FIFTEEN: Duration = Duration::from_secs(15 * 60);

    #[test]
    fn limits_are_read_from_proc_and_junk_reads_as_unknown() {
        assert_eq!(parse_limit("8192\n"), Some(8192));
        assert_eq!(parse_limit("  524288 "), Some(524_288));
        assert_eq!(parse_limit("lots"), None);
        assert_eq!(parse_limit(""), None);
        let root = fake_proc("8192\n", "128\n");
        assert_eq!(
            read_limits(root.path()),
            InotifyLimits {
                max_user_watches: Some(8192),
                max_user_instances: Some(128),
            }
        );
        let empty = tempfile::tempdir().unwrap();
        assert_eq!(read_limits(empty.path()), InotifyLimits::default());
    }

    #[test]
    fn the_estimate_adds_a_quarter_or_at_least_a_thousand_and_twenty_four() {
        assert_eq!(watches_needed(0), 1024);
        assert_eq!(watches_needed(100), 1124);
        assert_eq!(watches_needed(4096), 4096 + 1024);
        assert_eq!(watches_needed(40_000), 50_000);
        assert_eq!(watches_needed(u64::MAX), u64::MAX);
    }

    #[test]
    fn folders_are_counted_with_each_root() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a");
        std::fs::create_dir_all(a.join("Show/Season 1")).unwrap();
        std::fs::create_dir_all(a.join("Film")).unwrap();
        std::fs::write(a.join("Film/film.mkv"), "x").unwrap();
        let b = dir.path().join("b");
        std::fs::create_dir_all(&b).unwrap();
        // a, Show, Season 1, Film; and b.
        assert_eq!(count_folders(&[a, b]), 5);
    }

    #[test]
    fn a_container_is_known_by_its_marker_or_its_control_groups() {
        let plain = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(plain.path().join("proc/1")).unwrap();
        std::fs::write(plain.path().join("proc/1/cgroup"), "0::/init.scope\n").unwrap();
        assert!(!in_container(plain.path()));
        let docker = tempfile::tempdir().unwrap();
        std::fs::write(docker.path().join(".dockerenv"), "").unwrap();
        assert!(in_container(docker.path()));
        let v1 = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(v1.path().join("proc/1")).unwrap();
        std::fs::write(v1.path().join("proc/1/cgroup"), "12:pids:/docker/3f2a\n").unwrap();
        assert!(in_container(v1.path()));
    }

    #[test]
    fn enough_watches_is_ok_and_too_few_is_low_with_a_fix() {
        let root = fake_proc("8192", "128");
        let source = linux(root.path());
        let limits = read_limits(root.path());
        let ok = assess(&source, &measured(limits, 5000), FIFTEEN);
        assert_eq!(ok.status, LimitStatus::Ok);
        assert_eq!(ok.watches_needed, Some(6250));
        assert_eq!(ok.fix, None);
        assert!(!ok.reconcile_covering);
        assert_eq!(
            ok.summary,
            "Linux allows 8,192 folder watches, and the libraries need about 6,250."
        );

        let low = assess(&source, &measured(limits, 7000), FIFTEEN);
        assert_eq!(low.status, LimitStatus::Low);
        assert_eq!(low.watches_needed, Some(8750));
        let fix = low.fix.expect("a fix");
        assert!(!fix.on_host);
        assert_eq!(fix.file_path, SYSCTL_FILE);
        assert_eq!(fix.file_lines, vec!["fs.inotify.max_user_watches = 524288"]);
        assert_eq!(fix.apply_command, format!("sudo sysctl -p {SYSCTL_FILE}"));
        assert!(fix.steps.iter().any(|s| s.contains("no restart")));
    }

    #[test]
    fn a_huge_library_is_offered_more_than_the_usual_number() {
        let root = fake_proc("524288", "128");
        let source = linux(root.path());
        let report = assess(
            &source,
            &measured(read_limits(root.path()), 600_000),
            FIFTEEN,
        );
        assert_eq!(report.status, LimitStatus::Low);
        assert_eq!(
            report.fix.unwrap().file_lines,
            vec!["fs.inotify.max_user_watches = 2097152"]
        );
    }

    #[test]
    fn a_refusal_wins_and_says_reconcile_covers_it_and_how_often() {
        let root = fake_proc("524288", "128");
        let source = linux(root.path());
        let mut seen = measured(read_limits(root.path()), 10);
        seen.refused_folders = 2;
        seen.refusal = Some(Refusal::Watches);
        let report = assess(&source, &seen, FIFTEEN);
        assert_eq!(report.status, LimitStatus::Refused);
        assert!(report.reconcile_covering);
        assert_eq!(report.reconcile_every, Some(FIFTEEN));
        assert!(
            report.summary.contains("2 library folders"),
            "{}",
            report.summary
        );
        assert!(
            report.summary.contains("every 15 minutes"),
            "{}",
            report.summary
        );
        assert!(report.fix.is_some());

        // A watcher that couldn't open asks for more instances too.
        let mut none = measured(read_limits(root.path()), 10);
        none.other_refusals = 1;
        none.refusal = Some(Refusal::Instances);
        let fix = assess(&source, &none, FIFTEEN).fix.unwrap();
        assert_eq!(
            fix.file_lines,
            vec![
                "fs.inotify.max_user_watches = 524288",
                "fs.inotify.max_user_instances = 512"
            ]
        );
    }

    #[test]
    fn in_a_container_the_fix_is_for_the_host() {
        let root = fake_proc("8192", "128");
        let source = linux(root.path());
        let mut seen = measured(read_limits(root.path()), 9000);
        seen.in_container = true;
        let report = assess(&source, &seen, FIFTEEN);
        let fix = report.fix.unwrap();
        assert!(fix.on_host);
        assert!(fix.steps[0].contains("host"), "{}", fix.steps[0]);
    }

    #[test]
    fn other_systems_have_nothing_to_check_and_watching_off_says_so() {
        let source = LimitSource::NoLimit {
            backend: "fsevents",
        };
        let report = assess(&source, &measured(InotifyLimits::default(), 9000), FIFTEEN);
        assert_eq!(report.status, LimitStatus::NotApplicable);
        assert_eq!(report.folders, None);
        assert_eq!(report.fix, None);
        assert!(report.summary.contains("FSEvents"));

        let mut off = measured(InotifyLimits::default(), 0);
        off.watching = false;
        assert_eq!(assess(&source, &off, FIFTEEN).status, LimitStatus::Off);

        // Unreadable limits on Linux aren't guessed at.
        let empty = tempfile::tempdir().unwrap();
        let unread = assess(
            &linux(empty.path()),
            &measured(read_limits(empty.path()), 10),
            FIFTEEN,
        );
        assert_eq!(unread.status, LimitStatus::NotChecked);
    }

    #[test]
    fn this_system_is_named_by_what_notify_uses_here() {
        let source = LimitSource::for_this_system();
        if cfg!(target_os = "linux") {
            assert!(matches!(source, LimitSource::Inotify { .. }));
        } else if cfg!(target_os = "macos") {
            assert_eq!(source.backend(), "fsevents");
        } else if cfg!(windows) {
            assert_eq!(source.backend(), "read_directory_changes");
        }
    }

    #[test]
    fn the_bus_hears_only_when_the_status_changes() {
        let bus = mp_events::Bus::new(8);
        let mut sub = bus.subscribe(mp_events::Listener {
            user_id: "u".into(),
            profile_id: "p".into(),
            device_id: "d".into(),
        });
        let health = WatchHealth::new();
        let report = |status| WatchLimitReport {
            status,
            ..WatchLimitReport::default()
        };
        assert!(health.update(report(LimitStatus::Ok), Some(&bus)));
        assert!(!health.update(report(LimitStatus::Ok), Some(&bus)));
        assert!(health.update(report(LimitStatus::Refused), Some(&bus)));
        assert_eq!(health.report().status, LimitStatus::Refused);
        let mut heard = Vec::new();
        while let Ok(next) = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap()
            .block_on(async { tokio::time::timeout(Duration::from_millis(20), sub.next()).await })
        {
            if let mp_events::Next::Event(event) = next {
                heard.push((*event).clone());
            }
        }
        let status_of = |s| mp_events::Event::HealthChanged {
            check: mp_events::HealthCheck::FileWatching,
            status: s,
        };
        assert_eq!(heard, vec![status_of("ok"), status_of("refused")]);
    }
}
