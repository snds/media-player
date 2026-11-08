//! The FFmpeg process supervisor (SRV-070): start, watch, kill, restart.
//!
//! One task owns the child. A crash restarts it, and the caller's closure supplies fresh arguments
//! each time, so a session can resume where the crash left it rather than from the beginning. A
//! process that stops reporting progress counts as a crash: a hung driver mustn't hang a viewer.
//!
//! A program can also be fed: something else handles its stdin and stdout while it runs (SRV-249). The
//! feed's signs of life then count as progress, because the stdout isn't progress lines. If the feed says
//! the input can't be used, that's the end of it. No restart would help, so it fails at once with
//! that reason, and the program doesn't get the chance to finish what it had as if all were well.
//!
//! Known gap: if the server itself is killed outright, a running FFmpeg isn't told. It runs until
//! its file ends. Fixing that needs a platform call this crate's `unsafe_code = "forbid"` rules
//! out, or a small helper. Tracked in the spike's report.

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::{Duration, Instant};

use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::process::{ChildStdin, ChildStdout, Command};
use tokio::sync::watch;
use tokio::task::JoinHandle;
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

/// How a feed ended badly.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum FeedError {
    /// The input can't be used, and trying again gives the same answer. The text says why.
    Refused(String),
    /// Something went wrong that a fresh start might fix. The text says what.
    Crashed(String),
    /// The program stopped reading. Its own exit says why, so this adds nothing.
    ReaderGone,
}

/// One running feed.
pub struct Feed {
    /// Ends when the input and output do. Must close the stdin it was given, so the program sees the
    /// end of its input.
    pub task: JoinHandle<Result<(), FeedError>>,
    /// Each change counts as progress, so deliberately waiting isn't taken for a hang.
    pub alive: watch::Receiver<()>,
}

/// Starts a feed for one attempt of the program.
pub type FeedStarter = Box<dyn FnMut(u32, ChildStdin, ChildStdout) -> Feed + Send>;

/// How fast FFmpeg is working, from the latest block of `-progress` lines it wrote (SRV-292).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct EncodeProgress {
    /// How many seconds of film it makes in a second. Above 1 keeps ahead of a player.
    pub speed: Option<f64>,
    /// Frames it makes in a second.
    pub frames_per_second: Option<f64>,
}

/// Reads FFmpeg's `-progress` output, one `key=value` line at a time. A block ends with a
/// `progress=` line, and only then is what it said kept, so a half-read block is never seen.
#[derive(Default)]
struct ProgressLines {
    speed: Option<f64>,
    frames_per_second: Option<f64>,
}

impl ProgressLines {
    /// Takes one line, and gives back a whole block when this line ends one.
    fn take(&mut self, line: &str) -> Option<EncodeProgress> {
        let (key, value) = line.trim().split_once('=')?;
        let value = value.trim();
        match key.trim() {
            // `N/A` before the first frame, and `1.23x` after.
            "speed" => self.speed = number(value.trim_end_matches('x')),
            "fps" => self.frames_per_second = number(value),
            "progress" => {
                return Some(EncodeProgress {
                    speed: self.speed.take(),
                    frames_per_second: self.frames_per_second.take(),
                });
            }
            _ => {}
        }
        None
    }
}

/// A finite number that isn't below zero, or nothing.
fn number(text: &str) -> Option<f64> {
    text.parse::<f64>()
        .ok()
        .filter(|n| n.is_finite() && *n >= 0.0)
}

