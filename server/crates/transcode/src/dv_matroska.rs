//! A Dolby Vision profile 7 film as one live Matroska stream, with its TrueHD copied (SRV-264).
//!
//! HLS with fragmented MP4 can't carry TrueHD to the players that matter, so on that route it converts to
//! E-AC-3 and Atmos is lost. Matroska carries both. So this is the first half of [`crate::dv_remux`] with
//! nothing after it: one FFmpeg reads the source's packets as they are, [`mp_dovi::StreamRewriter`]
//! converts the picture's metadata as they pass, and the bytes go straight out over HTTP. The sound is
//! copied without being looked at, and no second FFmpeg touches anything.
//!
//! **Nothing goes to disk**, apart from the keyframe index's cache, which every Dolby Vision session has.
//!
//! **A slow reader slows the source.** Between the rewriter and the socket is a fixed buffer. When it's
//! full, the rewriter stops reading the pipe, the pipe fills, and FFmpeg stops reading the film. A reader
//! hanging up drops the buffer's far end, which cancels the run and kills FFmpeg.
//!
//! **A seek is a new request**, `?start_ms=`, which replaces whatever this session was sending: a viewer
//! is only ever at one place, so one session never runs two FFmpegs. The keyframe comes from the index,
//! and the reader starts at least [`MatroskaConfig::preroll_ms`] before it, for two reasons, both
//! measured on a real film with FFmpeg 9.0.2. A seek to a keyframe's own time lands one keyframe early.
//! And what comes first is wrong: the first frames get times of FFmpeg's own, up to 41 ms out, the sound
//! is skipped up to its next major sync, and that packet gets the *picture's* time, 84 ms out in the case
//! looked at. [`mp_dovi::StartGate`] then throws away everything before the keyframe, so none of it goes
//! out.
//!
//! **RASL frames.** The keyframe a seek opens on is that run's first frame, so DR-60's rule applies there
//! as it does at a film's start: its RASL frames show before it and need pictures that aren't in this
//! stream, so they're left out. RADL frames stay. A stream from the film's start reads the whole file,
//! with every sound packet in it.
//!
//! **Sound and picture start together.** After a seek, sound packets timed before the first picture go.
//! The first one kept is then within a packet's length of it. A TrueHD decoder can only begin at a major
//! sync, so what's heard can start later than that. The packets before it are still sent, unchanged,
//! because working out what a decoder will do isn't this route's job.
//!
//! **Times stay the film's own**, as on every Dolby Vision route: a stream from 90 minutes in has a first
//! frame timed at 90 minutes. Whether that suits a real player isn't known yet (see SRV-264's row).
//!
//! **What the Matroska header says.** A Segment of unknown length, no Duration, no seek table, no cue list.
//! The length isn't known when the header goes out: a stream can fail or be stopped, and one after a seek
//! is shorter than the film. Byte positions don't exist yet either. So all a player has is what's true:
//! the tracks, and then clusters in order. It gets the film's length from the server's API, and the time
//! this stream opens at from the `X-Stream-Start-Ms` response header.
//!
//! **`Range` and `HEAD`.** See [`crate::http`]. In short: there are no stable byte offsets, because the
//! stream is made as it's sent and depends on where it started, so `Accept-Ranges: none`. `bytes=0-` is
//! the whole stream, as any `GET` is, because FFmpeg-based and other players send it first. Any other range
//! gets 416. Ignoring it would hand a player that asked to resume the start of the film instead. `HEAD`
//! answers with the headers and starts nothing.
//!
//! **Failures are never a clean ending.** The source ending early, a broken packet, a rewriter failure and
//! FFmpeg dying all stop the stream with the HTTP body cut off, with no final chunk, so it can't look
//! complete. A failure before the first frame is an HTTP 500 instead. Either way
//! [`DvMatroskaSession::status`] has the `FailedRoute` to report to the decision engine. There's no
//! restart: bytes a player already has can't be taken back, and it can ask again with `start_ms`.
//!
//! FFmpeg's reader leaves every packet's bytes and time alone once it's settled. It does lose Matroska's
//! discardable flag, and adds a keyframe flag to a random access frame the source doesn't flag.
//!
//! Nothing here checks a TrueHD packet's insides, so a packet that's damaged in the source arrives damaged.
//! It's copied, and only a block's framing in the container is checked.
//!
//! Not shown by anything here: Dolby Vision on a screen, any real device, or any player but FFmpeg.
//!
//! **The plain route (SRV-283)** is this with the rewrite left out: [`MatroskaSession::new_plain`],
//! with a [`crate::plain_matroska::PlainMatroskaJob`]. Everything above holds for it, because all of it
//! lives in this session or in `mp_dovi`'s stream handling, which [`mp_dovi::StreamRewriter::copying`]
//! keeps: the gate, the run-up, the RASL rule, the sound trimmed to the first picture, the header, the
//! HTTP rules and the failures. What differs:
//!
//! - **Nothing is converted.** Every frame, and the track's header with its colour tags, HDR10 metadata
//!   and any Dolby Vision record, go out as FFmpeg's reader wrote them. So HDR10, HLG, SDR, and Dolby
//!   Vision of any profile the engine sends with no rewrite, which is profile 8 as a rule.
//! - **H.264 too.** It has no RASL marking, so at a run's start every frame after the keyframe that
//!   shows before it goes, and the first picture is the keyframe's. See `mp_dovi`'s copy.
//! - **Any source FFmpeg reads**, through [`crate::dv_index::load_remux_index`]'s keyframes: the
//!   Matroska reader for HEVC in Matroska, FFprobe's packet list otherwise. Tested from Matroska and
//!   MP4. An MPEG-TS source isn't tested, and its frames would change framing on the way, because
//!   Matroska stores NAL units with lengths and TS with start codes.
//! - **Every failure names `Repackage { Matroska }`**, because there's no rewrite to blame.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, ready};
use std::time::{Duration, Instant};

