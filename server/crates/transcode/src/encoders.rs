//! Hardware detection and the per-encoder self-test (SRV-071).
//!
//! An encoder being compiled in says nothing about whether it works here. So each one does a real
//! two-second encode, and the result is decoded again and compared with what went in. A driver that
//! fails, hangs or writes garbage gets flagged with a fix, not assumed. [`SelfTest::abilities`]
//! reports only what passed.
//!
//! This runs when asked. Plan 01 also wants it re-run when a driver changes, which isn't built.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use core_decision::ServerAbilities;
use core_mediainfo::{AudioCodec, VideoCodec};
use serde::Serialize;

use crate::colour::{self, LUMA_709, LUMA_2020};
use crate::ffmpeg::{BuildInfo, FfmpegError, FfmpegTools, capture_for};
use crate::pipeline::{sdr_filter, tail_filters};
use crate::tonemap::{CubeSource, ensure_cube};

/// How long the test clip is, in seconds, at 24 frames a second.
const TEST_SECS: u32 = 2;
/// An encoder that takes longer than this for the test is as good as broken.
const TEST_LIMIT: Duration = Duration::from_secs(20);
/// Below this the output isn't the picture that went in. testsrc2 at 3 Mbit/s scores far above it.
const MIN_PSNR_DB: f64 = 24.0;
/// A software encoder must beat this at 720p in the test to be offered: twice real time at 24
/// frames a second. A rough gate on an easy picture, not a promise for a real film.
const SOFTWARE_MIN_FPS: f64 = 48.0;

/// Who does the encoding.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
pub enum Backend {
    /// Apple's hardware encoders. Tested on one Mac.
    VideoToolbox,
    /// Linux VA-API. Never run.
    Vaapi,
    /// Intel Quick Sync. Never run.
    QuickSync,
    /// NVIDIA. Never run.
    Nvenc,
    /// AMD. Never run.
    Amf,
    /// Rockchip. Never run.
    Rkmpp,
    /// The CPU.
    Software,
}

/// An encoder this server knows how to drive.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
pub struct EncoderInfo {
    /// FFmpeg's name for it.
    pub name: &'static str,
    /// What it writes.
    pub codec: VideoCodec,
    /// Who does the work.
    pub backend: Backend,
}

const fn enc(name: &'static str, codec: VideoCodec, backend: Backend) -> EncoderInfo {
    EncoderInfo {
        name,
        codec,
        backend,
    }
}

/// Hardware first, because [`SelfTest::choose`] takes the first that works. So `libopenh264`, the
/// software fallback in our own build, runs only when no hardware encoder passes. `libx264` and `libx265`
/// only ever appear in an owner-supplied build. We don't ship them.
pub const CANDIDATES: [EncoderInfo; 18] = [
    enc("hevc_videotoolbox", VideoCodec::Hevc, Backend::VideoToolbox),
    enc("h264_videotoolbox", VideoCodec::H264, Backend::VideoToolbox),
    enc("hevc_qsv", VideoCodec::Hevc, Backend::QuickSync),
    enc("h264_qsv", VideoCodec::H264, Backend::QuickSync),
    enc("hevc_nvenc", VideoCodec::Hevc, Backend::Nvenc),
    enc("h264_nvenc", VideoCodec::H264, Backend::Nvenc),
    enc("hevc_vaapi", VideoCodec::Hevc, Backend::Vaapi),
    enc("h264_vaapi", VideoCodec::H264, Backend::Vaapi),
    enc("hevc_amf", VideoCodec::Hevc, Backend::Amf),
    enc("h264_amf", VideoCodec::H264, Backend::Amf),
    enc("hevc_rkmpp", VideoCodec::Hevc, Backend::Rkmpp),
    enc("h264_rkmpp", VideoCodec::H264, Backend::Rkmpp),
    enc("libopenh264", VideoCodec::H264, Backend::Software),
    enc("libx264", VideoCodec::H264, Backend::Software),
    enc("libkvazaar", VideoCodec::Hevc, Backend::Software),
    enc("libx265", VideoCodec::Hevc, Backend::Software),
    enc("libsvtav1", VideoCodec::Av1, Backend::Software),
    enc("libvpx-vp9", VideoCodec::Vp9, Backend::Software),
];

/// The render node VA-API and Quick Sync use.
pub const DRM_RENDER_NODE: &str = "/dev/dri/renderD128";

impl EncoderInfo {
    /// Options that go before the input, to open the device.
    pub fn device_args(self) -> Vec<String> {
        match self.backend {
            Backend::Vaapi => vec!["-vaapi_device".into(), DRM_RENDER_NODE.into()],
            Backend::QuickSync => vec![
                "-init_hw_device".into(),
                "qsv=hw".into(),
                "-filter_hw_device".into(),
                "hw".into(),
            ],
            _ => vec![],
        }
    }

