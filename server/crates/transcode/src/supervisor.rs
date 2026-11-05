//! The FFmpeg process supervisor (SRV-070): start, watch, kill, restart.
//!
//! One task owns the child. A crash restarts it, and the caller's closure supplies fresh arguments
//! each time, so a session can resume where the crash left it rather than from the beginning. A
//! process that stops reporting progress counts as a crash: a hung driver mustn't hang a viewer.
//!
//! Known gap: if the server itself is killed outright, a running FFmpeg isn't told. It runs until
//! its file ends. Fixing that needs a platform call this crate's `unsafe_code = "forbid"` rules
//! out, or a small helper. Tracked in the spike's report.

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::{Duration, Instant};

use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

/// How much to keep restarting, and when to call a silent process hung.
#[derive(Clone, Copy, Debug)]
pub struct SupervisorConfig {
    /// Crashes allowed inside `window` before it gives up.
    pub max_restarts: u32,
    /// See `max_restarts`.
    pub window: Duration,
    /// No progress line for this long counts as a crash. `None` never does.
    pub stall_timeout: Option<Duration>,
}

impl Default for SupervisorConfig {
    fn default() -> SupervisorConfig {
        SupervisorConfig {
            max_restarts: 3,
            window: Duration::from_secs(60),
            stall_timeout: Some(Duration::from_secs(20)),
        }
    }
}

/// Where the supervised program is up to.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ProcessState {
    /// About to start, or restarting.
    Starting,
    /// Running.
    Running {
        /// Its process id, if the OS gave one.
        pid: Option<u32>,
        /// 0 for the first start, then one more for each restart.
        attempt: u32,
    },
    /// Ran to the end and said it succeeded.
    Finished,
    /// Stopped because we asked.
    Stopped,
    /// Gave up. The text is the last of what it printed.
    Failed(String),
}

impl ProcessState {
    /// It won't change again.
    pub fn is_over(&self) -> bool {
        matches!(
            self,
            ProcessState::Finished | ProcessState::Stopped | ProcessState::Failed(_)
        )
    }
}

/// A handle on one supervised program. Dropping it stops the program.
pub struct Supervised {
    state: watch::Receiver<ProcessState>,
    stop: CancellationToken,
}

impl Drop for Supervised {
    fn drop(&mut self) {
        self.stop.cancel();
    }
}

impl Supervised {
    /// Starts `program`. `args` is called before each start with the attempt number.
    pub fn start<F>(program: PathBuf, config: SupervisorConfig, args: F) -> Supervised
    where
        F: FnMut(u32) -> Vec<OsString> + Send + 'static,
    {
        let (tx, state) = watch::channel(ProcessState::Starting);
        let stop = CancellationToken::new();
        tokio::spawn(run(program, config, args, tx, stop.clone()));
        Supervised { state, stop }
    }

    /// Where it's up to now.
    pub fn state(&self) -> ProcessState {
        self.state.borrow().clone()
    }

    /// Asks it to stop, and waits until it has. Safe to call more than once.
    pub async fn stop(&self) {
        self.stop.cancel();
        let mut rx = self.state.clone();
        let _ = rx.wait_for(ProcessState::is_over).await;
    }

    /// Waits for it to end by itself.
    pub async fn wait(&self) -> ProcessState {
        let mut rx = self.state.clone();
        let out = rx.wait_for(ProcessState::is_over).await;
        out.map_or(ProcessState::Stopped, |s| s.clone())
    }

    /// Watches for changes.
    pub fn watch(&self) -> watch::Receiver<ProcessState> {
        self.state.clone()
    }
}