/// A handle on one supervised program. Dropping it stops the program.
pub struct Supervised {
    state: watch::Receiver<ProcessState>,
    stop: CancellationToken,
    progress: watch::Receiver<Option<EncodeProgress>>,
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
        Supervised::launch(program, config, args, None)
    }

    /// As [`Supervised::start`], with `feed` handling the program's stdin and stdout on each attempt.
    pub fn start_fed<F>(
        program: PathBuf,
        config: SupervisorConfig,
        args: F,
        feed: FeedStarter,
    ) -> Supervised
    where
        F: FnMut(u32) -> Vec<OsString> + Send + 'static,
    {
        Supervised::launch(program, config, args, Some(feed))
    }

    fn launch<F>(
        program: PathBuf,
        config: SupervisorConfig,
        args: F,
        feed: Option<FeedStarter>,
    ) -> Supervised
    where
        F: FnMut(u32) -> Vec<OsString> + Send + 'static,
    {
        let (tx, state) = watch::channel(ProcessState::Starting);
        let (progress_tx, progress) = watch::channel(None);
        let stop = CancellationToken::new();
        tokio::spawn(run(
            program,
            config,
            args,
            feed,
            tx,
            progress_tx,
            stop.clone(),
        ));
        Supervised {
            state,
            stop,
            progress,
        }
    }

    /// How fast it's working, from the last whole block of progress lines it wrote. `None` before
    /// the first block, once it has ended, and always for a fed program, whose stdout isn't
    /// progress lines.
    pub fn progress(&self) -> Option<EncodeProgress> {
        if self.state().is_over() {
            return None;
        }
        *self.progress.borrow()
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

/// How long a feed gets to finish, once the program it feeds has ended well.
const FEED_FINISH: Duration = Duration::from_secs(30);

async fn run<F>(
    program: PathBuf,
    config: SupervisorConfig,
    mut args: F,
    mut feed_starter: Option<FeedStarter>,
    tx: watch::Sender<ProcessState>,
    progress_out: watch::Sender<Option<EncodeProgress>>,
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
            .stdin(if feed_starter.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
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

        let (mut feed_task, mut feed_alive) = match (
            feed_starter.as_mut(),
            child.stdin.take(),
            child.stdout.take(),
        ) {
            (Some(start), Some(stdin), Some(stdout)) => {
                let feed = start(attempt, stdin, stdout);
                (Some(feed.task), Some(feed.alive))
            }
            (None, _, stdout) => {
                child.stdout = stdout;
                (None, None)
            }
            _ => (None, None),
        };

        // Progress lines reset the stall clock, and say how fast it's going. Errors are kept for
        // the failure message. A restart starts with nothing known.
        let _ = progress_out.send(None);
        let (progress_tx, mut progress_rx) = watch::channel(());
        if let Some(out) = child.stdout.take() {
            let progress_out = progress_out.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(out).lines();
                let mut block = ProgressLines::default();
                while let Ok(Some(line)) = lines.next_line().await {
                    if let Some(read) = block.take(&line) {
                        let _ = progress_out.send(Some(read));
                    }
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
        let mut feed_said = String::new();
        let outcome = loop {
            let feed_ended = async {
                match feed_task.as_mut() {
                    Some(task) => task.await,
                    None => std::future::pending().await,
                }
            };
            let feed_signs_of_life = async {
                match feed_alive.as_mut() {
                    Some(alive) => {
                        // Closed means the feed has ended, and its task says how.
                        if alive.changed().await.is_err() {
                            std::future::pending::<()>().await;
                        }
                    }
                    None => std::future::pending().await,
                }
            };
            let stall = async {
                match config.stall_timeout {
                    Some(d) => tokio::time::sleep(d).await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                () = stop.cancelled() => break Exit::Asked,
                ended = feed_ended => {
                    feed_task = None;
                    match ended {
                        Ok(Ok(()) | Err(FeedError::ReaderGone)) => {}
                        Ok(Err(FeedError::Refused(why))) => break Exit::Refused(why),
                        Ok(Err(FeedError::Crashed(why))) => {
                            feed_said = why;
                            break Exit::Crashed;
                        }
                        Err(e) => {
                            feed_said = format!("the feed stopped: {e}");
                            break Exit::Crashed;
                        }
                    }
                }
                () = feed_signs_of_life => {}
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
        // A clean exit can race the feed's refusal, because a refused feed closes stdin too, and the
        // program then finishes normally on what it had. So look before calling it finished.
        // A stop asked for meanwhile still stops it at once: a feed may be holding back on purpose,
        // with the program's last output still in the pipe, and it isn't finished until it's read.
        let outcome = match (outcome, feed_task.take()) {
            (Exit::Clean, Some(mut task)) => {
                let finished = tokio::select! {
                    () = stop.cancelled() => None,
                    ended = tokio::time::timeout(FEED_FINISH, &mut task) => Some(ended),
                };
                match finished {
                    None => {
                        task.abort();
                        Exit::Asked
                    }
                    Some(Ok(Ok(Ok(()) | Err(FeedError::ReaderGone)))) => Exit::Clean,
                    Some(Ok(Ok(Err(FeedError::Refused(why))))) => Exit::Refused(why),
                    Some(Ok(Ok(Err(FeedError::Crashed(why))))) => {
                        feed_said = why;
                        Exit::Crashed
                    }
                    Some(Ok(Err(e))) => {
                        feed_said = format!("the feed stopped: {e}");
                        Exit::Crashed
                    }
                    Some(Err(_)) => {
                        task.abort();
                        feed_said = "the feed didn't finish after the program did".to_owned();
                        Exit::Crashed
                    }
                }
            }
            (outcome, Some(task)) => {
                task.abort();
                outcome
            }
            (outcome, None) => outcome,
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
            Exit::Refused(why) => {
                let _ = child.kill().await;
                tracing::warn!(attempt, %why, "the input was refused");
                let _ = tx.send(ProcessState::Failed(why));
                return;
            }
            Exit::Crashed | Exit::Hung => {
                let _ = child.kill().await;
                let mut said = stderr_task.await.unwrap_or_default();
                if !feed_said.is_empty() {
                    said.push_str(&feed_said);
                }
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
    Refused(String),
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
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// A stand-in for FFmpeg: a shell script. Its argument says which attempt this is.
    fn script(dir: &std::path::Path, body: &str) -> PathBuf {
        let path = dir.join("fake.sh");
        crate::testing::write_executable(&path, &format!("#!/bin/sh\n{body}\n")).unwrap();
        path
    }

    fn fast(stall: Option<Duration>) -> SupervisorConfig {
        SupervisorConfig {
            max_restarts: 2,
            window: Duration::from_secs(60),
            stall_timeout: stall,
        }
    }

    #[test]
    fn progress_is_read_a_whole_block_at_a_time() {
        let mut block = ProgressLines::default();
        assert_eq!(block.take("frame=10"), None);
        assert_eq!(block.take("fps=0.00"), None);
        assert_eq!(block.take("speed=N/A"), None);
        assert_eq!(
            block.take("progress=continue"),
            Some(EncodeProgress {
                speed: None,
                frames_per_second: Some(0.0),
            })
        );
        for line in ["fps=47.9", "out_time_us=2000000", "speed= 1.99x", "garbage"] {
            assert_eq!(block.take(line), None, "{line}");
        }
        assert_eq!(
            block.take("progress=end"),
            Some(EncodeProgress {
                speed: Some(1.99),
                frames_per_second: Some(47.9),
            })
        );
        // Nothing carries over into the next block.
        assert_eq!(
            block.take("progress=continue"),
            Some(EncodeProgress {
                speed: None,
                frames_per_second: None,
            })
        );
        assert_eq!(number("-1"), None);
        assert_eq!(number("inf"), None);
    }

    /// The speed comes from what the program wrote, while it runs, and goes when it ends.
    #[tokio::test]
    async fn a_running_programs_speed_is_what_it_last_wrote() {
        let dir = tempfile::tempdir().unwrap();
        let p = script(
            dir.path(),
            "echo fps=24\necho speed=1.5x\necho progress=continue\necho speed=3x\nexec sleep 30",
        );
        let s = Supervised::start(p, fast(None), |_| vec![]);
        let deadline = Instant::now() + Duration::from_secs(5);
        while s.progress().is_none() {
            assert!(Instant::now() < deadline, "no progress was read");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        // The `speed=3x` line has no `progress=` after it, so it isn't counted yet.
        assert_eq!(
            s.progress(),
            Some(EncodeProgress {
                speed: Some(1.5),
                frames_per_second: Some(24.0),
            })
        );
        s.stop().await;
        assert_eq!(s.progress(), None);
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

    /// `cat` as the program: exits cleanly when its stdin closes, whatever the reason it closed.
    fn fed(
        dir: &std::path::Path,
        stall: Option<Duration>,
        outcomes: Vec<Result<(), FeedError>>,
    ) -> (Supervised, Arc<AtomicU32>) {
        let p = script(dir, "exec cat >/dev/null");
        let starts = Arc::new(AtomicU32::new(0));
        let counted = starts.clone();
        let mut outcomes = outcomes.into_iter();
        let feed: FeedStarter = Box::new(move |_, stdin, _stdout| {
            counted.fetch_add(1, Ordering::SeqCst);
            let outcome = outcomes.next().unwrap_or(Ok(()));
            let (tx, alive) = watch::channel(());
            Feed {
                task: tokio::spawn(async move {
                    drop(stdin);
                    let _keep = tx;
                    outcome
                }),
                alive,
            }
        });
        (
            Supervised::start_fed(p, fast(stall), |_| vec![], feed),
            starts,
        )
    }

    #[tokio::test]
    async fn a_finished_feed_lets_the_program_finish() {
        let dir = tempfile::tempdir().unwrap();
        let (s, starts) = fed(dir.path(), None, vec![Ok(())]);
        assert_eq!(s.wait().await, ProcessState::Finished);
        assert_eq!(starts.load(Ordering::SeqCst), 1);
    }

    /// The program would happily exit 0 here, on half its input. That must not read as success.
    #[tokio::test]
    async fn a_refused_feed_fails_at_once_with_its_reason_and_no_restart() {
        let dir = tempfile::tempdir().unwrap();
        for _ in 0..20 {
            let (s, starts) = fed(
                dir.path(),
                None,
                vec![Err(FeedError::Refused("frame 3 has no metadata".into()))],
            );
            assert_eq!(
                s.wait().await,
                ProcessState::Failed("frame 3 has no metadata".into())
            );
            assert_eq!(starts.load(Ordering::SeqCst), 1);
        }
    }

    #[tokio::test]
    async fn a_crashed_feed_restarts_and_too_many_give_up_saying_why() {
        let dir = tempfile::tempdir().unwrap();
        let crash = || Err(FeedError::Crashed("the reader died".into()));
        let (s, starts) = fed(dir.path(), None, vec![crash(), Ok(())]);
        assert_eq!(s.wait().await, ProcessState::Finished);
        assert_eq!(starts.load(Ordering::SeqCst), 2);
        let (s, _) = fed(dir.path(), None, vec![crash(), crash(), crash(), crash()]);
        match s.wait().await {
            ProcessState::Failed(text) => assert!(text.contains("the reader died"), "{text}"),
            other => panic!("{other:?}"),
        }
    }

    /// A feed that holds back on purpose is alive, and one that's stuck isn't.
    #[tokio::test]
    async fn signs_of_life_from_a_feed_hold_off_the_hang_check() {
        let dir = tempfile::tempdir().unwrap();
        let p = script(dir.path(), "exec cat >/dev/null");
        let feed: FeedStarter = Box::new(|_, stdin, _stdout| {
            let (tx, alive) = watch::channel(());
            Feed {
                task: tokio::spawn(async move {
                    for _ in 0..12 {
                        tokio::time::sleep(Duration::from_millis(50)).await;
                        let _ = tx.send(());
                    }
                    drop(stdin);
                    Ok(())
                }),
                alive,
            }
        });
        let s = Supervised::start_fed(p, fast(Some(Duration::from_millis(200))), |_| vec![], feed);
        assert_eq!(s.wait().await, ProcessState::Finished);

        let p = script(dir.path(), "exec cat >/dev/null");
        let feed: FeedStarter = Box::new(|_, stdin, _stdout| {
            let (tx, alive) = watch::channel(());
            Feed {
                task: tokio::spawn(async move {
                    let _hold = (tx, stdin);
                    tokio::time::sleep(Duration::from_secs(30)).await;
                    Ok(())
                }),
                alive,
            }
        });
        let s = Supervised::start_fed(p, fast(Some(Duration::from_millis(100))), |_| vec![], feed);
        match s.wait().await {
            ProcessState::Failed(text) => {
                assert!(text.contains("stopped making progress"), "{text}")
            }
            other => panic!("{other:?}"),
        }
    }

    /// The program has ended well and its feed is holding back on purpose, with output left unread.
    /// A stop then stops it at once. It doesn't wait out the feed, and it isn't a crash.
    #[tokio::test]
    async fn a_stop_while_a_finished_programs_feed_holds_back_is_prompt() {
        // A system program, not a script written just now: running a file another test thread has
        // open for writing can fail with "text file busy".
        let p = PathBuf::from("/bin/echo");
        let (ended_tx, ended) = tokio::sync::oneshot::channel();
        let mut ended_tx = Some(ended_tx);
        let feed: FeedStarter = Box::new(move |_, stdin, mut stdout| {
            let (tx, alive) = watch::channel(());
            let ended_tx = ended_tx.take();
            Feed {
                task: tokio::spawn(async move {
                    drop(stdin);
                    let mut out = String::new();
                    let _ = stdout.read_to_string(&mut out).await;
                    if let Some(t) = ended_tx {
                        let _ = t.send(());
                    }
                    loop {
                        let _ = tx.send(());
                        tokio::time::sleep(Duration::from_millis(10)).await;
                    }
                }),
                alive,
            }
        });
        let s = Supervised::start_fed(
            p,
            fast(Some(Duration::from_millis(200))),
            |_| vec!["left-over".into()],
            feed,
        );
        assert!(ended.await.is_ok(), "the feed never ran: {:?}", s.state());
        // Its output has closed, so it has exited or is about to. Either order has to end the same.
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(matches!(s.state(), ProcessState::Running { .. }));
        let t = Instant::now();
        s.stop().await;
        assert_eq!(s.state(), ProcessState::Stopped);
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
