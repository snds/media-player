//! Running the server as a system service that starts on boot (SRV-016): a systemd unit on Linux,
//! a launchd daemon on macOS, and a Windows service.
//!
//! The files are made here from a few settings. The copies in `server/packaging` are made the same
//! way, and a test keeps them equal, so what `mp-server service install` writes can't drift from
//! what the docs show. Installing is a list of steps that is made first and shown in full, and only
//! then carried out. Nothing here runs anything with raised rights: the person runs the command
//! with `sudo`, or from an administrator window, and it stops with a plain message if they didn't.

pub mod launchd;
pub mod plan;
pub mod systemd;
#[cfg(windows)]
pub mod windows;

/// The service's name on every system: the systemd unit, the Windows service and the launchd
/// label's last part.
pub const SERVICE_NAME: &str = "mp-server";
/// The name people see in Windows' Services window and in the systemd unit's description.
pub const DISPLAY_NAME: &str = "Media server";
/// The account the Linux service runs as. It's made by `systemd-sysusers`, has no shell and no
/// password, and owns only the data folder.
pub const LINUX_USER: &str = "mp-server";
/// The launchd job's label. The product has no name or domain yet, and `local.` is the usual prefix
/// for a job with none.
pub const LAUNCHD_LABEL: &str = "local.mp-server";
/// The account the Windows service runs as: Windows' own low-rights service account, which can't
/// change the system and has no network credentials.
pub const WINDOWS_ACCOUNT: &str = r"NT AUTHORITY\LocalService";

/// Where things go on Linux.
pub mod linux_paths {
    /// The data folder. systemd makes it, owned by the service user, from `StateDirectory`.
    pub const DATA_DIR: &str = "/var/lib/mp-server";
    /// The unit file.
    pub const UNIT_FILE: &str = "/etc/systemd/system/mp-server.service";
    /// The folder the unit file goes in, which only an administrator can write to.
    pub const UNIT_DIR: &str = "/etc/systemd/system";
    /// The file that tells `systemd-sysusers` to make the service user.
    pub const SYSUSERS_FILE: &str = "/etc/sysusers.d/mp-server.conf";
}

/// Where things go on macOS.
pub mod macos_paths {
    /// The data folder.
    pub const DATA_DIR: &str = "/Library/Application Support/mp-server";
    /// The folder for the server's log file.
    pub const LOG_DIR: &str = "/Library/Logs/mp-server";
    /// The log file. launchd sends the server's output here.
    pub const LOG_FILE: &str = "/Library/Logs/mp-server/server.log";
    /// The folder for daemons that start before anyone signs in, which only an administrator can
    /// write to.
    pub const DAEMON_DIR: &str = "/Library/LaunchDaemons";
    /// The daemon's file.
    pub const PLIST_FILE: &str = "/Library/LaunchDaemons/local.mp-server.plist";
}

/// Where the shipped copies say the program is. `service install` uses wherever it really is.
pub const SHIPPED_EXECUTABLE: &str = "/usr/local/bin/mp-server";
/// The account the shipped launchd file names, for the person to replace with their own.
pub const SHIPPED_MAC_USER: &str = "YOUR-ACCOUNT";

/// What a service file needs to know. Paths are text, because each file format is text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// The full path of the `mp-server` program.
    pub executable: String,
    /// The data folder, passed to the server as `--data-dir`.
    pub data_dir: String,
    /// A config file, passed as `--config`, if there is one.
    pub config_file: Option<String>,
    /// The account the server runs as.
    pub user: String,
}

impl Settings {
    /// Linux: the `mp-server` user and `/var/lib/mp-server`.
    pub fn linux(executable: &str, config_file: Option<&str>) -> Self {
        Self {
            executable: executable.to_string(),
            data_dir: linux_paths::DATA_DIR.to_string(),
            config_file: config_file.map(str::to_string),
            user: LINUX_USER.to_string(),
        }
    }

    /// macOS: the named account and `/Library/Application Support/mp-server`.
    pub fn macos(executable: &str, config_file: Option<&str>, user: &str) -> Self {
        Self {
            executable: executable.to_string(),
            data_dir: macos_paths::DATA_DIR.to_string(),
            config_file: config_file.map(str::to_string),
            user: user.to_string(),
        }
    }

    /// Windows: LocalService and `mp-server` inside the ProgramData folder.
    pub fn windows(executable: &str, config_file: Option<&str>, program_data: &str) -> Self {
        Self {
            executable: executable.to_string(),
            data_dir: format!("{}\\{SERVICE_NAME}", program_data.trim_end_matches('\\')),
            config_file: config_file.map(str::to_string),
            user: WINDOWS_ACCOUNT.to_string(),
        }
    }

    /// What follows the program's path when the service starts it.
    pub fn server_arguments(&self) -> Vec<String> {
        let mut arguments = vec!["--data-dir".to_string(), self.data_dir.clone()];
        if let Some(config) = &self.config_file {
            arguments.push("--config".to_string());
            arguments.push(config.clone());
        }
        arguments
    }

    /// What Windows' service manager starts the program with. `service run` tells it that it was
    /// started as a service.
    pub fn windows_arguments(&self) -> Vec<String> {
        let mut arguments = vec!["service".to_string(), "run".to_string()];
        arguments.extend(self.server_arguments());
        arguments
    }
}