async fn run<F>(
    program: PathBuf,
    config: SupervisorConfig,
    mut args: F,
    tx: watch::Sender<ProcessState>,
    stop: CancellationToken,
) where
    F: FnMut(u32) -> Vec<OsString> + Send + 'static,
{
    let mut attempt = 0u32;
    let mut crashes: Vec<Instant> = Vec::new();
    loop {
        if stop.is_cancelled() {
            let _ = tx.send(ProcessState::Stopped);
            return;
        }
        let spawned = Command::new(&program)
            .args(args(attempt))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn();
        let mut child = match spawned {
            Ok(c) => c,
            Err(e) => {
                let _ = tx.send(ProcessState::Failed(format!(
                    "couldn't start {}: {e}",
                    program.display()
                )));
                return;
            }
        };
        let _ = tx.send(ProcessState::Running {
            pid: child.id(),
            attempt,
        });

        // Progress lines reset the stall clock. Errors are kept for the failure message.
        let (progress_tx, mut progress_rx) = watch::channel(());
        if let Some(out) = child.stdout.take() {
            tokio::spawn(async move {
                let mut lines = BufReader::new(out).lines();
                while let Ok(Some(_)) = lines.next_line().await {
                    let _ = progress_tx.send(());
                }
            });
        }
        let stderr = child.stderr.take();
        let stderr_task = tokio::spawn(async move {
            let mut text = String::new();
            if let Some(mut err) = stderr {
                let _ = err.read_to_string(&mut text).await;
            }
            text
        });

        let mut progress_open = true;
        let outcome = loop {
            let stall = async {
                match config.stall_timeout {
                    Some(d) => tokio::time::sleep(d).await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                () = stop.cancelled() => break Exit::Asked,
                status = child.wait() => {
                    break match status {
                        Ok(s) if s.success() => Exit::Clean,
                        _ => Exit::Crashed,
                    };
                }
                changed = progress_rx.changed(), if progress_open => {
                    // Its stdout closed if this errs. It's on its way out, and the exit will come.
                    progress_open = changed.is_ok();
                }
                () = stall => break Exit::Hung,
            }
        };
        match outcome {
            Exit::Asked => {
                let _ = child.kill().await;
                let _ = tx.send(ProcessState::Stopped);
                return;
            }
            Exit::Clean => {
                let _ = tx.send(ProcessState::Finished);
                return;
            }
            Exit::Crashed | Exit::Hung => {
                let _ = child.kill().await;
                let said = stderr_task.await.unwrap_or_default();
                let now = Instant::now();
                crashes.retain(|t| now.duration_since(*t) < config.window);
                crashes.push(now);
                tracing::warn!(attempt, hung = matches!(outcome, Exit::Hung), said = %tail(&said), "FFmpeg stopped unexpectedly");
                if crashes.len() as u32 > config.max_restarts {
                    let what = if matches!(outcome, Exit::Hung) {
                        "stopped making progress"
                    } else {
                        "kept crashing"
                    };
                    let _ = tx.send(ProcessState::Failed(format!(
                        "FFmpeg {what}: {}",
                        tail(&said)
                    )));
                    return;
                }
                attempt += 1;
                let _ = tx.send(ProcessState::Starting);
            }
        }
    }
}

enum Exit {
    Asked,
    Clean,
    Crashed,
    Hung,
}

fn tail(text: &str) -> String {
    let t = text.trim();
    let start = t.len().saturating_sub(400);
    let start = (start..=t.len())
        .find(|i| t.is_char_boundary(*i))
        .unwrap_or(t.len());
    t[start..].to_owned()
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// A stand-in for FFmpeg: a shell script. Its argument says which attempt this is.
    fn script(dir: &std::path::Path, body: &str) -> PathBuf {
        let path = dir.join("fake.sh");
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn fast(stall: Option<Duration>) -> SupervisorConfig {
        SupervisorConfig {
            max_restarts: 2,
            window: Duration::from_secs(60),
            stall_timeout: stall,
        }
    }

    #[tokio::test]
    async fn a_clean_exit_is_finished_with_no_restart() {
        let dir = tempfile::tempdir().unwrap();
        let p = script(dir.path(), "exit 0");
        let s = Supervised::start(p, fast(None), |_| vec![]);
        assert_eq!(s.wait().await, ProcessState::Finished);
    }

    #[tokio::test]
    async fn a_crash_restarts_with_fresh_arguments() {
        let dir = tempfile::tempdir().unwrap();
        // Crashes unless told this is attempt 1.
        let p = script(dir.path(), "[ \"$1\" = 1 ] && exit 0\nexit 3");
        let s = Supervised::start(p, fast(None), |a| vec![a.to_string().into()]);
        assert_eq!(s.wait().await, ProcessState::Finished);
    }

    #[tokio::test]
    async fn too_many_crashes_give_up_and_say_what_it_printed() {
        let dir = tempfile::tempdir().unwrap();
        let p = script(dir.path(), "echo 'driver said no' >&2\nexit 1");
        let s = Supervised::start(p, fast(None), |_| vec![]);
        match s.wait().await {
            ProcessState::Failed(text) => {
                assert!(
                    text.contains("kept crashing") && text.contains("driver said no"),
                    "{text}"
                );
            }
            other => panic!("{other:?}"),
        }
    }

    #[tokio::test]
    async fn a_silent_process_counts_as_hung() {
        let dir = tempfile::tempdir().unwrap();
        // exec, so the kill lands on the sleep itself and no child is left holding stderr open.
        let p = script(dir.path(), "exec sleep 30");
        let t = Instant::now();
        let s = Supervised::start(p, fast(Some(Duration::from_millis(150))), |_| vec![]);
        match s.wait().await {
            ProcessState::Failed(text) => {
                assert!(text.contains("stopped making progress"), "{text}")
            }
            other => panic!("{other:?}"),
        }
        assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
    }

    #[tokio::test]
    async fn stop_kills_it_and_a_missing_program_is_a_failure() {
        let dir = tempfile::tempdir().unwrap();
        let p = script(dir.path(), "exec sleep 30");
        let s = Supervised::start(p, fast(None), |_| vec![]);
        let mut w = s.watch();
        w.wait_for(|st| matches!(st, ProcessState::Running { .. }))
            .await
            .unwrap();
        let t = Instant::now();
        s.stop().await;
        assert_eq!(s.state(), ProcessState::Stopped);
        assert!(t.elapsed() < Duration::from_secs(5));
        let gone = Supervised::start(dir.path().join("nope"), fast(None), |_| vec![]);
        assert!(matches!(gone.wait().await, ProcessState::Failed(_)));
    }
}
