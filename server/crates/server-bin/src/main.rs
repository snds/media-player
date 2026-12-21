//! Process entry for the media server.
//!
//! Usage: `mp-server [--config FILE] [--data-dir DIR]` runs the server in the foreground, until
//! Ctrl-C or SIGTERM. `mp-server openapi` prints the API document. `mp-server recover-owner` sets a
//! new owner password, read from standard input, with the server stopped. The config file can also
//! come from `MP_SERVER_CONFIG`, and `--data-dir` beats `server.data_dir` wherever it's set.
//!
//! Starting on boot (SRV-016): `mp-server service install [--config FILE] [--user NAME]
//! [--dry-run]` sets the server up as this system's service, and `mp-server service uninstall`
//! removes it: a systemd unit on Linux, a launchd daemon on macOS (`--user` is the account it runs
//! as), and a Windows service. Each shows what it will do first, and needs `sudo` or an
//! administrator window. `--dry-run` shows the steps and files and changes nothing. Windows' service
//! manager starts `mp-server service run`, which stops on the service's stop request the same way
//! the foreground server stops on Ctrl-C. server/packaging/README.md has the details.
//!
//! Logs go to stderr as JSON lines and pass through the privacy filter. Stdout carries only the
//! short startup notice, so it can show a local file path that the logs never would.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use mp_api::{AppState, EventSettings, Events, Playback, SetupGate};
use mp_auth::{Auth, CLEANUP_JOB_KIND, CleanupJobHandler};
use mp_config::{ConfigHandle, ENV_CONFIG_FILE, Layers};
use mp_db::Db;
use mp_jobs::{Priority, Queue, Runner};
use mp_scanner::watcher::{LibraryWatcher, WatchSettings};
use mp_scanner::{FfprobeProbe, PlaybackGate, Probe, SCAN_JOB_KIND, ScanJobHandler};
use mp_sync::{COMPACT_JOB_KIND, CompactJobHandler, SyncLog};
use mp_transcode::{CacheLimits, FfmpegError, FfmpegTools, SessionConfig, SessionManager};
use tokio_util::sync::CancellationToken;

/// How long a session may sit with nobody asking for anything before it's stopped (working number). A
/// player back from a longer pause starts a new one.
const SESSION_IDLE_LIMIT: Duration = Duration::from_secs(10 * 60);
/// How often idle sessions are looked for.
const SESSION_REAP_EVERY: Duration = Duration::from_secs(60);
/// How long connections get to finish once the server is stopping. Streams, direct-play reads and
/// downloads are cut by `stop_all`, and their connections close even when nobody is reading them
/// (SRV-287), so they don't wait for this. It's left for a client that stopped reading partway through
/// a short answer, such as one segment, which would otherwise hold the server open for as long as it
/// stayed connected.
const SHUTDOWN_GRACE: Duration = Duration::from_secs(10);

/// What the server is started with, beyond its config file and the environment.
#[derive(Debug, Default)]
struct Options {
    /// From `--config` or `MP_SERVER_CONFIG`.
    config_file: Option<PathBuf>,
    /// From `--data-dir`. It beats `server.data_dir` from the file and the environment.
    data_dir: Option<PathBuf>,
    /// Logs go to `server.log` in the data folder, not stderr. A Windows service's output goes
    /// nowhere.
    log_to_file: bool,
    /// More `MP_SERVER_…` settings, which beat the environment. Tests use these.
    overrides: Vec<(String, String)>,
}

/// What the command line asks for.
#[derive(Debug, PartialEq, Eq)]
enum Mode {
    Serve,
    RecoverOwner,
    OpenApi,
    ServiceInstall,
    ServiceUninstall,
    /// Started by Windows' service manager.
    ServiceRun,
}

