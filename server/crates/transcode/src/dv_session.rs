//! A remuxed film as a whole HLS session: the playlist up front, segments on demand, seek, and cleanup.
//! [`RemuxSession`] runs either of two routes, and everything below holds for both:
//!
//! - **Dolby Vision profile 7 rewritten to 8.1** (SRV-081): [`crate::dv_remux`]'s two FFmpegs with the
//!   rewriter between them.
//! - **A plain remux** (SRV-074, SRV-079): one FFmpeg, the picture copied, the sound copied or converted.
//!   [`crate::plain_remux`] says what's particular to it.
//!
//! Either is run the way [`crate::session::Session`] runs an encoder, with these differences:
//!
//! - **The playlist comes from a keyframe index**, because a remux can only cut where the source has a
//!   keyframe. [`crate::dv_index::SegmentPlan`] decides every segment before any video is made. A
//!   run's cutter is then held to it: a run that finds anything else stops with an error, so a wrong
//!   index can't quietly turn into a wrong playlist.
//! - **A segment's bytes don't depend on the run that made it**, when the sound is copied. See below.
//!   That's what lets one run reuse what another made, and lets a deleted segment be made again.
//! - **It only claims `EXT-X-INDEPENDENT-SEGMENTS` when that's strictly so**, which on a real film it
//!   usually isn't: most keyframes there have RASL frames after them, which need the segment before.
//!   Cutting only at keyframes without them made segments up to 130 s long on that film, so segments
//!   start at any keyframe, the RASL frames stay in, and the tag stays off. In macOS AVPlayer, jumps
//!   came out the same with the tag and without: the right frames, at the right time, in the same
//!   time. Those RASL frames show before their segment's place in the playlist, so a jump into the
//!   segment never asks for them. `DvJumpProbe.swift` in `spikes/server-media/apple` measures this.
//!
//! How the same bytes come out of any run: a run starts reading a couple of seconds before the first
//! segment it wants, and throws away what comes before that segment. FFmpeg's times for a stream's first
//! frames are its best guess, a stream's sound starts wherever it starts, and the rewriter treats a
//! run's first keyframe specially, and this keeps all of those out of what's written. It's a guard, not
//! a fix for something seen: with no run-up the tests still pass, because FFmpeg's own seek landed a
//! keyframe before the time asked for on every clip tried, and nothing promises that it will.
//!
//! What's left that depends on the run is each fragment's number in its `mfhd` box, and the cutter
//! sets that from the plan. Tests compare the bytes, and a run reaching a segment that's already there
//! compares them too, and counts any difference in [`RemuxSession::differences`].
//!
//! **Where the bytes can still differ, in the sound only:**
//!
//! - **Sound frames that aren't a whole number of milliseconds long,** such as AC-3 at 44.1 kHz or any
//!   AAC. FFmpeg counts sound times on from a run's first sound frame, whose time Matroska stored to
//!   the millisecond. So two runs can disagree about the sound's times by up to a millisecond, and a
//!   sound frame can land in the neighbouring fragment for it. AC-3 and E-AC-3 at 48 kHz are 32 ms a
//!   frame, and come out the same.
//! - **Converted sound.** An encoder's frames depend on where it began. A player that crosses from one
//!   run's segment to another's can get a sound frame's worth of overlap or gap there, under 35 ms.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use core_mediainfo::VideoCodec;
use mp_dovi::Stats;
use mp_dovi::index::KeyframeIndex;
use tokio::io::AsyncReadExt;
use tokio::process::{ChildStdin, ChildStdout};
use tokio::sync::Mutex as AsyncMutex;
use tokio::sync::watch;

use crate::cache::{CacheMember, MemberView, SegmentCache, SegmentUse};
use crate::dv_index::{Boundaries, DecodeOffsets, RemuxIndex, SegmentPlan};
use crate::dv_remux::{
    CHUNK_BYTES, DvJob, bad_output, check_init, feed_writer, next_box, write_whole,
};
use crate::ffmpeg::FfmpegTools;
use crate::fmp4::{Init, StreamFacts, moof_frames, set_sequence_number, shift_decode_times};
use crate::plain_remux::{PlainJob, check_plain_init, plain_master_text};
use crate::session::{SessionError, neutralise_edit_lists};
use crate::supervisor::{Feed, FeedError, FeedStarter, ProcessState, Supervised, SupervisorConfig};

/// What a run's cutter says when the source and the index disagree. The cached index, if there is
/// one, gets thrown away, because it won't get any more right by asking again.
pub const INDEX_MISMATCH: &str = "the keyframe index doesn't match the film";

/// How often a cutter that's far enough ahead looks to see whether the player has caught up.
const HELD_POLL: Duration = Duration::from_millis(10);

/// When the playlist claims every segment can be decoded from its own bytes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IndependentClaim {
    /// Only if it's strictly so: no segment after the first opens on a keyframe with RASL frames.
    WhenTrue,
    /// Always. To test what a player does with the claim when it isn't strictly so.
    Always,
    /// Never.
    Never,
}

/// Settings for one session.
#[derive(Clone, Copy, Debug)]
pub struct DvSessionConfig {
    /// A segment runs on to the first allowed keyframe this far on.
    pub segment_secs: u32,
    /// Where segments may start.
    pub boundaries: Boundaries,
    /// When the playlist claims independence.
    pub independent: IndependentClaim,
    /// Stop the run when this many segments are waiting ahead of the player.
    pub ahead_segments: u32,
    /// A request further than this past where the run has got starts a new run there.
    pub restart_gap: u32,
    /// How long one request may wait for its segment.
    pub segment_wait: Duration,
    /// How far before its first wanted segment a run starts reading.
    pub preroll_ms: u64,
    /// The most segments may take up on disk. Past this the ones furthest from the player go, and
    /// they can be made again, byte for byte. Without it, a 72 Mbit/s film watched to the end is the
    /// film's whole size again on disk.
    pub max_disk_bytes: u64,
    /// How FFmpeg gets restarted.
    pub supervisor: SupervisorConfig,
}

