//! Installing and removing the service on Linux and macOS, as a list of steps.
//!
//! The list is made first and shown in full. Then the rights are checked, before anything changes.
//! Only then is each step taken, and each is shown as it's taken. Nothing here raises its own
//! rights: the person runs the command with `sudo`, which is their decision to make.

use std::fmt::Write as _;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::{LAUNCHD_LABEL, SERVICE_NAME, Settings, launchd, linux_paths, macos_paths, systemd};

/// One thing a plan does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Write a file that everyone can read and only its owner can change.
    WriteFile {
        /// Where.
        path: PathBuf,
        /// What.
        contents: String,
    },
    /// Remove a file, if it's there.
    RemoveFile(PathBuf),
    /// Make a folder, and any above it, that only its owner can use.
    MakeFolder(PathBuf),
    /// Run a program.
    Run {
        /// The program.
        program: String,
        /// Its arguments.
        args: Vec<String>,
        /// Carry on if it fails, as when stopping a service that isn't running.
        may_fail: bool,
    },
}

impl Step {
    fn run(program: &str, args: &[&str]) -> Self {
        Step::Run {
            program: program.to_string(),
            args: args.iter().map(|a| a.to_string()).collect(),
            may_fail: false,
        }
    }

    fn run_may_fail(program: &str, args: &[&str]) -> Self {
        match Self::run(program, args) {
            Step::Run { program, args, .. } => Step::Run {
                program,
                args,
                may_fail: true,
            },
            other => other,
        }
    }

    /// The step in words.
    pub fn describe(&self) -> String {
        match self {
            Step::WriteFile { path, .. } => format!("Write {}", path.display()),
            Step::RemoveFile(path) => format!("Remove {}", path.display()),
            Step::MakeFolder(path) => format!("Make the folder {}", path.display()),
            Step::Run {
                program,
                args,
                may_fail,
            } => {
                let mut text = format!("Run `{program} {}`", args.join(" "));
                if *may_fail {
                    text.push_str(" (it's fine if this fails)");
                }
                text
            }
        }
    }
}

/// What `service install` or `service uninstall` does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// What the plan is for, as the first line shown.
    pub title: String,
    /// A folder the plan writes to. Being able to write a file there is the rights check.
    pub rights_check: PathBuf,
    /// The steps, in order.
    pub steps: Vec<Step>,
    /// What to say when it's done.
    pub done: Vec<String>,
}

/// The message when the command was run without the rights it needs.
pub const NEEDS_ADMIN: &str = "This needs administrator rights, and it was run without them, so nothing was changed. Run the same command again with `sudo` in front.";

impl Plan {
    /// Everything the plan will do, as a numbered list.
    pub fn describe(&self) -> String {
        let mut text = format!("{}\n", self.title);
        for (n, step) in self.steps.iter().enumerate() {
            let _ = writeln!(text, "  {}. {}", n + 1, step.describe());
        }
        text
    }

    /// The plan with each file's contents, for `--dry-run`.
    pub fn describe_with_files(&self) -> String {
        let mut text = self.describe();
        for step in &self.steps {
            if let Step::WriteFile { path, contents } = step {
                let _ = write!(text, "\n--- {} ---\n{contents}", path.display());
            }
        }
        text
    }

    /// Shows the plan, checks the rights, then takes each step. It stops at the first step that
    /// fails and says which steps were taken.
    pub fn carry_out(&self, out: &mut dyn Write) -> Result<(), String> {
        let _ = write!(out, "{}", self.describe());
        let _ = out.flush();
        check_rights(&self.rights_check)?;
        for (n, step) in self.steps.iter().enumerate() {
            let _ = writeln!(out, "{}. {}", n + 1, step.describe());
            let _ = out.flush();
            take(step).map_err(|why| {
                let taken = if n == 0 {
                    "Nothing was changed.".to_string()
                } else {
                    format!("Steps 1 to {n} were taken.")
                };
                format!("Step {} failed: {why}. {taken}", n + 1)
            })?;
        }
        for line in &self.done {
            let _ = writeln!(out, "{line}");
        }
        Ok(())
    }
}

