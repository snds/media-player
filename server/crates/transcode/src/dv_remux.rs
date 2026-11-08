//! Dolby Vision profile 7 to 8.1, live, during a remux (SRV-249).
//!
//! Two FFmpeg processes with the rewriter between them, and a segmenter after them:
//!
//! 1. The first FFmpeg reads the source and writes its packets, unchanged, as Matroska to a pipe.
//! 2. `mp_dovi::StreamRewriter` converts that stream as it passes.
//! 3. The second FFmpeg turns it into one long fragmented MP4 on another pipe.
//! 4. [`Segmenter`] cuts that into `init.mp4`, numbered segments and a playlist.
//!
//! Matroska carries a time on every frame, which raw HEVC can't. That's why a shell pipe through
//! `dovi_tool` failed and this doesn't: frames with B-frame reordering keep the times they came with,
//! so none need guessing or counting.
//!
//! We cut the segments because FFmpeg's own HLS writer moves the first frame of every segment. On a
//! stream with B-frames, that frame's composition offset gets replaced with the first frame of the
//! film's, so it shows at the wrong time. Its fragmented MP4 writer doesn't do this. That's measured
//! on 9.0.2, on an H.265 clip, with the HLS writer's default settings. Any remux with B-frames that
//! goes through the HLS writer will have it, SRV-074's included.
//!
//! Nothing here touches a picture. There's no temporary video: the only files are the HLS output, and
//! a pipe's backpressure holds both processes when the player is far enough behind. A seek is a new
//! run, starting at a timestamp, and the film's own times stay on every frame (`-copyts`).
//!
//! A segment can only start on one of the source's keyframes, because nothing is re-encoded. So the
//! playlist can't be worked out from the film's length, as [`crate::session::Session`] does. It's
//! written as segments finish, and holds their real durations. [`crate::dv_session`] lists a whole
//! film before it's been read, with a keyframe index, and that's what sessions and routes use. This
//! one-run form stays for the self-test and for checking a whole film frame by frame.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use core_capabilities::DvProfileCap;
use core_decision::{
    AudioAction, Delivery, FailedRoute, PlanStatus, PlaybackPlan, SubAction, VideoAction,
    holds_audio,
};
use core_mediainfo::{Container, DvKind, MediaInfo};
use mp_dovi::{ConvertError, DoviConfig, Options, Stats, StreamRewriter};
use thiserror::Error;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::{ChildStdin, ChildStdout, Command};
use tokio::sync::watch;

use crate::encoders::SelfTest;
use crate::ffmpeg::{BuildInfo, FfmpegTools};
use crate::fmp4::{Init, moof_frames, read_box_head};
use crate::pipeline::{AudioStep, PlanError, audio_encoder};
use crate::supervisor::{Feed, FeedError, FeedStarter, ProcessState, Supervised, SupervisorConfig};

/// How much of the first FFmpeg's output gets converted at a time. A pipe holds far less than this.
pub(crate) const CHUNK_BYTES: usize = 256 * 1024;
/// How often to look again while holding back for the player.
const PARKED_POLL: Duration = Duration::from_millis(100);
/// What the self-test may take: it converts nine seconds of a tiny clip.
const SELF_TEST_LIMIT: Duration = Duration::from_secs(20);
/// The longest box the segmenter will hold, which means one fragment's picture and sound.
const MAX_BOX_BYTES: usize = 256 * 1024 * 1024;

/// A live conversion's failure.
#[derive(Debug, Error)]
pub enum DvRemuxError {
    /// Past the end of what this run made.
    #[error("there's no segment {0}")]
    NoSuchSegment(u32),
    /// The conversion or FFmpeg gave up. The text says why.
    #[error("the Dolby Vision conversion failed: {0}")]
    Failed(String),
    /// What came out doesn't say Dolby Vision 8.1, so a player wouldn't get what was promised.
    #[error("the output isn't Dolby Vision 8.1: {0}")]
    WrongOutput(String),
    /// Nothing came in time.
    #[error("the segment took too long")]
    TimedOut,
    /// Already stopped.
    #[error("the conversion has stopped")]
    Stopped,
    /// A file operation failed.
    #[error("file error: {0}")]
    Io(#[from] std::io::Error),
}

impl DvRemuxError {
    /// The route to report back to the decision engine, which can then play the base layer.
    pub fn failed_route(&self) -> Option<FailedRoute> {
        match self {
            DvRemuxError::Failed(_) | DvRemuxError::WrongOutput(_) => Some(FailedRoute::DvRewrite),
            _ => None,
        }
    }
}

/// Everything needed to run a conversion, any number of times, from any point.
#[derive(Clone, PartialEq, Debug)]
pub struct DvJob {
    /// The file. Must be an absolute path.
    pub source: PathBuf,
    /// Stream index of the picture.
    pub video_stream: u32,
    /// The sound.
    pub audio: AudioStep,
    /// How to convert.
    pub options: Options,
}

impl DvJob {
    /// Builds a job from what the engine decided.
    pub fn from_plan(
        plan: &PlaybackPlan,
        media: &MediaInfo,
        report: &SelfTest,
        source: &Path,
    ) -> Result<DvJob, PlanError> {
        if plan.status != PlanStatus::Ready {
            return Err(PlanError::Unplayable);
        }
        if !matches!(
            plan.video,
            VideoAction::DvRewrite {
                to: DvProfileCap::P8_1
            }
        ) {
            return Err(PlanError::NotBuilt("anything but a rewrite to profile 8.1"));
        }
        match plan.delivery {
            Delivery::DirectStream {
                container: Container::FragmentedMp4Hls,
            } => {}
            Delivery::DirectStream { container } => return Err(PlanError::Container(container)),
            _ => return Err(PlanError::BadMedia("a rewrite is always a remux")),
        }
        if matches!(plan.subtitles, SubAction::BurnIn { .. }) {
            return Err(PlanError::NotBuilt("burning subtitles into the picture"));
        }
        report
            .dv_rewrite
            .clone()
            .map_err(PlanError::DvRewriteBroken)?;
        let track = media
            .main_video()
            .ok_or(PlanError::BadMedia("no video track"))?;
        if !track
            .hdr
            .dolby_vision
            .is_some_and(|dv| dv.kind == DvKind::P7)
        {
            return Err(PlanError::BadMedia(
                "a rewrite of a file that isn't profile 7",
            ));
        }
        let audio = hls_audio_step(plan, media, report)?;
        Ok(DvJob {
            source: source.to_owned(),
            video_stream: track.index,
            audio,
            options: Options::default(),
        })
    }

