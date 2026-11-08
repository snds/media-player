//! A film whose picture needs nothing done to it, as one live Matroska stream, with its TrueHD copied
//! (SRV-283).
//!
//! The engine sends a plan here when the sound is TrueHD the device takes whole, the file has to go
//! through the server anyway (a container the device can't read, as a rule), and HLS can't carry
//! TrueHD. Without this route the sound was converted, and Atmos was lost.
//!
//! It's [`crate::dv_matroska`]'s session with the rewrite left out: one FFmpeg reads the source's packets
//! as they are, `mp_dovi`'s stream handling copies them through, and the bytes go straight out over
//! HTTP. Read that module's comment: everything in it holds here, and its last part says what differs.
//!
//! **What it takes.** H.264 and HEVC, SDR, HDR10, HLG, and Dolby Vision the engine copies, which is
//! profile 8 as a rule. The colour tags, HDR10's static metadata and the Dolby Vision record are FFmpeg's
//! reader's to carry from the source's header to the stream's, and the self-test checks they arrive. Any
//! source container FFmpeg reads, with its keyframes from [`crate::dv_index::load_remux_index`], though
//! only Matroska and MP4 are tested. The
//! sound only as the Dolby Vision route takes it: copied, and only TrueHD, because that's all the engine
//! sends here.
//!
//! **What it refuses**, each with `Repackage { Matroska }` so the engine looks again: AV1, VP9 and
//! anything else but H.264 and HEVC, a file with no picture, Dolby Vision with its second layer in a
//! track of its own, burned-in subtitles, converting the sound, and a plan when this route's own
//! self-test failed.
//!
//! **How a server comes to claim it.** `ServerAbilities` has one `matroska_stream` for both Matroska
//! routes. [`crate::SelfTest::abilities`] claims it once either route's self-test passed, and each route
//! checks its own result before it starts. So a server whose plain stream failed its self-test still
//! plans one, refuses it with the route, and the engine plans again without Matroska. That costs one
//! round of planning and never a stream that wasn't tested.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use core_decision::{Delivery, PlanStatus, PlaybackPlan, SubAction, VideoAction};
use core_mediainfo::{Container, MediaInfo, VideoCodec};
use mp_dovi::Options;

use crate::dv_index::load_remux_index;
use crate::dv_matroska::{Expected, MatroskaConfig, MatroskaSession, probe_read_back, read_all};
use crate::dv_remux::{matroska_audio_step, matroska_reader_args_at};
use crate::encoders::SelfTest;
use crate::ffmpeg::{BuildInfo, FfmpegTools, capture_for};
use crate::pipeline::{AudioStep, PlanError};

/// What the self-test may take: it sends a tiny clip twice and reads it back.
const SELF_TEST_LIMIT: Duration = Duration::from_secs(30);

/// Everything needed to send a plain copy as a Matroska stream, any number of times, from any point.
#[derive(Clone, PartialEq, Debug)]
pub struct PlainMatroskaJob {
    /// The file. Must be an absolute path.
    pub source: PathBuf,
    /// Stream index of the picture.
    pub video_stream: u32,
    /// What the picture is. Only H.264 and HEVC.
    pub codec: VideoCodec,
    /// The sound: copied, or none.
    pub audio: AudioStep,
    /// Nothing is converted, so these only matter for a copy made wrong on purpose, in a test.
    pub options: Options,
}

impl PlainMatroskaJob {
    /// Builds a job from what the engine decided.
    pub fn from_plan(
        plan: &PlaybackPlan,
        media: &MediaInfo,
        report: &SelfTest,
        source: &Path,
    ) -> Result<PlainMatroskaJob, PlanError> {
        if plan.status != PlanStatus::Ready {
            return Err(PlanError::Unplayable);
        }
        if plan.delivery
            != (Delivery::DirectStream {
                container: Container::Matroska,
            })
        {
            return Err(PlanError::BadMedia("this plan isn't for streamed Matroska"));
        }
        match plan.video {
            // The engine, not the server, does whatever these ask of the picture.
            VideoAction::Copy
            | VideoAction::ClientToneMap { .. }
            | VideoAction::ClientConvertPrimaries => {}
            VideoAction::DvRewrite { .. } => {
                return Err(PlanError::BadMedia(
                    "a rewrite goes by the Dolby Vision route",
                ));
            }
            VideoAction::None => {
                return Err(PlanError::PlainMatroskaNotBuilt("a file with no picture"));
            }
            VideoAction::ToneMap { .. } | VideoAction::Transcode { .. } => {
                return Err(PlanError::BadMedia("a plain copy doesn't re-encode"));
            }
        }
        if matches!(plan.subtitles, SubAction::BurnIn { .. }) {
            return Err(PlanError::NotBuilt("burning subtitles into the picture"));
        }
        report
            .plain_matroska
            .clone()
            .map_err(PlanError::PlainMatroskaBroken)?;
        let track = media
            .main_video()
            .ok_or(PlanError::BadMedia("no video track"))?;
        if !matches!(track.codec, VideoCodec::H264 | VideoCodec::Hevc) {
            return Err(PlanError::PlainMatroskaNotBuilt(
                "anything but H.264 or HEVC",
            ));
        }
        // Only one picture track is read, so a second layer stored on its own would be lost.
        if track.hdr.dolby_vision.is_some() && media.video.len() > 1 {
            return Err(PlanError::PlainMatroskaNotBuilt(
                "Dolby Vision with its second layer in a track of its own",
            ));
        }
        let audio = matroska_audio_step(plan, media)?;
        Ok(PlainMatroskaJob {
            source: source.to_owned(),
            video_stream: track.index,
            codec: track.codec,
            audio,
            options: Options::default(),
        })
    }