const USAGE: &str = "Use `--config FILE`, `--data-dir DIR`, `openapi`, `recover-owner`, `service install`, `service uninstall` or `service run`.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut options = Options {
        config_file: std::env::var_os(ENV_CONFIG_FILE).map(PathBuf::from),
        ..Options::default()
    };
    let mut mode = Mode::Serve;
    let mut user = None;
    let mut dry_run = false;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "recover-owner" => mode = Mode::RecoverOwner,
            "openapi" => mode = Mode::OpenApi,
            "service" => {
                mode = match iter.next().map(String::as_str) {
                    Some("install") => Mode::ServiceInstall,
                    Some("uninstall") => Mode::ServiceUninstall,
                    Some("run") => Mode::ServiceRun,
                    _ => {
                        return fail("`service` needs `install`, `uninstall` or `run` after it.");
                    }
                }
            }
            "--config" => match iter.next() {
                Some(path) => options.config_file = Some(PathBuf::from(path)),
                None => return fail("`--config` needs a file path after it."),
            },
            "--data-dir" => match iter.next() {
                Some(path) => options.data_dir = Some(PathBuf::from(path)),
                None => return fail("`--data-dir` needs a folder after it."),
            },
            "--user" => match iter.next() {
                Some(name) => user = Some(name.clone()),
                None => return fail("`--user` needs an account name after it."),
            },
            "--dry-run" => dry_run = true,
            other => return fail(&format!("`{other}` isn't an option. {USAGE}")),
        }
    }
    if user.is_some() && mode != Mode::ServiceInstall {
        return fail("`--user` goes with `service install` only.");
    }
    if dry_run && !matches!(mode, Mode::ServiceInstall | Mode::ServiceUninstall) {
        return fail("`--dry-run` goes with `service install` and `service uninstall` only.");
    }
    let outcome = match mode {
        Mode::OpenApi => {
            print!("{}", mp_api::openapi_json());
            Ok(())
        }
        Mode::ServiceInstall => service_install(&options, user, dry_run),
        Mode::ServiceUninstall => service_uninstall(dry_run),
        Mode::ServiceRun => service_run(options),
        Mode::Serve | Mode::RecoverOwner => match tokio::runtime::Runtime::new() {
            Err(error) => Err(format!("Could not start: {error}")),
            Ok(runtime) if mode == Mode::RecoverOwner => runtime.block_on(recover_owner(&options)),
            Ok(runtime) => runtime.block_on(run(options, wait_for_signal())),
        },
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => fail(&message),
    }
}

/// A path as text, which every service file format needs.
fn path_text(path: &Path, what: &str) -> Result<String, String> {
    path.to_str().map(str::to_string).ok_or_else(|| {
        format!(
            "The {what}'s path, {}, has characters a service file can't hold. Move it somewhere with a plainer name.",
            path.display()
        )
    })
}