use core_decision::FailedRoute;
use core_mediainfo::Container;
use mp_dovi::index::{Keyframe, KeyframeIndex};
use mp_dovi::{ConvertError, Options, StartGate, Stats, StreamRewriter};
use serde::Serialize;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt, DuplexStream, ReadBuf};
use tokio::process::Command;
use tokio::sync::Mutex as AsyncMutex;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio_util::sync::{CancellationToken, DropGuard};

use crate::dv_remux::{CHUNK_BYTES, DvJob};
use crate::ffmpeg::{BuildInfo, FfmpegTools, capture_for};
use crate::pipeline::AudioStep;
use crate::plain_matroska::PlainMatroskaJob;
use crate::session::SessionError;

/// What the self-test may take: it sends a tiny clip twice and reads it back.
const SELF_TEST_LIMIT: Duration = Duration::from_secs(30);
/// How much of what the first FFmpeg says about a failure gets kept.
const MOST_STDERR: usize = 2048;
/// A film whose last frame is this far from where the index ends it has ended early.
const END_TOLERANCE_MS: i64 = 100;

/// Settings for one session's streams.
#[derive(Clone, Copy, Debug)]
pub struct MatroskaConfig {
    /// How far before the keyframe a reader starts, at least. It has to be longer than the gap between
    /// major syncs in the sound, which was about 100 ms on the film measured.
    pub preroll_ms: u64,
    /// The buffer between the rewriter and the socket. This, one pipe and one cluster are what's held.
    pub buffer_bytes: usize,
    /// How long a request waits for the first frame.
    pub first_frame_wait: Duration,
    /// How long a read of the source may take before the source counts as gone.
    pub stall_limit: Duration,
}

impl Default for MatroskaConfig {
    fn default() -> MatroskaConfig {
        MatroskaConfig {
            preroll_ms: 500,
            buffer_bytes: 1024 * 1024,
            first_frame_wait: Duration::from_secs(30),
            stall_limit: Duration::from_secs(30),
        }
    }
}

/// Why a stream stopped, and what to tell the decision engine.
#[derive(Clone, PartialEq, Eq, Debug, Serialize)]
pub struct StreamFailure {
    /// The route to put in `UserChoice::excluded_routes`.
    pub route: FailedRoute,
    /// What happened. Never holds the film's path.
    pub why: String,
}

impl std::fmt::Display for StreamFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the Matroska stream stopped: {}", self.why)
    }
}

/// How a session's latest stream stands.
#[derive(Clone, Debug, Serialize)]
pub struct StreamStatus {
    /// A run is going.
    pub running: bool,
    /// The latest stream reached the film's end and was all handed over.
    pub ended_whole: bool,
    /// Frames converted, or copied on the plain route, in the latest stream.
    pub frames: u64,
    /// Sound blocks copied in the latest stream.
    pub sound_blocks: u64,
    /// RASL frames left out at its start, by DR-60's rule. For H.264, every frame after the opening
    /// keyframe that shows before it.
    pub rasl_left_out: u64,
    /// The latest show time of any frame it has handed over.
    pub latest_frame_ms: Option<i64>,
    /// Bytes handed to the buffer, in the latest stream.
    pub bytes: u64,
    /// Why it stopped, if it failed.
    pub failure: Option<StreamFailure>,
}

struct Shared {
    failure: Mutex<Option<StreamFailure>>,
    stats: Mutex<Stats>,
    last_touch: Mutex<Instant>,
    /// Runs still going, counted by the runs themselves. Never over 1 once a replaced run has ended.
    active_runs: AtomicU32,
    reader_pid: AtomicU32,
    bytes: AtomicU64,
    ended_whole: AtomicBool,
}

struct Run {
    cancel: CancellationToken,
    task: JoinHandle<()>,
}

/// Where one stream goes into the film.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Entry {
    /// `None` means the film's start, with nothing thrown away.
    pub gate: Option<StartGate>,
    /// Where the reader starts. `None` is the file's start.
    pub read_from_ms: Option<u64>,
    /// When the first picture will show.
    pub first_picture_ms: i64,
}

/// Works out where a stream asked to start at `start_ms` goes in: the last keyframe at or before it, or
/// the film's first. The film's first keyframe is its start, with no seek at all, so that's what's used
/// when there's no room for a run-up before the keyframe either.
pub fn entry_for(keys: &[Keyframe], start_ms: u64, preroll_ms: u64) -> Option<Entry> {
    let wanted = i64::try_from(start_ms).unwrap_or(i64::MAX);
    let at = keys
        .partition_point(|k| k.pts_ms <= wanted)
        .saturating_sub(1);
    let key = keys.get(at)?;
    if at == 0 {
        return Some(Entry {
            gate: None,
            read_from_ms: None,
            first_picture_ms: key.earliest_decodable_ms,
        });
    }
    let room = key.pts_ms.saturating_sub(preroll_ms as i64);
    let before = keys.partition_point(|k| k.pts_ms <= room);
    Some(Entry {
        gate: Some(StartGate {
            key_ms: key.pts_ms,
            sound_from_ms: key.earliest_decodable_ms,
        }),
        // Seeking to the film's first keyframe, or before it, is reading from the file's start.
        read_from_ms: (before >= 2).then(|| keys[before - 1].pts_ms as u64),
        first_picture_ms: key.earliest_decodable_ms,
    })
}