    /// Builds a job from a plan for streamed Matroska: the picture rewritten, and the sound copied. It's
    /// the one route that can carry TrueHD with Dolby Vision.
    pub fn from_matroska_plan(
        plan: &PlaybackPlan,
        media: &MediaInfo,
        report: &SelfTest,
        source: &Path,
    ) -> Result<DvJob, PlanError> {
        if plan.status != PlanStatus::Ready {
            return Err(PlanError::Unplayable);
        }
        if !matches!(
            plan.video,
            VideoAction::DvRewrite {
                to: DvProfileCap::P8_1
            }
        ) {
            return Err(PlanError::MatroskaWithoutRewrite);
        }
        if plan.delivery
            != (Delivery::DirectStream {
                container: Container::Matroska,
            })
        {
            return Err(PlanError::BadMedia("this plan isn't for streamed Matroska"));
        }
        if matches!(plan.subtitles, SubAction::BurnIn { .. }) {
            return Err(PlanError::NotBuilt("burning subtitles into the picture"));
        }
        report
            .matroska_stream
            .clone()
            .map_err(PlanError::MatroskaStreamBroken)?;
        let track = media
            .main_video()
            .ok_or(PlanError::BadMedia("no video track"))?;
        if !track
            .hdr
            .dolby_vision
            .is_some_and(|dv| dv.kind == DvKind::P7)
        {
            return Err(PlanError::BadMedia(
                "a rewrite of a file that isn't profile 7",
            ));
        }
        let audio = matroska_audio_step(plan, media)?;
        Ok(DvJob {
            source: source.to_owned(),
            video_stream: track.index,
            audio,
            options: Options::default(),
        })
    }

    /// As [`DvJob::reader_args`], for a run that has to enter the film at an exact point. `at_ms` is an
    /// actual show time: `-seek_timestamp`, or FFmpeg adds the file's start time to it.
    pub fn reader_args_at(&self, at_ms: Option<u64>) -> Vec<OsString> {
        matroska_reader_args_at(&self.source, self.video_stream, self.audio, at_ms)
    }