/// The service files name the program where it is now, and the config file by its full path.
fn service_paths(options: &Options) -> Result<(String, Option<String>), String> {
    if options.data_dir.is_some() {
        return Err(
            "`--data-dir` can't be set when installing: the service uses this system's usual data folder. `--dry-run` shows it, and the installed file can be edited afterwards."
                .to_string(),
        );
    }
    let executable = std::env::current_exe()
        .map_err(|e| format!("Could not find where this program is: {e}"))?;
    let executable = path_text(&executable, "program")?;
    let config = match &options.config_file {
        None => None,
        Some(file) => {
            let full = std::path::absolute(file)
                .map_err(|e| format!("Could not find the config file {}: {e}", file.display()))?;
            if !full.is_file() {
                return Err(format!("The config file {} doesn't exist.", full.display()));
            }
            Some(path_text(&full, "config file")?)
        }
    };
    println!(
        "The service will run the program at {executable}, so leave it there. A build folder is a poor place: copy it somewhere lasting, such as /usr/local/bin, and install from there."
    );
    Ok((executable, config))
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn carry_out(plan: mp_service::plan::Plan, dry_run: bool) -> Result<(), String> {
    if dry_run {
        print!("{}", plan.describe_with_files());
        println!("\nThis was a dry run, so nothing was changed.");
        return Ok(());
    }
    plan.carry_out(&mut std::io::stdout())
}

#[allow(unused_variables)]
fn service_install(options: &Options, user: Option<String>, dry_run: bool) -> Result<(), String> {
    #[cfg(not(target_os = "macos"))]
    if user.is_some() {
        return Err(
            "`--user` is for macOS only. Elsewhere the service has its own account.".to_string(),
        );
    }
    let (executable, config) = service_paths(options)?;
    #[cfg(target_os = "linux")]
    {
        let settings = mp_service::Settings::linux(&executable, config.as_deref());
        carry_out(mp_service::plan::linux_install(&settings), dry_run)
    }
    #[cfg(target_os = "macos")]
    {
        let user = mp_service::macos_account(user, std::env::var("SUDO_USER").ok())?;
        let settings = mp_service::Settings::macos(&executable, config.as_deref(), &user);
        carry_out(mp_service::plan::macos_install(&settings), dry_run)
    }
    #[cfg(windows)]
    {
        let settings =
            mp_service::Settings::windows(&executable, config.as_deref(), &program_data());
        if dry_run {
            println!("This would install the media server as a Windows service:");
            for (n, step) in mp_service::windows_install_steps(&settings)
                .iter()
                .enumerate()
            {
                println!("  {}. {step}", n + 1);
            }
            println!("\nThis was a dry run, so nothing was changed.");
            return Ok(());
        }
        mp_service::windows::install(&settings, &mut std::io::stdout())
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    {
        Err("Installing as a service works on Linux, macOS and Windows only.".to_string())
    }
}

fn service_uninstall(dry_run: bool) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        carry_out(mp_service::plan::linux_uninstall(), dry_run)
    }
    #[cfg(target_os = "macos")]
    {
        carry_out(mp_service::plan::macos_uninstall(), dry_run)
    }
    #[cfg(windows)]
    {
        let settings = mp_service::Settings::windows("", None, &program_data());
        if dry_run {
            println!(
                "This would stop the Windows service `{}` and remove it. The data in {} would be kept.\n\nThis was a dry run, so nothing was changed.",
                mp_service::SERVICE_NAME,
                settings.data_dir
            );
            return Ok(());
        }
        mp_service::windows::uninstall(&settings.data_dir, &mut std::io::stdout())
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    {
        let _ = dry_run;
        Err("Removing a service works on Linux, macOS and Windows only.".to_string())
    }
}

/// Where Windows keeps data for every account.
#[cfg(windows)]
fn program_data() -> String {
    std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".to_string())
}

/// Runs inside Windows' service manager. A stop request cancels the token, and the server stops
/// as it does on Ctrl-C: connections get their grace, jobs end, and the database is closed.
#[cfg(windows)]
fn service_run(mut options: Options) -> Result<(), String> {
    options.log_to_file = true;
    let data_dir = options.data_dir.clone();
    mp_service::windows::run_dispatcher(move |stop| {
        let outcome = tokio::runtime::Runtime::new()
            .map_err(|e| format!("Could not start: {e}"))
            .and_then(|runtime| runtime.block_on(run(options, stop.cancelled_owned())));
        // A failure before logging started would otherwise be lost.
        if let (Err(message), Some(dir)) = (&outcome, data_dir) {
            let _ = fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(dir.join("server.log"))
                .and_then(|mut log| writeln!(log, "The service stopped: {message}"));
        }
        outcome
    })
}

#[cfg(not(windows))]
fn service_run(_options: Options) -> Result<(), String> {
    Err("`service run` is for Windows' service manager only. Here, run `mp-server` with no command, or use `service install`.".to_string())
}

fn fail(message: &str) -> ExitCode {
    eprintln!("{message}");
    ExitCode::from(2)
}

/// Local recovery, for when the owner can't sign in. There is no network route to this. It needs
/// the server's data folder and config, and it holds the folder's lock, so the server can't be
/// running. Whoever can do that already controls the database. The password comes from standard
/// input, so it stays out of the shell history and the process list.
async fn recover_owner(options: &Options) -> Result<(), String> {
    let layers = base_layers(options)?;
    let config = layers.resolve().map_err(|e| e.to_string())?.config();
    if !config.data_dir.is_dir() {
        return Err("The data folder set by `server.data_dir` doesn't exist.".to_string());
    }
    let _instance_lock = lock_data_dir(&config.data_dir)?;
    let db = Db::connect(&config.database_url, 1)
        .await
        .map_err(|e| format!("Could not open the database set by `database.url`: {e}"))?;
    db.migrate()
        .await
        .map_err(|e| format!("Could not update the database: {e}"))?;
    let mut password = String::new();
    std::io::stdin()
        .lock()
        .read_line(&mut password)
        .map_err(|e| format!("Could not read the new password: {e}"))?;
    let password = password.trim_end_matches(['\r', '\n']);
    let username = Auth::new(db.clone())
        .recover_owner(password)
        .await
        .map_err(|e| match e {
            mp_auth::AuthError::NotFound => {
                "This server has no owner yet, so there's nothing to recover.".to_string()
            }
            mp_auth::AuthError::Invalid { message, .. } => message,
            other => format!("Could not recover the owner: {other}"),
        })?;
    db.close().await;
    println!("The owner `{username}` has a new password, and all their devices are signed out.");
    Ok(())
}

/// Runs the server until `stop` finishes, then stops it in order: connections get their grace,
/// background work ends, sessions stop, and the database is closed. Ctrl-C and SIGTERM in the
/// foreground and a Windows service's stop request all come through `stop`.
async fn run(
    options: Options,
    stop: impl Future<Output = ()> + Send + 'static,
) -> Result<(), String> {
    let layers = base_layers(&options)?;
    let config = layers.resolve().map_err(|e| e.to_string())?.config();

    make_private_dir(&config.data_dir)
        .map_err(|e| format!("Could not create the data folder set by `server.data_dir`: {e}"))?;
    let _instance_lock = lock_data_dir(&config.data_dir)?;

    let sink: mp_diagnostics::LogSink = if options.log_to_file {
        let file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(config.data_dir.join("server.log"))
            .map_err(|e| format!("Could not open the log file in the data folder: {e}"))?;
        Arc::new(Mutex::new(file))
    } else {
        Arc::new(Mutex::new(std::io::stderr()))
    };
    let log_handle = mp_diagnostics::init(&config.log_level, sink);

    let db = Db::connect(&config.database_url, config.database_max_connections)
        .await
        .map_err(|e| format!("Could not open the database set by `database.url`: {e}"))?;
    db.migrate()
        .await
        .map_err(|e| format!("Could not update the database: {e}"))?;

    // Saved admin changes are a layer too. Re-check them, as a later version may have new limits.
    let overrides = db.config_overrides().await.map_err(|e| e.to_string())?;
    let mut admin = BTreeMap::new();
    for (key, json) in overrides {
        let value = serde_json::from_str(&json)
            .map_err(|_| format!("The saved value of setting `{key}` can't be read."))?;
        admin.insert(key, value);
    }
    let config_handle = ConfigHandle::new(layers.with_admin(admin)).map_err(|e| e.to_string())?;
    let config = config_handle.get();
    log_handle.set_level(&config.log_level);

    let server_id = db.server_id().await.map_err(|e| e.to_string())?;
    let queue = Queue::new(db.clone());
    let (requeued, failed) = queue.recover().await.map_err(|e| e.to_string())?;
    if requeued + failed > 0 {
        tracing::warn!(
            requeued,
            failed,
            "recovered jobs left running by the previous process"
        );
    }

    let probe: Option<Arc<dyn Probe>> = config
        .ffprobe_path
        .clone()
        .map(|path| Arc::new(FfprobeProbe::new(path)) as Arc<dyn Probe>);
    if probe.is_none() {
        tracing::warn!("scan.ffprobe_path isn't set, so library scans will fail until it is");
    }
    // The event channel (SRV-022). Scans report to its bus.
    let events = Arc::new(Events::new(EventSettings::default()));
    // Scans and the watcher give way while playback starts and runs (SRV-041): one gate for all.
    let gate = PlaybackGate::default();
    let scan_handler = ScanJobHandler::new(
        db.clone(),
        config_handle.clone(),
        probe.clone(),
        gate.clone(),
    )
    .with_events(events.bus.clone());
    let shutdown = CancellationToken::new();
    // What the watcher finds about the system's watch limits, for the admin health route (SRV-048).
    let watch_health = mp_scanner::watch_limit::WatchHealth::new();
    // Watches local library folders and walks every library now and then (SRV-042). It needs the
    // probe, like a scan job.
    let watcher_task = probe.map(|probe| {
        let watcher = LibraryWatcher::new(
            db.clone(),
            probe,
            gate.clone(),
            WatchSettings {
                watch: config.watch_folders,
                reconcile_every: Duration::from_secs(config.reconcile_interval_mins * 60),
                ..WatchSettings::default()
            },
            Arc::new({
                let config = config_handle.clone();
                move || ScanJobHandler::settings_from(&config.get())
            }),
        )
        .with_events(events.bus.clone())
        .with_health(watch_health.clone());
        tokio::spawn(watcher.run(shutdown.clone()))
    });
    let auth = Auth::new(db.clone());
    let sync = SyncLog::new(db.clone());
    let runner = Runner::new(queue.clone(), config.job_workers)
        .handler(SCAN_JOB_KIND, Arc::new(scan_handler))
        .handler(
            COMPACT_JOB_KIND,
            Arc::new(CompactJobHandler::new(sync.clone())),
        )
        .handler(
            CLEANUP_JOB_KIND,
            Arc::new(CleanupJobHandler::new(auth.clone())),
        );
    let runner_task = tokio::spawn(runner.run(shutdown.clone()));

    let maintenance_task = tokio::spawn(run_maintenance(queue.clone(), shutdown.clone()));

    let playback = Arc::new(playback_state(&config).await?.with_scan_gate(gate.clone()));
    let reaper_task = tokio::spawn(run_session_reaper(playback.clone(), shutdown.clone()));
    // It takes many seconds, so it doesn't hold up starting. Until it's done, a new session is told to try
    // again in a moment.
    let abilities_task = tokio::spawn(playback.clone().learn_abilities());

    // Earlier builds left a bootstrap admin token here. Nothing reads it now.
    let _ = fs::remove_file(config.data_dir.join("admin-token"));
    let setup_path = config.data_dir.join("setup-code");
    let setup = if db.owner_exists().await.map_err(|e| e.to_string())? {
        let _ = fs::remove_file(&setup_path);
        SetupGate::done()
    } else {
        let code = write_setup_code(&setup_path)
            .map_err(|e| format!("Could not write the setup code into the data folder: {e}"))?;
        SetupGate::waiting_for(&code, Some(setup_path.clone()))
    };
    let setup_line = if setup.has_owner() {
        "Setup: done".to_string()
    } else {
        format!("Setup code file: {}", setup_path.display())
    };

    // The browser app's build, read once (SRV-228). Without one the server still runs.
    let web = mp_api::WebApp::from_config(&config);
    match web.missing_reason() {
        None => tracing::info!(files = web.file_count(), "serving the web app"),
        Some(reason) => {
            tracing::warn!(%reason, "the web app isn't installed, so browsers are told so")
        }
    }
    let state = AppState {
        db: db.clone(),
        config: config_handle,
        queue,
        server_id,
        auth,
        sync,
        setup: Arc::new(setup),
        log_handle: Some(log_handle),
        config_write: Default::default(),
        openapi_json: Arc::new(mp_api::openapi_json()),
        playback: playback.clone(),
        events: events.clone(),
        limiter: Arc::new(mp_api::RateLimiter::new(config.limits.tracked_keys)),
        web: Arc::new(web),
        resources: mp_api::Resources::default(),
        watch_health,
    };
    let listener = tokio::net::TcpListener::bind(config.bind)
        .await
        .map_err(|e| format!("Could not listen on the address set by `server.bind`: {e}"))?;
    let address = listener.local_addr().map_err(|e| e.to_string())?;
    println!("Listening on http://{address}");
    println!("{setup_line}");
    let _ = std::io::stdout().flush();
    tracing::info!(address = %address, "server started");

    let lan_task = start_lan_advertising(&state, address, shutdown.clone());

    let stop_requested = stop;
    let stop = shutdown.clone();
    let stopping_sessions = playback.clone();
    let stopping_events = events.clone();
    // The peer address is what sign-in and rate limits count against. A forwarded header is read only
    // from a proxy in `server.trusted_proxies` (SRV-026). A cut
    // response closes its connection through the listener (SRV-287).
    let app =
        mp_api::router(state).into_make_service_with_connect_info::<mp_api::connection::Peer>();
    let listener = mp_api::connection::Listener::new(listener);
    let served = axum::serve(listener, app).with_graceful_shutdown(async move {
        stop_requested.await;
        stop.cancel();
        // An event channel stays open for as long as its app runs, so each is told and closed.
        stopping_events
            .bus
            .close_all(mp_events::CloseReason::ServerStopping);
        // Shutting down waits for running requests, and a stream can run for hours.
        stopping_sessions.stop_all().await;
    });
    let out_of_time = shutdown.clone();
    tokio::select! {
        outcome = async move { served.await } => outcome.map_err(|e| e.to_string())?,
        () = async move {
            out_of_time.cancelled().await;
            tokio::time::sleep(SHUTDOWN_GRACE).await;
        } => tracing::warn!("stopped with connections still open"),
    }
    shutdown.cancel();
    let _ = runner_task.await;
    let _ = maintenance_task.await;
    if let Some(task) = watcher_task {
        let _ = task.await;
    }
    let _ = reaper_task.await;
    if let Some(task) = lan_task {
        // It sends its goodbye before it ends.
        let _ = task.await;
    }
    abilities_task.abort();
    playback.stop_all().await;
    db.close().await;
    tracing::info!("server stopped");
    Ok(())
}

/// Playback's state. FFmpeg is found the way `ffprobe` is, because `scan.ffprobe_path` names one and
/// the other sits beside it. A server with no usable FFmpeg still starts, and every session answers as
/// if it doesn't exist. Direct play needs no FFmpeg, so it still works if `ffprobe` can read a file's
/// facts. Only a folder that can't be made stops startup.
async fn playback_state(config: &mp_config::Config) -> Result<Playback, String> {
    let Some(ffprobe) = config.ffprobe_path.clone() else {
        tracing::warn!(
            "scan.ffprobe_path isn't set, so there's no FFmpeg, and nothing can be planned"
        );
        return Ok(Playback::without_ffmpeg());
    };
    let tools = FfmpegTools::beside_ffprobe(ffprobe);
    match tools.identify().await {
        Ok(build) => tracing::info!(
            version = %build.version,
            licence = ?build.licence,
            "FFmpeg is ready for playback sessions"
        ),
        Err(error) => {
            // Its own wording of these two names the file, and logs never do.
            let why = match error {
                FfmpegError::Start { source, .. } => source.to_string(),
                FfmpegError::TimedOut(_) => "it took too long to answer".to_string(),
                other => other.to_string(),
            };
            tracing::warn!(%why, "FFmpeg beside scan.ffprobe_path can't be used, so there's only direct play");
            return Ok(Playback::without_ffmpeg().with_ffprobe(tools));
        }
    }
    let root = config.data_dir.join("playback-sessions");
    make_private_dir(&root)
        .map_err(|e| format!("Could not create a folder in the data folder for playback: {e}"))?;
    let leftovers = SessionManager::remove_leftovers(&root);
    if leftovers > 0 {
        tracing::warn!(
            leftovers,
            "removed playback sessions left by the previous process"
        );
    }
    let limits = CacheLimits {
        max_bytes: config.segment_cache_max_mb * 1024 * 1024,
        ..CacheLimits::default()
    };
    tracing::info!(
        max_bytes = limits.max_bytes,
        "playback segments share one limit on disk"
    );
    let manager =
        SessionManager::new(tools, root, SessionConfig::default()).with_cache_limits(limits);
    Ok(Playback::new(Arc::new(manager)))
}

/// Announces the server on the local network with mDNS (SRV-024) until `stop`, then says goodbye.
///
/// Only when it listens beyond this computer: an app on another device can't reach a loopback
/// address, so the port 5353 socket isn't even opened. This version only allows loopback, so today
/// this always logs and returns `None`. Past that, `discovery.advertise`, the name and this computer's
/// address are read again every few seconds, so an admin change or a new address is announced, and
/// turning it off sends a goodbye.
fn start_lan_advertising(
    state: &AppState,
    address: std::net::SocketAddr,
    stop: CancellationToken,
) -> Option<tokio::task::JoinHandle<()>> {
    if address.ip().is_loopback() {
        tracing::info!(
            "not advertising on the local network, because the server listens only on this computer"
        );
        return None;
    }
    let socket = match mp_net::multicast_socket() {
        Ok(socket) => socket,
        Err(error) => {
            tracing::warn!(%error, "can't open the mDNS socket, so apps must be given the address");
            return None;
        }
    };
    let state = state.clone();
    let wanted = move || mp_api::lan_advert(&state, address, mp_net::lan_ipv4());
    Some(tokio::spawn(mp_net::advertise(
        socket,
        mp_net::MDNS_GROUP,
        wanted,
        mp_net::Timing::default(),
        stop,
    )))
}

/// Stops sessions nobody has asked anything of for a while.
async fn run_session_reaper(playback: Arc<Playback>, stop: CancellationToken) {
    loop {
        tokio::select! {
            () = stop.cancelled() => return,
            () = tokio::time::sleep(SESSION_REAP_EVERY) => {}
        }
        let reaped = playback.reap_idle(SESSION_IDLE_LIMIT).await;
        if reaped > 0 {
            tracing::info!(reaped, "stopped idle playback sessions");
        }
    }
}

fn base_layers(options: &Options) -> Result<Layers, String> {
    let mut layers = Layers::default();
    if let Some(path) = &options.config_file {
        let text = fs::read_to_string(path)
            .map_err(|e| format!("Could not read the config file {}: {e}", path.display()))?;
        layers = layers.with_file_text(&text).map_err(|e| e.to_string())?;
    }
    // Later pairs win, so `--data-dir` beats `MP_SERVER_SERVER__DATA_DIR`.
    let mut env: Vec<(String, String)> = std::env::vars().collect();
    if let Some(dir) = &options.data_dir {
        env.push((
            "MP_SERVER_SERVER__DATA_DIR".to_string(),
            path_text(dir, "data folder")?,
        ));
    }
    env.extend(options.overrides.iter().cloned());
    layers.with_env(env).map_err(|e| e.to_string())
}

fn make_private_dir(path: &Path) -> std::io::Result<()> {
    if path.is_dir() {
        return Ok(());
    }
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(path)
}

/// Two servers on one data folder would corrupt each other's job queue, because each treats
/// unfinished jobs as left over from a crash. The lock lasts as long as the process.
fn lock_data_dir(data_dir: &Path) -> Result<File, String> {
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(data_dir.join("server.lock"))
        .map_err(|e| format!("Could not create a lock file in the data folder: {e}"))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(fs::TryLockError::WouldBlock) => Err(
            "Another server is already using this data folder. Stop it, or set a different `server.data_dir`."
                .to_string(),
        ),
        Err(fs::TryLockError::Error(e)) => Err(format!("Could not lock the data folder: {e}")),
    }
}