/// What a run does between the reader and the socket.
#[derive(Clone, PartialEq, Debug)]
pub enum MatroskaRoute {
    /// Dolby Vision profile 7 rewritten to 8.1 as it passes (SRV-264).
    DolbyVision(DvJob),
    /// The picture as it is (SRV-283).
    Plain(PlainMatroskaJob),
}

impl MatroskaRoute {
    fn reader_args_at(&self, at_ms: Option<u64>) -> Vec<OsString> {
        match self {
            MatroskaRoute::DolbyVision(job) => job.reader_args_at(at_ms),
            MatroskaRoute::Plain(job) => job.reader_args_at(at_ms),
        }
    }

    fn source(&self) -> &Path {
        match self {
            MatroskaRoute::DolbyVision(job) => &job.source,
            MatroskaRoute::Plain(job) => &job.source,
        }
    }

    fn picture(&self) -> PictureStep {
        match self {
            MatroskaRoute::DolbyVision(job) => PictureStep::Rewrite(job.options),
            MatroskaRoute::Plain(job) => PictureStep::Copy(job.options),
        }
    }
}

/// What happens to the picture in a run. The options only change anything in a test, on purpose.
#[derive(Clone, Copy, Debug)]
enum PictureStep {
    Rewrite(Options),
    Copy(Options),
}

/// One viewer's film, sent as Matroska. It starts nothing until a request does.
pub struct MatroskaSession {
    id: String,
    tools: FfmpegTools,
    route: MatroskaRoute,
    config: MatroskaConfig,
    index: Arc<KeyframeIndex>,
    cached_index: Option<PathBuf>,
    default_start_ms: u64,
    shared: Arc<Shared>,
    run: AsyncMutex<Option<Run>>,
    runs_started: AtomicU32,
    stopped: AtomicBool,
}

/// The name this had when Dolby Vision was its only route.
pub type DvMatroskaSession = MatroskaSession;

impl MatroskaSession {
    /// A session for this Dolby Vision job. `default_start_ms` is where a request with no `start_ms`
    /// starts. `cached_index` is where `index` was cached, if it was, so a wrong one can be thrown away.
    pub fn new(
        tools: FfmpegTools,
        job: DvJob,
        config: MatroskaConfig,
        index: KeyframeIndex,
        cached_index: Option<PathBuf>,
        default_start_ms: u64,
    ) -> Arc<MatroskaSession> {
        let route = MatroskaRoute::DolbyVision(job);
        MatroskaSession::with_route(tools, route, config, index, cached_index, default_start_ms)
    }

    /// As [`MatroskaSession::new`], for a plain copy: the picture as it is.
    ///
    /// For H.264 every frame that shows before a run's opening keyframe goes (see `mp_dovi`'s copy), so
    /// the first picture is the keyframe's own, and that's what the index is held to here.
    pub fn new_plain(
        tools: FfmpegTools,
        job: PlainMatroskaJob,
        config: MatroskaConfig,
        mut index: KeyframeIndex,
        cached_index: Option<PathBuf>,
        default_start_ms: u64,
    ) -> Arc<MatroskaSession> {
        if job.codec == core_mediainfo::VideoCodec::H264 {
            for key in &mut index.keyframes {
                key.earliest_decodable_ms = key.pts_ms;
            }
        }
        let route = MatroskaRoute::Plain(job);
        MatroskaSession::with_route(tools, route, config, index, cached_index, default_start_ms)
    }

    fn with_route(
        tools: FfmpegTools,
        route: MatroskaRoute,
        config: MatroskaConfig,
        index: KeyframeIndex,
        cached_index: Option<PathBuf>,
        default_start_ms: u64,
    ) -> Arc<MatroskaSession> {
        Arc::new(MatroskaSession {
            id: ulid::Ulid::generate().to_string(),
            tools,
            route,
            config,
            index: Arc::new(index),
            cached_index,
            default_start_ms,
            shared: Arc::new(Shared {
                failure: Mutex::new(None),
                stats: Mutex::new(Stats::default()),
                last_touch: Mutex::new(Instant::now()),
                active_runs: AtomicU32::new(0),
                reader_pid: AtomicU32::new(0),
                bytes: AtomicU64::new(0),
                ended_whole: AtomicBool::new(false),
            }),
            run: AsyncMutex::new(None),
            runs_started: AtomicU32::new(0),
            stopped: AtomicBool::new(false),
        })
    }

    /// This session's name.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// What its runs do.
    pub fn route(&self) -> &MatroskaRoute {
        &self.route
    }

    /// Where a request with no `start_ms` starts.
    pub fn default_start_ms(&self) -> u64 {
        self.default_start_ms
    }

    /// The keyframes it can open on.
    pub fn index(&self) -> &KeyframeIndex {
        &self.index
    }

    /// Time since a stream last handed anything over. A stream a player has paused counts as idle, and
    /// a player back from a long pause asks again.
    pub fn idle(&self) -> Duration {
        self.shared
            .last_touch
            .lock()
            .map_or(Duration::ZERO, |t| t.elapsed())
    }

    /// How many runs it has started, for a report or a test.
    pub fn runs_started(&self) -> u32 {
        self.runs_started.load(Ordering::Relaxed)
    }

    /// Runs still going, which includes their reader and their task. For a report or a test.
    pub fn active_runs(&self) -> u32 {
        self.shared.active_runs.load(Ordering::SeqCst)
    }

    /// The running reader's process, for a report or a test.
    pub fn reader_pid(&self) -> Option<u32> {
        match self.shared.reader_pid.load(Ordering::SeqCst) {
            0 => None,
            pid => Some(pid),
        }
    }