    /// The first FFmpeg: the source's packets, as they are, as Matroska on stdout. `-copyts` keeps
    /// the film's own times after a seek, and without `-avoid_negative_ts disabled` the muxer may
    /// slide every time along to make room for the decode times of the first B-frames. CRC-32s go,
    /// because the rewriter changes what they cover.
    pub fn reader_args(&self, start_ms: u64) -> Vec<OsString> {
        matroska_reader_args(&self.source, self.video_stream, self.audio, start_ms)
    }
}

/// The sound for the streamed Matroska route, either way it goes: copied, and only what the route is
/// for, which is TrueHD. Anything else is a plan this route can't run without losing the sound.
pub(crate) fn matroska_audio_step(
    plan: &PlaybackPlan,
    media: &MediaInfo,
) -> Result<AudioStep, PlanError> {
    Ok(match plan.audio {
        AudioAction::None => AudioStep::None,
        AudioAction::Copy { track }
        | AudioAction::Passthrough { track, .. }
        | AudioAction::ClientDecodeToPcm { track, .. } => {
            let codec = media
                .audio
                .iter()
                .find(|a| a.index == track)
                .map(|a| a.codec)
                .ok_or(PlanError::BadMedia(
                    "the plan's sound track isn't in the file",
                ))?;
            if !holds_audio(Container::Matroska, codec) {
                return Err(PlanError::NotBuilt(
                    "copying anything but TrueHD into streamed Matroska",
                ));
            }
            AudioStep::Copy { stream: track }
        }
        AudioAction::Transcode { .. } => {
            return Err(PlanError::NotBuilt(
                "converting sound on the streamed Matroska route",
            ));
        }
    })
}

/// As [`matroska_reader_args`], for a run that has to enter the film at an exact point. `at_ms` is an
/// actual show time: `-seek_timestamp`, or FFmpeg adds the file's start time to it.
pub(crate) fn matroska_reader_args_at(
    source: &Path,
    video_stream: u32,
    audio: AudioStep,
    at_ms: Option<u64>,
) -> Vec<OsString> {
    let mut args = matroska_reader_args(source, video_stream, audio, at_ms.unwrap_or(0));
    if at_ms.is_some_and(|ms| ms > 0)
        && let Some(ss) = args.iter().position(|a| a == "-ss")
    {
        args.splice(ss..ss, ["-seek_timestamp", "1"].map(OsString::from));
    }
    args
}

/// The FFmpeg that reads a source for the Matroska routes and the rewrite: see [`DvJob::reader_args`].
/// Titles, tags and chapters stay behind (`-map_metadata -1`, `-map_chapters -1`), so a stream holds
/// nothing of the film's but its picture and sound.
pub(crate) fn matroska_reader_args(
    source: &Path,
    video_stream: u32,
    audio: AudioStep,
    start_ms: u64,
) -> Vec<OsString> {
    let mut a: Vec<OsString> = ["-hide_banner", "-nostdin", "-v", "error"]
        .map(OsString::from)
        .into();
    a.extend(["-protocol_whitelist", "file,pipe", "-copyts"].map(OsString::from));
    if start_ms > 0 {
        a.push("-ss".into());
        a.push(format!("{}.{:03}", start_ms / 1000, start_ms % 1000).into());
    }
    a.push("-i".into());
    a.push(source.to_owned().into());
    a.extend(["-map".into(), format!("0:{video_stream}").into()]);
    if let AudioStep::Copy { stream } | AudioStep::Encode { stream, .. } = audio {
        a.extend(["-map".into(), format!("0:{stream}").into()]);
    }
    a.extend(
        [
            "-c",
            "copy",
            "-map_metadata",
            "-1",
            "-map_chapters",
            "-1",
            "-avoid_negative_ts",
            "disabled",
            "-write_crc32",
            "0",
            "-strict",
            "unofficial",
            "-f",
            "matroska",
            "pipe:1",
        ]
        .map(OsString::from),
    );
    a
}

impl DvJob {
    /// The second FFmpeg: the converted Matroska stream on stdin, and one long fragmented MP4 on
    /// stdout, with a fragment starting at each keyframe. `-tag:v hvc1` and `-strict unofficial` are
    /// what make the MP4 writer put a `dvvC` box in the init segment.
    ///
    /// B-frames decode before they show, so the first frames' decode times are below their show
    /// times. FFmpeg's usual answer slides every time along, or leans on an edit list that not every
    /// HLS player applies. With negative composition offsets and `-avoid_negative_ts disabled`, the
    /// fragments themselves say the source's show times, with an edit list that shifts nothing.
    /// `delay_moov`, because some sound formats can't write a header until their first packet.
    /// `frag_discont`, or a run after a seek would restart its times at zero.
    pub fn writer_args(&self) -> Vec<OsString> {
        let mut a: Vec<OsString> = [
            "-hide_banner",
            "-nostdin",
            "-v",
            "error",
            "-protocol_whitelist",
            "file,pipe",
            "-copyts",
            "-f",
            "matroska",
            "-i",
            "pipe:0",
            "-map",
            "0:v:0",
            "-c:v",
            "copy",
            "-tag:v",
            "hvc1",
            "-strict",
            "unofficial",
            "-avoid_negative_ts",
            "disabled",
        ]
        .map(OsString::from)
        .into();
        a.extend(hls_audio_args(self.audio, "0:a:0"));
        a.extend(
            [
                "-movflags",
                "+frag_keyframe+delay_moov+default_base_moof+negative_cts_offsets+frag_discont",
                "-f",
                "mp4",
                "pipe:1",
            ]
            .map(OsString::from),
        );
        a
    }
}

/// The sound for a route into fragmented MP4 HLS, from a plan: copied if fMP4 can carry it, converted if the
/// plan says to and an encoder passed its self-test.
pub(crate) fn hls_audio_step(
    plan: &PlaybackPlan,
    media: &MediaInfo,
    report: &SelfTest,
) -> Result<AudioStep, PlanError> {
    Ok(match plan.audio {
        AudioAction::None => AudioStep::None,
        AudioAction::Copy { track }
        | AudioAction::Passthrough { track, .. }
        | AudioAction::ClientDecodeToPcm { track, .. } => {
            // The engine converts anything this route can't carry, so this means a plan and a file that
            // don't belong together. Writing it anyway would lose the sound, quietly.
            let codec = media
                .audio
                .iter()
                .find(|a| a.index == track)
                .map(|a| a.codec)
                .ok_or(PlanError::BadMedia(
                    "the plan's sound track isn't in the file",
                ))?;
            if !holds_audio(Container::FragmentedMp4Hls, codec) {
                return Err(PlanError::AudioDoesNotFit(codec));
            }
            AudioStep::Copy { stream: track }
        }
        AudioAction::Transcode {
            track,
            codec,
            channels,
        } => {
            if !report.audio.contains(&codec) || audio_encoder(codec).is_none() {
                return Err(PlanError::NoAudioEncoder(codec));
            }
            if !media.audio.iter().any(|a| a.index == track) {
                return Err(PlanError::BadMedia(
                    "the plan's sound track isn't in the file",
                ));
            }
            AudioStep::Encode {
                stream: track,
                codec,
                channels,
            }
        }
    })
}

/// FFmpeg's words for writing the sound, after `-map 0:v:0` or its like: the arguments that follow the
/// picture's, up to the muxer's. `input` is how the sound is mapped from that FFmpeg's input.
pub(crate) fn hls_audio_args(audio: AudioStep, input: &str) -> Vec<OsString> {
    let mut a: Vec<OsString> = vec![];
    match audio {
        AudioStep::None => a.push("-an".into()),
        AudioStep::Copy { .. } => {
            a.extend(["-map", input, "-c:a", "copy"].map(OsString::from));
        }
        AudioStep::Encode {
            codec, channels, ..
        } => {
            let (name, kbps) = audio_encoder(codec).unwrap_or(("aac", 128));
            a.extend(["-map", input, "-c:a", name, "-ac"].map(OsString::from));
            a.push(channels.to_string().into());
            let rate = kbps.min(u32::from(channels) * 96).max(96);
            a.extend(["-b:a".into(), format!("{rate}k").into()]);
        }
    }
    a
}

/// Settings for one conversion.
#[derive(Clone, Copy, Debug)]
pub struct DvRemuxConfig {
    /// Segments start on the first keyframe after this many seconds, so they can run longer.
    pub segment_secs: u32,
    /// Hold back when this many segments are waiting ahead of the player.
    pub ahead_segments: u32,
    /// How long one request may wait.
    pub segment_wait: Duration,
    /// How FFmpeg gets restarted.
    pub supervisor: SupervisorConfig,
}

impl Default for DvRemuxConfig {
    fn default() -> DvRemuxConfig {
        DvRemuxConfig {
            segment_secs: 4,
            ahead_segments: 8,
            segment_wait: Duration::from_secs(30),
            supervisor: SupervisorConfig::default(),
        }
    }
}

struct Shared {
    dir: PathBuf,
    requested: AtomicU32,
    ahead: u32,
    segment_secs: u32,
    stats: Mutex<Stats>,
    /// Each finished segment's real length, in seconds. A restart after a crash leaves this alone
    /// until it passes the end of it, so the playlist never goes backwards.
    made: Mutex<Vec<f64>>,
}

impl Shared {
    /// Enough is made already, so the pipes can sit full until the player catches up.
    fn far_enough_ahead(&self) -> bool {
        let next = self.requested.load(Ordering::Relaxed) + self.ahead;
        segment_path(&self.dir, next).exists()
    }
}

fn segment_path(dir: &Path, n: u32) -> PathBuf {
    dir.join(format!("seg{n:05}.m4s"))
}

/// One live conversion from one starting point. Stopping it deletes its folder.
pub struct DvRemux {
    id: String,
    root: PathBuf,
    tools: FfmpegTools,
    job: DvJob,
    config: DvRemuxConfig,
    start_ms: u64,
    shared: Arc<Shared>,
    process: Supervised,
    stopped: AtomicBool,
}

impl DvRemux {
    /// Creates a folder under `root` and starts converting from the keyframe at or before `start_ms`.
    pub async fn start(
        tools: FfmpegTools,
        job: DvJob,
        root: &Path,
        config: DvRemuxConfig,
        start_ms: u64,
    ) -> Result<Arc<DvRemux>, DvRemuxError> {
        let id = ulid::Ulid::generate().to_string();
        let dir = root.join(&id);
        tokio::fs::create_dir_all(&dir).await?;
        let shared = Arc::new(Shared {
            dir: dir.clone(),
            requested: AtomicU32::new(0),
            ahead: config.ahead_segments,
            segment_secs: config.segment_secs,
            stats: Mutex::new(Stats::default()),
            made: Mutex::new(vec![]),
        });
        let writer_args = job.writer_args();
        let feed: FeedStarter = {
            let tools = tools.clone();
            let job = job.clone();
            let shared = shared.clone();
            Box::new(move |_attempt, stdin, stdout| {
                let (alive_tx, alive) = watch::channel(());
                let task = tokio::spawn(pump(
                    tools.ffmpeg.clone(),
                    job.clone(),
                    start_ms,
                    stdin,
                    stdout,
                    shared.clone(),
                    alive_tx,
                ));
                Feed { task, alive }
            })
        };
        let process = Supervised::start_fed(
            tools.ffmpeg.clone(),
            config.supervisor,
            // A restart repeats the same run. It's deterministic, so the files it writes again are
            // the same bytes, and it reaches where it was at the conversion's own speed.
            move |_attempt| writer_args.clone(),
            feed,
        );
        Ok(Arc::new(DvRemux {
            id,
            root: root.to_owned(),
            tools,
            job,
            config,
            start_ms,
            shared,
            process,
            stopped: AtomicBool::new(false),
        }))
    }

