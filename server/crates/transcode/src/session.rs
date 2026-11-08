//! An HLS transcode session: start, segments on demand, stop, clean up. A seek restarts FFmpeg at
//! that segment's time. A crash restarts it at the first segment still missing.
//!
//! The playlist is written from the file's length, before any encoding, so a player can seek
//! anywhere at once. Segments are made ahead of the player up to a limit, and then FFmpeg is
//! stopped until the player catches up.
//!
//! A Dolby Vision profile 7 film goes through [`crate::dv_session`] instead, or [`crate::dv_matroska`]
//! when its plan keeps TrueHD. A film whose picture only needs a new container goes through the same
//! session as Dolby Vision with no rewriter, [`crate::plain_remux`], with its sound copied or converted
//! (SRV-074, SRV-079), or through the same Matroska stream with no rewriter when its plan keeps TrueHD,
//! [`crate::plain_matroska`] (SRV-283). [`SessionManager`] runs them all, so a plan gets the route it
//! calls for.
//!
//! Every HLS session's segments share one limit on disk, [`crate::cache::SegmentCache`] (SRV-078). A
//! segment it deleted is made again when it's asked for: a transcode session restarts FFmpeg there, as
//! for a seek.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use core_decision::{Delivery, FailedRoute, PlaybackPlan, VideoAction};
use core_mediainfo::{Container, MediaInfo, codec_string};
use thiserror::Error;
use tokio::sync::Mutex as AsyncMutex;

use crate::cache::{CacheLimits, CacheMember, CacheUsage, MemberView, SegmentCache, SegmentUse};

use crate::dv_index::{IndexOrigin, cache_path, load_index, load_remux_index};
use crate::dv_matroska::{DvMatroskaSession, MatroskaConfig, MatroskaSession, StreamFailure};
use crate::dv_remux::DvJob;
use crate::dv_session::{DvSession, DvSessionConfig, RemuxRoute, RemuxSession};
use crate::encoders::{EncoderInfo, SelfTest};
use crate::ffmpeg::FfmpegTools;
use crate::pipeline::{Job, PlanError};
use crate::plain_matroska::PlainMatroskaJob;
use crate::plain_remux::PlainJob;
use crate::supervisor::{EncodeProgress, ProcessState, Supervised, SupervisorConfig};

