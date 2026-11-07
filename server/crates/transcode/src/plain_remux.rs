//! A plain remux to HLS: the source's own picture packets, untouched, in fragmented MP4, with the sound
//! copied or converted (SRV-074, SRV-079).
//!
//! It's [`crate::dv_session`]'s session with one FFmpeg and no rewriter: the playlist comes from a keyframe
//! index before any video is made, a run's output is cut by our own cutter and held to that plan, a seek is
//! a new run that starts a little early, and a segment's bytes don't depend on the run that made it. Read
//! that module's comment for why each of those is so. In short, FFmpeg 9.0.2's HLS writer moves the first
//! frame of every segment when there are B-frames, so it isn't used; its MP4 writer is.
//!
//! What differs from the Dolby Vision route:
//!
//! - **One FFmpeg.** It reads the source and writes fragmented MP4 straight to the cutter. There's no
//!   Matroska pipe in between, so a source's own ticks reach the output as they are: an MP4 at 1/24000
//!   keeps 1/24000, where a Matroska pipe would have rounded every time to the millisecond.
//! - **Any H.264 or HEVC, in Matroska or MP4.** The index comes from [`crate::dv_index::load_remux_index`]:
//!   the Matroska reader for HEVC in Matroska, FFprobe's packet list for the rest.
//! - **No Dolby Vision.** A source with any is refused here, and the engine looks again. Copying profile 5
//!   or 8 needs its own labelling in the playlist, and that isn't built.
//! - **The colour tags and HDR10 metadata come through.** FFmpeg's MP4 writer puts the source's tags in a
//!   `colr` box and its mastering display and light levels in `mdcv` and `clli`. The playlist's
//!   `VIDEO-RANGE` comes from that `colr` box, as written.
//! - **The end of a run** is FFmpeg's `mfra` box, which it writes last, and only when it finishes. With no
//!   feeder FFmpeg to ask, that's how the cutter knows a stream that stopped had really reached its end.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use core_decision::{Delivery, PlanStatus, PlaybackPlan, SubAction, VideoAction};
use core_mediainfo::{Container, MediaInfo, Transfer, VideoCodec};

use crate::dv_index::{Boundaries, IndexOrigin, SegmentPlan, load_remux_index};
use crate::dv_remux::{hls_audio_args, hls_audio_step};
use crate::dv_session::{DvSessionConfig, IndependentClaim, RemuxSession};
use crate::encoders::SelfTest;
use crate::ffmpeg::{BuildInfo, FfmpegTools};
use crate::fmp4::{Init, StreamFacts, segment_frames};
use crate::pipeline::{AudioStep, PlanError};

/// What the self-test may take: two short runs and an index of a tiny clip, twice.
const SELF_TEST_LIMIT: Duration = Duration::from_secs(30);

/// The picture's range, for a playlist, when the init segment doesn't say.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Range {
    /// Standard range.
    Sdr,
    /// PQ, which HDR10 and HDR10+ are.
    Pq,
    /// HLG.
    Hlg,
}

impl Range {
    /// As HLS spells it.
    pub fn as_hls(self) -> &'static str {
        match self {
            Range::Sdr => "SDR",
            Range::Pq => "PQ",
            Range::Hlg => "HLG",
        }
    }

    fn of(transfer: Transfer) -> Range {
        match transfer {
            Transfer::Sdr => Range::Sdr,
            Transfer::Pq => Range::Pq,
            Transfer::Hlg => Range::Hlg,
        }
    }
}

/// Everything needed to run a plain remux, any number of times, from any point.
#[derive(Clone, PartialEq, Debug)]
pub struct PlainJob {
    /// The file. Must be an absolute path.
    pub source: PathBuf,
    /// Stream index of the picture.
    pub video_stream: u32,
    /// What the picture is. Only H.264 and HEVC.
    pub codec: VideoCodec,
    /// The sound.
    pub audio: AudioStep,
    /// What the probe said the picture's range is, for when the output doesn't say.
    pub range: Range,
}