    /// This run's name.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Its folder.
    pub fn dir(&self) -> &Path {
        &self.shared.dir
    }

    /// Where it started, as asked.
    pub fn start_ms(&self) -> u64 {
        self.start_ms
    }

    /// Where the process is up to.
    pub fn state(&self) -> ProcessState {
        self.process.state()
    }

    /// What the rewriter has done so far.
    pub fn stats(&self) -> Stats {
        self.shared.stats.lock().map_or(Stats::default(), |s| *s)
    }

    /// Waits for FFmpeg to end by itself, with every file written.
    pub async fn wait(&self) -> ProcessState {
        self.process.wait().await
    }

    /// A seek: stops this run, and starts another from the keyframe at or before `start_ms`.
    pub async fn seek(&self, start_ms: u64) -> Result<Arc<DvRemux>, DvRemuxError> {
        self.stop().await?;
        DvRemux::start(
            self.tools.clone(),
            self.job.clone(),
            &self.root,
            self.config,
            start_ms,
        )
        .await
    }

    fn check_alive(&self) -> Result<(), DvRemuxError> {
        if self.stopped.load(Ordering::Relaxed) {
            Err(DvRemuxError::Stopped)
        } else {
            Ok(())
        }
    }

    /// One segment's file, waiting until it's whole. Asking also tells the run how far the player
    /// has got, which lets it carry on.
    pub async fn segment(&self, n: u32) -> Result<PathBuf, DvRemuxError> {
        self.check_alive()?;
        self.shared.requested.store(n, Ordering::Relaxed);
        let path = segment_path(self.dir(), n);
        let deadline = Instant::now() + self.config.segment_wait;
        loop {
            self.check_alive()?;
            if path.exists() {
                return Ok(path);
            }
            match self.process.state() {
                ProcessState::Failed(text) => return Err(DvRemuxError::Failed(text)),
                ProcessState::Stopped => return Err(DvRemuxError::Stopped),
                ProcessState::Finished => {
                    return if path.exists() {
                        Ok(path)
                    } else {
                        Err(DvRemuxError::NoSuchSegment(n))
                    };
                }
                ProcessState::Starting | ProcessState::Running { .. } => {}
            }
            if Instant::now() > deadline {
                return Err(DvRemuxError::TimedOut);
            }
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
    }

    /// Waits for the first segment to be listed, without telling the run about the player. Doesn't
    /// look for the segment's own file, which may have been played and removed by then.
    async fn wait_for_output(&self) -> Result<(), DvRemuxError> {
        let first = self.dir().join("run.m3u8");
        let deadline = Instant::now() + self.config.segment_wait;
        while !first.exists() {
            self.check_alive()?;
            match self.process.state() {
                ProcessState::Failed(text) => return Err(DvRemuxError::Failed(text)),
                ProcessState::Stopped => return Err(DvRemuxError::Stopped),
                ProcessState::Finished if !first.exists() => {
                    return Err(DvRemuxError::NoSuchSegment(0));
                }
                _ => {}
            }
            if Instant::now() > deadline {
                return Err(DvRemuxError::TimedOut);
            }
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
        Ok(())
    }

    /// The init segment, once there's a segment for it to go with. Checks it really says Dolby Vision
    /// 8.1, because an FFmpeg that quietly leaves the box out still plays, in plain HDR10.
    pub async fn init_segment(&self) -> Result<PathBuf, DvRemuxError> {
        self.wait_for_output().await?;
        let path = self.dir().join("init.mp4");
        let bytes = tokio::fs::read(&path).await?;
        check_init(&bytes).map_err(DvRemuxError::WrongOutput)?;
        Ok(path)
    }

    /// The playlist as it stands, with the real duration of each segment made so far. It says
    /// `#EXT-X-ENDLIST` when the source has run out.
    pub async fn media_playlist(&self) -> Result<String, DvRemuxError> {
        self.wait_for_output().await?;
        Ok(tokio::fs::read_to_string(self.dir().join("run.m3u8")).await?)
    }

    /// Stops both FFmpegs and deletes the folder. Safe to call twice.
    pub async fn stop(&self) -> Result<(), DvRemuxError> {
        if self.stopped.swap(true, Ordering::Relaxed) {
            return Ok(());
        }
        self.process.stop().await;
        match tokio::fs::remove_dir_all(self.dir()).await {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.into()),
        }
    }
}

impl Drop for DvRemux {
    fn drop(&mut self) {
        if !self.stopped.load(Ordering::Relaxed) {
            let _ = std::fs::remove_dir_all(self.dir());
        }
    }
}

/// One attempt's feed: runs the first FFmpeg, passes its output through the rewriter to the second,
/// and cuts up what comes back. All on this one task, so dropping it stops everything, and that
/// includes killing the first FFmpeg.
async fn pump(
    ffmpeg: PathBuf,
    job: DvJob,
    start_ms: u64,
    stdin: ChildStdin,
    stdout: ChildStdout,
    shared: Arc<Shared>,
    alive: watch::Sender<()>,
) -> Result<(), FeedError> {
    let fed_to_the_end = AtomicBool::new(false);
    let reader_args = job.reader_args(start_ms);
    let feed = feed_writer(
        &ffmpeg,
        reader_args,
        job.options,
        stdin,
        || shared.far_enough_ahead(),
        &shared.stats,
        &alive,
        &fed_to_the_end,
    );
    let cut = cut_segments(stdout, &shared, &alive, &fed_to_the_end);
    tokio::try_join!(feed, cut)?;
    Ok(())
}

/// Runs the first FFmpeg and passes its output through the rewriter to the second. `hold` says to wait
/// for the player before reading more.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn feed_writer(
    ffmpeg: &Path,
    reader_args: Vec<OsString>,
    options: Options,
    mut stdin: ChildStdin,
    hold: impl Fn() -> bool,
    stats_out: &Mutex<Stats>,
    alive: &watch::Sender<()>,
    fed_to_the_end: &AtomicBool,
) -> Result<(), FeedError> {
    let mut reader = Command::new(ffmpeg)
        .args(reader_args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| FeedError::Crashed(format!("couldn't start {}: {e}", ffmpeg.display())))?;
    let Some(mut stdout) = reader.stdout.take() else {
        return Err(FeedError::Crashed("the first FFmpeg has no output".into()));
    };
    let stderr = reader.stderr.take();
    let stderr_task = tokio::spawn(async move {
        let mut text = String::new();
        if let Some(mut err) = stderr {
            let _ = err.read_to_string(&mut text).await;
        }
        text
    });
    let mut rewriter = StreamRewriter::new(options);
    let mut chunk = vec![0u8; CHUNK_BYTES];
    let mut out = Vec::with_capacity(CHUNK_BYTES);
    let refused = |e: ConvertError| FeedError::Refused(e.to_string());
    loop {
        while hold() {
            let _ = alive.send(());
            tokio::time::sleep(PARKED_POLL).await;
        }
        let read = stdout
            .read(&mut chunk)
            .await
            .map_err(|e| FeedError::Crashed(format!("reading the first FFmpeg: {e}")))?;
        if read == 0 {
            break;
        }
        out.clear();
        let pushed = rewriter.push(&chunk[..read], &mut out);
        if let Ok(mut stats) = stats_out.lock() {
            *stats = rewriter.stats();
        }
        pushed.map_err(refused)?;
        if stdin.write_all(&out).await.is_err() {
            return Err(FeedError::ReaderGone);
        }
        let _ = alive.send(());
    }
    let status = reader
        .wait()
        .await
        .map_err(|e| FeedError::Crashed(format!("waiting for the first FFmpeg: {e}")))?;
    if !status.success() {
        let said = stderr_task.await.unwrap_or_default();
        return Err(FeedError::Crashed(format!(
            "the first FFmpeg failed: {}",
            said.trim()
        )));
    }
    let stats = rewriter.finish().map_err(refused)?;
    if let Ok(mut shared_stats) = stats_out.lock() {
        *shared_stats = stats;
    }
    if stdin.shutdown().await.is_err() {
        return Err(FeedError::ReaderGone);
    }
    drop(stdin);
    fed_to_the_end.store(true, Ordering::SeqCst);
    Ok(())
}

async fn cut_segments(
    mut stdout: ChildStdout,
    shared: &Shared,
    alive: &watch::Sender<()>,
    fed_to_the_end: &AtomicBool,
) -> Result<(), FeedError> {
    let crashed = |e: std::io::Error| FeedError::Crashed(format!("writing a segment: {e}"));
    let mut segmenter = Segmenter::new(shared);
    let mut chunk = vec![0u8; CHUNK_BYTES];
    loop {
        let read = stdout
            .read(&mut chunk)
            .await
            .map_err(|e| FeedError::Crashed(format!("reading the second FFmpeg: {e}")))?;
        if read == 0 {
            break;
        }
        segmenter.push(&chunk[..read]).await?;
        let _ = alive.send(());
    }
    if !fed_to_the_end.load(Ordering::SeqCst) {
        // It stopped early, and its own exit says why.
        return Err(FeedError::ReaderGone);
    }
    segmenter.finish().await.map_err(|e| match e {
        SegmenterEnd::Io(e) => crashed(e),
        SegmenterEnd::Bad(text) => FeedError::Refused(text),
    })
}

enum SegmenterEnd {
    Io(std::io::Error),
    Bad(String),
}

/// Cuts a fragmented MP4 stream into HLS. A segment ends at the first fragment boundary at least
/// `segment_secs` after it began, and a fragment always starts on a keyframe. A file only gets its
/// final name when it's whole.
struct Segmenter<'a> {
    shared: &'a Shared,
    buf: Vec<u8>,
    init_bytes: Vec<u8>,
    init: Option<Init>,
    /// The segment being built.
    open: Vec<u8>,
    /// Earliest show time in the segment being built, and the latest frame's end.
    segment_start: Option<i64>,
    segment_end: i64,
    number: u32,
    pending_moof: Option<Vec<u8>>,
}