    /// The pixel format it wants from the CPU side.
    pub fn input_format(self, ten_bit: bool) -> &'static str {
        match (self.backend, ten_bit) {
            (Backend::Software, false) => "yuv420p",
            (Backend::Software, true) => "yuv420p10le",
            (_, false) => "nv12",
            (_, true) => "p010le",
        }
    }

    /// Options that pick and set the encoder. All of them hold a target bitrate.
    pub fn encode_args(self, bitrate_kbps: u32, ten_bit: bool) -> Vec<String> {
        let rate = format!("{bitrate_kbps}k");
        let mut a = vec![
            "-c:v".to_owned(),
            self.name.to_owned(),
            "-b:v".to_owned(),
            rate.clone(),
        ];
        let more: &[&str] = match self.name {
            // No B-frames: every segment then starts and ends on exact frame times.
            "hevc_videotoolbox" | "h264_videotoolbox" => &["-bf", "0"],
            "hevc_nvenc" | "h264_nvenc" => &["-preset", "p4", "-forced-idr", "1", "-bf", "0"],
            "hevc_qsv" | "h264_qsv" => &["-forced_idr", "1", "-bf", "0"],
            "hevc_vaapi" | "h264_vaapi" | "hevc_amf" | "h264_amf" => &["-bf", "0"],
            "libopenh264" => &["-threads", "4"],
            "libkvazaar" => &["-kvazaar-params", "preset=ultrafast"],
            "libx264" => &["-preset", "veryfast", "-bf", "0"],
            "libx265" => &["-preset", "veryfast", "-bf", "0"],
            "libsvtav1" => &["-preset", "10"],
            "libvpx-vp9" => &["-deadline", "realtime", "-cpu-used", "8", "-row-mt", "1"],
            _ => &[],
        };
        a.extend(more.iter().map(|s| (*s).to_owned()));
        if ten_bit {
            let profile = match self.backend {
                Backend::Software => None,
                _ => Some("main10"),
            };
            if let Some(p) = profile {
                a.push("-profile:v".to_owned());
                a.push(p.to_owned());
            }
        }
        if self.codec == VideoCodec::Hevc {
            a.push("-tag:v".to_owned());
            a.push("hvc1".to_owned());
        }
        a
    }

    fn fix(self) -> &'static str {
        match self.backend {
            Backend::VideoToolbox => {
                "macOS refused the hardware encoder. Restart the Mac, and check the server isn't running inside a sandbox."
            }
            Backend::Vaapi | Backend::QuickSync => {
                "Check the graphics driver is installed and that the server's user can open /dev/dri/renderD128 (usually the render group)."
            }
            Backend::Nvenc => {
                "Update the NVIDIA driver, and in a container pass the GPU through. Check nvidia-smi works for the server's user."
            }
            Backend::Amf => "Update the AMD driver.",
            Backend::Rkmpp => {
                "Check the Rockchip MPP driver is installed and /dev/mpp_service can be opened."
            }
            Backend::Software => {
                "This FFmpeg's copy of the encoder is broken. Replace the FFmpeg file."
            }
        }
    }

    fn device_present(self) -> bool {
        let exists = |p: &str| Path::new(p).exists();
        match self.backend {
            Backend::Software => true,
            Backend::VideoToolbox => cfg!(target_os = "macos"),
            Backend::Vaapi | Backend::QuickSync => exists(DRM_RENDER_NODE),
            Backend::Nvenc => cfg!(target_os = "windows") || exists("/dev/nvidia0"),
            Backend::Amf => cfg!(target_os = "windows"),
            Backend::Rkmpp => exists("/dev/mpp_service"),
        }
    }
}

/// What the test found for one encoder.
#[derive(Clone, PartialEq, Debug, Serialize)]
pub enum EncoderStatus {
    /// Passed: it wrote the picture that went in.
    Working {
        /// Frames a second in the test, including starting up. A 720p test pattern, so it's a
        /// rough sign only.
        fps: f64,
        /// How close the result was to what went in.
        psnr_db: f64,
    },
    /// The hardware or driver should be there and the encode failed. Show this to the admin.
    Broken {
        /// What happened.
        reason: String,
        /// What they can do about it.
        fix: String,
    },
    /// The build has it, and this machine doesn't have the device. Not a fault.
    NoDevice,
    /// This FFmpeg wasn't built with it.
    NotInBuild,
}

