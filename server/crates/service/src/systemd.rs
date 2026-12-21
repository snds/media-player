//! The systemd unit and the `systemd-sysusers` line for Linux.

use crate::{DISPLAY_NAME, Settings};

/// The unit file. The server can read the whole system, because media can be anywhere, but can
/// write only its data folder. It runs as its own user with no extra rights, and is restarted if it
/// stops with an error.
pub fn unit(settings: &Settings) -> String {
    let mut command = vec![exec_word(&settings.executable)];
    command.extend(settings.server_arguments().iter().map(|a| exec_word(a)));
    let command = command.join(" ");
    let user = &settings.user;
    // The data folder's last part, which StateDirectory takes relative to /var/lib.
    let state = settings
        .data_dir
        .strip_prefix("/var/lib/")
        .unwrap_or(crate::SERVICE_NAME);
    format!(
        "\
# The media server as a systemd service (SRV-016).
# `mp-server service install` writes this file. server/packaging/README.md says how to install it
# by hand.

[Unit]
Description={DISPLAY_NAME}
After=network-online.target
Wants=network-online.target

[Service]
Type=simple
User={user}
Group={user}
ExecStart={command}
# systemd makes the data folder, owned by the service user and closed to everyone else.
StateDirectory={state}
StateDirectoryMode=0700
UMask=0077
Restart=on-failure
RestartSec=5
# Stopping gives open connections 10 seconds, then closes the database. This leaves room for both.
TimeoutStopSec=30

# Hardening. The server reads media from anywhere but writes only its data folder, never gains
# rights, and can't change the kernel, the clock or the network setup.
NoNewPrivileges=yes
ProtectSystem=strict
ProtectHome=read-only
PrivateTmp=yes
ProtectKernelTunables=yes
ProtectKernelModules=yes
ProtectKernelLogs=yes
ProtectControlGroups=yes
ProtectClock=yes
ProtectHostname=yes
RestrictSUIDSGID=yes
RestrictRealtime=yes
RestrictNamespaces=yes
LockPersonality=yes
CapabilityBoundingSet=
AmbientCapabilities=
SystemCallArchitectures=native
RestrictAddressFamilies=AF_INET AF_INET6 AF_UNIX AF_NETLINK

[Install]
WantedBy=multi-user.target
"
    )
}

/// The `systemd-sysusers` line that makes the service user: a system account with no password, no
/// shell, and the data folder as its home.
pub fn sysusers(settings: &Settings) -> String {
    format!(
        "# The media server's own user (SRV-016). `systemd-sysusers` makes it.\nu {} - \"{DISPLAY_NAME}\" {}\n",
        settings.user, settings.data_dir
    )
}

/// One word of an `ExecStart` line. systemd reads `%` and `$` itself, so they're doubled, and a
/// word with a space or a quote in it is quoted.
pub fn exec_word(word: &str) -> String {
    let escaped = word
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('%', "%%")
        .replace('$', "$$");
    if word.is_empty()
        || word
            .chars()
            .any(|c| c.is_whitespace() || c == '"' || c == '\'')
    {
        format!("\"{escaped}\"")
    } else {
        escaped
    }
}

/// The shipped unit, as `server/packaging/linux/mp-server.service` holds it.
pub fn shipped_unit() -> String {
    unit(&Settings::linux(crate::SHIPPED_EXECUTABLE, None))
}

/// The shipped `sysusers.d` file.
pub fn shipped_sysusers() -> String {
    sysusers(&Settings::linux(crate::SHIPPED_EXECUTABLE, None))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<&str> {
        text.lines().collect()
    }

    #[test]
    fn the_unit_runs_as_its_own_user_and_restarts_after_a_failure() {
        let unit = unit(&Settings::linux("/usr/local/bin/mp-server", None));
        let lines = lines(&unit);
        for needed in [
            "User=mp-server",
            "Group=mp-server",
            "Restart=on-failure",
            "StateDirectory=mp-server",
            "StateDirectoryMode=0700",
            "WantedBy=multi-user.target",
            "ExecStart=/usr/local/bin/mp-server --data-dir /var/lib/mp-server",
        ] {
            assert!(lines.contains(&needed), "{needed} is missing from:\n{unit}");
        }
    }

    #[test]
    fn the_unit_is_hardened() {
        let unit = unit(&Settings::linux("/usr/local/bin/mp-server", None));
        let lines = lines(&unit);
        for needed in [
            "NoNewPrivileges=yes",
            "ProtectSystem=strict",
            "ProtectHome=read-only",
            "PrivateTmp=yes",
            "CapabilityBoundingSet=",
            "RestrictSUIDSGID=yes",
        ] {
            assert!(lines.contains(&needed), "{needed} is missing from:\n{unit}");
        }
        // It never asks for more rights than the user has.
        assert!(!unit.contains("User=root"));
        assert!(!unit.contains("AmbientCapabilities=CAP"));
    }

    #[test]
    fn the_config_file_is_passed_on() {
        let unit = unit(&Settings::linux(
            "/usr/local/bin/mp-server",
            Some("/etc/mp-server/config.toml"),
        ));
        assert!(
            unit.contains(
                "\nExecStart=/usr/local/bin/mp-server --data-dir /var/lib/mp-server --config /etc/mp-server/config.toml\n"
            ),
            "{unit}"
        );
    }

    #[test]
    fn odd_paths_are_quoted_so_systemd_reads_them_as_written() {
        assert_eq!(exec_word("/opt/mp/mp-server"), "/opt/mp/mp-server");
        assert_eq!(exec_word("/opt/my media/mp"), "\"/opt/my media/mp\"");
        assert_eq!(exec_word("/opt/100%/mp"), "/opt/100%%/mp");
        assert_eq!(exec_word("/opt/$HOME/mp"), "/opt/$$HOME/mp");
        assert_eq!(exec_word("/opt/a\"b"), "\"/opt/a\\\"b\"");
        let unit = unit(&Settings::linux("/opt/my media/mp-server", None));
        assert!(
            unit.contains(
                "\nExecStart=\"/opt/my media/mp-server\" --data-dir /var/lib/mp-server\n"
            ),
            "{unit}"
        );
    }

    #[test]
    fn sysusers_makes_a_system_user_with_the_data_folder_as_home() {
        let line = sysusers(&Settings::linux("/usr/local/bin/mp-server", None));
        assert!(
            line.lines()
                .any(|l| l == "u mp-server - \"Media server\" /var/lib/mp-server"),
            "{line}"
        );
    }

    /// The copies in server/packaging are what the docs tell people to install by hand.
    #[test]
    fn the_shipped_files_match_what_install_writes() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../packaging/linux");
        crate::check_shipped(&format!("{dir}/mp-server.service"), &shipped_unit());
        crate::check_shipped(
            &format!("{dir}/mp-server.sysusers.conf"),
            &shipped_sysusers(),
        );
    }
}