impl<'a> Segmenter<'a> {
    fn new(shared: &'a Shared) -> Segmenter<'a> {
        Segmenter {
            shared,
            buf: Vec::with_capacity(CHUNK_BYTES),
            init_bytes: vec![],
            init: None,
            open: vec![],
            segment_start: None,
            segment_end: 0,
            number: 0,
            pending_moof: None,
        }
    }

    async fn push(&mut self, input: &[u8]) -> Result<(), FeedError> {
        self.buf.extend_from_slice(input);
        while let Some((kind, whole)) = next_box(&mut self.buf)? {
            self.handle_box(&kind, whole).await?;
        }
        Ok(())
    }

    async fn handle_box(&mut self, kind: &[u8; 4], whole: Vec<u8>) -> Result<(), FeedError> {
        let crashed = |e: std::io::Error| FeedError::Crashed(format!("writing a segment: {e}"));
        match kind {
            b"moov" => {
                self.init_bytes.extend_from_slice(&whole);
                self.write_init().await?;
            }
            b"moof" => self.pending_moof = Some(whole),
            b"mdat" => {
                let Some(moof) = self.pending_moof.take() else {
                    return Err(FeedError::Refused(bad_output("media with no index")));
                };
                self.fragment(moof, whole).await.map_err(crashed)?;
            }
            // `ftyp` goes in the init segment. Anything before `moov` belongs with it, and after
            // that a stray box has no place.
            _ if self.init.is_none() => self.init_bytes.extend_from_slice(&whole),
            _ => {}
        }
        Ok(())
    }

    async fn write_init(&mut self) -> Result<(), FeedError> {
        check_init(&self.init_bytes)
            .map_err(|e| FeedError::Refused(format!("the output isn't Dolby Vision 8.1: {e}")))?;
        let init = Init::parse(&self.init_bytes).map_err(|e| FeedError::Refused(bad_output(&e)))?;
        self.init = Some(init);
        write_whole(&self.shared.dir, "init.mp4", &self.init_bytes)
            .await
            .map_err(|e| FeedError::Crashed(format!("writing a segment: {e}")))?;
        Ok(())
    }

    async fn fragment(&mut self, moof: Vec<u8>, mdat: Vec<u8>) -> std::io::Result<()> {
        let invalid = |e: String| std::io::Error::new(std::io::ErrorKind::InvalidData, e);
        let init = self
            .init
            .ok_or_else(|| invalid("a fragment came before the init segment".into()))?;
        // The moof's own head is 8 bytes, as FFmpeg writes it.
        let frames = moof_frames(&init, &moof[8..]).map_err(invalid)?;
        let start = frames.iter().map(|f| f.pts).min();
        if let (Some(segment_start), Some(start)) = (self.segment_start, start)
            && init.seconds(start - segment_start) >= f64::from(self.shared.segment_secs)
            && !self.open.is_empty()
        {
            self.close(init.seconds(start - segment_start)).await?;
        }
        if self.segment_start.is_none() {
            self.segment_start = start;
        }
        self.segment_end = frames
            .iter()
            .map(|f| f.pts + f.duration)
            .max()
            .unwrap_or(self.segment_end)
            .max(self.segment_end);
        self.open.extend_from_slice(&moof);
        self.open.extend_from_slice(&mdat);
        Ok(())
    }

    async fn close(&mut self, seconds: f64) -> std::io::Result<()> {
        let name = format!("seg{:05}.m4s", self.number);
        write_whole(&self.shared.dir, &name, &self.open).await?;
        self.open.clear();
        self.segment_start = None;
        let n = self.number as usize;
        self.number += 1;
        let list = match self.shared.made.lock() {
            Ok(mut made) if made.len() == n => {
                made.push(seconds);
                Some(playlist_text(&made, self.shared.segment_secs, false))
            }
            _ => None,
        };
        if let Some(list) = list {
            write_whole(&self.shared.dir, "run.m3u8", list.as_bytes()).await?;
        }
        Ok(())
    }

    async fn finish(mut self) -> Result<(), SegmenterEnd> {
        if !self.buf.is_empty() || self.pending_moof.is_some() {
            return Err(SegmenterEnd::Bad(bad_output(
                "it ended partway through a box",
            )));
        }
        let Some(init) = self.init else {
            return Err(SegmenterEnd::Bad(bad_output("it has no init segment")));
        };
        if let Some(start) = self.segment_start {
            let seconds = init.seconds(self.segment_end - start);
            self.close(seconds).await.map_err(SegmenterEnd::Io)?;
        }
        let list = self
            .shared
            .made
            .lock()
            .map(|made| playlist_text(&made, self.shared.segment_secs, true))
            .map_err(|_| SegmenterEnd::Bad("the playlist's lock broke".into()))?;
        write_whole(&self.shared.dir, "run.m3u8", list.as_bytes())
            .await
            .map_err(SegmenterEnd::Io)
    }
}

/// A box's type, and its bytes, head included.
pub(crate) type WholeBox = ([u8; 4], Vec<u8>);

/// Takes one whole box off the front of what's arrived, if there is one yet.
pub(crate) fn next_box(buf: &mut Vec<u8>) -> Result<Option<WholeBox>, FeedError> {
    let (kind, total) = {
        let Some(head) = read_box_head(buf).map_err(|e| FeedError::Refused(bad_output(&e)))? else {
            return Ok(None);
        };
        if head.total > MAX_BOX_BYTES {
            return Err(FeedError::Refused(bad_output("a box is too long to hold")));
        }
        (
            [head.kind[0], head.kind[1], head.kind[2], head.kind[3]],
            head.total,
        )
    };
    if buf.len() < total {
        return Ok(None);
    }
    Ok(Some((kind, buf.drain(..total).collect())))
}

pub(crate) fn bad_output(why: &str) -> String {
    format!("the second FFmpeg's output can't be read: {why}")
}

/// Writes a file under a temporary name and renames it, so its real name means it's whole.
pub(crate) async fn write_whole(dir: &Path, name: &str, bytes: &[u8]) -> std::io::Result<()> {
    let part = dir.join(format!("{name}.part"));
    tokio::fs::write(&part, bytes).await?;
    tokio::fs::rename(&part, dir.join(name)).await
}

/// An HLS event playlist. The target duration can't change once a playlist is out, and a segment
/// runs on to the next keyframe. So it's generous, and rises if a film's keyframes are rarer still.
fn playlist_text(made: &[f64], segment_secs: u32, ended: bool) -> String {
    let longest = made.iter().copied().fold(0.0, f64::max).ceil() as u32;
    let target = longest.max(segment_secs + 6);
    let mut out = format!(
        "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:{target}\n#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-PLAYLIST-TYPE:EVENT\n#EXT-X-INDEPENDENT-SEGMENTS\n#EXT-X-MAP:URI=\"init.mp4\"\n"
    );
    for (n, seconds) in made.iter().enumerate() {
        out.push_str(&format!("#EXTINF:{seconds:.3},\nseg{n:05}.m4s\n"));
    }
    if ended {
        out.push_str("#EXT-X-ENDLIST\n");
    }
    out
}

/// Checks an init segment's video sample entry holds a `dvvC` box saying profile 8, compatibility 1,
/// with no enhancement layer. The text says what's wrong.
pub fn check_init(init: &[u8]) -> Result<DoviConfig, String> {
    if init.windows(4).any(|w| w == b"dvcC") {
        return Err("the init segment still has a dvcC box, for a profile 7 stream".into());
    }
    let at = init
        .windows(4)
        .position(|w| w == b"dvvC")
        .ok_or("the init segment has no dvvC box")?;
    let config = DoviConfig::parse(&init[at + 4..]).map_err(|e| e.to_string())?;
    if config.profile != 8 {
        return Err(format!("the dvvC box says profile {}", config.profile));
    }
    if config.compatibility != 1 {
        return Err(format!(
            "the dvvC box says compatibility {}",
            config.compatibility
        ));
    }
    if config.el_present || !config.bl_present || !config.rpu_present {
        return Err(format!("the dvvC box says {config:?}"));
    }
    Ok(config)
}

/// Runs a synthetic clip through the whole path with this FFmpeg, and looks at what came out. The
/// rewriter's in this binary, so the question is whether this FFmpeg can do its two jobs.
pub async fn self_test(
    tools: &FfmpegTools,
    build: &BuildInfo,
    work_dir: &Path,
) -> Result<(), String> {
    for muxer in ["matroska", "hls", "mp4"] {
        if !build.muxers.contains(muxer) {
            return Err(format!("this FFmpeg has no {muxer} writer"));
        }
    }
    let dir = work_dir.join("dv-selftest");
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|e| e.to_string())?;
    let result = tokio::time::timeout(SELF_TEST_LIMIT, self_test_in(tools, &dir)).await;
    let _ = tokio::fs::remove_dir_all(&dir).await;
    result.map_err(|_| "it took too long".to_owned())?
}

