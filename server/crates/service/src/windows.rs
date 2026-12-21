//! The Windows service: registering it, removing it, and running inside it.
//!
//! Windows' service manager starts `mp-server service run …`. That hands this thread to the
//! service manager, which calls back on another thread. A request to stop, or the computer shutting
//! down, cancels the token the server waits on, which is the same path Ctrl-C takes.

use std::ffi::{OsStr, OsString};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use tokio_util::sync::CancellationToken;
use windows_service::service::{
    ServiceAccess, ServiceAction, ServiceActionType, ServiceControl, ServiceControlAccept,
    ServiceErrorControl, ServiceExitCode, ServiceFailureActions, ServiceFailureResetPeriod,
    ServiceInfo, ServiceStartType, ServiceState, ServiceStatus, ServiceType,
};
use windows_service::service_control_handler::{self, ServiceControlHandlerResult};
use windows_service::service_manager::{ServiceManager, ServiceManagerAccess};
use windows_service::{define_windows_service, service_dispatcher};

use crate::{DISPLAY_NAME, SERVICE_NAME, Settings};

/// The message when the command was run without the rights it needs.
pub const NEEDS_ADMIN: &str = "This needs administrator rights, and it was run without them, so nothing was changed. Open PowerShell with \"Run as administrator\" and run the same command again.";

/// How long the service manager is told stopping may take: the 10 seconds connections get, then
/// closing the database.
const STOP_WAIT: Duration = Duration::from_secs(30);

/// What the service runs. It gets a token that's cancelled when Windows asks it to stop.
type Body = Box<dyn FnOnce(CancellationToken) -> Result<(), String> + Send>;

static BODY: Mutex<Option<Body>> = Mutex::new(None);

define_windows_service!(ffi_service_main, service_main);

/// True for the requests that mean "stop now": a stop from the Services window or `sc stop`, and
/// the computer shutting down.
pub fn is_stop_request(control: &ServiceControl) -> bool {
    matches!(
        control,
        ServiceControl::Stop | ServiceControl::Shutdown | ServiceControl::Preshutdown
    )
}

/// What the service tells Windows when it ends: success, or a failure Windows restarts it after.
pub fn exit_code(outcome: &Result<(), String>) -> ServiceExitCode {
    match outcome {
        Ok(()) => ServiceExitCode::NO_ERROR,
        Err(_) => ServiceExitCode::ServiceSpecific(2),
    }
}

/// Runs `body` as the Windows service, until it returns. Only Windows' service manager can start
/// this; run by hand, it fails at once with a message saying so.
pub fn run_dispatcher(
    body: impl FnOnce(CancellationToken) -> Result<(), String> + Send + 'static,
) -> Result<(), String> {
    *BODY.lock().unwrap_or_else(|p| p.into_inner()) = Some(Box::new(body));
    service_dispatcher::start(SERVICE_NAME, ffi_service_main).map_err(|e| {
        format!(
            "Could not start as a Windows service: {e}. Only Windows' service manager runs `service run`. To run the server yourself, leave out `service run`."
        )
    })
}

fn status(state: ServiceState, exit: ServiceExitCode, wait_hint: Duration) -> ServiceStatus {
    ServiceStatus {
        service_type: ServiceType::OWN_PROCESS,
        current_state: state,
        controls_accepted: if state == ServiceState::Running {
            ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN
        } else {
            ServiceControlAccept::empty()
        },
        exit_code: exit,
        checkpoint: if state == ServiceState::StopPending {
            1
        } else {
            0
        },
        wait_hint,
        process_id: None,
    }
}

fn service_main(_arguments: Vec<OsString>) {
    let Some(body) = BODY.lock().unwrap_or_else(|p| p.into_inner()).take() else {
        return;
    };
    let stop = CancellationToken::new();
    let (told, heard) = mpsc::channel::<()>();
    let asked = stop.clone();
    let handler = move |control: ServiceControl| -> ServiceControlHandlerResult {
        if is_stop_request(&control) {
            asked.cancel();
            let _ = told.send(());
            ServiceControlHandlerResult::NoError
        } else if matches!(control, ServiceControl::Interrogate) {
            ServiceControlHandlerResult::NoError
        } else {
            ServiceControlHandlerResult::NotImplemented
        }
    };
    let Ok(handle) = service_control_handler::register(SERVICE_NAME, handler) else {
        return;
    };
    let _ = handle.set_service_status(status(
        ServiceState::Running,
        ServiceExitCode::NO_ERROR,
        Duration::ZERO,
    ));
    // Tells Windows that stopping is under way, so it waits for the database to close.
    std::thread::spawn(move || {
        if heard.recv().is_ok() {
            let _ = handle.set_service_status(status(
                ServiceState::StopPending,
                ServiceExitCode::NO_ERROR,
                STOP_WAIT,
            ));
        }
    });
    let outcome = body(stop);
    let _ = handle.set_service_status(status(
        ServiceState::Stopped,
        exit_code(&outcome),
        Duration::ZERO,
    ));
}

fn needs_admin_or(error: windows_service::Error, what: &str) -> String {
    if let windows_service::Error::Winapi(io) = &error
        && io.raw_os_error() == Some(5)
    {
        return NEEDS_ADMIN.to_string();
    }
    format!("{what}: {error}")
}