impl Default for DvSessionConfig {
    fn default() -> DvSessionConfig {
        DvSessionConfig {
            segment_secs: 4,
            boundaries: Boundaries::AnyKeyframe,
            independent: IndependentClaim::WhenTrue,
            ahead_segments: 8,
            restart_gap: 3,
            segment_wait: Duration::from_secs(30),
            preroll_ms: 2000,
            max_disk_bytes: 8 * 1024 * 1024 * 1024,
            supervisor: SupervisorConfig::default(),
        }
    }
}

/// What a run does between the source and the cutter.
#[derive(Clone, PartialEq, Debug)]
pub enum RemuxRoute {
    /// Dolby Vision profile 7 rewritten to 8.1: two FFmpegs with the rewriter between them.
    DolbyVision(DvJob),
    /// The source's own picture, untouched, through one FFmpeg.
    Plain(PlainJob),
}

/// What the cutter checks a run's init segment for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Expect {
    /// Dolby Vision 8.1.
    DolbyVision,
    /// This codec, with no claim of Dolby Vision.
    Plain(VideoCodec),
}

/// What every run of a session shares.
struct Shared {
    dir: PathBuf,
    expect: Expect,
    /// Where the source stores decode times: what puts every run on one clock.
    offsets: Option<DecodeOffsets>,
    plan: Arc<SegmentPlan>,
    stats: Mutex<Stats>,
    /// Segments a run reached that were already there, and matched.
    same: AtomicU64,
    /// The same, and didn't.
    differ: AtomicU64,
    /// Where the player is: the segment the request in charge wants, or else the last one asked for.
    last_requested: AtomicU32,
    /// [`DvSessionConfig::ahead_segments`].
    ahead: u32,
    /// The limit on every session's segments together, which a cutter asks for room before it writes.
    cache: Option<Arc<SegmentCache>>,
}

impl Shared {
    fn segment_path(&self, n: u32) -> PathBuf {
        segment_path(&self.dir, n)
    }

    /// The player has `ahead` segments waiting, one after another from where it is. A run's cutter
    /// waits here before going on, and the session's watcher stops a run that's waiting. Without the
    /// wait, a run could make far more than that, or the whole film, before the watcher looked.
    fn far_enough_ahead(&self) -> bool {
        let from = self.last_requested.load(Ordering::Relaxed);
        let to = from.saturating_add(self.ahead);
        to <= self.plan.segments.len() as u32 && (from..to).all(|n| self.segment_path(n).exists())
    }
}

fn segment_path(dir: &Path, n: u32) -> PathBuf {
    dir.join(format!("seg{n:05}.m4s"))
}

struct Run {
    first: u32,
    /// The next segment this run will reach.
    position: Arc<AtomicU32>,
    process: Supervised,
}

/// One viewer's film.
pub struct RemuxSession {
    id: String,
    dir: PathBuf,
    tools: FfmpegTools,
    route: RemuxRoute,
    config: DvSessionConfig,
    index: Arc<KeyframeIndex>,
    shared: Arc<Shared>,
    frame_rate: Option<f64>,
    control: AsyncMutex<Option<Run>>,
    /// Where to delete a cached index that turned out wrong.
    cached_index: Option<PathBuf>,
    /// Goes up with every request.
    tickets: AtomicU64,
    /// The newest request still waiting, or 0. Only it may move the run, so two waiting requests far
    /// apart can't keep restarting it for each other.
    in_charge: Arc<AtomicU64>,
    runs_started: AtomicU32,
    last_touch: Mutex<Instant>,
    stopped: AtomicBool,
    /// What the player has had, for the segment cache.
    uses: SegmentUse,
}

/// The name this had when Dolby Vision was its only route.
pub type DvSession = RemuxSession;

impl RemuxSession {
    /// Creates the session folder under `root`, and starts converting Dolby Vision at the segment holding
    /// `start_ms`. `frame_rate` is what the source's probe said, for a track whose header doesn't say.
    /// `cached_index` is where `index` was cached, if it was, so a wrong one can be thrown away.
    #[allow(clippy::too_many_arguments)]
    pub async fn start(
        tools: FfmpegTools,
        job: DvJob,
        root: &Path,
        config: DvSessionConfig,
        index: KeyframeIndex,
        frame_rate: Option<f64>,
        cached_index: Option<PathBuf>,
        start_ms: u64,
    ) -> Result<Arc<RemuxSession>, SessionError> {
        let route = RemuxRoute::DolbyVision(job);
        RemuxSession::start_route(
            tools,
            route,
            root,
            config,
            index,
            None,
            frame_rate,
            cached_index,
            start_ms,
            None,
        )
        .await
    }

    /// As [`RemuxSession::start`], for a plain remux: the picture copied as it is.
    #[allow(clippy::too_many_arguments)]
    pub async fn start_plain(
        tools: FfmpegTools,
        job: PlainJob,
        root: &Path,
        config: DvSessionConfig,
        index: RemuxIndex,
        frame_rate: Option<f64>,
        cached_index: Option<PathBuf>,
        start_ms: u64,
    ) -> Result<Arc<RemuxSession>, SessionError> {
        let route = RemuxRoute::Plain(job);
        RemuxSession::start_route(
            tools,
            route,
            root,
            config,
            index.keyframes,
            index.decode_offsets,
            frame_rate,
            cached_index,
            start_ms,
            None,
        )
        .await
    }