async fn self_test_in(tools: &FfmpegTools, dir: &Path) -> Result<(), String> {
    let source = dir.join("p7.mkv");
    let clip =
        mp_dovi::synth::p7_clip(mp_dovi::synth::Layer::Fel, &[]).map_err(|e| e.to_string())?;
    tokio::fs::write(&source, clip)
        .await
        .map_err(|e| e.to_string())?;
    let job = DvJob {
        source,
        video_stream: 0,
        audio: AudioStep::None,
        options: Options::default(),
    };
    let config = DvRemuxConfig {
        segment_secs: 2,
        ahead_segments: 1000,
        ..DvRemuxConfig::default()
    };
    let run = DvRemux::start(tools.clone(), job, dir, config, 0)
        .await
        .map_err(|e| e.to_string())?;
    let result = async {
        match run.wait().await {
            ProcessState::Finished => {}
            ProcessState::Failed(text) => return Err(text),
            other => return Err(format!("it ended as {other:?}")),
        }
        run.init_segment().await.map_err(|e| e.to_string())?;
        let playlist = run.media_playlist().await.map_err(|e| e.to_string())?;
        let total: f64 = playlist
            .lines()
            .filter_map(|l| l.strip_prefix("#EXTINF:"))
            .filter_map(|l| l.trim_end_matches(',').parse::<f64>().ok())
            .sum();
        let segments = playlist.matches("#EXTINF:").count();
        // A pipe that lost the times gives one segment with no real length. That's the failure here.
        if segments < 2 || !(8.0..10.0).contains(&total) {
            return Err(format!("{segments} segments totalling {total:.2} s"));
        }
        if run.stats().frames == 0 {
            return Err("no frames converted".to_owned());
        }
        Ok(())
    }
    .await;
    let _ = run.stop().await;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encoders::SelfTest;
    use crate::ffmpeg::{BuildInfo, Licence};
    use core_decision::{ExpectedOutput, Picture};
    use core_mediainfo::{
        AudioCodec, ColourTags, DolbyVision, Hdr, Transfer, VideoCodec, VideoTrack,
    };
    use std::collections::BTreeSet;

    fn report(dv_rewrite: Result<(), String>) -> SelfTest {
        SelfTest {
            build: BuildInfo {
                version: "9.0.2".into(),
                licence: Licence::Lgpl,
                configuration: String::new(),
                encoders: BTreeSet::new(),
                filters: BTreeSet::new(),
                muxers: BTreeSet::new(),
            },
            encoders: vec![],
            tone_map: Ok(()),
            audio: vec![AudioCodec::Aac],
            can_package: true,
            plain_remux: Ok(()),
            dv_rewrite,
            matroska_stream: Ok(()),
            plain_matroska: Ok(()),
        }
    }

    fn media(profile: u8) -> MediaInfo {
        MediaInfo {
            container: Container::Matroska,
            duration_ms: Some(60_000),
            bit_rate_kbps: None,
            video: vec![VideoTrack {
                index: 0,
                codec: VideoCodec::Hevc,
                profile: None,
                level: None,
                width: 3840,
                height: 2160,
                bit_depth: 10,
                frame_rate: None,
                bit_rate_kbps: None,
                hdr: Hdr {
                    transfer: Transfer::Pq,
                    hdr10plus: Some(false),
                    dolby_vision: Some(DolbyVision::from_config(profile, 6, 1, true, true)),
                },
                colour: ColourTags::default(),
            }],
            audio: vec![core_mediainfo::AudioTrack {
                index: 2,
                codec: AudioCodec::TrueHd,
                profile: None,
                channels: 8,
                sample_rate_hz: Some(48_000),
                bit_rate_kbps: None,
                atmos: true,
                dts_x: false,
                language: None,
                default: true,
                commentary: false,
            }],
            subtitles: vec![],
        }
    }

    fn plan() -> PlaybackPlan {
        PlaybackPlan {
            status: PlanStatus::Ready,
            engine: Some("e".into()),
            version: Some("main".into()),
            delivery: Delivery::DirectStream {
                container: Container::FragmentedMp4Hls,
            },
            video: VideoAction::DvRewrite {
                to: DvProfileCap::P8_1,
            },
            audio: AudioAction::Transcode {
                track: 2,
                codec: AudioCodec::Aac,
                channels: 2,
            },
            subtitles: SubAction::Off,
            subtitle_error: None,
            display_request: None,
            expected: ExpectedOutput {
                picture: Picture::DolbyVision,
                atmos: false,
                channels: 2,
            },
            ladder_step: 4,
            reasons: vec![],
            alternatives: vec![],
            decision_rules_version: 1,
        }
    }

    fn from(p: &PlaybackPlan, m: &MediaInfo, r: &SelfTest) -> Result<DvJob, PlanError> {
        DvJob::from_plan(p, m, r, Path::new("/m.mkv"))
    }

    #[test]
    fn a_rewrite_plan_becomes_a_job() {
        let j = from(&plan(), &media(7), &report(Ok(()))).unwrap();
        assert_eq!(
            j.audio,
            AudioStep::Encode {
                stream: 2,
                codec: AudioCodec::Aac,
                channels: 2
            }
        );
        assert_eq!(j.video_stream, 0);
    }

    #[test]
    fn a_plan_that_doesnt_fit_is_refused_with_a_route_where_there_is_one() {
        let broken = from(&plan(), &media(7), &report(Err("no dvvC".into()))).unwrap_err();
        assert_eq!(broken.failed_route(), Some(FailedRoute::DvRewrite));
        let ok = report(Ok(()));
        assert!(matches!(
            from(&plan(), &media(8), &ok),
            Err(PlanError::BadMedia(_))
        ));
        let mut p = plan();
        p.delivery = Delivery::DirectStream {
            container: Container::Matroska,
        };
        assert!(matches!(
            from(&p, &media(7), &ok),
            Err(PlanError::Container(Container::Matroska))
        ));
        let mut p = plan();
        p.video = VideoAction::Copy;
        assert!(matches!(
            from(&p, &media(7), &ok),
            Err(PlanError::NotBuilt(_))
        ));
        let mut p = plan();
        p.status = PlanStatus::Unplayable;
        assert!(matches!(
            from(&p, &media(7), &ok),
            Err(PlanError::Unplayable)
        ));
    }

    #[test]
    fn abilities_say_what_the_self_test_found() {
        assert!(report(Ok(())).abilities().dv_rewrite);
        assert!(!report(Err("no".into())).abilities().dv_rewrite);
        let mut no_packaging = report(Ok(()));
        no_packaging.can_package = false;
        assert!(!no_packaging.abilities().dv_rewrite);
        // The Matroska streams have their own self-tests, and only those decide. Either one passing is
        // enough to claim the route, because each refuses a plan its own test didn't pass.
        assert!(report(Ok(())).abilities().matroska_stream);
        let mut no_stream = report(Ok(()));
        no_stream.matroska_stream = Err("no".into());
        assert!(no_stream.abilities().matroska_stream);
        no_stream.plain_matroska = Err("no".into());
        let abilities = no_stream.abilities();
        assert!(!abilities.matroska_stream);
        assert!(abilities.dv_rewrite);
        let mut plain_only = report(Ok(()));
        plain_only.plain_matroska = Err("no".into());
        assert!(plain_only.abilities().matroska_stream);
    }

    fn line(args: Vec<OsString>) -> String {
        args.iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Both commands, pinned. Timing traps live in these words.
    #[test]
    fn golden_arguments_for_a_seek_with_sound() {
        let job = DvJob {
            source: "/media/film.mkv".into(),
            video_stream: 0,
            audio: AudioStep::Copy { stream: 1 },
            options: Options::default(),
        };
        assert_eq!(
            line(job.reader_args(12_500)),
            "-hide_banner -nostdin -v error -protocol_whitelist file,pipe -copyts -ss 12.500 -i /media/film.mkv -map 0:0 -map 0:1 -c copy -map_metadata -1 -map_chapters -1 -avoid_negative_ts disabled -write_crc32 0 -strict unofficial -f matroska pipe:1"
        );
        assert_eq!(
            line(job.writer_args()),
            "-hide_banner -nostdin -v error -protocol_whitelist file,pipe -copyts -f matroska -i pipe:0 -map 0:v:0 -c:v copy -tag:v hvc1 -strict unofficial -avoid_negative_ts disabled -map 0:a:0 -c:a copy -movflags +frag_keyframe+delay_moov+default_base_moof+negative_cts_offsets+frag_discont -f mp4 pipe:1"
        );
    }

    #[test]
    fn the_playlist_keeps_real_lengths_and_only_ends_when_told() {
        let text = playlist_text(&[4.004, 2.5], 4, false);
        assert!(text.contains("#EXTINF:4.004,\nseg00000.m4s\n#EXTINF:2.500,\nseg00001.m4s\n"));
        assert!(text.contains("#EXT-X-TARGETDURATION:10\n"));
        assert!(!text.contains("ENDLIST"));
        assert!(playlist_text(&[4.004], 4, true).ends_with("#EXT-X-ENDLIST\n"));
        assert!(playlist_text(&[14.2], 4, false).contains("#EXT-X-TARGETDURATION:15\n"));
    }

    #[test]
    fn check_init_refuses_anything_but_8_1() {
        assert!(check_init(b"nothing here").unwrap_err().contains("no dvvC"));
        assert!(
            check_init(b"xxxxdvcCxxxxxxxx")
                .unwrap_err()
                .contains("dvcC")
        );
        let mut good = b"xxxxdvvC".to_vec();
        good.extend(DoviConfig::converted_record(&DoviConfig::profile7_record(6)).unwrap());
        assert_eq!(check_init(&good).unwrap().profile, 8);
        let mut still_7 = b"xxxxdvvC".to_vec();
        still_7.extend(DoviConfig::profile7_record(6));
        assert!(check_init(&still_7).unwrap_err().contains("profile 7"));
    }
}