/// One encoder's line in the report.
#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct EncoderResult {
    /// Which encoder.
    pub info: EncoderInfo,
    /// What the test found.
    pub status: EncoderStatus,
    /// Passed a second encode at 10 bits. HDR can't be kept without this.
    pub ten_bit: bool,
}

impl EncoderResult {
    /// It passed.
    pub fn works(&self) -> bool {
        matches!(self.status, EncoderStatus::Working { .. })
    }

    /// Worth offering: it passed, and if it's software, it was fast enough on the test picture. AV1
    /// and VP9 are reported but not offered, because the speed measured doesn't justify them yet.
    pub fn offered(&self) -> bool {
        let EncoderStatus::Working { fps, .. } = self.status else {
            return false;
        };
        matches!(self.info.codec, VideoCodec::H264 | VideoCodec::Hevc)
            && (self.info.backend != Backend::Software || fps >= SOFTWARE_MIN_FPS)
    }
}

/// The whole report.
#[derive(Clone, Debug, Serialize)]
pub struct SelfTest {
    /// What the build says about itself.
    pub build: BuildInfo,
    /// One line per known encoder.
    pub encoders: Vec<EncoderResult>,
    /// The tone-map filters ran and gave the right pixels. `Err` says what went wrong.
    pub tone_map: Result<(), String>,
    /// Audio encoders that ran.
    pub audio: Vec<AudioCodec>,
    /// HLS and MP4 muxers are in the build.
    pub can_package: bool,
    /// A synthetic HEVC clip with B-frames really came out as HLS with the picture untouched: every frame
    /// at its own time, from Matroska and from MP4, and the same bytes from a run that started in the
    /// middle. `Err` says what went wrong.
    pub plain_remux: Result<(), String>,
    /// A synthetic Dolby Vision profile 7 clip really came out as 8.1 HLS. `Err` says what went wrong.
    pub dv_rewrite: Result<(), String>,
    /// A synthetic Dolby Vision profile 7 clip with TrueHD really came out as a Matroska stream, and read
    /// back right. `Err` says what went wrong.
    pub matroska_stream: Result<(), String>,
    /// A synthetic HDR10 clip with a profile 8 record and TrueHD really came out as a Matroska stream with
    /// nothing changed: every frame and sound packet, the colour tags, the static metadata and the record.
    /// `Err` says what went wrong.
    pub plain_matroska: Result<(), String>,
}

impl SelfTest {
    /// Runs every test. `work_dir` holds small temporary files and the cube, and is left in place.
    pub async fn run(tools: &FfmpegTools, work_dir: &Path) -> Result<SelfTest, FfmpegError> {
        SelfTest::run_with(tools, work_dir, false).await
    }

    /// As [`SelfTest::run`]. With `assume_devices` it tries every encoder in the build even when
    /// the device looks missing, which is how a test shows a broken driver being flagged.
    pub async fn run_with(
        tools: &FfmpegTools,
        work_dir: &Path,
        assume_devices: bool,
    ) -> Result<SelfTest, FfmpegError> {
        let build = tools.identify().await?;
        tokio::fs::create_dir_all(work_dir)
            .await
            .map_err(|source| FfmpegError::Start {
                path: work_dir.to_owned(),
                source,
            })?;
        let mut encoders = Vec::new();
        for info in CANDIDATES {
            let result = if !build.encoders.contains(info.name) {
                EncoderResult {
                    info,
                    status: EncoderStatus::NotInBuild,
                    ten_bit: false,
                }
            } else if !assume_devices && !info.device_present() {
                EncoderResult {
                    info,
                    status: EncoderStatus::NoDevice,
                    ten_bit: false,
                }
            } else {
                test_encoder(tools, work_dir, info).await
            };
            if let EncoderStatus::Broken { reason, .. } = &result.status {
                tracing::warn!(encoder = info.name, %reason, "encoder failed its self-test");
            }
            encoders.push(result);
        }
        let tone_map = test_tone_map(tools, &build, work_dir).await;
        let mut audio = Vec::new();
        for (name, codec) in [
            ("eac3", AudioCodec::Eac3),
            ("aac", AudioCodec::Aac),
            ("libopus", AudioCodec::Opus),
            ("ac3", AudioCodec::Ac3),
        ] {
            if build.encoders.contains(name) && test_audio(tools, name).await {
                audio.push(codec);
            }
        }
        let can_package = build.muxers.contains("hls") && build.muxers.contains("mp4");
        let plain_remux = crate::plain_remux::self_test(tools, &build, work_dir).await;
        if let Err(reason) = &plain_remux {
            tracing::warn!(%reason, "the plain remux failed its self-test");
        }
        let dv_rewrite = crate::dv_remux::self_test(tools, &build, work_dir).await;
        if let Err(reason) = &dv_rewrite {
            tracing::warn!(%reason, "the Dolby Vision conversion failed its self-test");
        }
        let matroska_stream = crate::dv_matroska::self_test(tools, &build, work_dir).await;
        if let Err(reason) = &matroska_stream {
            tracing::warn!(%reason, "the Matroska stream failed its self-test");
        }
        let plain_matroska = crate::plain_matroska::self_test(tools, &build, work_dir).await;
        if let Err(reason) = &plain_matroska {
            tracing::warn!(%reason, "the plain Matroska stream failed its self-test");
        }
        Ok(SelfTest {
            build,
            encoders,
            tone_map,
            audio,
            can_package,
            plain_remux,
            dv_rewrite,
            matroska_stream,
            plain_matroska,
        })
    }