/// Registers and starts the service. It shows every step first, and checks the rights before
/// changing anything.
pub fn install(settings: &Settings, out: &mut dyn Write) -> Result<(), String> {
    let steps = crate::windows_install_steps(settings);
    let _ = writeln!(
        out,
        "This will install the media server as a Windows service that starts on boot:"
    );
    for (n, step) in steps.iter().enumerate() {
        let _ = writeln!(out, "  {}. {step}", n + 1);
    }
    // The rights check: opening the service manager to add a service fails without them.
    let manager = ServiceManager::local_computer(
        None::<&str>,
        ServiceManagerAccess::CONNECT | ServiceManagerAccess::CREATE_SERVICE,
    )
    .map_err(|e| needs_admin_or(e, "Could not open Windows' service manager"))?;
    let step = |n: usize, out: &mut dyn Write| {
        let _ = writeln!(out, "{n}. {}", steps[n - 1]);
    };

    step(1, out);
    std::fs::create_dir_all(&settings.data_dir)
        .map_err(|e| format!("Step 1 failed: {e}. Nothing was changed."))?;
    step(2, out);
    let rights = std::process::Command::new("icacls")
        .args(crate::windows_folder_rights(&settings.data_dir))
        .stdout(std::process::Stdio::null())
        .status();
    match rights {
        Ok(done) if done.success() => {}
        Ok(done) => {
            return Err(format!(
                "Step 2 failed: `icacls` ended with {done}. Step 1 was taken."
            ));
        }
        Err(e) => {
            return Err(format!(
                "Step 2 failed: `icacls` could not start: {e}. Step 1 was taken."
            ));
        }
    }
    step(3, out);
    let info = ServiceInfo {
        name: OsString::from(SERVICE_NAME),
        display_name: OsString::from(DISPLAY_NAME),
        service_type: ServiceType::OWN_PROCESS,
        start_type: ServiceStartType::AutoStart,
        error_control: ServiceErrorControl::Normal,
        executable_path: PathBuf::from(&settings.executable),
        launch_arguments: settings
            .windows_arguments()
            .into_iter()
            .map(OsString::from)
            .collect(),
        dependencies: vec![],
        account_name: Some(OsString::from(&settings.user)),
        account_password: None,
    };
    let service = manager
        .create_service(
            &info,
            ServiceAccess::QUERY_STATUS | ServiceAccess::START | ServiceAccess::CHANGE_CONFIG,
        )
        .map_err(|e| {
            format!(
                "Step 3 failed: {}. Steps 1 to 2 were taken. If the service is already there, run `mp-server service uninstall` first.",
                needs_admin_or(e, "Could not register the service")
            )
        })?;
    let _ = service.set_description("Serves your films and shows to your devices.");
    step(4, out);
    service
        .update_failure_actions(ServiceFailureActions {
            reset_period: ServiceFailureResetPeriod::After(Duration::from_secs(24 * 60 * 60)),
            reboot_msg: None,
            command: None,
            actions: Some(vec![
                ServiceAction {
                    action_type: ServiceActionType::Restart,
                    delay: Duration::from_secs(5),
                };
                3
            ]),
        })
        .and_then(|()| service.set_failure_actions_on_non_crash_failures(true))
        .map_err(|e| format!("Step 4 failed: {e}. Steps 1 to 3 were taken."))?;
    step(5, out);
    service
        .start(&[] as &[&OsStr])
        .map_err(|e| format!("Step 5 failed: {e}. Steps 1 to 4 were taken."))?;
    let _ = writeln!(out, "Done. The server is running and starts on boot.");
    let _ = writeln!(out, "Its data is in {}.", settings.data_dir);
    let _ = writeln!(
        out,
        "Its setup code is in {}\\setup-code.",
        settings.data_dir
    );
    let _ = writeln!(out, "Its logs are in {}\\server.log.", settings.data_dir);
    Ok(())
}

/// Stops the service, waits for it, and removes it. The data folder stays.
pub fn uninstall(data_dir: &str, out: &mut dyn Write) -> Result<(), String> {
    let _ = writeln!(
        out,
        "This will stop the media server's Windows service and remove it:\n  1. Stop the service `{SERVICE_NAME}` and wait up to {} seconds.\n  2. Remove it.",
        STOP_WAIT.as_secs()
    );
    let manager = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)
        .map_err(|e| needs_admin_or(e, "Could not open Windows' service manager"))?;
    let service = manager
        .open_service(
            SERVICE_NAME,
            ServiceAccess::QUERY_STATUS | ServiceAccess::STOP | ServiceAccess::DELETE,
        )
        .map_err(|e| needs_admin_or(e, "Could not find the service. Is it installed?"))?;
    let _ = writeln!(out, "1. Stop the service.");
    let running = service
        .query_status()
        .map(|s| s.current_state != ServiceState::Stopped)
        .unwrap_or(false);
    if running {
        let _ = service.stop();
        let started = Instant::now();
        while started.elapsed() < STOP_WAIT {
            match service.query_status() {
                Ok(s) if s.current_state == ServiceState::Stopped => break,
                _ => std::thread::sleep(Duration::from_millis(250)),
            }
        }
    }
    let _ = writeln!(out, "2. Remove it.");
    service
        .delete()
        .map_err(|e| format!("Step 2 failed: {e}. Step 1 was taken."))?;
    let _ = writeln!(
        out,
        "Done. The service is gone. The data in {data_dir} is kept. Remove it by hand if you want to."
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_and_shutdown_stop_the_server() {
        assert!(is_stop_request(&ServiceControl::Stop));
        assert!(is_stop_request(&ServiceControl::Shutdown));
        assert!(is_stop_request(&ServiceControl::Preshutdown));
        assert!(!is_stop_request(&ServiceControl::Interrogate));
        assert!(!is_stop_request(&ServiceControl::Pause));
    }

    #[test]
    fn a_failed_run_is_reported_so_windows_restarts_it() {
        assert_eq!(exit_code(&Ok(())), ServiceExitCode::NO_ERROR);
        assert_eq!(
            exit_code(&Err("broken".to_string())),
            ServiceExitCode::ServiceSpecific(2)
        );
    }
}