    /// How the latest stream stands.
    pub fn status(&self) -> StreamStatus {
        let stats = self.shared.stats.lock().map_or(Stats::default(), |s| *s);
        StreamStatus {
            running: self.active_runs() > 0,
            ended_whole: self.shared.ended_whole.load(Ordering::SeqCst),
            frames: stats.frames,
            sound_blocks: stats.other_blocks,
            rasl_left_out: stats.undecodable_leading_dropped,
            latest_frame_ms: stats.latest_frame_ms,
            bytes: self.shared.bytes.load(Ordering::SeqCst),
            failure: self.failure(),
        }
    }

    /// Why the latest stream failed, if it did.
    pub fn failure(&self) -> Option<StreamFailure> {
        self.shared.failure.lock().ok().and_then(|f| f.clone())
    }

    /// Where a stream asked for at this time would open.
    pub fn entry(&self, start_ms: u64) -> Option<Entry> {
        entry_for(&self.index.keyframes, start_ms, self.config.preroll_ms)
    }

    /// Starts a stream at the keyframe at or before `start_ms`, replacing any stream this session is
    /// sending, and comes back once its first frame is ready. So a stream that can't start at all is an
    /// `Err`, and not a good-looking response that stops.
    pub async fn stream(&self, start_ms: u64) -> Result<LiveStream, SessionError> {
        if self.stopped.load(Ordering::SeqCst) {
            return Err(SessionError::Stopped);
        }
        let entry = self
            .entry(start_ms)
            .ok_or_else(|| SessionError::Index("the film has no keyframes".into()))?;
        let (cancel, ready, whole, far_end) = {
            let mut slot = self.run.lock().await;
            if let Some(old) = slot.take() {
                old.cancel.cancel();
                let _ = old.task.await;
            }
            // A request that lost a race with `stop` mustn't leave a run behind.
            if self.stopped.load(Ordering::SeqCst) {
                return Err(SessionError::Stopped);
            }
            if let Ok(mut failure) = self.shared.failure.lock() {
                *failure = None;
            }
            if let Ok(mut stats) = self.shared.stats.lock() {
                *stats = Stats::default();
            }
            self.shared.bytes.store(0, Ordering::SeqCst);
            self.shared.ended_whole.store(false, Ordering::SeqCst);
            self.runs_started.fetch_add(1, Ordering::Relaxed);
            self.touch();
            let (near_end, far_end) = tokio::io::duplex(self.config.buffer_bytes);
            let (ready_tx, ready) = oneshot::channel();
            let cancel = CancellationToken::new();
            let whole = Arc::new(AtomicBool::new(false));
            self.shared.active_runs.fetch_add(1, Ordering::SeqCst);
            let task = tokio::spawn(run_task(RunInput {
                ffmpeg: self.tools.ffmpeg.clone(),
                reader_args: self.route.reader_args_at(entry.read_from_ms),
                source: self.route.source().to_owned(),
                picture: self.route.picture(),
                gate: entry.gate,
                end_ms: self.index.end_ms,
                frame_ms: self
                    .index
                    .default_duration_ns
                    .map_or(42, |ns| (ns / 1_000_000) as i64),
                config: self.config,
                shared: self.shared.clone(),
                cached_index: self.cached_index.clone(),
                near_end,
                ready: Some(ready_tx),
                cancel: cancel.clone(),
                whole: whole.clone(),
            }));
            *slot = Some(Run {
                cancel: cancel.clone(),
                task,
            });
            (cancel, ready, whole, far_end)
        };
        let stopper = cancel.clone();
        // From here on, this request going away for any reason stops the run.
        let guard = cancel.drop_guard();
        match tokio::time::timeout(self.config.first_frame_wait, ready).await {
            Err(_) => Err(SessionError::TimedOut),
            Ok(Err(_)) => Err(SessionError::Superseded),
            Ok(Ok(Err(failure))) => Err(SessionError::Stream(failure)),
            Ok(Ok(Ok(()))) => Ok(LiveStream {
                far_end,
                whole,
                stopper,
                shared: self.shared.clone(),
                first_picture_ms: entry.first_picture_ms,
                _guard: guard,
            }),
        }
    }

    fn touch(&self) {
        touch(&self.shared);
    }

    /// Stops whatever it's sending. Safe to call twice.
    pub async fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        if let Some(run) = self.run.lock().await.take() {
            run.cancel.cancel();
            let _ = run.task.await;
        }
    }
}

fn touch(shared: &Shared) {
    if let Ok(mut t) = shared.last_touch.lock() {
        *t = Instant::now();
    }
}

/// The stream's bytes, as they come. It says so with an error if it ends any way but whole, and dropping
/// it stops the run.
pub struct LiveStream {
    far_end: DuplexStream,
    whole: Arc<AtomicBool>,
    stopper: CancellationToken,
    shared: Arc<Shared>,
    first_picture_ms: i64,
    _guard: DropGuard,
}

impl LiveStream {
    /// When the first picture shows, on the film's own clock.
    pub fn first_picture_ms(&self) -> i64 {
        self.first_picture_ms
    }

    /// What stops this stream from outside. It works even when nobody is reading.
    pub fn stopper(&self) -> StreamStopper {
        StreamStopper {
            token: self.stopper.clone(),
            whole: self.whole.clone(),
        }
    }
}

/// Stops one stream from outside, as an incomplete response, and its reader goes with it. It only ever
/// touches this stream, and not one that later replaced it on the same session.
#[derive(Clone)]
pub struct StreamStopper {
    token: CancellationToken,
    whole: Arc<AtomicBool>,
}

impl StreamStopper {
    /// One that stops whatever else watches this token, such as a file being sent. `whole` says when
    /// everything it had to send has been handed over, so a stop after that isn't a cut.
    pub fn from_token(token: CancellationToken, whole: Arc<AtomicBool>) -> StreamStopper {
        StreamStopper { token, whole }
    }