    /// The encoder to use for this job: first that passed, so hardware first, or `None`.
    pub fn choose(&self, codec: VideoCodec, bit_depth: u8) -> Option<&EncoderResult> {
        self.encoders
            .iter()
            .find(|e| e.info.codec == codec && e.offered() && (bit_depth <= 8 || e.ten_bit))
    }

    /// What this server can truly do, for the decision engine. Only what passed.
    ///
    /// `ServerAbilities` has no separate tone-map field: its `video_encoders` means "tone mapping
    /// and re-encoding". So if the tone-map test failed this offers no encoders, which is the safe
    /// reading. And it can't say which encoders do 10 bits, so `choose` can refuse a plan: then
    /// report `FailedRoute::VideoEncode` and ask again. See the spike's report.
    pub fn abilities(&self) -> ServerAbilities {
        let video_encoders = if self.tone_map.is_ok() && self.can_package {
            [VideoCodec::Hevc, VideoCodec::H264]
                .into_iter()
                .filter(|c| self.choose(*c, 8).is_some())
                .collect()
        } else {
            vec![]
        };
        ServerAbilities {
            // A remux of any kind, Dolby Vision's included, only after a plain one really worked.
            remux: self.can_package && self.plain_remux.is_ok(),
            dv_rewrite: self.can_package && self.dv_rewrite.is_ok(),
            // One claim for both Matroska routes: see `crate::plain_matroska` for why that's safe. Each
            // route refuses a plan, with its route, if its own self-test didn't pass.
            matroska_stream: self.matroska_stream.is_ok() || self.plain_matroska.is_ok(),
            video_encoders,
            audio_encoders: self.audio.clone(),
            p5_reshape: false,
            hlg_to_pq: false,
        }
    }
}

async fn test_encoder(tools: &FfmpegTools, dir: &Path, info: EncoderInfo) -> EncoderResult {
    let broken = |reason: String| EncoderResult {
        info,
        status: EncoderStatus::Broken {
            reason,
            fix: info.fix().to_owned(),
        },
        ten_bit: false,
    };
    let (fps, psnr_db) = match encode_and_verify(tools, dir, info, false).await {
        Ok(v) => v,
        Err(reason) => return broken(reason),
    };
    // Only HEVC is ever kept at 10 bits. A failure here costs HDR and doesn't break 8-bit.
    let ten_bit =
        info.codec == VideoCodec::Hevc && encode_and_verify(tools, dir, info, true).await.is_ok();
    EncoderResult {
        info,
        status: EncoderStatus::Working { fps, psnr_db },
        ten_bit,
    }
}

fn test_source(format: &str, upload: &str) -> String {
    format!(
        "testsrc2=s=1280x720:r=24:d={TEST_SECS},format={format}{}{upload}[v]",
        if upload.is_empty() { "" } else { "," }
    )
}

async fn encode_and_verify(
    tools: &FfmpegTools,
    dir: &Path,
    info: EncoderInfo,
    ten_bit: bool,
) -> Result<(f64, f64), String> {
    let out = dir.join(format!(
        "selftest-{}-{}.mkv",
        info.name,
        if ten_bit { 10 } else { 8 }
    ));
    let mut args: Vec<String> = vec![
        "-hide_banner".into(),
        "-nostdin".into(),
        "-v".into(),
        "error".into(),
        "-y".into(),
    ];
    args.extend(info.device_args());
    let tail = tail_filters(info, ten_bit);
    let (format, upload) = tail.split_once(',').unwrap_or((tail.as_str(), ""));
    let format = format.strip_prefix("format=").unwrap_or(format);
    args.extend([
        "-filter_complex".into(),
        test_source(format, upload),
        "-map".into(),
        "[v]".into(),
    ]);
    args.extend(info.encode_args(3000, ten_bit));
    args.extend(["-f".into(), "matroska".into(), path_arg(&out)]);
    let started = Instant::now();
    let ran = capture_for(&tools.ffmpeg, &args, TEST_LIMIT)
        .await
        .map_err(|e| e.to_string())?;
    let elapsed = started.elapsed().as_secs_f64();
    if !ran.success {
        let _ = tokio::fs::remove_file(&out).await;
        return Err(first_useful_line(&ran.stderr));
    }
    let verified = verify_output(tools, &out, ten_bit).await;
    let _ = tokio::fs::remove_file(&out).await;
    let psnr = verified?;
    let frames = f64::from(TEST_SECS * 24);
    Ok(((frames / elapsed * 10.0).round() / 10.0, psnr))
}

