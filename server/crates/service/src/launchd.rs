//! The launchd daemon file for macOS.
//!
//! It's a daemon, not an agent: it starts at boot before anyone signs in, and a daemon doesn't get
//! the Local Network prompt (engineering/surfaces/macos.md). It runs as a named account, never as
//! root.

use crate::{LAUNCHD_LABEL, Settings, macos_paths};

/// The property list for `/Library/LaunchDaemons`. launchd restarts the server if it stops with an
/// error, and leaves it stopped after a clean stop.
pub fn plist(settings: &Settings) -> String {
    let mut arguments = String::new();
    for word in std::iter::once(settings.executable.clone()).chain(settings.server_arguments()) {
        arguments.push_str(&format!("\t\t<string>{}</string>\n", xml(&word)));
    }
    let label = xml(LAUNCHD_LABEL);
    let user = xml(&settings.user);
    let log = xml(macos_paths::LOG_FILE);
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<!-- The media server as a launchd daemon (SRV-016). `mp-server service install` writes this file.
     server/packaging/README.md says how to install it by hand. -->
<plist version="1.0">
<dict>
	<key>Label</key>
	<string>{label}</string>
	<key>ProgramArguments</key>
	<array>
{arguments}	</array>
	<key>UserName</key>
	<string>{user}</string>
	<key>RunAtLoad</key>
	<true/>
	<key>KeepAlive</key>
	<dict>
		<key>SuccessfulExit</key>
		<false/>
	</dict>
	<key>ThrottleInterval</key>
	<integer>5</integer>
	<key>ExitTimeOut</key>
	<integer>30</integer>
	<key>Umask</key>
	<integer>63</integer>
	<key>StandardOutPath</key>
	<string>{log}</string>
	<key>StandardErrorPath</key>
	<string>{log}</string>
</dict>
</plist>
"#
    )
}

/// The shipped copy, `server/packaging/macos/local.mp-server.plist`, with an account to replace.
pub fn shipped_plist() -> String {
    plist(&Settings::macos(
        crate::SHIPPED_EXECUTABLE,
        None,
        crate::SHIPPED_MAC_USER,
    ))
}

/// Text made safe inside an XML element.
fn xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sean() -> Settings {
        Settings::macos("/usr/local/bin/mp-server", None, "sean")
    }

    /// The value after a key, on the next line.
    fn after_key<'a>(plist: &'a str, key: &str) -> &'a str {
        let mut lines = plist.lines();
        lines
            .find(|line| line.trim() == format!("<key>{key}</key>"))
            .unwrap_or_else(|| panic!("no {key} in:\n{plist}"));
        lines.next().unwrap().trim()
    }

    #[test]
    fn it_starts_at_boot_as_the_named_account() {
        let plist = plist(&sean());
        assert_eq!(
            after_key(&plist, "Label"),
            "<string>local.mp-server</string>"
        );
        assert_eq!(after_key(&plist, "RunAtLoad"), "<true/>");
        assert_eq!(after_key(&plist, "UserName"), "<string>sean</string>");
    }

    #[test]
    fn it_is_restarted_only_after_a_failure() {
        let plist = plist(&sean());
        assert_eq!(after_key(&plist, "KeepAlive"), "<dict>");
        assert_eq!(after_key(&plist, "SuccessfulExit"), "<false/>");
        // launchd waits this long after asking it to stop, which covers the 10 second grace.
        assert_eq!(after_key(&plist, "ExitTimeOut"), "<integer>30</integer>");
    }

    #[test]
    fn it_runs_the_program_with_its_data_folder() {
        let plist = plist(&Settings::macos(
            "/usr/local/bin/mp-server",
            Some("/etc/mp/config.toml"),
            "sean",
        ));
        assert!(
            plist.contains(
                "\t<array>\n\
                 \t\t<string>/usr/local/bin/mp-server</string>\n\
                 \t\t<string>--data-dir</string>\n\
                 \t\t<string>/Library/Application Support/mp-server</string>\n\
                 \t\t<string>--config</string>\n\
                 \t\t<string>/etc/mp/config.toml</string>\n\
                 \t</array>\n"
            ),
            "{plist}"
        );
        assert_eq!(
            after_key(&plist, "StandardErrorPath"),
            "<string>/Library/Logs/mp-server/server.log</string>"
        );
    }

    #[test]
    fn odd_characters_in_paths_cant_break_the_file() {
        let plist = plist(&Settings::macos("/Users/a&b/<mp>", None, "sean"));
        assert!(
            plist.contains("<string>/Users/a&amp;b/&lt;mp&gt;</string>"),
            "{plist}"
        );
        assert!(!plist.contains("a&b"));
    }

    /// macOS's own checker, where there is one.
    #[cfg(target_os = "macos")]
    #[test]
    fn plutil_accepts_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("local.mp-server.plist");
        std::fs::write(&path, plist(&sean())).unwrap();
        let checked = std::process::Command::new("plutil")
            .arg("-lint")
            .arg(&path)
            .output()
            .unwrap();
        assert!(
            checked.status.success(),
            "{}",
            String::from_utf8_lossy(&checked.stdout)
        );
    }

    #[test]
    fn the_shipped_file_matches_what_install_writes() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../packaging/macos/local.mp-server.plist"
        );
        crate::check_shipped(path, &shipped_plist());
    }
}