    /// Stops the stream. Whatever is still in the buffer doesn't go out.
    pub fn stop(&self) {
        self.token.cancel();
    }

    /// Comes back once the stream has been stopped, replaced or dropped. A stream that reached the
    /// film's end comes back here too, when its response is done with it.
    pub async fn stopped(&self) {
        self.token.cancelled().await;
    }

    /// Whether everything was handed over to the response before it stopped. After
    /// [`StreamStopper::stopped`], `false` means it was cut short, and the response is incomplete.
    pub fn ended_whole(&self) -> bool {
        self.whole.load(Ordering::SeqCst)
    }
}

impl AsyncRead for LiveStream {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        let this = self.get_mut();
        if this.stopper.is_cancelled() && !this.whole.load(Ordering::SeqCst) {
            return Poll::Ready(Err(std::io::Error::other("the stream was stopped")));
        }
        let before = buf.filled().len();
        ready!(Pin::new(&mut this.far_end).poll_read(cx, buf))?;
        if buf.filled().len() == before && !this.whole.load(Ordering::SeqCst) {
            let why = this
                .shared
                .failure
                .lock()
                .ok()
                .and_then(|f| f.as_ref().map(|f| f.why.clone()))
                .unwrap_or_else(|| "the stream was stopped".to_owned());
            return Poll::Ready(Err(std::io::Error::other(why)));
        }
        Poll::Ready(Ok(()))
    }
}

struct RunInput {
    ffmpeg: PathBuf,
    reader_args: Vec<OsString>,
    source: PathBuf,
    picture: PictureStep,
    gate: Option<StartGate>,
    end_ms: i64,
    frame_ms: i64,
    config: MatroskaConfig,
    shared: Arc<Shared>,
    cached_index: Option<PathBuf>,
    near_end: DuplexStream,
    ready: Option<oneshot::Sender<Result<(), StreamFailure>>>,
    cancel: CancellationToken,
    whole: Arc<AtomicBool>,
}

fn repackage_failed(why: String) -> StreamFailure {
    StreamFailure {
        route: FailedRoute::Repackage {
            container: Container::Matroska,
        },
        why,
    }
}

/// What a rewriter's error says went wrong. A stream that stops partway or holds no frames is the
/// source or the reader, and anything else is the conversion. A copy converts nothing, so anything that
/// stops it is the route itself.
fn failure_of(e: &ConvertError, picture: PictureStep) -> StreamFailure {
    match (e, picture) {
        (_, PictureStep::Copy(_)) | (ConvertError::Truncated | ConvertError::NoFrames, _) => {
            repackage_failed(e.to_string())
        }
        (_, PictureStep::Rewrite(_)) => StreamFailure {
            route: FailedRoute::DvRewrite,
            why: e.to_string(),
        },
    }
}

/// How a run ended.
enum Ending {
    /// It reached the film's end, and the reader said all's well.
    Whole,
    /// It was stopped, or nobody's reading any more. Nothing's wrong.
    Stopped,
    /// Something's wrong.
    Failed(StreamFailure),
}

/// One run, from start to end. Every way out goes through here, so the count, the process id and the
/// report all stay true.
async fn run_task(mut input: RunInput) {
    let ending = run_reader(&mut input).await;
    input.shared.reader_pid.store(0, Ordering::SeqCst);
    match ending {
        Ending::Whole => input.whole.store(true, Ordering::SeqCst),
        Ending::Stopped => {}
        Ending::Failed(failure) => {
            tracing::warn!(route = ?failure.route, "{}", failure.why);
            if let Ok(mut slot) = input.shared.failure.lock() {
                *slot = Some(failure.clone());
            }
            if let Some(ready) = input.ready.take() {
                let _ = ready.send(Err(failure));
            }
        }
    }
    let whole = input.whole.load(Ordering::SeqCst);
    input.shared.ended_whole.store(whole, Ordering::SeqCst);
    // The far end sees the stream end once this goes, after everything above is true.
    drop(input.near_end);
    input.shared.active_runs.fetch_sub(1, Ordering::SeqCst);
}