impl PlainJob {
    /// Builds a job from what the engine decided.
    pub fn from_plan(
        plan: &PlaybackPlan,
        media: &MediaInfo,
        report: &SelfTest,
        source: &Path,
    ) -> Result<PlainJob, PlanError> {
        if plan.status != PlanStatus::Ready {
            return Err(PlanError::Unplayable);
        }
        match plan.delivery {
            Delivery::DirectStream {
                container: Container::FragmentedMp4Hls,
            } => {}
            Delivery::DirectStream { container } => return Err(PlanError::Container(container)),
            _ => {
                return Err(PlanError::BadMedia(
                    "a plain remux is always a direct stream",
                ));
            }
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
                return Err(PlanError::PlainRemuxNotBuilt("a file with no picture"));
            }
            VideoAction::ToneMap { .. } | VideoAction::Transcode { .. } => {
                return Err(PlanError::BadMedia("a plain remux doesn't re-encode"));
            }
        }
        if matches!(plan.subtitles, SubAction::BurnIn { .. }) {
            return Err(PlanError::NotBuilt("burning subtitles into the picture"));
        }
        report
            .plain_remux
            .clone()
            .map_err(PlanError::PlainRemuxBroken)?;
        let track = media
            .main_video()
            .ok_or(PlanError::BadMedia("no video track"))?;
        if !matches!(track.codec, VideoCodec::H264 | VideoCodec::Hevc) {
            return Err(PlanError::PlainRemuxNotBuilt("anything but H.264 or HEVC"));
        }
        if track.hdr.dolby_vision.is_some() {
            return Err(PlanError::PlainRemuxNotBuilt(
                "copying Dolby Vision without a rewrite",
            ));
        }
        let audio = hls_audio_step(plan, media, report)?;
        Ok(PlainJob {
            source: source.to_owned(),
            video_stream: track.index,
            codec: track.codec,
            audio,
            range: Range::of(track.hdr.transfer),
        })
    }

    /// The one FFmpeg: the source, from `at_ms` if it's given, as one long fragmented MP4 on stdout, with a
    /// fragment at each keyframe.
    ///
    /// `at_ms` is an actual show time, so `-seek_timestamp`, or FFmpeg adds the file's start time to it.
    /// `-copyts` keeps the film's own times after a seek. The timing words are the Dolby Vision writer's,
    /// for the same reasons: see [`crate::dv_remux::DvJob::writer_args`]. `-tag:v hvc1` because that's the
    /// HEVC label every Apple player takes. Titles and chapters stay behind.
    pub fn args_at(&self, at_ms: Option<u64>) -> Vec<OsString> {
        let mut a: Vec<OsString> = ["-hide_banner", "-nostdin", "-v", "error"]
            .map(OsString::from)
            .into();
        a.extend(["-protocol_whitelist", "file,pipe", "-copyts"].map(OsString::from));
        if let Some(ms) = at_ms.filter(|ms| *ms > 0) {
            a.extend(["-seek_timestamp", "1", "-ss"].map(OsString::from));
            a.push(format!("{}.{:03}", ms / 1000, ms % 1000).into());
        }
        a.push("-i".into());
        a.push(self.source.clone().into());
        a.extend(["-map".into(), format!("0:{}", self.video_stream).into()]);
        a.extend(["-c:v", "copy"].map(OsString::from));
        if self.codec == VideoCodec::Hevc {
            a.extend(["-tag:v", "hvc1"].map(OsString::from));
        }
        let input = match self.audio {
            AudioStep::Copy { stream } | AudioStep::Encode { stream, .. } => format!("0:{stream}"),
            AudioStep::None => String::new(),
        };
        a.extend(hls_audio_args(self.audio, &input));
        a.extend(
            [
                "-map_metadata",
                "-1",
                "-map_chapters",
                "-1",
                "-avoid_negative_ts",
                "disabled",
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

/// Checks an init segment is what a plain remux of this codec should write: its picture under the sample
/// entry Apple players take, and no claim of Dolby Vision. The text says what's wrong.
pub fn check_plain_init(init: &[u8], codec: VideoCodec) -> Result<StreamFacts, String> {
    let facts = StreamFacts::parse(init)?;
    let wanted = match codec {
        VideoCodec::H264 => "avc1",
        VideoCodec::Hevc => "hvc1",
        other => return Err(format!("a plain remux isn't built for {other:?}")),
    };
    if facts.video_entry != wanted {
        return Err(format!(
            "the picture is labelled {}, and {wanted} was asked for",
            facts.video_entry
        ));
    }
    if ["dvcC", "dvvC", "dvwC"]
        .iter()
        .any(|b| init.windows(4).any(|w| w == b.as_bytes()))
    {
        return Err("the init segment says Dolby Vision, which this route doesn't claim".into());
    }
    Ok(facts)
}

/// The master playlist's text for a plain remux, from an init segment's bytes. The codec strings, size and
/// range come from what was really written. `range` is the probe's, for an init segment with no `colr`
/// box.
pub fn plain_master_text(
    init: &[u8],
    codec: VideoCodec,
    range: Range,
    frame_rate: Option<f64>,
    peak: u64,
    average: u64,
) -> Result<String, String> {
    let facts = check_plain_init(init, codec)?;
    let written = match facts.transfer {
        Some(16) => Some(Range::Pq),
        Some(18) => Some(Range::Hlg),
        // BT.709, BT.601, BT.2020's own SDR curves, and sRGB.
        Some(1 | 6 | 13 | 14 | 15) => Some(Range::Sdr),
        _ => None,
    };
    if let Some(written) = written
        && written != range
    {
        // What's written is what a player reads. The probe can be wrong, and so can a label.
        tracing::warn!(?written, probed = ?range, "the output's colr box and the probe disagree about the range");
    }
    let range = written.unwrap_or(range);
    let mut codecs = vec![facts.video_codec];
    codecs.extend(facts.audio_codec);
    let rate = frame_rate
        .filter(|r| *r > 0.0)
        .ok_or("the frame rate isn't known")?;
    Ok(format!(
        "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-STREAM-INF:BANDWIDTH={peak},AVERAGE-BANDWIDTH={average},CODECS=\"{}\",RESOLUTION={}x{},FRAME-RATE={rate:.3},VIDEO-RANGE={}\nmedia.m3u8\n",
        codecs.join(","),
        facts.width,
        facts.height,
        range.as_hls(),
    ))
}

/// Runs the base HEVC clip, B-frames and all, through a real session from the start and from the middle,
/// from Matroska and again from an MP4 that FFmpeg makes of it, and looks at what came out: every frame there
/// at its own time, and the middle segment the same bytes from either run. Only then can a server say it
/// remuxes. It needs no encoder: nothing here encodes.
pub async fn self_test(
    tools: &FfmpegTools,
    build: &BuildInfo,
    work_dir: &Path,
) -> Result<(), String> {
    for muxer in ["mp4", "matroska"] {
        if !build.muxers.contains(muxer) {
            return Err(format!("this FFmpeg has no {muxer} writer"));
        }
    }
    let dir = work_dir.join("plain-selftest");
    let _ = tokio::fs::remove_dir_all(&dir).await;
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|e| e.to_string())?;
    let result = tokio::time::timeout(SELF_TEST_LIMIT, self_test_in(tools, &dir)).await;
    let _ = tokio::fs::remove_dir_all(&dir).await;
    result.map_err(|_| "it took too long".to_owned())?
}

async fn self_test_in(tools: &FfmpegTools, dir: &Path) -> Result<(), String> {
    let mkv = dir.join("base.mkv");
    tokio::fs::write(&mkv, mp_dovi::synth::BASE_CLIP)
        .await
        .map_err(|e| e.to_string())?;
    // What the clip holds, read without FFmpeg: each frame's show time, in decode order.
    let packets =
        mp_dovi::read_video_packets(mp_dovi::synth::BASE_CLIP).map_err(|e| e.to_string())?;
    let source_times: Vec<i64> = packets.packets.iter().map(|p| p.0).collect();
    check_source(tools, &mkv, dir, &source_times)
        .await
        .map_err(|e| format!("from Matroska: {e}"))?;
    let mp4 = dir.join("base.mp4");
    let mut args: Vec<OsString> = ["-hide_banner", "-nostdin", "-v", "error", "-y", "-i"]
        .map(OsString::from)
        .into();
    args.push(mkv.clone().into());
    args.extend(["-c", "copy", "-tag:v", "hvc1"].map(OsString::from));
    args.push(mp4.clone().into());
    let made = crate::ffmpeg::capture_for(&tools.ffmpeg, args, Duration::from_secs(10))
        .await
        .map_err(|e| e.to_string())?;
    if !made.success {
        return Err(format!(
            "making an MP4 to test with: {}",
            made.stderr.trim()
        ));
    }
    check_source(tools, &mp4, dir, &source_times)
        .await
        .map_err(|e| format!("from MP4: {e}"))
}

async fn check_source(
    tools: &FfmpegTools,
    source: &Path,
    dir: &Path,
    source_times: &[i64],
) -> Result<(), String> {
    let (index, origin) = load_remux_index(tools, source, 0, None).await?;
    debug_assert_eq!(origin, IndexOrigin::Read);
    let job = PlainJob {
        source: source.to_owned(),
        video_stream: 0,
        codec: VideoCodec::Hevc,
        audio: AudioStep::None,
        range: Range::Sdr,
    };
    let config = DvSessionConfig {
        segment_secs: 2,
        boundaries: Boundaries::AnyKeyframe,
        independent: IndependentClaim::WhenTrue,
        ahead_segments: 1000,
        ..DvSessionConfig::default()
    };
    let plan = SegmentPlan::for_copy(&index.keyframes, config.segment_secs, config.boundaries);
    let total = plan.segments.len() as u32;
    if total < 3 {
        return Err(format!("only {total} segments"));
    }
    let middle = total / 2;
    let root = dir.join("sessions");
    let whole = RemuxSession::start_plain(
        tools.clone(),
        job.clone(),
        &root,
        config,
        index.clone(),
        Some(24.0),
        None,
        0,
    )
    .await
    .map_err(|e| e.to_string())?;
    let outcome = async {
        let init = tokio::fs::read(whole.init_segment().await.map_err(|e| e.to_string())?)
            .await
            .map_err(|e| e.to_string())?;
        check_plain_init(&init, VideoCodec::Hevc)?;
        let info = Init::parse(&init)?;
        let ms = |t: i64| (info.seconds(t) * 1000.0).round() as i64;
        let mut times = vec![];
        let mut middle_bytes = vec![];
        for n in 0..total {
            let bytes = tokio::fs::read(whole.segment(n).await.map_err(|e| e.to_string())?)
                .await
                .map_err(|e| e.to_string())?;
            times.extend(segment_frames(&info, &bytes)?.iter().map(|f| ms(f.pts)));
            if n == middle {
                middle_bytes = bytes;
            }
        }
        if times != source_times {
            return Err(format!(
                "{} frames came out, and the source has {}, or their times differ",
                times.len(),
                source_times.len()
            ));
        }
        // A seek: a run that starts in the middle makes the same bytes.
        let seek_ms = plan.segments[middle as usize].key_ms.max(0) as u64;
        let seek = RemuxSession::start_plain(
            tools.clone(),
            job.clone(),
            &root,
            config,
            index.clone(),
            Some(24.0),
            None,
            seek_ms,
        )
        .await
        .map_err(|e| e.to_string())?;
        let again = async {
            let path = seek.segment(middle).await.map_err(|e| e.to_string())?;
            tokio::fs::read(path).await.map_err(|e| e.to_string())
        }
        .await;
        let _ = seek.stop().await;
        if again? != middle_bytes {
            return Err(format!(
                "segment {middle} came out differently from a run that started there"
            ));
        }
        Ok(())
    }
    .await;
    let _ = whole.stop().await;
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(args: Vec<OsString>) -> String {
        args.iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Pinned, because timing traps live in these words.
    #[test]
    fn golden_arguments() {
        let job = PlainJob {
            source: "/media/film.mkv".into(),
            video_stream: 0,
            codec: VideoCodec::Hevc,
            audio: AudioStep::Copy { stream: 2 },
            range: Range::Pq,
        };
        assert_eq!(
            line(job.args_at(Some(12_500))),
            "-hide_banner -nostdin -v error -protocol_whitelist file,pipe -copyts -seek_timestamp 1 -ss 12.500 -i /media/film.mkv -map 0:0 -c:v copy -tag:v hvc1 -map 0:2 -c:a copy -map_metadata -1 -map_chapters -1 -avoid_negative_ts disabled -movflags +frag_keyframe+delay_moov+default_base_moof+negative_cts_offsets+frag_discont -f mp4 pipe:1"
        );
        let job = PlainJob {
            codec: VideoCodec::H264,
            audio: AudioStep::Encode {
                stream: 1,
                codec: core_mediainfo::AudioCodec::Aac,
                channels: 2,
            },
            ..job
        };
        assert_eq!(
            line(job.args_at(None)),
            "-hide_banner -nostdin -v error -protocol_whitelist file,pipe -copyts -i /media/film.mkv -map 0:0 -c:v copy -map 0:1 -c:a aac -ac 2 -b:a 192k -map_metadata -1 -map_chapters -1 -avoid_negative_ts disabled -movflags +frag_keyframe+delay_moov+default_base_moof+negative_cts_offsets+frag_discont -f mp4 pipe:1"
        );
        let silent = PlainJob {
            audio: AudioStep::None,
            ..job
        };
        assert!(
            line(silent.args_at(Some(0)))
                .contains("-copyts -i /media/film.mkv -map 0:0 -c:v copy -an -map_metadata")
        );
    }

    fn make(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut out = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        out.extend_from_slice(kind);
        out.extend_from_slice(body);
        out
    }

    /// The smallest init segment `StreamFacts` reads: one HEVC video track, its sample entry and `hvcC`.
    fn plain_init() -> Vec<u8> {
        let hvcc = make(b"hvcC", &[1, 2, 0x20, 0, 0, 0, 0xb0, 0, 0, 0, 0, 0, 120]);
        let mut entry = vec![0u8; 78];
        entry[24..26].copy_from_slice(&1920u16.to_be_bytes());
        entry[26..28].copy_from_slice(&1080u16.to_be_bytes());
        entry.extend(hvcc);
        let mut stsd = vec![0u8, 0, 0, 0, 0, 0, 0, 1];
        stsd.extend(make(b"hvc1", &entry));
        let stbl = make(b"stbl", &make(b"stsd", &stsd));
        let minf = make(b"minf", &stbl);
        let hdlr = make(b"hdlr", b"\0\0\0\0\0\0\0\0vide");
        let mdia = make(b"mdia", &[hdlr, minf].concat());
        let moov = make(b"moov", &make(b"trak", &mdia));
        [make(b"ftyp", b"isom\0\0\0\0"), moov].concat()
    }

    /// Any of the three Dolby Vision boxes is refused, by the check for them and nothing else: the same
    /// init segment without one passes.
    #[test]
    fn an_init_segment_that_claims_dolby_vision_is_refused() {
        let plain = plain_init();
        let facts = check_plain_init(&plain, VideoCodec::Hevc).unwrap();
        assert_eq!(facts.video_entry, "hvc1");
        for kind in [b"dvcC", b"dvvC", b"dvwC"] {
            // A box of its own after `moov`, which nothing else here reads, so only this check can see it.
            let mut claimed = plain.clone();
            claimed.extend(make(kind, &[1, 0, 0x10, 0x35, 0, 0, 0, 0]));
            assert!(StreamFacts::parse(&claimed).is_ok());
            let refused = check_plain_init(&claimed, VideoCodec::Hevc).unwrap_err();
            assert!(refused.contains("Dolby Vision"), "{refused}");
        }
        // The other checks still hold: the wrong codec asked for.
        assert!(check_plain_init(&plain, VideoCodec::H264).is_err());
    }

    #[test]
    fn ranges_as_hls_spells_them() {
        assert_eq!(Range::of(Transfer::Pq).as_hls(), "PQ");
        assert_eq!(Range::of(Transfer::Hlg).as_hls(), "HLG");
        assert_eq!(Range::of(Transfer::Sdr).as_hls(), "SDR");
    }
}