    /// Either route. With a `cache`, the session joins it before its first run, and its cutter asks the
    /// cache for room before every segment it writes.
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn start_route(
        tools: FfmpegTools,
        route: RemuxRoute,
        root: &Path,
        config: DvSessionConfig,
        index: KeyframeIndex,
        offsets: Option<DecodeOffsets>,
        frame_rate: Option<f64>,
        cached_index: Option<PathBuf>,
        start_ms: u64,
        cache: Option<Arc<SegmentCache>>,
    ) -> Result<Arc<RemuxSession>, SessionError> {
        let id = ulid::Ulid::generate().to_string();
        let dir = root.join(&id);
        tokio::fs::create_dir_all(&dir).await?;
        let (plan, expect) = match &route {
            RemuxRoute::DolbyVision(_) => (
                SegmentPlan::new(&index, config.segment_secs, config.boundaries),
                Expect::DolbyVision,
            ),
            RemuxRoute::Plain(job) => (
                SegmentPlan::for_copy(&index, config.segment_secs, config.boundaries),
                Expect::Plain(job.codec),
            ),
        };
        let plan = Arc::new(plan);
        let first = plan.segment_at(start_ms);
        let session = Arc::new(RemuxSession {
            id,
            tools,
            route,
            config,
            index: Arc::new(index),
            shared: Arc::new(Shared {
                dir: dir.clone(),
                expect,
                offsets,
                plan,
                stats: Mutex::new(Stats::default()),
                same: AtomicU64::new(0),
                differ: AtomicU64::new(0),
                last_requested: AtomicU32::new(first),
                ahead: config.ahead_segments,
                cache: cache.clone(),
            }),
            dir,
            frame_rate,
            control: AsyncMutex::new(None),
            cached_index,
            tickets: AtomicU64::new(0),
            in_charge: Arc::new(AtomicU64::new(0)),
            runs_started: AtomicU32::new(0),
            last_touch: Mutex::new(Instant::now()),
            stopped: AtomicBool::new(false),
            uses: SegmentUse::default(),
        });
        if let Some(cache) = &cache {
            let member: Arc<dyn CacheMember> = session.clone();
            cache.join(Arc::downgrade(&member));
        }
        {
            let mut run = session.control.lock().await;
            session.start_run(&mut run, first).await;
        }
        tokio::spawn(watch_over(Arc::downgrade(&session)));
        Ok(session)
    }

    /// This session's name.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Its folder of segments.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The segments it lists.
    pub fn plan(&self) -> &SegmentPlan {
        &self.shared.plan
    }

    /// The keyframes the plan came from.
    pub fn index(&self) -> &KeyframeIndex {
        &self.index
    }

    /// How many segments the film has.
    pub fn total_segments(&self) -> u32 {
        self.shared.plan.segments.len() as u32
    }

    /// Time since a player last asked for something.
    pub fn idle(&self) -> Duration {
        self.last_touch
            .lock()
            .map_or(Duration::ZERO, |t| t.elapsed())
    }

    fn touch(&self) {
        if let Ok(mut t) = self.last_touch.lock() {
            *t = Instant::now();
        }
    }

    /// What it runs.
    pub fn route(&self) -> &RemuxRoute {
        &self.route
    }

    /// What the rewriter has done, in the latest run. All zeros on a plain remux, which has none.
    pub fn stats(&self) -> Stats {
        self.shared.stats.lock().map_or(Stats::default(), |s| *s)
    }

    /// How many runs it has started, for a report or a test.
    pub fn runs_started(&self) -> u32 {
        self.runs_started.load(Ordering::Relaxed)
    }

    /// Segments a run reached that were already made, and how many of those matched byte for byte.
    pub fn compared(&self) -> (u64, u64) {
        (
            self.shared.same.load(Ordering::Relaxed),
            self.shared.differ.load(Ordering::Relaxed),
        )
    }

    /// Segments a run made again that came out different. See the top of this file for when that's
    /// expected. For anything else it's a fault.
    pub fn differences(&self) -> u64 {
        self.shared.differ.load(Ordering::Relaxed)
    }

    /// Whether a run is going right now, and how it's doing.
    pub async fn run_state(&self) -> Option<ProcessState> {
        self.control
            .lock()
            .await
            .as_ref()
            .map(|r| r.process.state())
    }

    fn check_alive(&self) -> Result<(), SessionError> {
        if self.stopped.load(Ordering::Relaxed) {
            Err(SessionError::Stopped)
        } else {
            Ok(())
        }
    }

    /// Where a run should start reading to have settled by segment `n`. `None` is the file's start.
    fn read_from(&self, n: u32) -> Option<u64> {
        if n == 0 {
            return None;
        }
        let wanted = self.shared.plan.segments[n as usize].key_ms - self.config.preroll_ms as i64;
        let keys = &self.index.keyframes;
        let at = keys.partition_point(|k| k.pts_ms <= wanted);
        // The film's first keyframe is its start as far as a run is concerned.
        (at >= 2).then(|| keys[at - 1].pts_ms as u64)
    }

    async fn start_run(&self, slot: &mut Option<Run>, start: u32) {
        if let Some(old) = slot.take() {
            old.process.stop().await;
        }
        self.runs_started.fetch_add(1, Ordering::Relaxed);
        let position = Arc::new(AtomicU32::new(start));
        let preroll: Vec<Option<u64>> = (0..self.total_segments())
            .map(|n| self.read_from(n))
            .collect();
        let process = match &self.route {
            RemuxRoute::DolbyVision(job) => {
                self.start_dv_run(job, start, preroll, position.clone())
            }
            RemuxRoute::Plain(job) => self.start_plain_run(job, start, preroll, position.clone()),
        };
        *slot = Some(Run {
            first: start,
            position,
            process,
        });
    }