/// Fails with [`NEEDS_ADMIN`] if this process can't write in `dir`. It writes a file there and
/// removes it, which is the one test that asks the system itself.
pub fn check_rights(dir: &Path) -> Result<(), String> {
    let probe = dir.join(format!(".{SERVICE_NAME}-rights-check"));
    let _ = std::fs::remove_file(&probe);
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            Ok(())
        }
        Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
            Err(NEEDS_ADMIN.to_string())
        }
        Err(error) => Err(format!(
            "Could not check for administrator rights in {}: {error}. Nothing was changed.",
            dir.display()
        )),
    }
}

fn take(step: &Step) -> Result<(), String> {
    match step {
        Step::WriteFile { path, contents } => {
            std::fs::write(path, contents).map_err(|e| e.to_string())?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o644))
                    .map_err(|e| e.to_string())?;
            }
            Ok(())
        }
        Step::RemoveFile(path) => match std::fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        },
        Step::MakeFolder(path) => {
            let mut builder = std::fs::DirBuilder::new();
            builder.recursive(true);
            #[cfg(unix)]
            std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
            builder.create(path).map_err(|e| e.to_string())
        }
        Step::Run {
            program,
            args,
            may_fail,
        } => {
            let outcome = Command::new(program).args(args).status();
            match outcome {
                Ok(status) if status.success() => Ok(()),
                _ if *may_fail => Ok(()),
                Ok(status) => Err(format!("`{program}` ended with {status}")),
                Err(error) => Err(format!("`{program}` could not start: {error}")),
            }
        }
    }
}

/// Installing on Linux: make the user, write the unit, then enable and (re)start it.
pub fn linux_install(settings: &Settings) -> Plan {
    let unit = linux_paths::UNIT_FILE;
    let unit_name = format!("{SERVICE_NAME}.service");
    Plan {
        title: "This will install the media server as a systemd service that starts on boot:"
            .to_string(),
        rights_check: PathBuf::from(linux_paths::UNIT_DIR),
        steps: vec![
            Step::WriteFile {
                path: PathBuf::from(linux_paths::SYSUSERS_FILE),
                contents: systemd::sysusers(settings),
            },
            Step::run("systemd-sysusers", &[linux_paths::SYSUSERS_FILE]),
            Step::WriteFile {
                path: PathBuf::from(unit),
                contents: systemd::unit(settings),
            },
            Step::run("systemctl", &["daemon-reload"]),
            Step::run("systemctl", &["enable", &unit_name]),
            Step::run("systemctl", &["restart", &unit_name]),
        ],
        done: vec![
            format!(
                "Done. The server runs as the `{}` user and starts on boot.",
                settings.user
            ),
            format!("Its data is in {}.", settings.data_dir),
            format!("Its setup code: sudo cat {}/setup-code", settings.data_dir),
            format!("Its logs: journalctl -u {SERVICE_NAME}"),
        ],
    }
}

/// Removing on Linux. The data folder and the user stay, so nothing is lost by accident.
pub fn linux_uninstall() -> Plan {
    let unit_name = format!("{SERVICE_NAME}.service");
    Plan {
        title: "This will stop the media server's systemd service and remove it:".to_string(),
        rights_check: PathBuf::from(linux_paths::UNIT_DIR),
        steps: vec![
            Step::run_may_fail("systemctl", &["disable", "--now", &unit_name]),
            Step::RemoveFile(PathBuf::from(linux_paths::UNIT_FILE)),
            Step::run("systemctl", &["daemon-reload"]),
        ],
        done: vec![
            "Done. The service is gone.".to_string(),
            format!(
                "The data in {} and the `{}` user are kept. To remove them too: sudo rm -r {} && sudo userdel {} && sudo rm {}",
                linux_paths::DATA_DIR,
                crate::LINUX_USER,
                linux_paths::DATA_DIR,
                crate::LINUX_USER,
                linux_paths::SYSUSERS_FILE
            ),
        ],
    }
}

