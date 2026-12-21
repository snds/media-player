//! The `service` commands of the real binary (SRV-016). Only dry runs and refusals: a test never
//! installs a service on the computer it runs on.

use std::process::{Command, Output};

fn mp_server(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_mp-server"))
        .args(args)
        .env_remove("SUDO_USER")
        .output()
        .unwrap()
}

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

#[test]
fn a_dry_run_shows_the_plan_and_changes_nothing() {
    let mut args = vec!["service", "install", "--dry-run"];
    if cfg!(target_os = "macos") {
        args.extend(["--user", "tester"]);
    }
    let output = mp_server(&args);
    let said = text(&output);
    assert!(output.status.success(), "{said}");
    assert!(
        said.contains("This was a dry run, so nothing was changed."),
        "{said}"
    );
    let file = if cfg!(target_os = "linux") {
        "/etc/systemd/system/mp-server.service"
    } else if cfg!(target_os = "macos") {
        "/Library/LaunchDaemons/local.mp-server.plist"
    } else {
        "Register the Windows service `mp-server`"
    };
    assert!(said.contains(file), "{said}");
    // The service runs the program from where it is now.
    let program = env!("CARGO_BIN_EXE_mp-server");
    let canonical = std::fs::canonicalize(program).unwrap();
    let canonical = canonical.to_str().unwrap().trim_start_matches(r"\\?\");
    assert!(
        said.contains(program) || said.contains(canonical),
        "{program} isn't in:\n{said}"
    );

    let output = mp_server(&["service", "uninstall", "--dry-run"]);
    let said = text(&output);
    assert!(output.status.success(), "{said}");
    assert!(said.contains("nothing was changed"), "{said}");
}

#[test]
fn install_refuses_a_data_folder_of_its_own() {
    let output = mp_server(&["service", "install", "--dry-run", "--data-dir", "/srv/mp"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        text(&output).contains("`--data-dir` can't be set when installing"),
        "{}",
        text(&output)
    );
}

#[test]
fn service_options_go_only_with_service_commands() {
    let output = mp_server(&["--user", "sean"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(text(&output).contains("`--user` goes with `service install` only"));

    let output = mp_server(&["--dry-run"]);
    assert_eq!(output.status.code(), Some(2));

    let output = mp_server(&["service"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(text(&output).contains("needs `install`, `uninstall` or `run`"));
}

#[cfg(not(windows))]
#[test]
fn service_run_is_only_for_windows() {
    let output = mp_server(&["service", "run"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        text(&output).contains("for Windows' service manager only"),
        "{}",
        text(&output)
    );
}

#[cfg(target_os = "macos")]
#[test]
fn the_mac_daemon_never_runs_as_root() {
    let output = mp_server(&["service", "install", "--dry-run", "--user", "root"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(text(&output).contains("shouldn't run as root"));
}