    fn start_dv_run(
        &self,
        job: &DvJob,
        start: u32,
        preroll: Vec<Option<u64>>,
        position: Arc<AtomicU32>,
    ) -> Supervised {
        let args_for_writer = job.writer_args();
        let feed: FeedStarter = {
            let ffmpeg = self.tools.ffmpeg.clone();
            let job = job.clone();
            let shared = self.shared.clone();
            Box::new(move |attempt, stdin, stdout| {
                let from = resume_point(&shared, start, attempt);
                position.store(from, Ordering::Relaxed);
                let reader_args = job.reader_args_at(preroll[from as usize]);
                let (alive_tx, alive) = watch::channel(());
                let task = tokio::spawn(pump(
                    ffmpeg.clone(),
                    job.options,
                    reader_args,
                    from,
                    stdin,
                    stdout,
                    shared.clone(),
                    position.clone(),
                    alive_tx,
                ));
                Feed { task, alive }
            })
        };
        Supervised::start_fed(
            self.tools.ffmpeg.clone(),
            self.config.supervisor,
            move |_attempt| args_for_writer.clone(),
            feed,
        )
    }

    /// One FFmpeg, whose arguments say where to start. They're worked out first, and the feed is told.
    fn start_plain_run(
        &self,
        job: &PlainJob,
        start: u32,
        preroll: Vec<Option<u64>>,
        position: Arc<AtomicU32>,
    ) -> Supervised {
        let from_here = Arc::new(AtomicU32::new(start));
        let args = {
            let job = job.clone();
            let shared = self.shared.clone();
            let from_here = from_here.clone();
            move |attempt| {
                let from = resume_point(&shared, start, attempt);
                from_here.store(from, Ordering::Relaxed);
                job.args_at(preroll[from as usize])
            }
        };
        let feed: FeedStarter = {
            let shared = self.shared.clone();
            Box::new(move |_attempt, stdin, stdout| {
                // It reads the file itself. Closing its input now changes nothing for it.
                drop(stdin);
                let from = from_here.load(Ordering::Relaxed);
                position.store(from, Ordering::Relaxed);
                let (alive_tx, alive) = watch::channel(());
                let shared = shared.clone();
                let position = position.clone();
                let task = tokio::spawn(async move {
                    cut_to_plan(stdout, &shared, from, &position, &alive_tx, Ending::Trailer).await
                });
                Feed { task, alive }
            })
        };
        Supervised::start_fed(
            self.tools.ffmpeg.clone(),
            self.config.supervisor,
            args,
            feed,
        )
    }

    fn failed(&self, text: String) -> SessionError {
        // Whatever made the index wrong, the cached copy shouldn't get another go.
        if text.starts_with(INDEX_MISMATCH)
            && let Some(path) = &self.cached_index
        {
            let _ = std::fs::remove_file(path);
        }
        match self.route {
            RemuxRoute::DolbyVision(_) => SessionError::DvFailed(text),
            RemuxRoute::Plain(_) => SessionError::RemuxFailed(text),
        }
    }

