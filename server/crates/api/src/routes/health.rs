//! The server's health checks, one card each on the admin overview (SRV-048). Every check lives
//! here, under one route, so the overview reads them in one go. The first is file watching.

use axum::Json;
use axum::extract::State;
use mp_auth::Permission;
use mp_scanner::watch_limit::{LimitStatus, Refusal, WatchLimitReport};
use serde::Serialize;
use utoipa::ToSchema;

use crate::AppState;
use crate::authn::Signed;
use crate::problem::{ApiError, Problem};

/// Every health check the server runs.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"file_watching": {
    "status": "ok",
    "summary": "Linux allows 524,288 folder watches, and the libraries need about 11,375.",
    "backend": "inotify",
    "max_user_watches": 524288,
    "max_user_instances": 128,
    "folders": 9100,
    "watches_needed": 11375,
    "refused_folders": 0,
    "in_container": false,
    "reconcile": {"every_secs": 900, "covering": false},
    "checked_at_ms": 1800000000000u64
}}))]
pub(crate) struct ServerHealth {
    /// Whether the system lets the server watch every library folder for changes.
    pub file_watching: FileWatchingHealth,
}

/// Where the file watching check stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum FileWatchingStatus {
    /// Not checked yet: the watcher isn't running, or hasn't looked yet.
    NotChecked,
    /// Linux's watch limit is enough for the libraries, with headroom.
    Ok,
    /// Linux's watch limit is below what the libraries need. Show the fix.
    Low,
    /// Linux refused a watch because a limit was reached. Those folders get their changes from the
    /// full scan until it's raised. Show the fix.
    Refused,
    /// This system (macOS, Windows) has no such limit.
    NotApplicable,
    /// Watching is turned off (`scan.watch = false`).
    Off,
}

/// Which limit Linux said was reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum WatchLimitRefusal {
    /// `fs.inotify.max_user_watches`: a folder couldn't be watched.
    Watches,
    /// `fs.inotify.max_user_instances`: the watcher couldn't be opened.
    Instances,
}

/// How reconcile, the full scan of every library, covers for folders that aren't watched.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({"every_secs": 900, "covering": true}))]
pub(crate) struct ReconcileCover {
    /// How often it walks every library, in seconds.
    pub every_secs: u64,
    /// Whether it's covering now for folders the system refused to watch.
    pub covering: bool,
}

/// The fix for a watch limit that's too low, in steps a person can follow.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({
    "on_host": true,
    "file_path": "/etc/sysctl.d/60-media-server-inotify.conf",
    "file_lines": ["fs.inotify.max_user_watches = 524288"],
    "apply_command": "sudo sysctl -p /etc/sysctl.d/60-media-server-inotify.conf",
    "steps": [
        "This server runs in a container. The limit belongs to the host, the machine that runs Docker, and can't be changed from inside the container. Do these steps on the host.",
        "Create the file /etc/sysctl.d/60-media-server-inotify.conf with this text: fs.inotify.max_user_watches = 524288",
        "Apply it now, with no restart, by running: sudo sysctl -p /etc/sysctl.d/60-media-server-inotify.conf. The file keeps it after a restart.",
        "The server sees the new limit within a minute and watches the folders it couldn't. Until then, the full scan finds their changes."
    ]
}))]
pub(crate) struct WatchLimitFix {
    /// The steps are for the host, the machine that runs the container, not inside it.
    pub on_host: bool,
    /// The file to create, so the limit stays after a restart.
    pub file_path: String,
    /// What goes in the file, one setting a line. Offer to copy them.
    pub file_lines: Vec<String>,
    /// Applies the file now, with no restart. Offer to copy it.
    pub apply_command: String,
    /// Each step in plain words, in order.
    pub steps: Vec<String>,
}