/// The `icacls` arguments that leave the Windows data folder to the service, the system and
/// administrators. Inherited rights are dropped, so ordinary users can't read the setup code.
/// Accounts are given by their fixed IDs, which don't change with the system's language.
pub fn windows_folder_rights(data_dir: &str) -> Vec<String> {
    [
        data_dir,
        "/inheritance:r",
        "/grant:r",
        // SYSTEM, full control.
        "*S-1-5-18:(OI)(CI)F",
        // The Administrators group, full control.
        "*S-1-5-32-544:(OI)(CI)F",
        // LocalService, the service's own account: read and write.
        "*S-1-5-19:(OI)(CI)M",
    ]
    .iter()
    .map(|part| part.to_string())
    .collect()
}

/// The steps `service install` takes on Windows, in the words it shows before taking them.
pub fn windows_install_steps(settings: &Settings) -> Vec<String> {
    vec![
        format!("Make the data folder {}.", settings.data_dir),
        format!(
            "Run `icacls {}` so only the service, the system and administrators can use it.",
            windows_folder_rights(&settings.data_dir)[1..].join(" ")
        ),
        format!(
            "Register the Windows service `{SERVICE_NAME}` (\"{DISPLAY_NAME}\"), started on boot as {}, running `{}` with `{}`.",
            settings.user,
            settings.executable,
            settings.windows_arguments().join(" ")
        ),
        "Tell Windows to restart it if it stops with an error.".to_string(),
        "Start it.".to_string(),
    ]
}

/// The account the macOS daemon runs as: the one named with `--user`, or else the one that ran
/// `sudo`. Never root, which would give the server the whole computer.
pub fn macos_account(named: Option<String>, sudo_user: Option<String>) -> Result<String, String> {
    let account = named
        .or(sudo_user)
        .filter(|name| !name.trim().is_empty())
        .ok_or("Say which account the server runs as, with `--user NAME`.")?;
    if account == "root" {
        return Err(
            "The server shouldn't run as root. Name an ordinary account with `--user NAME`."
                .to_string(),
        );
    }
    Ok(account)
}

/// Fails if a shipped copy in `server/packaging` differs from `expected`. With
/// `MP_WRITE_SHIPPED=1` it writes the file instead, for after a deliberate change.
#[cfg(test)]
fn check_shipped(path: &str, expected: &str) {
    if std::env::var_os("MP_WRITE_SHIPPED").is_some() {
        std::fs::write(path, expected).unwrap();
        return;
    }
    let shipped = std::fs::read_to_string(path).unwrap_or_default();
    assert_eq!(
        shipped.replace("\r\n", "\n"),
        expected,
        "{path} is out of date. If the change is meant, run the tests once with MP_WRITE_SHIPPED=1."
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mac_daemon_runs_as_the_named_account_or_the_one_that_ran_sudo_never_root() {
        let some = |s: &str| Some(s.to_string());
        assert_eq!(macos_account(some("film"), some("sean")), Ok("film".into()));
        assert_eq!(macos_account(None, some("sean")), Ok("sean".into()));
        let error = macos_account(None, None).unwrap_err();
        assert!(error.contains("--user NAME"), "{error}");
        assert!(macos_account(None, some("")).is_err());
        let error = macos_account(None, some("root")).unwrap_err();
        assert!(error.contains("shouldn't run as root"), "{error}");
        assert!(macos_account(some("root"), some("sean")).is_err());
    }

    #[test]
    fn the_server_is_told_its_data_folder_and_config_file() {
        let settings = Settings::linux("/opt/mp/mp-server", Some("/etc/mp-server/config.toml"));
        assert_eq!(
            settings.server_arguments(),
            [
                "--data-dir",
                "/var/lib/mp-server",
                "--config",
                "/etc/mp-server/config.toml"
            ]
        );
        let without = Settings::linux("/opt/mp/mp-server", None);
        assert_eq!(
            without.server_arguments(),
            ["--data-dir", "/var/lib/mp-server"]
        );
    }

    #[test]
    fn the_windows_service_is_started_as_a_service_in_program_data() {
        let settings = Settings::windows(
            r"C:\Program Files\mp\mp-server.exe",
            None,
            r"C:\ProgramData\",
        );
        assert_eq!(settings.data_dir, r"C:\ProgramData\mp-server");
        assert_eq!(
            settings.windows_arguments(),
            ["service", "run", "--data-dir", r"C:\ProgramData\mp-server"]
        );
        assert_eq!(settings.user, r"NT AUTHORITY\LocalService");
    }

    #[test]
    fn the_windows_data_folder_drops_inherited_rights_and_keeps_out_ordinary_users() {
        let rights = windows_folder_rights(r"C:\ProgramData\mp-server");
        assert_eq!(rights[0], r"C:\ProgramData\mp-server");
        assert!(rights.contains(&"/inheritance:r".to_string()), "{rights:?}");
        assert!(
            rights.contains(&"*S-1-5-19:(OI)(CI)M".to_string()),
            "{rights:?}"
        );
        // Users (S-1-5-32-545) and Everyone (S-1-1-0) get nothing.
        assert!(
            !rights
                .iter()
                .any(|r| r.contains("S-1-5-32-545") || r.contains("S-1-1-0"))
        );
    }

    #[test]
    fn the_windows_steps_are_all_said_before_they_are_taken() {
        let settings = Settings::windows(
            r"C:\mp\mp-server.exe",
            Some(r"C:\mp\config.toml"),
            r"C:\ProgramData",
        );
        let steps = windows_install_steps(&settings).join("\n");
        for needed in [
            r"C:\ProgramData\mp-server",
            "icacls",
            r"NT AUTHORITY\LocalService",
            r"C:\mp\mp-server.exe",
            r"--config C:\mp\config.toml",
            "restart",
            "Start it",
        ] {
            assert!(steps.contains(needed), "{needed} is missing from:\n{steps}");
        }
    }
}