/// Installing on macOS: make the data and log folders for the account, write the daemon file, and
/// load it. A daemon that was already loaded is unloaded first, so a new file takes effect.
pub fn macos_install(settings: &Settings) -> Plan {
    let target = format!("system/{LAUNCHD_LABEL}");
    Plan {
        title: format!(
            "This will install the media server as a launchd daemon that starts on boot and runs as `{}`:",
            settings.user
        ),
        rights_check: PathBuf::from(macos_paths::DAEMON_DIR),
        steps: vec![
            Step::MakeFolder(PathBuf::from(&settings.data_dir)),
            Step::run("chown", &[&settings.user, &settings.data_dir]),
            Step::MakeFolder(PathBuf::from(macos_paths::LOG_DIR)),
            Step::run("chown", &[&settings.user, macos_paths::LOG_DIR]),
            Step::run_may_fail("launchctl", &["bootout", &target]),
            Step::WriteFile {
                path: PathBuf::from(macos_paths::PLIST_FILE),
                contents: launchd::plist(settings),
            },
            Step::run(
                "launchctl",
                &["bootstrap", "system", macos_paths::PLIST_FILE],
            ),
        ],
        done: vec![
            "Done. The server is running and starts on boot.".to_string(),
            format!("Its data is in {}.", settings.data_dir),
            format!("Its setup code: cat \"{}/setup-code\"", settings.data_dir),
            format!("Its logs: {}", macos_paths::LOG_FILE),
        ],
    }
}