async fn verify_output(tools: &FfmpegTools, out: &Path, ten_bit: bool) -> Result<f64, String> {
    let probe = capture_for(
        &tools.ffprobe,
        [
            "-v",
            "error",
            "-count_frames",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=nb_read_frames,pix_fmt",
            "-of",
            "json",
            &path_arg(out),
        ],
        TEST_LIMIT,
    )
    .await
    .map_err(|e| e.to_string())?;
    let json: serde_json::Value =
        serde_json::from_str(&probe.stdout).map_err(|e| format!("unreadable output: {e}"))?;
    let stream = &json["streams"][0];
    let frames: u32 = stream["nb_read_frames"]
        .as_str()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    if frames + 2 < TEST_SECS * 24 {
        return Err(format!("wrote only {frames} of {} frames", TEST_SECS * 24));
    }
    if ten_bit && !stream["pix_fmt"].as_str().unwrap_or("").contains("10") {
        return Err("asked for 10 bits and got fewer".to_owned());
    }
    let compare = capture_for(
        &tools.ffmpeg,
        [
            "-hide_banner",
            "-nostdin",
            "-i",
            &path_arg(out),
            "-filter_complex",
            &format!("testsrc2=s=1280x720:r=24:d={TEST_SECS},format=yuv420p[r];[0:v]format=yuv420p[d];[d][r]psnr"),
            "-f",
            "null",
            "-",
        ],
        TEST_LIMIT,
    )
    .await
    .map_err(|e| e.to_string())?;
    let psnr = parse_psnr(&compare.stderr).ok_or("couldn't compare the output with the input")?;
    if psnr < MIN_PSNR_DB {
        return Err(format!(
            "wrote a damaged picture: {psnr:.1} dB against what went in"
        ));
    }
    Ok(psnr)
}

/// Pulls `average:NN` out of the `psnr` filter's last line.
fn parse_psnr(stderr: &str) -> Option<f64> {
    let value = stderr
        .lines()
        .rev()
        .find_map(|l| l.split("average:").nth(1))?
        .split_whitespace()
        .next()?;
    if value == "inf" {
        return Some(100.0);
    }
    value.parse().ok()
}

async fn test_audio(tools: &FfmpegTools, name: &str) -> bool {
    capture_for(
        &tools.ffmpeg,
        [
            "-hide_banner",
            "-nostdin",
            "-v",
            "error",
            "-filter_complex",
            "sine=frequency=440:duration=0.2,aformat=channel_layouts=stereo[a]",
            "-map",
            "[a]",
            "-c:a",
            name,
            "-f",
            "null",
            "-",
        ],
        TEST_LIMIT,
    )
    .await
    .is_ok_and(|r| r.success)
}