    /// The one FFmpeg: the source's packets, as they are, as Matroska on stdout, from `at_ms` if it's
    /// given. The same words as the Dolby Vision route's reader: see [`crate::DvJob::reader_args`].
    pub fn reader_args_at(&self, at_ms: Option<u64>) -> Vec<OsString> {
        matroska_reader_args_at(&self.source, self.video_stream, self.audio, at_ms)
    }
}

/// An HDR10 film with a profile 8.1 Dolby Vision record and an RPU in every frame, B-frames and RASL
/// frames, and TrueHD, through this whole route from the film's start and from a keyframe partway
/// through. Read back block by block against the clip, and by ffprobe for the codecs, the colour tags,
/// the static metadata and the Dolby Vision record. Only then can a server say it streams a plain copy.
/// It needs no encoder: nothing here encodes.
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

/// As [`self_test`], with these options. It's public so a test can show that a copy made wrong on
/// purpose fails it.
pub async fn self_test_with(
    tools: &FfmpegTools,
    work_dir: &Path,
    options: Options,
) -> Result<(), String> {
    let dir = work_dir.join("plain-matroska-selftest");
    let _ = tokio::fs::remove_dir_all(&dir).await;
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|e| e.to_string())?;
    let result = tokio::time::timeout(SELF_TEST_LIMIT, self_test_in(tools, &dir, options)).await;
    let _ = tokio::fs::remove_dir_all(&dir).await;
    result.map_err(|_| "it took too long".to_owned())?
}

async fn self_test_in(tools: &FfmpegTools, dir: &Path, options: Options) -> Result<(), String> {
    use mp_dovi::synth::{Colour, plain_hevc_clip_with_sound, truehd_blocks};
    let sound = truehd_blocks(1, 1);
    let clip = plain_hevc_clip_with_sound(Some(Colour::hdr10()), true, 1, &sound)
        .map_err(|e| e.to_string())?;
    let source = dir.join("plain.mkv");
    tokio::fs::write(&source, &clip)
        .await
        .map_err(|e| e.to_string())?;
    let (index, _) = load_remux_index(tools, &source, 0, None).await?;
    let keys = index.keyframes.keyframes.clone();
    let middle = keys.get(keys.len() / 2).copied().ok_or("no keyframes")?;
    let job = PlainMatroskaJob {
        source,
        video_stream: 0,
        codec: VideoCodec::Hevc,
        audio: AudioStep::Copy { stream: 1 },
        options,
    };
    let session = MatroskaSession::new_plain(
        tools.clone(),
        job,
        MatroskaConfig::default(),
        index.keyframes,
        None,
        0,
    );
    let from_start = read_all(session.stream(0).await).await?;
    let from_middle = read_all(session.stream(middle.pts_ms as u64).await).await?;
    session.stop().await;
    if session.active_runs() != 0 {
        return Err("a run was left going".into());
    }
    let expected = Expected::copied(&clip)?;
    expected.check(&from_start, None, &sound)?;
    expected.check(&from_middle, Some(middle), &sound)?;
    let file = dir.join("read-back.mkv");
    tokio::fs::write(&file, &from_start)
        .await
        .map_err(|e| e.to_string())?;
    probe_read_back(tools, &file).await?;
    probe_colour(tools, &file).await
}

/// FFmpeg's own reading of the stream's colour: BT.2020 with PQ, and both kinds of HDR10's static
/// metadata, at the clip's values.
async fn probe_colour(tools: &FfmpegTools, file: &Path) -> Result<(), String> {
    let path = file.to_string_lossy().into_owned();
    let probe = capture_for(
        &tools.ffprobe,
        [
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=color_transfer,color_primaries,color_space:stream_side_data=side_data_type,max_content,max_average,max_luminance",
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
    let stream = &json["streams"][0];
    let tags = (
        stream["color_transfer"].as_str(),
        stream["color_primaries"].as_str(),
        stream["color_space"].as_str(),
    );
    if tags != (Some("smpte2084"), Some("bt2020"), Some("bt2020nc")) {
        return Err(format!("ffprobe sees the colour tags as {tags:?}"));
    }
    let side = stream["side_data_list"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let of = |kind: &str| {
        side.iter()
            .find(|s| s["side_data_type"].as_str() == Some(kind))
            .cloned()
    };
    let light = of("Content light level metadata").ok_or("ffprobe sees no light levels")?;
    if light["max_content"] != 1000 || light["max_average"] != 400 {
        return Err(format!("ffprobe sees the light levels as {light}"));
    }
    let mastering = of("Mastering display metadata").ok_or("ffprobe sees no mastering display")?;
    if !mastering["max_luminance"]
        .as_str()
        .is_some_and(|l| l.starts_with("1000"))
    {
        return Err(format!("ffprobe sees the mastering display as {mastering}"));
    }
    Ok(())
}