/// Removing on macOS. The data and logs stay.
pub fn macos_uninstall() -> Plan {
    let target = format!("system/{LAUNCHD_LABEL}");
    Plan {
        title: "This will stop the media server's launchd daemon and remove it:".to_string(),
        rights_check: PathBuf::from(macos_paths::DAEMON_DIR),
        steps: vec![
            Step::run_may_fail("launchctl", &["bootout", &target]),
            Step::RemoveFile(PathBuf::from(macos_paths::PLIST_FILE)),
        ],
        done: vec![
            "Done. The daemon is gone.".to_string(),
            format!(
                "The data in {} and the logs in {} are kept. Remove them by hand if you want to.",
                macos_paths::DATA_DIR,
                macos_paths::LOG_DIR
            ),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linux_install_makes_the_user_before_the_unit_needs_it_and_starts_it_last() {
        let plan = linux_install(&Settings::linux("/usr/local/bin/mp-server", None));
        let text = plan.describe();
        let order = [
            "Write /etc/sysusers.d/mp-server.conf",
            "Run `systemd-sysusers /etc/sysusers.d/mp-server.conf`",
            "Write /etc/systemd/system/mp-server.service",
            "Run `systemctl daemon-reload`",
            "Run `systemctl enable mp-server.service`",
            "Run `systemctl restart mp-server.service`",
        ];
        let mut from = 0;
        for step in order {
            let at = text[from..]
                .find(step)
                .unwrap_or_else(|| panic!("{step} is missing or out of order in:\n{text}"));
            from += at + step.len();
        }
        assert_eq!(plan.steps.len(), order.len(), "{text}");
        assert_eq!(plan.rights_check, Path::new("/etc/systemd/system"));
        assert!(
            plan.steps.contains(&Step::WriteFile {
                path: PathBuf::from("/etc/systemd/system/mp-server.service"),
                contents: systemd::unit(&Settings::linux("/usr/local/bin/mp-server", None)),
            }),
            "{plan:?}"
        );
    }

    #[test]
    fn uninstalling_keeps_the_data_and_says_so() {
        let plan = linux_uninstall();
        assert!(!plan.describe().contains("/var/lib/mp-server"));
        assert!(plan.done.join("\n").contains("/var/lib/mp-server"));
        let plan = macos_uninstall();
        assert!(!plan.describe().contains("Application Support"));
        assert!(plan.done.join("\n").contains("kept"));
    }

    #[test]
    fn macos_install_gives_the_folders_to_the_account_and_loads_the_daemon() {
        let plan = macos_install(&Settings::macos("/usr/local/bin/mp-server", None, "sean"));
        let text = plan.describe();
        for needed in [
            "Make the folder /Library/Application Support/mp-server",
            "Run `chown sean /Library/Application Support/mp-server`",
            "Run `chown sean /Library/Logs/mp-server`",
            "Write /Library/LaunchDaemons/local.mp-server.plist",
            "Run `launchctl bootstrap system /Library/LaunchDaemons/local.mp-server.plist`",
        ] {
            assert!(text.contains(needed), "{needed} is missing from:\n{text}");
        }
        assert!(text.ends_with(
            "launchctl bootstrap system /Library/LaunchDaemons/local.mp-server.plist`\n"
        ));
    }

    #[test]
    fn a_dry_run_shows_every_file_in_full() {
        let settings = Settings::linux("/usr/local/bin/mp-server", None);
        let text = linux_install(&settings).describe_with_files();
        assert!(text.contains(&systemd::unit(&settings)));
        assert!(text.contains(&systemd::sysusers(&settings)));
    }

    /// A plan that writes into a temporary folder, so it can really be carried out.
    fn temp_plan(dir: &Path) -> Plan {
        Plan {
            title: "Test plan:".to_string(),
            rights_check: dir.to_path_buf(),
            steps: vec![
                Step::MakeFolder(dir.join("data")),
                Step::WriteFile {
                    path: dir.join("unit"),
                    contents: "hello\n".to_string(),
                },
            ],
            done: vec!["All done.".to_string()],
        }
    }

    #[test]
    fn the_plan_is_shown_before_any_step_is_taken() {
        let dir = tempfile::tempdir().unwrap();
        let mut out = Vec::new();
        temp_plan(dir.path()).carry_out(&mut out).unwrap();
        let out = String::from_utf8(out).unwrap();
        let shown = out.find("  2. Write").unwrap();
        let taken = out.find("\n1. Make the folder").unwrap();
        assert!(shown < taken, "{out}");
        assert!(out.ends_with("All done.\n"), "{out}");
        assert_eq!(
            std::fs::read_to_string(dir.path().join("unit")).unwrap(),
            "hello\n"
        );
        assert!(dir.path().join("data").is_dir());
    }

    /// Without the rights, it says so plainly and changes nothing.
    #[cfg(unix)]
    #[test]
    fn without_rights_it_stops_before_changing_anything() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let locked = dir.path().join("locked");
        std::fs::create_dir(&locked).unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o500)).unwrap();
        if std::fs::write(locked.join("probe"), "").is_ok() {
            // Running as root, which can write anywhere, so there's nothing to test.
            eprintln!("skipped: this test can't lock out an administrator");
            return;
        }
        let mut plan = temp_plan(&locked);
        // The steps write somewhere they could, to show it's the check that stops them.
        plan.steps = temp_plan(dir.path()).steps;
        let mut out = Vec::new();
        let error = plan.carry_out(&mut out).unwrap_err();
        assert_eq!(error, NEEDS_ADMIN);
        assert!(error.contains("sudo") && error.contains("nothing was changed"));
        assert!(!dir.path().join("unit").exists());
        assert!(!dir.path().join("data").exists());
        assert!(!locked.join(".mp-server-rights-check").exists());
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o700)).unwrap();
    }

    #[test]
    fn a_failing_step_says_which_steps_were_taken() {
        let dir = tempfile::tempdir().unwrap();
        let mut plan = temp_plan(dir.path());
        plan.steps.push(Step::run("mp-server-no-such-program", &[]));
        let error = plan.carry_out(&mut Vec::new()).unwrap_err();
        assert!(error.starts_with("Step 3 failed: "), "{error}");
        assert!(error.ends_with("Steps 1 to 2 were taken."), "{error}");
        // A step that may fail doesn't stop the plan.
        let mut plan = temp_plan(dir.path());
        plan.steps
            .insert(0, Step::run_may_fail("mp-server-no-such-program", &[]));
        plan.carry_out(&mut Vec::new()).unwrap();
    }
}