/// Pushes known greys through the real filter chain and checks the pixels against our curve.
async fn test_tone_map(tools: &FfmpegTools, build: &BuildInfo, dir: &Path) -> Result<(), String> {
    for needed in ["lut3d", "scale", "setparams", "format", "sidedata"] {
        if !build.filters.contains(needed) {
            return Err(format!("this FFmpeg has no {needed} filter"));
        }
    }
    const SIZE: usize = 64;
    let source = CubeSource::Pq { peak: 4000 };
    let cube = ensure_cube(dir, source).map_err(|e| e.to_string())?;
    let bands = [203.0, 1000.0];
    let code = |nits: f64| {
        let signal = colour::pq_from_nits(nits);
        colour::quantise_narrow(colour::rgb_to_ycc([signal; 3], LUMA_2020), 10)
    };
    let mut raw = Vec::with_capacity(SIZE * SIZE * 3);
    for row in 0..SIZE {
        let c = code(bands[row * bands.len() / SIZE]);
        for _ in 0..SIZE {
            raw.extend_from_slice(&c[0].to_le_bytes());
        }
    }
    for _plane in 1..=2 {
        for row in 0..SIZE / 2 {
            let c = code(bands[row * 2 * bands.len() / SIZE]);
            for _ in 0..SIZE / 2 {
                raw.extend_from_slice(&c[1].to_le_bytes());
            }
        }
    }
    let input = dir.join("selftest-tonemap-in.raw");
    let output = dir.join("selftest-tonemap-out.raw");
    tokio::fs::write(&input, &raw)
        .await
        .map_err(|e| e.to_string())?;
    let filter = sdr_filter(&cube, SIZE as u32, SIZE as u32, "tv", "format=yuv420p");
    let ran = capture_for(
        &tools.ffmpeg,
        [
            "-hide_banner",
            "-nostdin",
            "-v",
            "error",
            "-y",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "yuv420p10le",
            "-s",
            &format!("{SIZE}x{SIZE}"),
            "-i",
            &path_arg(&input),
            "-vf",
            &filter,
            "-frames:v",
            "1",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "yuv420p",
            &path_arg(&output),
        ],
        TEST_LIMIT,
    )
    .await
    .map_err(|e| e.to_string())?;
    let got = tokio::fs::read(&output).await.unwrap_or_default();
    let _ = tokio::fs::remove_file(&input).await;
    let _ = tokio::fs::remove_file(&output).await;
    if !ran.success {
        return Err(first_useful_line(&ran.stderr));
    }
    if got.len() < SIZE * SIZE {
        return Err("the tone-map filters wrote no picture".to_owned());
    }
    for (i, nits) in bands.iter().enumerate() {
        let want_rgb = source.output_for([colour::pq_from_nits(*nits); 3]);
        let want = colour::quantise_narrow(colour::rgb_to_ycc(want_rgb, LUMA_709), 8)[0];
        let row = SIZE * i / bands.len() + SIZE / (2 * bands.len());
        let have = u16::from(got[row * SIZE + SIZE / 2]);
        if have.abs_diff(want) > 3 {
            return Err(format!(
                "a {nits}-nit grey came out as code {have}, and our curve says {want}"
            ));
        }
    }
    Ok(())
}

fn first_useful_line(stderr: &str) -> String {
    let t = stderr.trim();
    if t.is_empty() {
        return "it failed and said nothing".to_owned();
    }
    let line = t
        .lines()
        .find(|l| {
            let l = l.to_ascii_lowercase();
            l.contains("cannot") || l.contains("fail") || l.contains("error") || l.contains("not ")
        })
        .unwrap_or_else(|| t.lines().next().unwrap_or(t));
    line.chars().take(240).collect()
}

