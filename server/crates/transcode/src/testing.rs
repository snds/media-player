//! Helpers for tests that run a stand-in for FFmpeg. Not for anything else.
//!
//! A test that writes a script and runs it can fail with "Text file busy" (`ETXTBSY`): while this
//! process has the file open to write it, another test's thread may start a child, and that child holds
//! a copy of the open file until it runs its own program. The system refuses to run a file someone has
//! open for writing. So [`write_executable`] never opens the script for writing in this process: it
//! writes the text to a side file, and a separate `cp` writes the script itself and exits before anything
//! runs it.

/// Writes `text` to `path` as a program this process can run, without ever holding it open for writing.
#[cfg(unix)]
pub fn write_executable(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mut side = path.as_os_str().to_owned();
    side.push(".text");
    let side = std::path::PathBuf::from(side);
    std::fs::write(&side, text)?;
    let copied = std::process::Command::new("cp")
        .arg(&side)
        .arg(path)
        .status()?;
    let _ = std::fs::remove_file(&side);
    if !copied.success() {
        return Err(std::io::Error::other(format!("cp ended with {copied}")));
    }
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
}