/// Why a session couldn't give what was asked.
#[derive(Debug, Error)]
pub enum SessionError {
    /// Past the end of the film.
    #[error("there's no segment {0}")]
    NoSuchSegment(u32),
    /// FFmpeg gave up. The text says why.
    #[error("the transcode failed: {0}")]
    Failed(String),
    /// The Dolby Vision conversion gave up, or its output isn't what's promised. The text says why.
    #[error("the Dolby Vision conversion failed: {0}")]
    DvFailed(String),
    /// The plain remux gave up, or its output isn't what's promised. The text says why.
    #[error("the remux failed: {0}")]
    RemuxFailed(String),
    /// Nothing came in time.
    #[error("the segment took too long")]
    TimedOut,
    /// Already stopped.
    #[error("the session has stopped")]
    Stopped,
    /// The film's keyframes couldn't be read.
    #[error("the film's keyframes couldn't be read: {0}")]
    Index(String),
    /// A Matroska stream stopped, and says which route to report.
    #[error("{0}")]
    Stream(StreamFailure),
    /// A newer request on the same session took over before this one's first frame.
    #[error("a newer request replaced this one")]
    Superseded,
    /// This session isn't that kind: it's HLS and asked for a stream, or the other way round.
    #[error("this session doesn't serve that")]
    OtherRoute,
    /// The plan can't be run.
    #[error(transparent)]
    Plan(#[from] PlanError),
    /// A file operation failed.
    #[error("file error: {0}")]
    Io(#[from] std::io::Error),
}

impl SessionError {
    /// The route to report back to the decision engine, which can then look for another way.
    pub fn failed_route(&self) -> Option<FailedRoute> {
        match self {
            SessionError::DvFailed(_) | SessionError::Index(_) => Some(FailedRoute::DvRewrite),
            SessionError::RemuxFailed(_) => Some(FailedRoute::Repackage {
                container: Container::FragmentedMp4Hls,
            }),
            SessionError::Plan(e) => e.failed_route(),
            SessionError::Stream(failure) => Some(failure.route),
            _ => None,
        }
    }
}

/// Session settings.
#[derive(Clone, Copy, Debug)]
pub struct SessionConfig {
    /// Length of each segment, in seconds. Shorter makes a seek quicker and costs some quality.
    pub segment_secs: u32,
    /// Stop encoding when this many segments are waiting ahead of the player.
    pub ahead_segments: u32,
    /// A request further than this past the newest segment restarts at it rather than waiting.
    pub restart_gap: u32,
    /// How long one request may wait for its segment.
    pub segment_wait: Duration,
    /// How FFmpeg gets restarted.
    pub supervisor: SupervisorConfig,
}

impl Default for SessionConfig {
    fn default() -> SessionConfig {
        SessionConfig {
            segment_secs: 2,
            ahead_segments: 30,
            restart_gap: 3,
            segment_wait: Duration::from_secs(30),
            supervisor: SupervisorConfig::default(),
        }
    }
}

struct Run {
    start: u32,
    process: Supervised,
}

/// One viewer's transcode.
pub struct Session {
    id: String,
    dir: PathBuf,
    tools: FfmpegTools,
    job: Job,
    config: SessionConfig,
    total: u32,
    control: AsyncMutex<Option<Run>>,
    /// Goes up with each start, so each run's init file has its own name.
    run_counter: Arc<AtomicU32>,
    last_requested: AtomicU32,
    last_touch: Mutex<Instant>,
    stopped: AtomicBool,
    /// What the player has had, and what the segment cache deleted.
    uses: SegmentUse,
}

impl Session {
    /// Creates the session folder under `root` and starts encoding from the given time.
    pub async fn start(
        tools: FfmpegTools,
        job: Job,
        root: &Path,
        config: SessionConfig,
        start_ms: u64,
    ) -> Result<Arc<Session>, SessionError> {
        let id = ulid::Ulid::generate().to_string();
        let dir = root.join(&id);
        tokio::fs::create_dir_all(&dir).await?;
        let seg_ms = u64::from(config.segment_secs) * 1000;
        let total = total_segments(job.duration_ms, seg_ms);
        let first = ((start_ms / seg_ms) as u32).min(total - 1);
        let session = Arc::new(Session {
            id,
            dir,
            tools,
            job,
            config,
            total,
            control: AsyncMutex::new(None),
            run_counter: Arc::new(AtomicU32::new(0)),
            last_requested: AtomicU32::new(first),
            last_touch: Mutex::new(Instant::now()),
            stopped: AtomicBool::new(false),
            uses: SegmentUse::default(),
        });
        {
            let mut run = session.control.lock().await;
            session.start_run(&mut run, first).await;
        }
        tokio::spawn(watch_for_parking(Arc::downgrade(&session)));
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

    /// How many segments the film has.
    pub fn total_segments(&self) -> u32 {
        self.total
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

    fn segment_path(&self, n: u32) -> PathBuf {
        segment_path(&self.dir, n)
    }

    /// Made by a run: there now, or deleted by the cache since, which a run doesn't go back for.
    fn made(&self, n: u32) -> bool {
        self.segment_path(n).exists() || self.uses.was_evicted(n)
    }

    /// The newest of the unbroken run of made segments beginning at `from`. `None` if `from` itself
    /// isn't made.
    fn frontier(&self, from: u32) -> Option<u32> {
        let mut last = None;
        let mut n = from;
        while n < self.total && self.made(n) {
            last = Some(n);
            n += 1;
        }
        last
    }

    async fn start_run(&self, slot: &mut Option<Run>, start: u32) {
        if let Some(old) = slot.take() {
            old.process.stop().await;
        }
        // This run makes everything from `start` again, deleted or not.
        self.uses.clear_evicted_from(start);
        let dir = self.dir.clone();
        let job = self.job.clone();
        let total = self.total;
        let secs = self.config.segment_secs;
        let counter = self.run_counter.clone();
        let process = Supervised::start(
            self.tools.ffmpeg.clone(),
            self.config.supervisor,
            move |attempt| {
                // After a crash, carry on from the first segment still missing.
                let mut from = start;
                if attempt > 0 {
                    while from + 1 < total && segment_path(&dir, from).exists() {
                        from += 1;
                    }
                }
                let run = counter.fetch_add(1, Ordering::Relaxed);
                job.args(&dir, from, secs, &run.to_string())
            },
        );
        *slot = Some(Run { start, process });
    }

    /// The master playlist. Waits for the first segment, because its codec string comes from what
    /// was really written. If the string can't be worked out, it's left out.
    ///
    /// `FRAME-RATE` isn't optional in practice. macOS refused a PQ variant without it (-1002), and
    /// played the same variant with it. This answers the question SRV-002 left open.
    pub async fn master_playlist(&self) -> Result<String, SessionError> {
        let init = self.init_segment().await?;
        let (mut codecs, mut width, mut height) =
            (vec![], self.job.encode.width, self.job.encode.height);
        let mut frame_rate = 24.0;
        // The init segment alone doesn't give the profile and level. It takes a frame as well.
        let sample = self
            .dir
            .join(format!("probe-{}.mp4", ulid::Ulid::generate()));
        let mut bytes = tokio::fs::read(&init).await?;
        if let Some(segment) = self.any_segment() {
            bytes.extend(tokio::fs::read(segment).await?);
        }
        tokio::fs::write(&sample, bytes).await?;
        let probe = crate::ffmpeg::capture_for(
            &self.tools.ffprobe,
            [
                "-v",
                "error",
                "-of",
                "json",
                "-show_format",
                "-show_streams",
                &sample.to_string_lossy(),
            ],
            Duration::from_secs(10),
        )
        .await;
        let _ = tokio::fs::remove_file(&sample).await;
        if let Ok(p) = probe
            && let Ok(info) = core_mediainfo::ffprobe::parse(&p.stdout)
        {
            if let Some(v) = info.main_video() {
                width = v.width;
                height = v.height;
                codecs.extend(codec_string::plain_video(v));
                if let Some(r) = v.frame_rate.filter(|r| r.den > 0) {
                    frame_rate = f64::from(r.num) / f64::from(r.den);
                }
            }
            for a in &info.audio {
                codecs.extend(codec_string::audio(a));
            }
        }
        let bandwidth = u64::from(self.job.encode.bitrate_kbps) * 1200;
        let codec_attr = if codecs.is_empty() {
            String::new()
        } else {
            format!(",CODECS=\"{}\"", codecs.join(","))
        };
        Ok(format!(
            "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-INDEPENDENT-SEGMENTS\n#EXT-X-STREAM-INF:BANDWIDTH={bandwidth},RESOLUTION={width}x{height},FRAME-RATE={frame_rate:.3},VIDEO-RANGE={}{codec_attr}\nmedia.m3u8\n",
            self.job.tone.video_range(),
        ))
    }

    /// The media playlist, whole, from the film's length.
    pub fn media_playlist(&self) -> String {
        self.touch();
        let secs = self.config.segment_secs;
        // The last segment can hold a short tail, so the target allows for one more second.
        let target = secs + 1;
        let mut out = format!(
            "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:{target}\n#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-INDEPENDENT-SEGMENTS\n#EXT-X-MAP:URI=\"init.mp4\"\n"
        );
        let seg_ms = u64::from(secs) * 1000;
        for n in 0..self.total {
            let left = self.job.duration_ms.saturating_sub(u64::from(n) * seg_ms);
            let dur = if n + 1 == self.total {
                left
            } else {
                left.min(seg_ms)
            } as f64
                / 1000.0;
            out.push_str(&format!("#EXTINF:{dur:.3},\nseg/{n:05}.m4s\n"));
        }
        out.push_str("#EXT-X-ENDLIST\n");
        out
    }

    /// The init segment. FFmpeg writes one per run, all alike because the settings are alike. The
    /// first is kept under a fixed name, so a restart can't swap a file a player is reading.
    pub async fn init_segment(&self) -> Result<PathBuf, SessionError> {
        let path = self.dir.join("init.mp4");
        if path.exists() {
            self.touch();
            return Ok(path);
        }
        let deadline = Instant::now() + self.config.segment_wait;
        loop {
            self.check_alive()?;
            // A run's init is complete once any segment exists, because FFmpeg writes it first.
            if self.any_segment_exists()
                && let Some(run_init) = self.newest_run_init()
            {
                let tmp = self
                    .dir
                    .join(format!("init-{}.tmp", ulid::Ulid::generate()));
                let mut bytes = tokio::fs::read(&run_init).await?;
                neutralise_edit_lists(&mut bytes);
                tokio::fs::write(&tmp, &bytes).await?;
                tokio::fs::rename(&tmp, &path).await?;
                return Ok(path);
            }
            self.check_failed().await?;
            if Instant::now() > deadline {
                return Err(SessionError::TimedOut);
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    fn any_segment_exists(&self) -> bool {
        self.any_segment().is_some()
    }

    fn any_segment(&self) -> Option<PathBuf> {
        std::fs::read_dir(&self.dir)
            .ok()?
            .filter_map(Result::ok)
            .find(|e| e.file_name().to_string_lossy().ends_with(".m4s"))
            .map(|e| e.path())
    }

    fn newest_run_init(&self) -> Option<PathBuf> {
        let mut found: Vec<PathBuf> = std::fs::read_dir(&self.dir)
            .ok()?
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| {
                p.file_name().is_some_and(|n| {
                    let n = n.to_string_lossy();
                    n.starts_with("init-") && n.ends_with(".mp4")
                })
            })
            .collect();
        found.sort();
        found.into_iter().next()
    }

    fn check_alive(&self) -> Result<(), SessionError> {
        if self.stopped.load(Ordering::Relaxed) {
            Err(SessionError::Stopped)
        } else {
            Ok(())
        }
    }

    async fn check_failed(&self) -> Result<(), SessionError> {
        let run = self.control.lock().await;
        if let Some(r) = run.as_ref()
            && let ProcessState::Failed(text) = r.process.state()
        {
            return Err(SessionError::Failed(text));
        }
        Ok(())
    }

    /// One segment's file, waiting for it to be made. Asking for one far from where FFmpeg is, or
    /// behind it, restarts FFmpeg there. That is what a seek is.
    pub async fn segment(&self, n: u32) -> Result<PathBuf, SessionError> {
        self.check_alive()?;
        if n >= self.total {
            return Err(SessionError::NoSuchSegment(n));
        }
        self.touch();
        self.last_requested.store(n, Ordering::Relaxed);
        let path = self.segment_path(n);
        let deadline = Instant::now() + self.config.segment_wait;
        loop {
            self.check_alive()?;
            if path.exists() {
                self.resume_if_needed(n).await;
                self.uses.served(n);
                return Ok(path);
            }
            self.ensure_covering(n).await?;
            if Instant::now() > deadline {
                return Err(SessionError::TimedOut);
            }
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
    }

    async fn ensure_covering(&self, n: u32) -> Result<(), SessionError> {
        let mut slot = self.control.lock().await;
        // The cache deleted it after a run made it, and no run goes back. Make it again from there.
        let evicted = self.uses.was_evicted(n) && !self.segment_path(n).exists();
        let restart = match slot.as_ref() {
            _ if evicted => true,
            None => true,
            Some(run) => match run.process.state() {
                ProcessState::Failed(text) => return Err(SessionError::Failed(text)),
                ProcessState::Finished if n >= run.start => {
                    // It wrote everything it could from there, and this one isn't among them.
                    // The length was rounded up, or the file is shorter than it said.
                    if self.segment_path(n).exists() {
                        return Ok(());
                    }
                    return Err(SessionError::NoSuchSegment(n));
                }
                ProcessState::Finished | ProcessState::Stopped => true,
                ProcessState::Starting | ProcessState::Running { .. } => {
                    let next = self.frontier(run.start).map_or(run.start, |f| f + 1);
                    n < run.start || n > next + self.config.restart_gap
                }
            },
        };
        if restart {
            self.start_run(&mut slot, n).await;
        }
        Ok(())
    }

    /// Parked, and the player has come close to the end of what's made: start again after it.
    async fn resume_if_needed(&self, n: u32) {
        let mut slot = self.control.lock().await;
        let frontier = self.frontier(n).unwrap_or(n);
        let done = frontier + 1 >= self.total;
        if slot.is_none() && !done && frontier < n + self.config.ahead_segments / 2 {
            self.start_run(&mut slot, frontier + 1).await;
        }
    }

    /// The encoder this session's picture goes through.
    pub fn encoder(&self) -> EncoderInfo {
        self.job.encoder
    }

    /// How fast FFmpeg is encoding now. `None` while it rests because it's far enough ahead of the
    /// player, before its first progress report, and once it has ended.
    pub async fn encode_progress(&self) -> Option<EncodeProgress> {
        self.control
            .lock()
            .await
            .as_ref()
            .and_then(|r| r.process.progress())
    }

    /// Whether FFmpeg is running right now, for a report or a test.
    pub async fn encoder_state(&self) -> Option<ProcessState> {
        self.control
            .lock()
            .await
            .as_ref()
            .map(|r| r.process.state())
    }

    /// Stops FFmpeg and deletes the folder. Safe to call twice.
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
}

impl CacheMember for Session {
    fn cache_dir(&self) -> &Path {
        &self.dir
    }

    fn cache_view(&self) -> MemberView {
        MemberView {
            playhead: self.last_requested.load(Ordering::Relaxed),
            ahead: self.config.ahead_segments,
            total: self.total,
            idle: self.idle(),
            asks_first: false,
        }
    }

    fn segment_use(&self) -> &SegmentUse {
        &self.uses
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if !self.stopped.load(Ordering::Relaxed) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }
}

/// Frames a second, as the probe found them.
fn frame_rate_of(media: &MediaInfo) -> Option<f64> {
    media
        .main_video()
        .and_then(|v| v.frame_rate)
        .filter(|r| r.den > 0)
        .map(|r| f64::from(r.num) / f64::from(r.den))
}

/// Turns every edit list in an init segment into free space, in place. A run that started after a
/// seek writes one saying "this track starts late", and a player keeping that init segment would
/// shift every later segment by it. The segments' own timestamps hold the real times. No output here
/// has B-frames, so nothing needs an edit list to line up.
pub fn neutralise_edit_lists(init: &mut [u8]) {
    let mut from = 0;
    while let Some(found) = init[from..].windows(4).position(|w| w == b"edts") {
        init[from + found..from + found + 4].copy_from_slice(b"free");
        from += found + 4;
    }
}

/// How many segments to list. A container's length usually runs a little past the last video frame
/// because of the sound, and a segment needs a frame to start on. So a short tail joins the segment
/// before it, or the playlist would list one that never comes.
fn total_segments(duration_ms: u64, seg_ms: u64) -> u32 {
    const TAIL_MS: u64 = 500;
    duration_ms.saturating_sub(TAIL_MS).div_ceil(seg_ms).max(1) as u32
}

fn segment_path(dir: &Path, n: u32) -> PathBuf {
    dir.join(format!("seg{n:05}.m4s"))
}

/// Stops FFmpeg once it's far enough ahead. Ends with the session.
async fn watch_for_parking(session: Weak<Session>) {
    loop {
        tokio::time::sleep(Duration::from_millis(250)).await;
        let Some(s) = session.upgrade() else { return };
        if s.stopped.load(Ordering::Relaxed) {
            return;
        }
        let requested = s.last_requested.load(Ordering::Relaxed);
        let mut slot = s.control.lock().await;
        let Some(run) = slot.as_ref() else { continue };
        if run.process.state().is_over() {
            continue;
        }
        let frontier = s.frontier(requested).unwrap_or(requested);
        if frontier >= requested + s.config.ahead_segments
            && let Some(run) = slot.take()
        {
            run.process.stop().await;
        }
    }
}

/// One running session, whichever route it is.
#[derive(Clone)]
pub enum ActiveSession {
    /// The picture is being encoded.
    Transcode(Arc<Session>),
    /// A Dolby Vision profile 7 film, being converted as it's remuxed.
    DolbyVision(Arc<DvSession>),
    /// The same, sent as one Matroska stream, with its TrueHD copied.
    DolbyVisionMatroska(Arc<DvMatroskaSession>),
    /// The picture copied as it is, into HLS, with the sound copied or converted.
    Remux(Arc<RemuxSession>),
    /// The picture copied as it is, sent as one Matroska stream, with its TrueHD copied.
    PlainMatroska(Arc<MatroskaSession>),
}

impl ActiveSession {
    /// This session's name.
    pub fn id(&self) -> &str {
        match self {
            ActiveSession::Transcode(s) => s.id(),
            ActiveSession::DolbyVision(s) => s.id(),
            ActiveSession::DolbyVisionMatroska(s) | ActiveSession::PlainMatroska(s) => s.id(),
            ActiveSession::Remux(s) => s.id(),
        }
    }

    /// Time since a player last asked for something.
    pub fn idle(&self) -> Duration {
        match self {
            ActiveSession::Transcode(s) => s.idle(),
            ActiveSession::DolbyVision(s) => s.idle(),
            ActiveSession::DolbyVisionMatroska(s) | ActiveSession::PlainMatroska(s) => s.idle(),
            ActiveSession::Remux(s) => s.idle(),
        }
    }

    /// The master playlist.
    pub async fn master_playlist(&self) -> Result<String, SessionError> {
        match self {
            ActiveSession::Transcode(s) => s.master_playlist().await,
            ActiveSession::DolbyVision(s) | ActiveSession::Remux(s) => s.master_playlist().await,
            ActiveSession::DolbyVisionMatroska(_) | ActiveSession::PlainMatroska(_) => {
                Err(SessionError::OtherRoute)
            }
        }
    }

    /// The media playlist, if this session has one.
    pub fn media_playlist(&self) -> Option<String> {
        match self {
            ActiveSession::Transcode(s) => Some(s.media_playlist()),
            ActiveSession::DolbyVision(s) | ActiveSession::Remux(s) => Some(s.media_playlist()),
            ActiveSession::DolbyVisionMatroska(_) | ActiveSession::PlainMatroska(_) => None,
        }
    }

    /// The init segment's file.
    pub async fn init_segment(&self) -> Result<PathBuf, SessionError> {
        match self {
            ActiveSession::Transcode(s) => s.init_segment().await,
            ActiveSession::DolbyVision(s) | ActiveSession::Remux(s) => s.init_segment().await,
            ActiveSession::DolbyVisionMatroska(_) | ActiveSession::PlainMatroska(_) => {
                Err(SessionError::OtherRoute)
            }
        }
    }

    /// One segment's file.
    pub async fn segment(&self, n: u32) -> Result<PathBuf, SessionError> {
        match self {
            ActiveSession::Transcode(s) => s.segment(n).await,
            ActiveSession::DolbyVision(s) | ActiveSession::Remux(s) => s.segment(n).await,
            ActiveSession::DolbyVisionMatroska(_) | ActiveSession::PlainMatroska(_) => {
                Err(SessionError::OtherRoute)
            }
        }
    }

    /// How fast FFmpeg is encoding the picture now. Only an encode reports it: the routes that copy
    /// the picture feed FFmpeg themselves, and its output isn't progress lines.
    pub async fn encode_progress(&self) -> Option<EncodeProgress> {
        match self {
            ActiveSession::Transcode(s) => s.encode_progress().await,
            _ => None,
        }
    }

    /// Stops it and deletes its folder.
    pub async fn stop(&self) -> Result<(), SessionError> {
        match self {
            ActiveSession::Transcode(s) => s.stop().await,
            ActiveSession::DolbyVision(s) | ActiveSession::Remux(s) => s.stop().await,
            ActiveSession::DolbyVisionMatroska(s) | ActiveSession::PlainMatroska(s) => {
                s.stop().await;
                Ok(())
            }
        }
    }
}

/// Which route a plan calls for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PlanRoute {
    /// Encode the picture: [`Session`].
    Transcode,
    /// Convert Dolby Vision during a remux: [`DvSession`].
    DolbyVision,
    /// Convert Dolby Vision and send it as one Matroska stream: [`DvMatroskaSession`].
    DolbyVisionMatroska,
    /// Copy the picture and send it as one Matroska stream: [`MatroskaSession`] with no rewriter
    /// (SRV-283).
    PlainMatroska,
    /// Copy the picture into HLS, the sound copied or converted: [`RemuxSession`] with no rewriter.
    PlainRemux,
}

impl PlanRoute {
    /// Reads a plan.
    pub fn of(plan: &PlaybackPlan) -> PlanRoute {
        let matroska = plan.delivery
            == Delivery::DirectStream {
                container: Container::Matroska,
            };
        match (
            matches!(plan.video, VideoAction::DvRewrite { .. }),
            matroska,
        ) {
            (true, true) => PlanRoute::DolbyVisionMatroska,
            (true, false) => PlanRoute::DolbyVision,
            (false, true) => PlanRoute::PlainMatroska,
            (false, false) if matches!(plan.delivery, Delivery::DirectStream { .. }) => {
                PlanRoute::PlainRemux
            }
            (false, false) => PlanRoute::Transcode,
        }
    }
}

/// All the sessions on a server.
pub struct SessionManager {
    tools: FfmpegTools,
    root: PathBuf,
    config: SessionConfig,
    dv_config: DvSessionConfig,
    remux_config: DvSessionConfig,
    matroska_config: MatroskaConfig,
    sessions: Mutex<HashMap<String, ActiveSession>>,
    cache: Arc<SegmentCache>,
}

impl SessionManager {
    /// Sessions live in folders under `root`.
    pub fn new(tools: FfmpegTools, root: PathBuf, config: SessionConfig) -> SessionManager {
        SessionManager {
            tools,
            root,
            config,
            dv_config: DvSessionConfig::default(),
            remux_config: DvSessionConfig::default(),
            matroska_config: MatroskaConfig::default(),
            sessions: Mutex::new(HashMap::new()),
            cache: SegmentCache::new(CacheLimits::default()),
        }
    }

    /// With this limit on every session's segments together, in place of [`CacheLimits::default`].
    pub fn with_cache_limits(mut self, limits: CacheLimits) -> SessionManager {
        self.cache = SegmentCache::new(limits);
        self
    }

    /// The limit on every session's segments together.
    pub fn cache(&self) -> &Arc<SegmentCache> {
        &self.cache
    }

    /// How full the segment cache is.
    pub fn cache_usage(&self) -> CacheUsage {
        self.cache.usage()
    }

    /// With these settings for Dolby Vision sessions.
    pub fn with_dv_config(mut self, dv_config: DvSessionConfig) -> SessionManager {
        self.dv_config = dv_config;
        self
    }

    /// With these settings for plain remux sessions.
    pub fn with_remux_config(mut self, remux_config: DvSessionConfig) -> SessionManager {
        self.remux_config = remux_config;
        self
    }

    /// With these settings for Matroska streams.
    pub fn with_matroska_config(mut self, matroska_config: MatroskaConfig) -> SessionManager {
        self.matroska_config = matroska_config;
        self
    }

    /// The folder sessions live under.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The programs it runs.
    pub fn tools(&self) -> &FfmpegTools {
        &self.tools
    }

    fn remember(&self, session: ActiveSession) {
        if let Ok(mut map) = self.sessions.lock() {
            map.insert(session.id().to_owned(), session);
        }
    }

    /// Starts a transcode session.
    pub async fn start(&self, job: Job, start_ms: u64) -> Result<Arc<Session>, SessionError> {
        let s = Session::start(self.tools.clone(), job, &self.root, self.config, start_ms).await?;
        let member: Arc<dyn CacheMember> = s.clone();
        self.cache.join(Arc::downgrade(&member));
        self.remember(ActiveSession::Transcode(s.clone()));
        Ok(s)
    }

    /// A film's keyframes, and where they're cached.
    async fn film_index(
        &self,
        job: &DvJob,
    ) -> Result<(mp_dovi::index::KeyframeIndex, PathBuf), SessionError> {
        let cache_dir = self.root.join("keyframes");
        let stream = job.video_stream;
        let source = job.source.clone();
        let (index, origin) = {
            let cache_dir = cache_dir.clone();
            let source = source.clone();
            tokio::task::spawn_blocking(move || load_index(&source, stream, Some(&cache_dir)))
                .await
                .map_err(|e| SessionError::Index(e.to_string()))?
                .map_err(|e| SessionError::Index(e.to_string()))?
        };
        tracing::info!(
            keyframes = index.keyframes.len(),
            source = ?index.source,
            cached = origin == IndexOrigin::Cached,
            "keyframe index"
        );
        Ok((index, cache_path(&cache_dir, &source, stream)))
    }

    /// Prepares a Dolby Vision film to go as a Matroska stream. Nothing runs until a request asks.
    /// A request with no time of its own starts at `start_ms`.
    pub async fn start_dv_matroska(
        &self,
        job: DvJob,
        start_ms: u64,
    ) -> Result<Arc<DvMatroskaSession>, SessionError> {
        let (index, cached_index) = self.film_index(&job).await?;
        let s = DvMatroskaSession::new(
            self.tools.clone(),
            job,
            self.matroska_config,
            index,
            Some(cached_index),
            start_ms,
        );
        self.remember(ActiveSession::DolbyVisionMatroska(s.clone()));
        Ok(s)
    }

    /// Prepares a plain copy to go as a Matroska stream. Nothing runs until a request asks. A film's
    /// keyframes come from `<root>/keyframes` after the first time, as a plain remux's do. Any failure here
    /// names streamed Matroska as the route that failed.
    pub async fn start_plain_matroska(
        &self,
        job: PlainMatroskaJob,
        start_ms: u64,
    ) -> Result<Arc<MatroskaSession>, SessionError> {
        let cache_dir = self.root.join("keyframes");
        let (index, origin) =
            load_remux_index(&self.tools, &job.source, job.video_stream, Some(&cache_dir))
                .await
                .map_err(|e| {
                    SessionError::Stream(StreamFailure {
                        route: FailedRoute::Repackage {
                            container: Container::Matroska,
                        },
                        why: format!("the film's keyframes couldn't be read: {e}"),
                    })
                })?;
        tracing::info!(
            keyframes = index.keyframes.keyframes.len(),
            source = ?index.keyframes.source,
            cached = origin == IndexOrigin::Cached,
            "keyframe index"
        );
        let cached_index = cache_path(&cache_dir, &job.source, job.video_stream);
        let s = MatroskaSession::new_plain(
            self.tools.clone(),
            job,
            self.matroska_config,
            index.keyframes,
            Some(cached_index),
            start_ms,
        );
        self.remember(ActiveSession::PlainMatroska(s.clone()));
        Ok(s)
    }

    /// Starts a Dolby Vision session. Finding a film's keyframes takes seconds the first time, and
    /// then they come from `<root>/keyframes`.
    pub async fn start_dv(
        &self,
        job: DvJob,
        frame_rate: Option<f64>,
        start_ms: u64,
    ) -> Result<Arc<DvSession>, SessionError> {
        let (index, cached_index) = self.film_index(&job).await?;
        let s = RemuxSession::start_route(
            self.tools.clone(),
            RemuxRoute::DolbyVision(job),
            &self.root,
            self.dv_config,
            index,
            None,
            frame_rate,
            Some(cached_index),
            start_ms,
            Some(self.cache.clone()),
        )
        .await?;
        self.remember(ActiveSession::DolbyVision(s.clone()));
        Ok(s)
    }

    /// Starts a plain remux. A film's keyframes come from `<root>/keyframes` after the first time, as a
    /// Dolby Vision film's do. Any failure here names the plain remux as the route that failed.
    pub async fn start_plain(
        &self,
        job: PlainJob,
        frame_rate: Option<f64>,
        start_ms: u64,
    ) -> Result<Arc<RemuxSession>, SessionError> {
        let cache_dir = self.root.join("keyframes");
        let (index, origin) =
            load_remux_index(&self.tools, &job.source, job.video_stream, Some(&cache_dir))
                .await
                .map_err(|e| {
                    SessionError::RemuxFailed(format!("the film's keyframes couldn't be read: {e}"))
                })?;
        tracing::info!(
            keyframes = index.keyframes.keyframes.len(),
            source = ?index.keyframes.source,
            decode_offsets = index.decode_offsets.is_some(),
            cached = origin == IndexOrigin::Cached,
            "keyframe index"
        );
        let cached_index = cache_path(&cache_dir, &job.source, job.video_stream);
        let s = RemuxSession::start_route(
            self.tools.clone(),
            RemuxRoute::Plain(job),
            &self.root,
            self.remux_config,
            index.keyframes,
            index.decode_offsets,
            frame_rate,
            Some(cached_index),
            start_ms,
            Some(self.cache.clone()),
        )
        .await?;
        self.remember(ActiveSession::Remux(s.clone()));
        Ok(s)
    }

    /// Starts whichever session this plan calls for. An `Err` here may carry a route to report back to
    /// the decision engine, through [`SessionError::failed_route`], so it can look for another way.
    ///
    /// `claimed_peak_nits` and `cube_dir` are for tone mapping, as in [`Job::from_plan`].
    #[allow(clippy::too_many_arguments)]
    pub async fn start_from_plan(
        &self,
        plan: &PlaybackPlan,
        media: &MediaInfo,
        report: &SelfTest,
        source: &Path,
        claimed_peak_nits: Option<u32>,
        cube_dir: &Path,
        start_ms: u64,
    ) -> Result<ActiveSession, SessionError> {
        match PlanRoute::of(plan) {
            PlanRoute::DolbyVision => {
                let job = DvJob::from_plan(plan, media, report, source)?;
                let s = self.start_dv(job, frame_rate_of(media), start_ms).await?;
                Ok(ActiveSession::DolbyVision(s))
            }
            PlanRoute::DolbyVisionMatroska => {
                let job = DvJob::from_matroska_plan(plan, media, report, source)?;
                let s = self.start_dv_matroska(job, start_ms).await?;
                Ok(ActiveSession::DolbyVisionMatroska(s))
            }
            PlanRoute::PlainMatroska => {
                let job = PlainMatroskaJob::from_plan(plan, media, report, source)?;
                let s = self.start_plain_matroska(job, start_ms).await?;
                Ok(ActiveSession::PlainMatroska(s))
            }
            PlanRoute::PlainRemux => {
                let job = PlainJob::from_plan(plan, media, report, source)?;
                let s = self
                    .start_plain(job, frame_rate_of(media), start_ms)
                    .await?;
                Ok(ActiveSession::Remux(s))
            }
            PlanRoute::Transcode => {
                let job = Job::from_plan(plan, media, report, source, claimed_peak_nits, cube_dir)?;
                Ok(ActiveSession::Transcode(self.start(job, start_ms).await?))
            }
        }
    }

    /// A session by name.
    pub fn get(&self, id: &str) -> Option<ActiveSession> {
        self.sessions.lock().ok()?.get(id).cloned()
    }

    /// Stops one session and forgets it.
    pub async fn stop(&self, id: &str) -> Result<bool, SessionError> {
        let found = self.sessions.lock().ok().and_then(|mut m| m.remove(id));
        match found {
            Some(s) => {
                s.stop().await?;
                Ok(true)
            }
            None => Ok(false),
        }
    }

    /// Stops every session idle for longer than `limit`. Returns how many.
    pub async fn reap_idle(&self, limit: Duration) -> usize {
        let ids: Vec<String> = self.sessions.lock().map_or(vec![], |m| {
            m.iter()
                .filter(|(_, s)| s.idle() > limit)
                .map(|(k, _)| k.clone())
                .collect()
        });
        for id in &ids {
            let _ = self.stop(id).await;
        }
        ids.len()
    }

    /// Deletes what a server that crashed left under `root`: the folders of sessions nobody can reach
    /// now. Only folders named like a session go, so the keyframe cache stays. Call it before anything
    /// starts. Returns how many went.
    pub fn remove_leftovers(root: &Path) -> usize {
        let Ok(entries) = std::fs::read_dir(root) else {
            return 0;
        };
        entries
            .filter_map(Result::ok)
            .filter(|e| e.path().is_dir())
            .filter(|e| {
                e.file_name()
                    .to_str()
                    .is_some_and(|n| ulid::Ulid::from_string(n).is_ok())
            })
            .filter(|e| std::fs::remove_dir_all(e.path()).is_ok())
            .count()
    }

    /// Stops everything, for shutdown.
    pub async fn stop_all(&self) {
        let all: Vec<ActiveSession> = self
            .sessions
            .lock()
            .map_or(vec![], |mut m| m.drain().map(|(_, s)| s).collect());
        for s in all {
            let _ = s.stop().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{SessionManager, neutralise_edit_lists, total_segments};

    #[test]
    fn leftovers_go_and_the_keyframe_cache_stays() {
        let root = tempfile::tempdir().unwrap();
        let session = root.path().join(ulid::Ulid::generate().to_string());
        std::fs::create_dir_all(session.join("nested")).unwrap();
        // Segments a crashed server left, which nothing counts or deletes now (SRV-078).
        std::fs::write(session.join("seg00000.m4s"), [0u8; 64]).unwrap();
        std::fs::write(session.join("seg00001.m4s.tmp"), [0u8; 64]).unwrap();
        let keyframes = root.path().join("keyframes");
        std::fs::create_dir(&keyframes).unwrap();
        let file = root.path().join(ulid::Ulid::generate().to_string() + "x");
        std::fs::write(&file, b"not a session folder").unwrap();
        assert_eq!(SessionManager::remove_leftovers(root.path()), 1);
        assert!(!session.exists());
        assert!(keyframes.exists() && file.exists());
        assert_eq!(SessionManager::remove_leftovers(&root.path().join("no")), 0);
    }

    #[test]
    fn edit_lists_become_free_space_and_nothing_else_changes() {
        let mut b = b"....moov....edts....elst....trak....edts..".to_vec();
        let len = b.len();
        neutralise_edit_lists(&mut b);
        assert_eq!(b, b"....moov....free....elst....trak....free..".to_vec());
        assert_eq!(b.len(), len);
    }

    #[test]
    fn a_short_tail_joins_the_last_segment() {
        assert_eq!(total_segments(40_000, 2000), 20);
        assert_eq!(total_segments(40_021, 2000), 20);
        assert_eq!(total_segments(40_499, 2000), 20);
        assert_eq!(total_segments(40_501, 2000), 21);
        assert_eq!(total_segments(1, 2000), 1);
        assert_eq!(total_segments(0, 2000), 1);
    }
}