fn path_arg(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// The folder a test or the server keeps self-test files in, under a given root.
pub fn work_dir(root: &Path) -> PathBuf {
    root.join("selftest")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn psnr_line_is_read() {
        let s = "frame=48\n[Parsed_psnr_3 @ 0x1] PSNR y:40.1 u:45.2 v:46.3 average:41.25 min:39.00 max:42.00\n";
        assert_eq!(parse_psnr(s), Some(41.25));
        assert_eq!(parse_psnr("nothing"), None);
        assert_eq!(parse_psnr("x average:inf min:inf"), Some(100.0));
    }

    /// Golden arguments per back-end (SRV-217). Hardware rows other than VideoToolbox have never
    /// run: they are written from FFmpeg's documentation and pinned here, so a change is on purpose.
    #[test]
    fn golden_encoder_arguments() {
        let by_name = |n: &str| *CANDIDATES.iter().find(|e| e.name == n).unwrap();
        let line = |n: &str, ten| by_name(n).encode_args(8000, ten).join(" ");
        assert_eq!(
            line("h264_videotoolbox", false),
            "-c:v h264_videotoolbox -b:v 8000k -bf 0"
        );
        assert_eq!(
            line("hevc_videotoolbox", true),
            "-c:v hevc_videotoolbox -b:v 8000k -bf 0 -profile:v main10 -tag:v hvc1"
        );
        assert_eq!(
            line("libopenh264", false),
            "-c:v libopenh264 -b:v 8000k -threads 4"
        );
        assert_eq!(
            line("hevc_qsv", true),
            "-c:v hevc_qsv -b:v 8000k -forced_idr 1 -bf 0 -profile:v main10 -tag:v hvc1"
        );
        assert_eq!(
            line("h264_nvenc", false),
            "-c:v h264_nvenc -b:v 8000k -preset p4 -forced-idr 1 -bf 0"
        );
        assert_eq!(
            line("h264_vaapi", false),
            "-c:v h264_vaapi -b:v 8000k -bf 0"
        );
        assert_eq!(
            by_name("h264_qsv").device_args().join(" "),
            "-init_hw_device qsv=hw -filter_hw_device hw"
        );
        assert_eq!(
            by_name("hevc_vaapi").device_args().join(" "),
            format!("-vaapi_device {DRM_RENDER_NODE}")
        );
        assert_eq!(by_name("libopenh264").input_format(false), "yuv420p");
        assert_eq!(by_name("hevc_videotoolbox").input_format(true), "p010le");
    }

    #[test]
    fn broken_encoders_and_slow_software_are_not_offered() {
        let info = enc("libkvazaar", VideoCodec::Hevc, Backend::Software);
        let r = |status| EncoderResult {
            info,
            status,
            ten_bit: false,
        };
        assert!(
            r(EncoderStatus::Working {
                fps: 60.0,
                psnr_db: 40.0
            })
            .offered()
        );
        assert!(
            !r(EncoderStatus::Working {
                fps: 13.0,
                psnr_db: 40.0
            })
            .offered()
        );
        assert!(!r(EncoderStatus::NoDevice).offered());
        let av1 = EncoderResult {
            info: enc("libsvtav1", VideoCodec::Av1, Backend::Software),
            status: EncoderStatus::Working {
                fps: 90.0,
                psnr_db: 40.0,
            },
            ten_bit: true,
        };
        assert!(!av1.offered());
    }
}

/// Software is the fallback: used only when no hardware encoder passes, and only if it's fast enough.
#[cfg(test)]
mod fallback {
    use super::*;

    const WORKS: EncoderStatus = EncoderStatus::Working {
        fps: 200.0,
        psnr_db: 40.0,
    };

    /// A report over the real list in its real order, with the status each encoder is given.
    fn report(status: impl Fn(&EncoderInfo) -> EncoderStatus) -> SelfTest {
        SelfTest {
            build: BuildInfo {
                version: "9.0.2".into(),
                licence: crate::ffmpeg::Licence::Lgpl,
                configuration: String::new(),
                encoders: Default::default(),
                filters: Default::default(),
                muxers: Default::default(),
            },
            encoders: CANDIDATES
                .iter()
                .map(|info| EncoderResult {
                    info: *info,
                    status: status(info),
                    ten_bit: info.codec == VideoCodec::Hevc && status(info) == WORKS,
                })
                .collect(),
            tone_map: Ok(()),
            audio: vec![],
            can_package: true,
            plain_remux: Ok(()),
            dv_rewrite: Ok(()),
            matroska_stream: Ok(()),
            plain_matroska: Ok(()),
        }
    }

    #[test]
    fn remux_is_only_offered_once_a_plain_remux_really_worked() {
        let mut r = report(|_| EncoderStatus::NotInBuild);
        assert!(r.abilities().remux);
        r.plain_remux = Err("the frames came out at the wrong times".into());
        assert!(!r.abilities().remux);
        r.plain_remux = Ok(());
        r.can_package = false;
        assert!(!r.abilities().remux);
    }

    fn broken() -> EncoderStatus {
        EncoderStatus::Broken {
            reason: "driver said no".into(),
            fix: "fix it".into(),
        }
    }

    /// The build's own software encoder and whatever hardware `hardware` names.
    fn with_openh264(hardware: EncoderStatus) -> SelfTest {
        report(|info| match (info.backend, info.name) {
            (Backend::Software, "libopenh264") => WORKS,
            (Backend::Software, _) => EncoderStatus::NotInBuild,
            _ => hardware.clone(),
        })
    }

    #[test]
    fn every_hardware_encoder_comes_before_every_software_one() {
        let last_hardware = CANDIDATES
            .iter()
            .rposition(|e| e.backend != Backend::Software)
            .unwrap();
        let first_software = CANDIDATES
            .iter()
            .position(|e| e.backend == Backend::Software)
            .unwrap();
        assert!(last_hardware < first_software);
    }

    #[test]
    fn working_hardware_is_chosen_over_openh264() {
        let report = with_openh264(WORKS);
        let chosen = report.choose(VideoCodec::H264, 8).unwrap();
        assert_ne!(chosen.info.backend, Backend::Software, "{chosen:?}");
    }

    #[test]
    fn openh264_is_chosen_when_no_hardware_passes() {
        for hardware in [broken(), EncoderStatus::NoDevice, EncoderStatus::NotInBuild] {
            let report = with_openh264(hardware);
            assert_eq!(
                report.choose(VideoCodec::H264, 8).unwrap().info.name,
                "libopenh264"
            );
            assert_eq!(report.abilities().video_encoders, vec![VideoCodec::H264]);
        }
    }

    /// One working hardware encoder is enough to keep the fallback out of that codec.
    #[test]
    fn one_passing_hardware_encoder_keeps_openh264_out() {
        let report = report(|info| match info.name {
            "h264_vaapi" | "libopenh264" => WORKS,
            _ => broken(),
        });
        assert_eq!(
            report.choose(VideoCodec::H264, 8).unwrap().info.name,
            "h264_vaapi"
        );
    }

    /// What the fallback can't do. The engine has to hear this, or it plans a job nothing can run.
    #[test]
    fn openh264_offers_no_hevc_and_no_10_bit() {
        let report = with_openh264(broken());
        assert!(report.choose(VideoCodec::Hevc, 8).is_none());
        assert!(report.choose(VideoCodec::Hevc, 10).is_none());
        assert!(report.choose(VideoCodec::H264, 10).is_none());
    }

    #[test]
    fn a_fallback_under_the_speed_gate_or_failing_its_test_is_not_offered() {
        let at = |fps: f64| {
            report(|info| match info.name {
                "libopenh264" => EncoderStatus::Working { fps, psnr_db: 40.0 },
                _ => EncoderStatus::NoDevice,
            })
        };
        assert!(at(SOFTWARE_MIN_FPS).choose(VideoCodec::H264, 8).is_some());
        let slow = at(SOFTWARE_MIN_FPS - 0.1);
        assert!(slow.choose(VideoCodec::H264, 8).is_none());
        assert!(slow.abilities().video_encoders.is_empty());
        let failed = report(|_| broken());
        assert!(failed.choose(VideoCodec::H264, 8).is_none());
        assert!(failed.abilities().video_encoders.is_empty());
    }
}

#[cfg(all(test, unix))]
mod fake_ffmpeg {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// A stand-in FFmpeg that lists a hardware encoder and fails when asked to use it, as a machine
    /// with a broken driver does. The real thing is covered in tests/hdr_to_sdr.rs.
    const SCRIPT: &str = r#"#!/bin/sh
case "$*" in
  *-version*) echo "ffmpeg version 9.0.2 Copyright"; echo "configuration: --enable-static"; exit 0;;
  *-encoders*) echo " V....D hevc_vaapi  VAAPI"; echo " V....D h264_vaapi  VAAPI"; exit 0;;
  *-filters*) echo " .. scale  V->V  Scale"; exit 0;;
  *-muxers*) echo "  E hls  HLS"; echo "  E mp4  MP4"; exit 0;;