async fn run_reader(input: &mut RunInput) -> Ending {
    let spawned = Command::new(&input.ffmpeg)
        .args(&input.reader_args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn();
    let mut reader = match spawned {
        Ok(reader) => reader,
        Err(e) => return Ending::Failed(repackage_failed(format!("FFmpeg didn't start: {e}"))),
    };
    input
        .shared
        .reader_pid
        .store(reader.id().unwrap_or(0), Ordering::SeqCst);
    let Some(stdout) = reader.stdout.take() else {
        return Ending::Failed(repackage_failed("FFmpeg has no output".into()));
    };
    let stderr = reader.stderr.take();
    let stderr_task: JoinHandle<String> = tokio::spawn(async move {
        let mut kept = Vec::new();
        if let Some(mut err) = stderr {
            let mut chunk = [0u8; 1024];
            while let Ok(read) = err.read(&mut chunk).await {
                if read == 0 {
                    break;
                }
                kept.extend_from_slice(&chunk[..read]);
                let extra = kept.len().saturating_sub(MOST_STDERR);
                kept.drain(..extra);
            }
        }
        String::from_utf8_lossy(&kept).into_owned()
    });
    let mut stderr_task = stderr_task;
    let ending = match pump(input, stdout).await {
        PumpEnd::Stopped => Ending::Stopped,
        PumpEnd::Failed(failure) => Ending::Failed(failure),
        PumpEnd::ReachedEnd(rewriter) => {
            match finish(input, &mut reader, rewriter, &mut stderr_task).await {
                Ok(()) => Ending::Whole,
                Err(failure) => Ending::Failed(failure),
            }
        }
    };
    // Not left to `kill_on_drop`: when this returns, the process has gone.
    let _ = reader.kill().await;
    stderr_task.abort();
    ending
}

enum PumpEnd {
    ReachedEnd(Box<StreamRewriter>),
    Stopped,
    Failed(StreamFailure),
}

/// The reader's output through the rewriter and into the buffer, until the reader stops writing.
async fn pump(input: &mut RunInput, mut stdout: tokio::process::ChildStdout) -> PumpEnd {
    let mut rewriter = Box::new(match (input.picture, input.gate) {
        (PictureStep::Rewrite(options), Some(gate)) => StreamRewriter::from_keyframe(options, gate),
        (PictureStep::Rewrite(options), None) => StreamRewriter::new(options),
        (PictureStep::Copy(options), Some(gate)) => {
            StreamRewriter::copying_from_keyframe(options, gate)
        }
        (PictureStep::Copy(options), None) => StreamRewriter::copying(options),
    });
    let mut chunk = vec![0u8; CHUNK_BYTES];
    let mut out = Vec::with_capacity(CHUNK_BYTES);
    let cancel = input.cancel.clone();
    loop {
        let read = tokio::select! {
            biased;
            () = cancel.cancelled() => return PumpEnd::Stopped,
            read = tokio::time::timeout(input.config.stall_limit, stdout.read(&mut chunk)) => read,
        };
        let read = match read {
            Err(_) => {
                return PumpEnd::Failed(repackage_failed(format!(
                    "the source gave nothing for {} s",
                    input.config.stall_limit.as_secs()
                )));
            }
            Ok(Err(e)) => {
                return PumpEnd::Failed(repackage_failed(format!("reading FFmpeg: {e}")));
            }
            Ok(Ok(read)) => read,
        };
        if read == 0 {
            return PumpEnd::ReachedEnd(rewriter);
        }
        out.clear();
        let pushed = rewriter.push(&chunk[..read], &mut out);
        let stats = rewriter.stats();
        if let Ok(mut shared) = input.shared.stats.lock() {
            *shared = stats;
        }
        // The good frames from before a bad one in the same read still go out, as they would if the
        // read had ended a block sooner. Nothing after the bad one does.
        if !out.is_empty() {
            // Before the write, which can only finish once somebody is reading.
            if stats.frames > 0
                && let Some(ready) = input.ready.take()
                && ready.send(Ok(())).is_err()
            {
                return PumpEnd::Stopped;
            }
            let wrote = tokio::select! {
                biased;
                () = cancel.cancelled() => return PumpEnd::Stopped,
                wrote = input.near_end.write_all(&out) => wrote,
            };
            if wrote.is_err() {
                return PumpEnd::Stopped;
            }
            input
                .shared
                .bytes
                .fetch_add(out.len() as u64, Ordering::SeqCst);
            touch(&input.shared);
        }
        if let Err(e) = pushed {
            // Whatever made the index wrong, the cached copy shouldn't get another go.
            if matches!(e, ConvertError::MissedStart { .. })
                && let Some(path) = &input.cached_index
            {
                let _ = std::fs::remove_file(path);
            }
            return PumpEnd::Failed(failure_of(&e, input.picture));
        }
    }
}

/// The reader has stopped writing. It's only a good ending if it says so, the stream ended on a whole
/// element, and the last frame is where the index says the film ends. FFmpeg can reach the end of a
/// file that's been cut short and call that a success.
async fn finish(
    input: &mut RunInput,
    reader: &mut tokio::process::Child,
    mut rewriter: Box<StreamRewriter>,
    stderr_task: &mut JoinHandle<String>,
) -> Result<(), StreamFailure> {
    let status = reader
        .wait()
        .await
        .map_err(|e| repackage_failed(format!("waiting for FFmpeg: {e}")))?;
    if !status.success() {
        // Its stderr ends with it. If that takes long, the text isn't worth waiting for.
        let said = tokio::time::timeout(Duration::from_millis(500), stderr_task)
            .await
            .ok()
            .and_then(Result::ok)
            .unwrap_or_default();
        // FFmpeg's messages can name the file, and this text goes out to whoever asks.
        let said = said.replace(&*input.source.to_string_lossy(), "<source>");
        return Err(repackage_failed(format!(
            "FFmpeg stopped with {status}: {}",
            said.trim()
        )));
    }
    let stats = rewriter
        .finish()
        .map_err(|e| failure_of(&e, input.picture))?;
    if let Ok(mut shared) = input.shared.stats.lock() {
        *shared = stats;
    }
    let Some(latest) = stats.latest_frame_ms else {
        return Err(repackage_failed("no frame came through".into()));
    };
    let reached = latest + input.frame_ms;
    if (reached - input.end_ms).abs() > END_TOLERANCE_MS {
        return Err(repackage_failed(format!(
            "the source ended early: the film is listed up to {} ms, and its last frame ends at {reached} ms",
            input.end_ms
        )));
    }
    Ok(())
}

/// A synthetic clip with TrueHD, through this whole route, read back two ways: by ffprobe, and block by
/// block against what it must be. From the film's start and from a keyframe partway through.
pub async fn self_test(
    tools: &FfmpegTools,
    build: &BuildInfo,
    work_dir: &Path,
) -> Result<(), String> {
    if !build.muxers.contains("matroska") {
        return Err("this FFmpeg has no matroska writer".into());
    }
    self_test_with(tools, work_dir, Options::default()).await
}

/// As [`self_test`], with these conversion options. It's public so a test can show that a conversion
/// made wrong on purpose fails it.
pub async fn self_test_with(
    tools: &FfmpegTools,
    work_dir: &Path,
    options: Options,
) -> Result<(), String> {
    let dir = work_dir.join("dv-matroska-selftest");
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|e| e.to_string())?;
    let result = tokio::time::timeout(SELF_TEST_LIMIT, self_test_in(tools, &dir, options)).await;
    let _ = tokio::fs::remove_dir_all(&dir).await;
    result.map_err(|_| "it took too long".to_owned())?
}

