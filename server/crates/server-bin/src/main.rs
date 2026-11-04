//! Process entry for the media server.
//!
//! Usage: `mp-server [--config FILE]` runs the server. `mp-server openapi` prints the API document.
//! `mp-server recover-owner [--config FILE]` sets a new owner password, read from standard input,
//! with the server stopped. The file can also come from `MP_SERVER_CONFIG`. Service integration (systemd, launchd, Windows
//! service) isn't built yet: this runs in the foreground and stops on Ctrl-C or SIGTERM.
//!
//! Logs go to stderr as JSON lines and pass through the privacy filter. Stdout carries only the
//! short startup notice, so it can show a local file path that the logs never would.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, Mutex};

use mp_api::{AppState, SetupGate};
use mp_auth::{Auth, CLEANUP_JOB_KIND, CleanupJobHandler};
use mp_config::{ConfigHandle, ENV_CONFIG_FILE, Layers};
use mp_db::Db;
use mp_jobs::{Priority, Queue, Runner};
use mp_scanner::{FfprobeProbe, PlaybackGate, Probe, SCAN_JOB_KIND, ScanJobHandler};
use mp_sync::{COMPACT_JOB_KIND, CompactJobHandler, SyncLog};
use tokio_util::sync::CancellationToken;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut config_file = std::env::var_os(ENV_CONFIG_FILE).map(PathBuf::from);
    let mut recover = false;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "recover-owner" => recover = true,
            "openapi" => {
                print!("{}", mp_api::openapi_json());
                return ExitCode::SUCCESS;
            }
            "--config" => match iter.next() {
                Some(path) => config_file = Some(PathBuf::from(path)),
                None => return fail("`--config` needs a file path after it."),
            },
            other => {
                return fail(&format!(
                    "`{other}` isn't an option. Use `--config FILE`, `openapi` or `recover-owner`."
                ));
            }
        }
    }
    let runtime = match tokio::runtime::Runtime::new() {
        Ok(runtime) => runtime,
        Err(error) => return fail(&format!("Could not start: {error}")),
    };
    let outcome = if recover {
        runtime.block_on(recover_owner(config_file))
    } else {
        runtime.block_on(run(config_file))
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => fail(&message),
    }
}

fn fail(message: &str) -> ExitCode {
    eprintln!("{message}");
    ExitCode::from(2)
}

/// Local recovery, for when the owner can't sign in. There is no network route to this. It needs
/// the server's data folder and config, and it holds the folder's lock, so the server can't be
/// running. Whoever can do that already controls the database. The password comes from standard
/// input, so it stays out of the shell history and the process list.
async fn recover_owner(config_file: Option<PathBuf>) -> Result<(), String> {
    let layers = base_layers(config_file.as_deref())?;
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

async fn run(config_file: Option<PathBuf>) -> Result<(), String> {
    let layers = base_layers(config_file.as_deref())?;
    let config = layers.resolve().map_err(|e| e.to_string())?.config();

    make_private_dir(&config.data_dir)
        .map_err(|e| format!("Could not create the data folder set by `server.data_dir`: {e}"))?;
    let _instance_lock = lock_data_dir(&config.data_dir)?;

    let log_handle =
        mp_diagnostics::init(&config.log_level, Arc::new(Mutex::new(std::io::stderr())));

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
    let scan_handler = ScanJobHandler::new(
        db.clone(),
        config_handle.clone(),
        probe,
        PlaybackGate::default(),
    );
    let shutdown = CancellationToken::new();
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
    };
    let listener = tokio::net::TcpListener::bind(config.bind)
        .await
        .map_err(|e| format!("Could not listen on the address set by `server.bind`: {e}"))?;
    let address = listener.local_addr().map_err(|e| e.to_string())?;
    println!("Listening on http://{address}");
    println!("{setup_line}");
    let _ = std::io::stdout().flush();
    tracing::info!(address = %address, "server started");

    let stop = shutdown.clone();
    // The peer address is what sign-in limits count against. Forwarded headers are never read.
    let app = mp_api::router(state).into_make_service_with_connect_info::<std::net::SocketAddr>();
    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            wait_for_signal().await;
            stop.cancel();
        })
        .await
        .map_err(|e| e.to_string())?;
    shutdown.cancel();
    let _ = runner_task.await;
    let _ = maintenance_task.await;
    db.close().await;
    tracing::info!("server stopped");
    Ok(())
}

fn base_layers(config_file: Option<&Path>) -> Result<Layers, String> {
    let mut layers = Layers::default();
    if let Some(path) = config_file {
        let text = fs::read_to_string(path)
            .map_err(|e| format!("Could not read the config file {}: {e}", path.display()))?;
        layers = layers.with_file_text(&text).map_err(|e| e.to_string())?;
    }
    layers.with_env(std::env::vars()).map_err(|e| e.to_string())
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