/// Whether the system lets the server watch every library folder for changes. On Linux each folder
/// takes one of a limited number of watches; elsewhere there's no limit to check.
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({
    "status": "refused",
    "summary": "Linux refused to watch 1 library folder, because its watch limit was reached. Changes there are found by the full scan every 15 minutes until it's raised.",
    "backend": "inotify",
    "max_user_watches": 8192,
    "max_user_instances": 128,
    "folders": 9100,
    "watches_needed": 11375,
    "refused_folders": 1,
    "refusal": "watches",
    "in_container": true,
    "reconcile": {"every_secs": 900, "covering": true},
    "fix": {
        "on_host": true,
        "file_path": "/etc/sysctl.d/60-media-server-inotify.conf",
        "file_lines": ["fs.inotify.max_user_watches = 524288"],
        "apply_command": "sudo sysctl -p /etc/sysctl.d/60-media-server-inotify.conf",
        "steps": ["…"]
    },
    "checked_at_ms": 1800000000000u64
}))]
pub(crate) struct FileWatchingHealth {
    /// Where it stands. `low` and `refused` come with a `fix`.
    pub status: FileWatchingStatus,
    /// One plain sentence that says so, for the card.
    pub summary: String,
    /// How the system watches: `inotify` (Linux), `fsevents` (macOS), `read_directory_changes`
    /// (Windows), `kqueue` or `poll`.
    pub backend: String,
    /// `fs.inotify.max_user_watches`, on Linux when it can be read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_user_watches: Option<u64>,
    /// `fs.inotify.max_user_instances`, on Linux when it can be read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_user_instances: Option<u64>,
    /// Folders inside the local library folders, each one watch on Linux. Left out elsewhere, and
    /// until counted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folders: Option<u64>,
    /// Watches those folders need, with headroom for other programs and growth.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub watches_needed: Option<u64>,
    /// Library folders the system refused to watch.
    pub refused_folders: u64,
    /// Which limit was reached, when one was.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refusal: Option<WatchLimitRefusal>,
    /// The server looks to be running in a container, whose limit is the host's.
    pub in_container: bool,
    /// How the full scan covers meanwhile. Left out when the watcher isn't running.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reconcile: Option<ReconcileCover>,
    /// The fix, when `status` is `low` or `refused` on Linux.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<WatchLimitFix>,
    /// When this was worked out, in milliseconds since 1970. Left out before the first check.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checked_at_ms: Option<i64>,
}

pub(crate) fn file_watching_status_view(status: LimitStatus) -> FileWatchingStatus {
    match status {
        LimitStatus::NotChecked => FileWatchingStatus::NotChecked,
        LimitStatus::Ok => FileWatchingStatus::Ok,
        LimitStatus::Low => FileWatchingStatus::Low,
        LimitStatus::Refused => FileWatchingStatus::Refused,
        LimitStatus::NotApplicable => FileWatchingStatus::NotApplicable,
        LimitStatus::Off => FileWatchingStatus::Off,
    }
}

fn file_watching_view(report: WatchLimitReport) -> FileWatchingHealth {
    FileWatchingHealth {
        status: file_watching_status_view(report.status),
        summary: report.summary,
        backend: report.backend.to_string(),
        max_user_watches: report.limits.max_user_watches,
        max_user_instances: report.limits.max_user_instances,
        folders: report.folders,
        watches_needed: report.watches_needed,
        refused_folders: report.refused_folders,
        refusal: report.refusal.map(|r| match r {
            Refusal::Watches => WatchLimitRefusal::Watches,
            Refusal::Instances => WatchLimitRefusal::Instances,
        }),
        in_container: report.in_container,
        reconcile: report.reconcile_every.map(|every| ReconcileCover {
            every_secs: every.as_secs(),
            covering: report.reconcile_covering,
        }),
        fix: report.fix.map(|fix| WatchLimitFix {
            on_host: fix.on_host,
            file_path: fix.file_path.to_string(),
            file_lines: fix.file_lines,
            apply_command: fix.apply_command,
            steps: fix.steps,
        }),
        checked_at_ms: report.checked_at_ms,
    }
}

/// Read the server's health checks.
///
/// Needs the right to manage the server. Each check is one card on the admin overview. A
/// `server.health_changed` event on the event channel says when a check's status changes, so read
/// this again then.
#[utoipa::path(
    get,
    path = "/api/v1/admin/health",
    operation_id = "get_server_health",
    tag = "admin",
    security(("access_token" = [])),
    responses(
        (status = 200, description = "Every check, as it stands", body = ServerHealth),
        (status = 401, description = "Not signed in", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "This account can't do that", body = Problem, content_type = "application/problem+json"),
    )
)]
pub(crate) async fn get_server_health(
    Signed(caller): Signed,
    State(state): State<AppState>,
) -> Result<Json<ServerHealth>, ApiError> {
    caller.require(Permission::ManageServer)?;
    Ok(Json(ServerHealth {
        file_watching: file_watching_view(state.watch_health.report()),
    }))
}