pub(crate) async fn read_all(stream: Result<LiveStream, SessionError>) -> Result<Vec<u8>, String> {
    let mut stream = stream.map_err(|e| e.to_string())?;
    let mut all = vec![];
    stream
        .read_to_end(&mut all)
        .await
        .map_err(|e| e.to_string())?;
    Ok(all)
}

async fn self_test_in(tools: &FfmpegTools, dir: &Path, options: Options) -> Result<(), String> {
    use mp_dovi::synth::{Layer, p7_clip_with_sound, truehd_blocks};
    let layer = Layer::Fel;
    let sound = truehd_blocks(1, 1);
    let clip = p7_clip_with_sound(layer, &[], 1, &sound).map_err(|e| e.to_string())?;
    let source = dir.join("p7.mkv");
    tokio::fs::write(&source, &clip)
        .await
        .map_err(|e| e.to_string())?;
    let index = {
        let source = source.clone();
        tokio::task::spawn_blocking(move || crate::dv_index::load_index(&source, 0, None))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?
            .0
    };
    let keys = index.keyframes.clone();
    let middle = keys.get(keys.len() / 2).copied().ok_or("no keyframes")?;
    let job = DvJob {
        source,
        video_stream: 0,
        audio: AudioStep::Copy { stream: 1 },
        options,
    };
    let session = DvMatroskaSession::new(
        tools.clone(),
        job,
        MatroskaConfig::default(),
        index,
        None,
        0,
    );
    let from_start = read_all(session.stream(0).await).await?;
    let from_middle = read_all(session.stream(middle.pts_ms as u64).await).await?;
    session.stop().await;
    if session.active_runs() != 0 {
        return Err("a run was left going".into());
    }
    let expected = Expected::of(&clip, layer)?;
    expected.check(&from_start, None, &sound)?;
    expected.check(&from_middle, Some(middle), &sound)?;
    let file = dir.join("read-back.mkv");
    tokio::fs::write(&file, &from_start)
        .await
        .map_err(|e| e.to_string())?;
    probe_read_back(tools, &file).await
}

/// What a self-test clip's frames must become, from the clip itself and the library's sample answers.
pub(crate) struct Expected {
    /// Show time and bytes, in decode order.
    frames: Vec<(i64, Vec<u8>)>,
    length_size: usize,
}

impl Expected {
    fn of(clip: &[u8], layer: mp_dovi::synth::Layer) -> Result<Expected, String> {
        let source = mp_dovi::read_video_packets(clip).map_err(|e| e.to_string())?;
        let size = source.length_size;
        let answer = mp_dovi::synth::rpu_nal(layer.known_answer());
        let mut frames = vec![];
        for (time, _, packet) in &source.packets {
            let mut bytes = vec![];
            for nal in mp_dovi::nal_units(packet, size) {
                let nal = nal.map_err(|e| e.to_string())?;
                let (nal, keep): (&[u8], bool) = match (nal[0] >> 1) & 0x3f {
                    62 => (&answer, true),
                    63 => (nal, false),
                    _ => (nal, true),
                };
                if keep {
                    bytes.extend_from_slice(&(nal.len() as u32).to_be_bytes()[4 - size..]);
                    bytes.extend_from_slice(nal);
                }
            }
            frames.push((*time, bytes));
        }
        Ok(Expected {
            frames,
            length_size: size,
        })
    }

    /// For a copy: every frame exactly as the clip has it.
    pub(crate) fn copied(clip: &[u8]) -> Result<Expected, String> {
        let source = mp_dovi::read_video_packets(clip).map_err(|e| e.to_string())?;
        Ok(Expected {
            frames: source.packets.into_iter().map(|(t, _, p)| (t, p)).collect(),
            length_size: source.length_size,
        })
    }

    /// Checks one stream's bytes. `key` is the keyframe it should open on, or `None` for the film's
    /// start. Frames the stream may leave out are RASL frames right after that opening.
    pub(crate) fn check(
        &self,
        stream: &[u8],
        key: Option<Keyframe>,
        sound: &[mp_dovi::synth::SoundBlock],
    ) -> Result<(), String> {
        let got = mp_dovi::read_video_packets(stream).map_err(|e| e.to_string())?;
        if !got.track_entry.windows(4).any(|w| w == b"dvvC") {
            return Err("the track's configuration doesn't say dvvC".into());
        }
        if got.track_entry.windows(4).any(|w| w == b"dvcC") {
            return Err("the track still says dvcC".into());
        }
        let opening = match key {
            Some(key) => key.pts_ms,
            None => self
                .frames
                .first()
                .map(|f| f.0)
                .ok_or("the clip has no frames")?,
        };
        let at = self
            .frames
            .iter()
            .position(|f| f.0 == opening)
            .ok_or("the opening keyframe isn't in the clip")?;
        let is_rasl = |bytes: &[u8]| {
            let size = self.length_size;
            mp_dovi::nal_units(bytes, size)
                .filter_map(Result::ok)
                .map(|n| (n[0] >> 1) & 0x3f)
                .find(|t| *t <= 31)
                .is_some_and(|t| matches!(t, 8 | 9))
        };
        let mut rest = self.frames[at..].iter().peekable();
        let first = rest.next().ok_or("nothing to compare")?;
        let mut wanted = vec![first];
        while rest.next_if(|f| is_rasl(&f.1)).is_some() {}
        wanted.extend(rest);
        if wanted.len() != got.packets.len() {
            return Err(format!(
                "{} frames came back, and there should be {}",
                got.packets.len(),
                wanted.len()
            ));
        }
        for (n, (want, have)) in wanted.iter().zip(&got.packets).enumerate() {
            if want.0 != have.0 {
                return Err(format!(
                    "frame {n} shows at {} ms, and should at {} ms",
                    have.0, want.0
                ));
            }
            if want.1 != have.2 {
                return Err(format!("frame {n} isn't what it should be"));
            }
        }
        let sound_from = key.map_or(i64::MIN, |k| k.earliest_decodable_ms);
        let wanted: Vec<_> = sound.iter().filter(|b| b.0 >= sound_from).collect();
        let have = mp_dovi::read_track_blocks(stream, 2).map_err(|e| e.to_string())?;
        if wanted.len() != have.len() {
            return Err(format!(
                "{} sound packets came back, and there should be {}",
                have.len(),
                wanted.len()
            ));
        }
        for (n, (want, have)) in wanted.iter().zip(&have).enumerate() {
            if want.0 != have.0 || want.2 != have.2 {
                return Err(format!("sound packet {n} isn't what it should be"));
            }
        }
        Ok(())
    }
}