    /// One segment's file, waiting for it to be made. Asking for one the run isn't near starts a new
    /// run there, which is what a seek is.
    pub async fn segment(&self, n: u32) -> Result<PathBuf, SessionError> {
        self.check_alive()?;
        if n >= self.total_segments() {
            return Err(SessionError::NoSuchSegment(n));
        }
        self.touch();
        self.shared.last_requested.store(n, Ordering::Relaxed);
        let ticket = self.tickets.fetch_add(1, Ordering::Relaxed) + 1;
        self.in_charge.store(ticket, Ordering::Relaxed);
        // Dropped when this request ends, however it ends. A player giving up cancels it midway.
        let _waiting = Waiting {
            in_charge: self.in_charge.clone(),
            ticket,
        };
        let path = self.shared.segment_path(n);
        let deadline = Instant::now() + self.config.segment_wait;
        loop {
            self.check_alive()?;
            if path.exists() {
                self.resume_if_needed(n).await;
                self.touch();
                self.uses.served(n);
                return Ok(path);
            }
            // A request older than the one in charge takes over once that one's done.
            let may_move = self
                .in_charge
                .compare_exchange(0, ticket, Ordering::Relaxed, Ordering::Relaxed)
                .map_or_else(|holder| holder == ticket, |_| true);
            // The request in charge is where the player is. Another request may have come and gone
            // since this one began, and the watcher mustn't stop the run this one is waiting for
            // because of where that one was.
            if may_move {
                self.shared.last_requested.store(n, Ordering::Relaxed);
            }
            self.ensure_covering(n, may_move).await?;
            if Instant::now() > deadline {
                return Err(SessionError::TimedOut);
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    async fn ensure_covering(&self, n: u32, may_move: bool) -> Result<(), SessionError> {
        let mut slot = self.control.lock().await;
        let restart = match slot.as_ref() {
            None => true,
            Some(run) => match run.process.state() {
                ProcessState::Failed(text) => return Err(self.failed(text)),
                ProcessState::Finished | ProcessState::Stopped => {
                    !self.shared.segment_path(n).exists()
                }
                ProcessState::Starting | ProcessState::Running { .. } => {
                    let at = run.position.load(Ordering::Relaxed);
                    // Behind where the run has got means it won't come back for this one.
                    n < run.first || n < at || n > at + self.config.restart_gap
                }
            },
        };
        // Checked after the run's position: a segment's file appears before its run moves on, so this
        // can't take a segment that was finished a moment ago for one the run missed.
        if restart && may_move && !self.shared.segment_path(n).exists() {
            self.start_run(&mut slot, n).await;
        }
        Ok(())
    }

    /// The first missing segment from `from`.
    fn next_missing(&self, from: u32) -> u32 {
        let total = self.total_segments();
        let mut n = from;
        while n < total && self.shared.segment_path(n).exists() {
            n += 1;
        }
        n
    }

    /// Stopped for being far ahead, and the player has come close to the end of what's made.
    async fn resume_if_needed(&self, n: u32) {
        let mut slot = self.control.lock().await;
        let over = slot.as_ref().is_none_or(|r| r.process.state().is_over());
        if !over {
            return;
        }
        let missing = self.next_missing(n);
        if missing < self.total_segments() && missing < n + self.config.ahead_segments / 2 {
            self.start_run(&mut slot, missing).await;
        }
    }

    /// The init segment, once the run has written it.
    pub async fn init_segment(&self) -> Result<PathBuf, SessionError> {
        let path = self.dir.join("init.mp4");
        let deadline = Instant::now() + self.config.segment_wait;
        loop {
            self.check_alive()?;
            if path.exists() {
                self.touch();
                return Ok(path);
            }
            {
                let slot = self.control.lock().await;
                if let Some(run) = slot.as_ref()
                    && let ProcessState::Failed(text) = run.process.state()
                {
                    return Err(self.failed(text));
                }
            }
            if Instant::now() > deadline {
                return Err(SessionError::TimedOut);
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    /// The master playlist, from what was really written: the init segment's own boxes for the codec
    /// strings, size and range, the index for the rate and bitrate.
    ///
    /// The picture is labelled `hvc1` with Dolby Vision as a supplement, not `dvh1`. That's the label
    /// that played on every Apple target in SRV-002, and it says what's true of the stream: a player
    /// with no Dolby Vision has an ordinary HDR10 stream here.
    ///
    /// A plain remux is labelled as what it is: `avc1` or `hvc1`, and its range from the init segment's
    /// `colr` box. See [`plain_master_text`].
    pub async fn master_playlist(&self) -> Result<String, SessionError> {
        let init = tokio::fs::read(self.init_segment().await?).await?;
        let (peak, average) = self.shared.plan.bandwidth();
        match &self.route {
            RemuxRoute::DolbyVision(_) => {
                master_text(&init, self.frame_rate(), peak, average).map_err(SessionError::DvFailed)
            }
            RemuxRoute::Plain(job) => plain_master_text(
                &init,
                job.codec,
                job.range,
                self.frame_rate(),
                peak,
                average,
            )
            .map_err(SessionError::RemuxFailed),
        }
    }

    /// Frames a second, from the track's header, or else from the source's probe.
    pub fn frame_rate(&self) -> Option<f64> {
        self.index
            .default_duration_ns
            .filter(|ns| *ns > 0)
            .map(|ns| 1e9 / ns as f64)
            .or(self.frame_rate)
    }

    /// The media playlist: the whole film, listed before it's read.
    pub fn media_playlist(&self) -> String {
        self.touch();
        let claim = match self.config.independent {
            IndependentClaim::Always => true,
            IndependentClaim::Never => false,
            IndependentClaim::WhenTrue => self.shared.plan.every_segment_independent(),
        };
        media_text(&self.shared.plan, claim)
    }

    /// Stops the run and deletes the folder. Safe to call twice.
    pub async fn stop(&self) -> Result<(), SessionError> {
        if self.stopped.swap(true, Ordering::Relaxed) {
            return Ok(());
        }
        let run = self.control.lock().await.take();
        if let Some(run) = run {
            run.process.stop().await;
        }
        match tokio::fs::remove_dir_all(&self.dir).await {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.into()),
        }
    }

    /// Deletes segments furthest from the player until they fit, ones behind it first. Never the one
    /// it asked for, or the ones it's about to want.
    fn trim_disk(&self, player: u32) {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return;
        };
        let mut found: Vec<(u32, u64)> = entries
            .filter_map(Result::ok)
            .filter_map(|e| {
                let name = e.file_name();
                let n = name.to_str()?.strip_prefix("seg")?.strip_suffix(".m4s")?;
                Some((n.parse().ok()?, e.metadata().ok()?.len()))
            })
            .collect();
        let mut total: u64 = found.iter().map(|f| f.1).sum();
        if total <= self.config.max_disk_bytes {
            return;
        }
        let keep = player..player.saturating_add(self.config.ahead_segments);
        // Those behind, oldest first, and then those ahead, furthest first.
        found.sort_by_key(|f| {
            if f.0 < player {
                (0, f.0)
            } else {
                (1, u32::MAX - f.0)
            }
        });
        for (n, len) in found {
            if total <= self.config.max_disk_bytes {
                break;
            }
            if keep.contains(&n) {
                continue;
            }
            if std::fs::remove_file(self.shared.segment_path(n)).is_ok() {
                total -= len;
            }
        }
    }
}

impl CacheMember for RemuxSession {
    fn cache_dir(&self) -> &Path {
        &self.dir
    }

    fn cache_view(&self) -> MemberView {
        MemberView {
            playhead: self.shared.last_requested.load(Ordering::Relaxed),
            ahead: self.config.ahead_segments,
            total: self.total_segments(),
            idle: self.idle(),
            asks_first: true,
        }
    }

    fn segment_use(&self) -> &SegmentUse {
        &self.uses
    }
}

impl Drop for RemuxSession {
    fn drop(&mut self) {
        if !self.stopped.load(Ordering::Relaxed) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }
}

struct Waiting {
    in_charge: Arc<AtomicU64>,
    ticket: u64,
}

impl Drop for Waiting {
    fn drop(&mut self) {
        let _ =
            self.in_charge
                .compare_exchange(self.ticket, 0, Ordering::Relaxed, Ordering::Relaxed);
    }
}

/// Stops a run once it's far enough ahead of the player, and keeps the disk within its limit. Ends with
/// the session. By then the run's cutter is already waiting (see [`Shared::far_enough_ahead`]), so
/// what's made stops at the limit however fast the run is.
async fn watch_over(session: Weak<RemuxSession>) {
    loop {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let Some(s) = session.upgrade() else { return };
        if s.stopped.load(Ordering::Relaxed) {
            return;
        }
        let requested = s.shared.last_requested.load(Ordering::Relaxed);
        s.trim_disk(requested);
        let mut slot = s.control.lock().await;
        let Some(run) = slot.as_ref() else { continue };
        if run.process.state().is_over() {
            continue;
        }
        if s.shared.far_enough_ahead()
            && let Some(run) = slot.take()
        {
            run.process.stop().await;
        }
    }
}

/// Where an attempt starts: where the run was asked to, or after a crash, the first segment still missing.
fn resume_point(shared: &Shared, start: u32, attempt: u32) -> u32 {
    let total = shared.plan.segments.len() as u32;
    let mut from = start;
    if attempt > 0 {
        while from + 1 < total && shared.segment_path(from).exists() {
            from += 1;
        }
    }
    from
}

/// How the cutter knows a stream that stopped had reached its end, and didn't just stop.
#[derive(Clone, Copy, Debug)]
enum Ending<'a> {
    /// The feeder says it gave the second FFmpeg the whole of its input.
    Fed(&'a AtomicBool),
    /// FFmpeg wrote its `mfra` box, which it only does as it finishes.
    Trailer,
}

/// The media playlist's text.
pub fn media_text(plan: &SegmentPlan, independent: bool) -> String {
    let target = plan.target_duration();
    let mut out = format!(
        "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:{target}\n#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-PLAYLIST-TYPE:VOD\n"
    );
    if independent {
        out.push_str("#EXT-X-INDEPENDENT-SEGMENTS\n");
    }
    out.push_str("#EXT-X-MAP:URI=\"init.mp4\"\n");
    for n in 0..plan.segments.len() {
        let seconds = plan.length_ms(n) as f64 / 1000.0;
        out.push_str(&format!("#EXTINF:{seconds:.3},\nseg/{n:05}.m4s\n"));
    }
    out.push_str("#EXT-X-ENDLIST\n");
    out
}

/// The master playlist's text, from an init segment's bytes. An `Err` says what's wrong with the
/// stream, because a label that isn't true is worse than none.
pub fn master_text(
    init: &[u8],
    frame_rate: Option<f64>,
    peak: u64,
    average: u64,
) -> Result<String, String> {
    let facts = StreamFacts::parse(init)?;
    if facts.video_entry != "hvc1" {
        return Err(format!(
            "the picture is labelled {}, and only hvc1 is known to work on every Apple target",
            facts.video_entry
        ));
    }
    let (profile, level) = facts
        .dolby_vision
        .ok_or("the init segment has no dvvC box")?;
    if profile != 8 {
        return Err(format!("the dvvC box says profile {profile}"));
    }
    check_init(init)?;
    // A profile 8.1 stream is HDR10 underneath, by definition. Anything else in `colr` contradicts it.
    let range = match facts.transfer {
        Some(16) | None => "PQ",
        Some(other) => {
            return Err(format!(
                "the stream says profile 8.1, which is PQ, and its colr box says transfer {other}"
            ));
        }
    };
    let mut codecs = vec![facts.video_codec];
    codecs.extend(facts.audio_codec);
    let rate = frame_rate
        .filter(|r| *r > 0.0)
        .ok_or("the frame rate isn't known")?;
    Ok(format!(
        "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-STREAM-INF:BANDWIDTH={peak},AVERAGE-BANDWIDTH={average},CODECS=\"{}\",SUPPLEMENTAL-CODECS=\"dvh1.{profile:02}.{level:02}/db1p\",RESOLUTION={}x{},FRAME-RATE={rate:.3},VIDEO-RANGE={range}\nmedia.m3u8\n",
        codecs.join(","),
        facts.width,
        facts.height,
    ))
}

/// One attempt's feed: the first FFmpeg through the rewriter to the second, and the cutter on what
/// comes back. On one task, so dropping it stops everything.
#[allow(clippy::too_many_arguments)]
async fn pump(
    ffmpeg: PathBuf,
    options: mp_dovi::Options,
    reader_args: Vec<std::ffi::OsString>,
    first_wanted: u32,
    stdin: ChildStdin,
    stdout: ChildStdout,
    shared: Arc<Shared>,
    position: Arc<AtomicU32>,
    alive: watch::Sender<()>,
) -> Result<(), FeedError> {
    let fed_to_the_end = AtomicBool::new(false);
    let feed = feed_writer(
        &ffmpeg,
        reader_args,
        options,
        stdin,
        || false,
        &shared.stats,
        &alive,
        &fed_to_the_end,
    );
    let cut = cut_to_plan(
        stdout,
        &shared,
        first_wanted,
        &position,
        &alive,
        Ending::Fed(&fed_to_the_end),
    );
    tokio::try_join!(feed, cut)?;
    Ok(())
}

async fn cut_to_plan(
    mut stdout: ChildStdout,
    shared: &Shared,
    first_wanted: u32,
    position: &AtomicU32,
    alive: &watch::Sender<()>,
    ending: Ending<'_>,
) -> Result<(), FeedError> {
    let mut cutter = Cutter::new(shared, first_wanted, position);
    let mut buf = Vec::with_capacity(CHUNK_BYTES);
    let mut chunk = vec![0u8; CHUNK_BYTES];
    loop {
        let read = stdout
            .read(&mut chunk)
            .await
            .map_err(|e| FeedError::Crashed(format!("reading the second FFmpeg: {e}")))?;
        if read == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..read]);
        while let Some((kind, whole)) = next_box(&mut buf)? {
            let reached = position.load(Ordering::Relaxed);
            cutter.handle_box(&kind, whole).await?;
            // A segment was written. Enough waiting for the player means reading no further: FFmpeg
            // fills its pipe and waits, and the watcher stops the run. Signs of life keep the waiting
            // from looking like a hang. A run that can make the rest of the film in less time than
            // the watcher takes to look still stops here, and doesn't finish the film.
            if position.load(Ordering::Relaxed) != reached {
                while shared.far_enough_ahead() {
                    let _ = alive.send(());
                    tokio::time::sleep(HELD_POLL).await;
                }
            }
        }
        let _ = alive.send(());
    }
    let finished = match ending {
        Ending::Fed(fed_to_the_end) => fed_to_the_end.load(Ordering::SeqCst),
        Ending::Trailer => cutter.saw_trailer,
    };
    if !finished {
        // It stopped early, and its own exit says why.
        return Err(FeedError::ReaderGone);
    }
    if !buf.is_empty() {
        return Err(FeedError::Refused(bad_output(
            "it ended partway through a box",
        )));
    }
    cutter.finish().await
}

fn crashed(e: std::io::Error) -> FeedError {
    FeedError::Crashed(format!("writing a segment: {e}"))
}

/// Cuts a fragmented MP4 stream at the plan's keyframes, and only there.
struct Cutter<'a> {
    shared: &'a Shared,
    position: &'a AtomicU32,
    wanted: u32,
    init_bytes: Vec<u8>,
    init: Option<Init>,
    pending_moof: Option<Vec<u8>>,
    /// The segment being built: its number, its bytes, its earliest show time, its fragments.
    open: Option<(u32, Vec<u8>, i64, u32)>,
    last_end_ms: i64,
    /// FFmpeg wrote its closing `mfra` box.
    saw_trailer: bool,
    /// How far this run's decode times move to be on the clock of a run from the start. Known from its
    /// first fragment.
    delta: Option<i64>,
}

impl<'a> Cutter<'a> {
    fn new(shared: &'a Shared, wanted: u32, position: &'a AtomicU32) -> Cutter<'a> {
        Cutter {
            shared,
            position,
            wanted,
            init_bytes: vec![],
            init: None,
            pending_moof: None,
            open: None,
            last_end_ms: 0,
            saw_trailer: false,
            delta: None,
        }
    }