/// A new one-time setup code, readable only by this user. On Windows the file gets the folder's
/// normal permissions, which is weaker. The file goes when setup finishes, and each start without
/// an owner makes a new code.
fn write_setup_code(path: &Path) -> std::io::Result<String> {
    let code = mp_auth::secret::new_setup_code().map_err(std::io::Error::other)?;
    let _ = fs::remove_file(path);
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)?.write_all(code.as_bytes())?;
    Ok(code)
}

/// Queues the daily upkeep: sync compaction and removing expired sign-in records. It runs once
/// soon after starting, because a home server may not stay up for a whole day.
async fn run_maintenance(queue: Queue, stop: CancellationToken) {
    const EVERY: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);
    loop {
        for kind in [COMPACT_JOB_KIND, CLEANUP_JOB_KIND] {
            let queued = queue
                .enqueue(
                    kind,
                    Priority::Low,
                    serde_json::json!({}),
                    Some(kind.to_string()),
                )
                .await;
            if let Err(error) = queued {
                tracing::error!(%error, "could not queue upkeep");
            }
        }
        tokio::select! {
            () = stop.cancelled() => return,
            () = tokio::time::sleep(EVERY) => {}
        }
    }
}

async fn wait_for_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        match signal(SignalKind::terminate()) {
            Ok(mut term) => {
                tokio::select! {
                    _ = term.recv() => {}
                    _ = tokio::signal::ctrl_c() => {}
                }
            }
            Err(_) => {
                let _ = tokio::signal::ctrl_c().await;
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    /// The stop path a Windows service takes: a cancelled token, with no signal involved. The
    /// end-to-end tests cover SIGTERM, which takes the same path once the signal arrives.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_service_stop_request_drains_and_closes_the_database() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        let options = Options {
            data_dir: Some(data.clone()),
            overrides: vec![(
                "MP_SERVER_SERVER__BIND".to_string(),
                "127.0.0.1:0".to_string(),
            )],
            ..Options::default()
        };
        let stop = CancellationToken::new();
        let server = tokio::spawn(run(options, stop.clone().cancelled_owned()));
        let started = Instant::now();
        // The setup code is written once the database is open and up to date.
        while !data.join("setup-code").exists() {
            assert!(!server.is_finished(), "it stopped by itself");
            assert!(
                started.elapsed() < Duration::from_secs(30),
                "it never started"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(
            data.join("server.db-wal").exists(),
            "the database isn't open"
        );

        stop.cancel();
        let outcome = tokio::time::timeout(Duration::from_secs(30), server)
            .await
            .expect("it didn't stop")
            .unwrap();
        assert_eq!(outcome, Ok(()));
        // Closing the database writes its log back into the file and removes it. Left open, the
        // log would still be there.
        assert!(
            !data.join("server.db-wal").exists(),
            "the database wasn't closed"
        );
        // The data folder is free for the next start.
        lock_data_dir(&data).unwrap();
    }

    #[test]
    fn the_data_dir_flag_sets_the_data_folder() {
        let options = Options {
            data_dir: Some(PathBuf::from("/from/the/flag")),
            ..Options::default()
        };
        let config = base_layers(&options).unwrap().resolve().unwrap().config();
        assert_eq!(config.data_dir, Path::new("/from/the/flag"));
    }
}