esac
echo "[AVHWDeviceContext @ 0x1] Failed to initialise VAAPI connection: -1 (unknown libva error)." >&2
exit 1
"#;

    #[tokio::test]
    async fn a_broken_driver_is_flagged_and_never_offered() {
        let dir = tempfile::tempdir().unwrap();
        let ff = dir.path().join("ffmpeg");
        std::fs::write(&ff, SCRIPT).unwrap();
        std::fs::set_permissions(&ff, std::fs::Permissions::from_mode(0o755)).unwrap();
        let tools = FfmpegTools::beside(&ff);
        let report = SelfTest::run_with(&tools, &dir.path().join("w"), true)
            .await
            .unwrap();
        let vaapi = report
            .encoders
            .iter()
            .find(|e| e.info.name == "hevc_vaapi")
            .unwrap();
        match &vaapi.status {
            EncoderStatus::Broken { reason, fix } => {
                assert!(reason.contains("VAAPI"), "{reason}");
                assert!(fix.contains("/dev/dri/renderD128"), "{fix}");
            }
            other => panic!("{other:?}"),
        }
        assert!(report.tone_map.is_err());
        let abilities = report.abilities();
        assert!(abilities.video_encoders.is_empty());
        // This script lists the muxers, and can't remux anything. Only a remux that really worked counts.
        assert!(report.can_package);
        assert!(report.plain_remux.is_err());
        assert!(!abilities.remux);
        assert!(!abilities.p5_reshape && !abilities.hlg_to_pq && !abilities.dv_rewrite);
    }

    #[tokio::test]
    async fn too_old_an_ffmpeg_is_refused_with_a_fix() {
        let dir = tempfile::tempdir().unwrap();
        let ff = dir.path().join("ffmpeg");
        std::fs::write(&ff, "#!/bin/sh\necho 'ffmpeg version 6.1 Copyright'\n").unwrap();
        std::fs::set_permissions(&ff, std::fs::Permissions::from_mode(0o755)).unwrap();
        let err = FfmpegTools::beside(&ff).identify().await.unwrap_err();
        assert!(
            matches!(err, FfmpegError::Unsupported(ref t) if t.contains("Replace the file")),
            "{err}"
        );
    }
}