/// FFmpeg's own reading of the stream, which shares nothing with the code that wrote it.
pub(crate) async fn probe_read_back(tools: &FfmpegTools, file: &Path) -> Result<(), String> {
    let path = file.to_string_lossy().into_owned();
    let probe = capture_for(
        &tools.ffprobe,
        [
            "-v",
            "error",
            "-show_entries",
            "stream=codec_name:stream_side_data=dv_profile,dv_bl_signal_compatibility_id,el_present_flag",
            "-of",
            "json",
            &path,
        ],
        Duration::from_secs(10),
    )
    .await
    .map_err(|e| e.to_string())?;
    let json: serde_json::Value = serde_json::from_str(&probe.stdout)
        .map_err(|e| format!("ffprobe's answer can't be read: {e}"))?;
    let streams = json["streams"].as_array().cloned().unwrap_or_default();
    let names: Vec<&str> = streams
        .iter()
        .filter_map(|s| s["codec_name"].as_str())
        .collect();
    if names != ["hevc", "truehd"] {
        return Err(format!("ffprobe sees {names:?}"));
    }
    let side = streams[0]["side_data_list"]
        .as_array()
        .and_then(|list| list.iter().find(|s| s["dv_profile"].is_number()))
        .ok_or("ffprobe sees no Dolby Vision configuration")?;
    if side["dv_profile"] != 8
        || side["dv_bl_signal_compatibility_id"] != 1
        || side["el_present_flag"] != 0
    {
        return Err(format!("ffprobe sees the configuration as {side}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(pts_ms: i64, rasl: u8) -> Keyframe {
        Keyframe {
            pts_ms,
            position: 0,
            nal_type: if rasl > 0 { 21 } else { 19 },
            rasl,
            radl: 0,
            earliest_ms: pts_ms - i64::from(rasl) * 42,
            earliest_decodable_ms: pts_ms,
        }
    }

    #[test]
    fn a_time_finds_its_keyframe_with_a_run_up_before_it() {
        let keys = [
            key(84, 2),
            key(1000, 2),
            key(2000, 0),
            key(3000, 2),
            key(4000, 0),
        ];
        let at = |ms| entry_for(&keys, ms, 500).unwrap();
        // Before the second keyframe, it's the film's start, with nothing thrown away.
        assert_eq!(at(0).gate, None);
        assert_eq!(at(999).gate, None);
        assert_eq!(at(999).read_from_ms, None);
        assert_eq!(at(0).first_picture_ms, 84);
        // On or just after a keyframe, it's that one. With no second keyframe before the run-up's start,
        // the reader starts from the file's start, and the run-up is thrown away.
        let second = at(1000);
        assert_eq!(second.gate.unwrap().key_ms, 1000);
        assert_eq!(second.read_from_ms, None);
        assert_eq!(at(1999).gate.unwrap().key_ms, 1000);
        // Far enough in, the reader goes to a keyframe at least the run-up before it.
        let third = at(3000);
        assert_eq!(third.gate.unwrap().key_ms, 3000);
        assert_eq!(third.read_from_ms, Some(2000));
        let fourth = at(4001);
        assert_eq!(fourth.gate.unwrap().key_ms, 4000);
        assert_eq!(fourth.read_from_ms, Some(3000));
        // Past the end, the last one.
        assert_eq!(at(u64::MAX).gate.unwrap().key_ms, 4000);
    }

    #[test]
    fn no_keyframes_is_no_entry() {
        assert_eq!(entry_for(&[], 0, 500), None);
    }

    #[test]
    fn a_failure_says_which_route_failed() {
        let rewrite = PictureStep::Rewrite(Options::default());
        let matroska = FailedRoute::Repackage {
            container: Container::Matroska,
        };
        assert_eq!(
            failure_of(&ConvertError::Truncated, rewrite).route,
            matroska
        );
        assert_eq!(
            failure_of(&ConvertError::WrongProfile(5), rewrite).route,
            FailedRoute::DvRewrite
        );
        // A copy has no rewrite to blame, whatever stopped it.
        let copy = PictureStep::Copy(Options::default());
        for e in [
            ConvertError::Truncated,
            ConvertError::NotCopied("V_VP9".into()),
            ConvertError::MissedStart {
                wanted_ms: 1,
                reached_ms: 2,
            },
        ] {
            assert_eq!(failure_of(&e, copy).route, matroska, "{e}");
        }
    }
}