    async fn handle_box(&mut self, kind: &[u8; 4], whole: Vec<u8>) -> Result<(), FeedError> {
        match kind {
            b"moov" => {
                self.init_bytes.extend_from_slice(&whole);
                self.write_init().await
            }
            b"moof" => {
                self.pending_moof = Some(whole);
                Ok(())
            }
            b"mdat" => {
                let Some(moof) = self.pending_moof.take() else {
                    return Err(FeedError::Refused(bad_output("media with no index")));
                };
                self.fragment(moof, whole).await
            }
            // `ftyp` goes in the init segment. Anything before `moov` belongs with it, and after that
            // a stray box has no place.
            _ if self.init.is_none() => {
                self.init_bytes.extend_from_slice(&whole);
                Ok(())
            }
            b"mfra" => {
                self.saw_trailer = true;
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// Every run writes the same init segment, once its edit list is gone: a run's edit list says
    /// where that run happened to start, which isn't for a player to act on. The fragments' own
    /// times are right on their own.
    async fn write_init(&mut self) -> Result<(), FeedError> {
        match self.shared.expect {
            Expect::DolbyVision => {
                check_init(&self.init_bytes).map_err(|e| {
                    FeedError::Refused(format!("the output isn't Dolby Vision 8.1: {e}"))
                })?;
            }
            Expect::Plain(codec) => {
                check_plain_init(&self.init_bytes, codec).map_err(|e| {
                    FeedError::Refused(format!("the output isn't what was asked for: {e}"))
                })?;
            }
        }
        let init = Init::parse(&self.init_bytes).map_err(|e| FeedError::Refused(bad_output(&e)))?;
        self.init = Some(init);
        let mut bytes = self.init_bytes.clone();
        neutralise_edit_lists(&mut bytes);
        let path = self.shared.dir.join("init.mp4");
        if path.exists() {
            let there = tokio::fs::read(&path).await.map_err(crashed)?;
            if there != bytes {
                self.shared.differ.fetch_add(1, Ordering::Relaxed);
                tracing::warn!("a run's init segment differs from the first run's");
            }
            return Ok(());
        }
        let _room = self
            .shared
            .cache
            .as_ref()
            .map(|c| c.make_room(bytes.len() as u64));
        write_whole(&self.shared.dir, "init.mp4", &bytes)
            .await
            .map_err(crashed)
    }

    fn mismatch(&self, what: String) -> FeedError {
        FeedError::Refused(format!("{INDEX_MISMATCH}: {what}"))
    }

    async fn fragment(&mut self, mut moof: Vec<u8>, mdat: Vec<u8>) -> Result<(), FeedError> {
        let init = self
            .init
            .ok_or_else(|| FeedError::Refused(bad_output("a fragment came before its init")))?;
        let frames =
            moof_frames(&init, &moof[8..]).map_err(|e| FeedError::Refused(bad_output(&e)))?;
        let ms = |t: i64| (init.seconds(t) * 1000.0).round() as i64;
        if self.delta.is_none()
            && let Some(first) = frames.first()
        {
            let delta = match &self.shared.offsets {
                None => 0,
                Some(offsets) => offsets
                    .delta(ms(first.pts), init.timescale)
                    .ok_or_else(|| {
                        self.mismatch(format!(
                            "the run started at {} ms, which isn't a keyframe the index knows",
                            ms(first.pts)
                        ))
                    })?,
            };
            self.delta = Some(delta);
        }
        if let Some(delta) = self.delta.filter(|d| *d != 0) {
            shift_decode_times(&mut moof, init.track, delta)
                .map_err(|e| FeedError::Refused(bad_output(&e)))?;
        }
        let plan = &self.shared.plan;
        // The stored order is decode order, so the first frame is the fragment's keyframe.
        if let Some(first) = frames.first() {
            let key_ms = ms(first.pts);
            if self.open.is_none() {
                let want = plan.segments[self.wanted as usize].key_ms;
                if key_ms < want {
                    return Ok(());
                }
                if key_ms > want {
                    return Err(self.mismatch(format!(
                        "segment {} should open at {want} ms, and the stream reached {key_ms} ms",
                        self.wanted
                    )));
                }
                self.open = Some((self.wanted, vec![], i64::MAX, 0));
                self.position.store(self.wanted, Ordering::Relaxed);
            } else if let Some(n) = self.open.as_ref().map(|o| o.0)
                && let Some(next) = plan.segments.get(n as usize + 1)
            {
                if key_ms > next.key_ms {
                    return Err(self.mismatch(format!(
                        "segment {} should open at {} ms, and the stream reached {key_ms} ms",
                        n + 1,
                        next.key_ms
                    )));
                }
                if key_ms == next.key_ms {
                    self.close().await?;
                    self.open = Some((n + 1, vec![], i64::MAX, 0));
                    self.position.store(n + 1, Ordering::Relaxed);
                }
            }
        }
        let Some((n, bytes, earliest, count)) = self.open.as_mut() else {
            return Ok(());
        };
        // Worked out from the plan, so it's the same in every run, and still goes up through the film.
        let number = (*n << 12) + (*count).min(0xfff) + 1;
        *count += 1;
        set_sequence_number(&mut moof, number).map_err(|e| FeedError::Refused(bad_output(&e)))?;
        if let Some(lowest) = frames.iter().map(|f| ms(f.pts)).min() {
            *earliest = (*earliest).min(lowest);
        }
        bytes.extend_from_slice(&moof);
        bytes.extend_from_slice(&mdat);
        if let Some(end) = frames.iter().map(|f| ms(f.pts + f.duration)).max() {
            self.last_end_ms = self.last_end_ms.max(end);
        }
        Ok(())
    }

    /// Writes the open segment, after checking it starts where the playlist said.
    async fn close(&mut self) -> Result<(), FeedError> {
        let Some((n, bytes, earliest, _)) = self.open.take() else {
            return Ok(());
        };
        let planned = self.shared.plan.segments[n as usize];
        let listed = planned.earliest_ms;
        // A file that opens on a keyframe with leading frames: those can't be decoded, having nothing
        // before them, and FFmpeg guesses their times when it copies them, from no decode times at all in
        // Matroska. Somewhere from the earliest of them to the keyframe is all that can be said.
        let opening_guess = n == 0
            && matches!(self.shared.expect, Expect::Plain(_))
            && (listed - 1..=planned.key_ms + 1).contains(&earliest);
        if (earliest - listed).abs() > 1 && !opening_guess {
            return Err(self.mismatch(format!(
                "segment {n} should show from {listed} ms, and its first frame shows at {earliest} ms"
            )));
        }
        let name = format!("seg{n:05}.m4s");
        // It may be there already, and it may be trimmed away between looking and reading.
        match tokio::fs::read(self.shared.segment_path(n)).await {
            Ok(there) if there == bytes => {
                self.shared.same.fetch_add(1, Ordering::Relaxed);
            }
            Ok(_) => {
                self.shared.differ.fetch_add(1, Ordering::Relaxed);
                tracing::warn!(segment = n, "a run made a segment differently");
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                // Room first, held until the file is whole, so the cache's limit holds.
                let _room = self
                    .shared
                    .cache
                    .as_ref()
                    .map(|c| c.make_room(bytes.len() as u64));
                write_whole(&self.shared.dir, &name, &bytes)
                    .await
                    .map_err(crashed)?;
            }
            Err(e) => return Err(crashed(e)),
        }
        self.position.store(n + 1, Ordering::Relaxed);
        Ok(())
    }

    async fn finish(mut self) -> Result<(), FeedError> {
        if self.pending_moof.is_some() {
            return Err(FeedError::Refused(bad_output(
                "it ended partway through a box",
            )));
        }
        if self.init.is_none() {
            return Err(FeedError::Refused(bad_output("it has no init segment")));
        }
        let plan = self.shared.plan.clone();
        let last = plan.segments.len() as u32 - 1;
        let reached = self.open.as_ref().map(|o| o.0);
        if reached != Some(last) {
            return Err(self.mismatch(format!("the stream ended in segment {reached:?} of {last}")));
        }
        self.close().await?;
        // Within two frames, because the listed end adds one frame to the last one's show time.
        if (self.last_end_ms - plan.end_ms).abs() > 100 {
            return Err(self.mismatch(format!(
                "the film is listed up to {} ms, and its last frame ends at {} ms",
                plan.end_ms, self.last_end_ms
            )));
        }
        Ok(())
    }
}
