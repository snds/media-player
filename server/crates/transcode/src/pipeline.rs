//! Transcode jobs as typed data, and the one place they become FFmpeg arguments (part of SRV-217).
//!
//! A [`Job`] comes from a plan the decision engine made. [`Job::args`] turns it into arguments for
//! one run. Filter text is built only here, with paths escaped.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use core_decision::{
    AudioAction, Delivery, Encode, FailedRoute, PlanStatus, PlaybackPlan, SubAction, ToneMapTarget,
    VideoAction,
};
use core_mediainfo::{AudioCodec, ColourRange, Container, DvKind, MediaInfo, Transfer, VideoCodec};
use thiserror::Error;

use crate::encoders::{EncoderInfo, SelfTest};
use crate::tonemap::{CubeSource, ensure_cube};

/// Why a plan can't become a job. Each carries the route to report back to the decision engine, so
/// it can look for another way.
#[derive(Debug, Error)]
pub enum PlanError {
    /// The plan doesn't ask this server to re-encode anything.
    #[error("this plan doesn't re-encode the picture")]
    NotATranscode,
    /// The plan says nothing can play.
    #[error("the plan says this can't play")]
    Unplayable,
    /// Asks for a container HLS sessions don't write.
    #[error("sessions write fMP4 over HLS, not {0:?}")]
    Container(Container),
    /// Profile 5 needs its reshaping step first. Without it the colours are wrong, SDR or not.
    #[error(
        "Dolby Vision profile 5 can't be converted yet: the reshaping step (SRV-265) isn't built"
    )]
    NeedsReshaper,
    /// No encoder that passed the self-test can do this.
    #[error("no working encoder for {codec:?} at {bit_depth} bits")]
    NoEncoder {
        /// Codec asked for.
        codec: VideoCodec,
        /// Depth asked for.
        bit_depth: u8,
    },
    /// The tone-map filters failed their self-test.
    #[error("tone mapping failed its self-test: {0}")]
    ToneMapBroken(String),
    /// Something the plan asks for isn't written yet.
    #[error("not built yet: {0}")]
    NotBuilt(&'static str),
    /// No such audio encoder here, or an audio codec with no known settings.
    #[error("can't encode audio as {0:?} here")]
    NoAudioEncoder(AudioCodec),
    /// The Dolby Vision rewrite failed its self-test.
    #[error("the Dolby Vision conversion failed its self-test: {0}")]
    DvRewriteBroken(String),
    /// The plain remux failed its self-test.
    #[error("the plain remux failed its self-test: {0}")]
    PlainRemuxBroken(String),
    /// A plain remux of something it isn't built for. The engine is told it can't, so it looks again.
    #[error("a plain remux isn't built for {0}")]
    PlainRemuxNotBuilt(&'static str),
    /// The Matroska stream failed its self-test.
    #[error("the Matroska stream failed its self-test: {0}")]
    MatroskaStreamBroken(String),
    /// A plan without a rewrite sent to the Dolby Vision Matroska route. A plain copy goes by
    /// [`crate::plain_matroska`] (SRV-283).
    #[error(
        "this plan doesn't rewrite Dolby Vision, so it isn't for the Dolby Vision Matroska route"
    )]
    MatroskaWithoutRewrite,
    /// The plain streamed Matroska copy failed its self-test.
    #[error("the plain Matroska stream failed its self-test: {0}")]
    PlainMatroskaBroken(String),
    /// A plain streamed Matroska copy of something it isn't built for. The engine is told it can't, so it
    /// looks again.
    #[error("a plain Matroska stream isn't built for {0}")]
    PlainMatroskaNotBuilt(&'static str),
    /// The file's facts don't fit the plan.
    #[error("the media info doesn't fit the plan: {0}")]
    BadMedia(&'static str),
    /// The plan copies sound this route can't carry, which would lose it.
    #[error(
        "{0:?} sound can't be copied into fragmented MP4: convert it, or use streamed Matroska"
    )]
    AudioDoesNotFit(AudioCodec),
    /// The cube couldn't be written.
    #[error("couldn't write the tone-map curve: {0}")]
    Io(#[from] std::io::Error),
}

impl PlanError {
    /// The route to put in `UserChoice::excluded_routes` when asking for a new plan, if there is one.
    pub fn failed_route(&self) -> Option<FailedRoute> {
        match self {
            PlanError::NoEncoder { codec, .. } => Some(FailedRoute::VideoEncode { codec: *codec }),
            PlanError::NoAudioEncoder(codec) => Some(FailedRoute::AudioEncode { codec: *codec }),
            PlanError::DvRewriteBroken(_) => Some(FailedRoute::DvRewrite),
            PlanError::Container(container) => Some(FailedRoute::Repackage {
                container: *container,
            }),
            PlanError::PlainRemuxBroken(_) | PlanError::PlainRemuxNotBuilt(_) => {
                Some(FailedRoute::Repackage {
                    container: Container::FragmentedMp4Hls,
                })
            }
            PlanError::MatroskaStreamBroken(_)
            | PlanError::MatroskaWithoutRewrite
            | PlanError::PlainMatroskaBroken(_)
            | PlanError::PlainMatroskaNotBuilt(_) => Some(FailedRoute::Repackage {
                container: Container::Matroska,
            }),
            _ => None,
        }
    }
}

/// What happens to the picture's brightness and colour.
#[derive(Clone, PartialEq, Debug)]
pub enum Tone {
    /// HDR to SDR BT.709 through our curve.
    ToSdr {
        /// The `.cube` file.
        cube: PathBuf,
    },
    /// SDR stays as it is, tags included.
    KeepSdr,
    /// PQ stays PQ, at 10 bits, and static HDR metadata survives.
    KeepPq,
    /// HLG stays HLG, at 10 bits.
    KeepHlg,
}

impl Tone {
    /// What a player should expect: `SDR`, `PQ` or `HLG`, as HLS spells it.
    pub fn video_range(&self) -> &'static str {
        match self {
            Tone::ToSdr { .. } | Tone::KeepSdr => "SDR",
            Tone::KeepPq => "PQ",
            Tone::KeepHlg => "HLG",
        }
    }
}

/// The sound.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AudioStep {
    /// No sound in the output.
    None,
    /// This stream, unchanged.
    Copy {
        /// Stream index in the source.
        stream: u32,
    },
    /// This stream, converted.
    Encode {
        /// Stream index in the source.
        stream: u32,
        /// What to write.
        codec: AudioCodec,
        /// How many channels.
        channels: u8,
    },
}

/// Everything needed to run a transcode, any number of times, from any point.
#[derive(Clone, PartialEq, Debug)]
pub struct Job {
    /// The file. Must be an absolute path.
    pub source: PathBuf,
    /// Stream index of the picture.
    pub video_stream: u32,
    /// Length. Sets how many segments the playlist lists.
    pub duration_ms: u64,
    /// The encoder.
    pub encoder: EncoderInfo,
    /// Size, bitrate and depth.
    pub encode: Encode,
    /// What happens to the colours.
    pub tone: Tone,
    /// The sound.
    pub audio: AudioStep,
    /// The source's colour range, for reading it correctly.
    pub source_range: ColourRange,
}

impl Job {
    /// Builds a job from what the engine decided. Writes the cube if it isn't there yet, which takes
    /// a moment, so call this off the async workers when that matters.
    ///
    /// `claimed_peak_nits` comes from [`probe_claimed_peak`], because `MediaInfo` doesn't carry it.
    pub fn from_plan(
        plan: &PlaybackPlan,
        media: &MediaInfo,
        report: &SelfTest,
        source: &Path,
        claimed_peak_nits: Option<u32>,
        cube_dir: &Path,
    ) -> Result<Job, PlanError> {
        if plan.status != PlanStatus::Ready {
            return Err(PlanError::Unplayable);
        }
        match plan.delivery {
            Delivery::Transcode {
                container: Container::FragmentedMp4Hls,
            } => {}
            Delivery::Transcode { container } => return Err(PlanError::Container(container)),
            _ => return Err(PlanError::NotATranscode),
        }
        if matches!(plan.subtitles, SubAction::BurnIn { .. }) {
            return Err(PlanError::NotBuilt("burning subtitles into the picture"));
        }
        let track = media
            .main_video()
            .ok_or(PlanError::BadMedia("no video track"))?;
        // Frame tags can't reveal profile 5, so this goes by the Dolby Vision profile (colour
        // spike, O1). No reshaper means no route, on every action.
        if let Some(dv) = track.hdr.dolby_vision
            && matches!(dv.kind, DvKind::P5 | DvKind::P10)
        {
            return Err(PlanError::NeedsReshaper);
        }
        let (encode, tone) = match plan.video {
            VideoAction::ToneMap {
                to: ToneMapTarget::Sdr,
                encode,
            } => {
                report.tone_map.clone().map_err(PlanError::ToneMapBroken)?;
                let cube_source = match track.hdr.transfer {
                    Transfer::Pq => CubeSource::pq_from_claimed_peak(claimed_peak_nits),
                    Transfer::Hlg => CubeSource::Hlg,
                    Transfer::Sdr => return Err(PlanError::BadMedia("tone-map of an SDR file")),
                };
                let cube = ensure_cube(cube_dir, cube_source)?;
                (encode, Tone::ToSdr { cube })
            }
            VideoAction::ToneMap {
                to: ToneMapTarget::Hdr10,
                ..
            } => {
                return Err(PlanError::NotBuilt(
                    "HLG to PQ, or converting profile 5 to HDR10",
                ));
            }
            VideoAction::Transcode { encode } => {
                let tone = match (track.hdr.transfer, encode.bit_depth > 8) {
                    (Transfer::Pq, true) => Tone::KeepPq,
                    (Transfer::Hlg, true) => Tone::KeepHlg,
                    (Transfer::Sdr, _) => Tone::KeepSdr,
                    // The engine plans this for an SDR screen, calling the picture `HlgAsSdr`. As
                    // the picture is being re-encoded anyway, a real conversion costs little and
                    // is right: colour spike row 4g scored 0.2, and leaving it as it is scored 41.
                    (Transfer::Hlg, false) => {
                        report.tone_map.clone().map_err(PlanError::ToneMapBroken)?;
                        Tone::ToSdr {
                            cube: ensure_cube(cube_dir, CubeSource::Hlg)?,
                        }
                    }
                    // Writing PQ at 8 bits, or as SDR with no conversion, is a known colour fault.
                    (Transfer::Pq, false) => {
                        return Err(PlanError::BadMedia("PQ at 8 bits with no tone map"));
                    }
                };
                (encode, tone)
            }
            _ => return Err(PlanError::NotATranscode),
        };
        let chosen = report
            .choose(encode.codec, encode.bit_depth)
            .ok_or(PlanError::NoEncoder {
                codec: encode.codec,
                bit_depth: encode.bit_depth,
            })?;
        let audio = match plan.audio {
            AudioAction::None => AudioStep::None,
            AudioAction::Copy { track }
            | AudioAction::Passthrough { track, .. }
            | AudioAction::ClientDecodeToPcm { track, .. } => AudioStep::Copy { stream: track },
            AudioAction::Transcode {
                track,
                codec,
                channels,
            } => {
                if !report.audio.contains(&codec) || audio_encoder(codec).is_none() {
                    return Err(PlanError::NoAudioEncoder(codec));
                }
                AudioStep::Encode {
                    stream: track,
                    codec,
                    channels,
                }
            }
        };
        let mut encode = encode;
        encode.width &= !1;
        encode.height &= !1;
        Ok(Job {
            source: source.to_owned(),
            video_stream: track.index,
            duration_ms: media
                .duration_ms
                .ok_or(PlanError::BadMedia("unknown length"))?,
            encoder: chosen.info,
            encode,
            tone,
            audio,
            source_range: track.colour.range,
        })
    }

    /// FFmpeg's arguments for one run: write segments numbered from `start_segment` into `dir`.
    pub fn args(
        &self,
        dir: &Path,
        start_segment: u32,
        segment_secs: u32,
        run: &str,
    ) -> Vec<OsString> {
        let start_secs = u64::from(start_segment) * u64::from(segment_secs);
        let ten_bit = self.encode.bit_depth > 8;
        let tail = tail_filters(self.encoder, ten_bit);
        let range = if self.source_range == ColourRange::Full {
            "pc"
        } else {
            "tv"
        };
        let (w, h) = (self.encode.width, self.encode.height);
        let filter = match &self.tone {
            Tone::ToSdr { cube } => sdr_filter(cube, w, h, range, &tail),
            Tone::KeepSdr => format!("scale={w}:{h}:flags=bicubic,{tail}"),
            Tone::KeepPq | Tone::KeepHlg => format!(
                "scale={w}:{h}:flags=bicubic+accurate_rnd+full_chroma_int:in_color_matrix=bt2020nc:out_color_matrix=bt2020nc:in_range={range}:out_range=tv,{DROP_DYNAMIC},{tail}"
            ),
        };
        let mut a: Vec<OsString> = Vec::new();
        let mut text = |list: &[&str]| a.extend(list.iter().map(OsString::from));
        text(&[
            "-hide_banner",
            "-nostdin",
            "-v",
            "error",
            "-y",
            "-progress",
            "pipe:1",
            "-stats_period",
            "0.5",
        ]);
        let device = self.encoder.device_args();
        a.extend(device.iter().map(OsString::from));
        if self.encoder.backend == crate::Backend::VideoToolbox {
            a.extend(["-hwaccel", "videotoolbox"].map(OsString::from));
        }
        a.extend(["-protocol_whitelist", "file,pipe"].map(OsString::from));
        if start_secs > 0 {
            a.push("-ss".into());
            a.push(start_secs.to_string().into());
        }
        a.push("-i".into());
        a.push(self.source.clone().into());
        a.extend(["-map".into(), format!("0:{}", self.video_stream).into()]);
        match self.audio {
            AudioStep::None => a.push("-an".into()),
            AudioStep::Copy { stream } => {
                a.extend(["-map".into(), format!("0:{stream}").into()]);
                a.extend(["-c:a", "copy"].map(OsString::from));
            }
            AudioStep::Encode {
                stream,
                codec,
                channels,
            } => {
                let (name, kbps) = audio_encoder(codec).unwrap_or(("aac", 128));
                a.extend(["-map".into(), format!("0:{stream}").into()]);
                a.extend([
                    "-c:a".into(),
                    name.into(),
                    "-ac".into(),
                    channels.to_string().into(),
                ]);
                let rate = kbps.min(u32::from(channels) * 96).max(96);
                a.extend(["-b:a".into(), format!("{rate}k").into()]);
            }
        }
        // The source's title and comments would go into the init segment, and from there to anyone who
        // can read the session's output (SRV-060 checked: they did). Chapters can name things too. This also
        // drops the sound track's language tag. Nothing reads it from this output today.
        a.extend(["-map_metadata", "-1", "-map_chapters", "-1"].map(OsString::from));
        a.extend(["-vf".into(), OsString::from(filter)]);
        a.extend(
            self.encoder
                .encode_args(self.encode.bitrate_kbps, ten_bit)
                .iter()
                .map(OsString::from),
        );
        let tags: &[&str] = match self.tone {
            Tone::ToSdr { .. } => &TAGS_709,
            Tone::KeepPq => &TAGS_PQ,
            Tone::KeepHlg => &TAGS_HLG,
            Tone::KeepSdr => &[],
        };
        a.extend(tags.iter().map(OsString::from));
        a.push("-force_key_frames".into());
        a.push(format!("expr:gte(t,n_forced*{segment_secs})").into());
        // Timestamps follow the film, so a restart after a seek lines up with the playlist.
        if start_secs > 0 {
            a.extend(["-output_ts_offset".into(), start_secs.to_string().into()]);
        }
        a.extend(["-f", "hls", "-hls_time"].map(OsString::from));
        a.push(segment_secs.to_string().into());
        a.extend(
            [
                "-hls_list_size",
                "0",
                "-hls_playlist_type",
                "event",
                "-hls_segment_type",
                "fmp4",
                // Without this a segment's own timestamp restarts at 0 on every run, and a player
                // can't line a seek up with the playlist.
                "-hls_segment_options",
                "movflags=+frag_discont",
            ]
            .map(OsString::from),
        );
        a.extend(["-start_number".into(), start_segment.to_string().into()]);
        a.extend([
            "-hls_fmp4_init_filename".into(),
            format!("init-{run}.mp4").into(),
        ]);
        a.push("-hls_segment_filename".into());
        a.push(hls_path(&dir.join("seg%05d.m4s")));
        a.extend(["-hls_flags", "independent_segments+temp_file"].map(OsString::from));
        a.push(hls_path(&dir.join(format!("run-{run}.m3u8"))));
        a
    }
}

/// A path as FFmpeg's HLS muxer needs it. The muxer puts the init segment beside the playlist by
/// looking for the playlist's last `/`, and only `/`. So on Windows, a path written with `\` sent
/// `init-r1.mp4` to the server's working folder instead, and the session waited for it until it
/// timed out (found by the Windows CI job, SRV-285). Windows reads `/` as a separator too.
fn hls_path(path: &Path) -> OsString {
    if cfg!(windows) {
        forward_slashes(&path.to_string_lossy()).into()
    } else {
        path.as_os_str().to_owned()
    }
}

/// Every `\` turned into `/`, except in a `\\?\` path, which Windows reads literally.
fn forward_slashes(path: &str) -> String {
    if path.starts_with(r"\\?\") {
        path.to_owned()
    } else {
        path.replace('\\', "/")
    }
}

const TAGS_709: [&str; 8] = [
    "-color_primaries",
    "bt709",
    "-color_trc",
    "bt709",
    "-colorspace",
    "bt709",
    "-color_range",
    "tv",
];
const TAGS_PQ: [&str; 8] = [
    "-color_primaries",
    "bt2020",
    "-color_trc",
    "smpte2084",
    "-colorspace",
    "bt2020nc",
    "-color_range",
    "tv",
];
const TAGS_HLG: [&str; 8] = [
    "-color_primaries",
    "bt2020",
    "-color_trc",
    "arib-std-b67",
    "-colorspace",
    "bt2020nc",
    "-color_range",
    "tv",
];

/// Dolby Vision and HDR10+ data can't apply to the re-encoded picture. Static metadata stays.
const DROP_DYNAMIC: &str = "sidedata=mode=delete:type=DYNAMIC_HDR_PLUS,sidedata=mode=delete:type=DOVI_METADATA,sidedata=mode=delete:type=DOVI_RPU_BUFFER";
/// All of it goes for SDR. A mastering box left on an SDR stream tells a player the wrong thing:
/// the spike saw it happen when these weren't deleted.
const DROP_ALL_HDR: &str = "sidedata=mode=delete:type=MASTERING_DISPLAY_METADATA,sidedata=mode=delete:type=CONTENT_LIGHT_LEVEL,sidedata=mode=delete:type=DYNAMIC_HDR_PLUS,sidedata=mode=delete:type=DOVI_METADATA,sidedata=mode=delete:type=DOVI_RPU_BUFFER";

pub(crate) fn audio_encoder(codec: AudioCodec) -> Option<(&'static str, u32)> {
    match codec {
        AudioCodec::Aac => Some(("aac", 256)),
        AudioCodec::Eac3 => Some(("eac3", 640)),
        AudioCodec::Ac3 => Some(("ac3", 640)),
        AudioCodec::Opus => Some(("libopus", 256)),
        _ => None,
    }
}

/// The filters at the end of a chain: the encoder's pixel format, and hardware upload if it needs it.
pub fn tail_filters(encoder: EncoderInfo, ten_bit: bool) -> String {
    let format = format!("format={}", encoder.input_format(ten_bit));
    match encoder.backend {
        crate::Backend::Vaapi => format!("{format},hwupload"),
        crate::Backend::QuickSync => format!("{format},hwupload=extra_hw_frames=64"),
        _ => format,
    }
}

/// HDR to SDR, ending in `tail`. Reads Y'CbCr BT.2020 as `range`, scales in the source's own
/// brightness code, applies the cube in 16-bit RGB, then writes BT.709 limited range.
///
/// The tags are set by hand at each step because the frames still claim PQ after the cube, and an
/// untagged `scale` must not convert anything. `gbrp16le` measured as good as float and twice as
/// fast in the spike.
pub fn sdr_filter(cube: &Path, w: u32, h: u32, range: &str, tail: &str) -> String {
    format!(
        "{DROP_ALL_HDR},scale={w}:{h}:flags=bicubic:in_color_matrix=bt2020nc:in_range={range},format=gbrp16le,lut3d=file={}:interp=tetrahedral,setparams=color_primaries=bt709:color_trc=bt709:colorspace=gbr:range=pc,scale=flags=bilinear:out_color_matrix=bt709:out_range=tv,{tail},setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709:range=tv",
        escape_filter_value(&cube.to_string_lossy())
    )
}

/// Escapes a value for FFmpeg's filter syntax: once for the option, once for the graph.
pub fn escape_filter_value(value: &str) -> String {
    let mut once = String::new();
    for c in value.chars() {
        if matches!(c, '\\' | '\'' | ':') {
            once.push('\\');
        }
        once.push(c);
    }
    let mut twice = String::new();
    for c in once.chars() {
        if matches!(c, '\\' | '\'' | ',' | ';' | '[' | ']' | ' ') {
            twice.push('\\');
        }
        twice.push(c);
    }
    twice
}

/// Reads the brightest the first frame's metadata claims: the mastering display's peak if it says,
/// else MaxCLL. `None` if it says neither. `core_mediainfo` doesn't carry this yet.
pub fn parse_claimed_peak(ffprobe_json: &str) -> Option<u32> {
    let json: serde_json::Value = serde_json::from_str(ffprobe_json).ok()?;
    let side = json["frames"][0]["side_data_list"].as_array()?;
    let mastering = side.iter().find_map(|s| {
        let text = s["max_luminance"].as_str()?;
        let (n, d) = text.split_once('/')?;
        let (n, d): (f64, f64) = (n.parse().ok()?, d.parse().ok()?);
        (d > 0.0 && n > 0.0).then(|| (n / d).round() as u32)
    });
    mastering.or_else(|| {
        side.iter().find_map(|s| {
            let v = s["max_content"].as_u64()?;
            (v > 0).then_some(v as u32)
        })
    })
}

/// How long each of the two ffprobe runs in [`probe_source`] may take.
pub const PROBE_LIMIT: std::time::Duration = std::time::Duration::from_secs(20);

/// Runs ffprobe for the facts a plan needs. Returns the parsed media and the claimed peak.
///
/// There are two runs, because `-select_streams` narrows `-show_streams` too. The first frame's data goes
/// into the parser as `frames`, because HDR10+ only shows there, and so does the ST 2086 or MaxCLL that
/// tells an untagged HDR10 file from SDR. Without it, that file would plan as SDR with nothing to show
/// it went wrong. Files are untrusted, so the output has a size limit and only local files can be read.
pub async fn probe_source(
    tools: &crate::FfmpegTools,
    source: &Path,
) -> Result<(MediaInfo, Option<u32>), crate::FfmpegError> {
    let bad = |e: String| crate::FfmpegError::BadOutput(e);
    let path = source.as_os_str();
    let most = core_mediainfo::ffprobe::MAX_INPUT_BYTES as u64;
    let run = async |view: &[&str]| {
        let mut args: Vec<&std::ffi::OsStr> = ["-v", "error", "-of", "json"]
            .iter()
            .chain(view)
            .chain(&["-protocol_whitelist", "file", "-i"])
            .map(std::ffi::OsStr::new)
            .collect();
        args.push(path);
        crate::ffmpeg::capture_bounded(&tools.ffprobe, args, PROBE_LIMIT, most)
            .await?
            .ok_or_else(|| bad("ffprobe wrote too much".to_owned()))
    };
    let streams = run(&["-show_format", "-show_streams"]).await?;
    let frames = run(&[
        "-select_streams",
        "v:0",
        "-show_frames",
        "-read_intervals",
        "%+#1",
    ])
    .await?;
    let media = core_mediainfo::ffprobe::parse(&with_first_frame(&streams.stdout, &frames.stdout))
        .map_err(|e| bad(format!("{e:?}")))?;
    Ok((media, parse_claimed_peak(&frames.stdout)))
}

/// The first run's JSON with the second run's `frames` in it. If either isn't JSON, the first as it
/// is, for the parser to judge.
fn with_first_frame(streams: &str, frames: &str) -> String {
    let (Ok(mut whole), Ok(extra)) = (
        serde_json::from_str::<serde_json::Value>(streams),
        serde_json::from_str::<serde_json::Value>(frames),
    ) else {
        return streams.to_owned();
    };
    if let (Some(whole), Some(list)) = (whole.as_object_mut(), extra.get("frames")) {
        whole.insert("frames".to_owned(), list.clone());
    }
    whole.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encoders::{CANDIDATES, EncoderResult, EncoderStatus};
    use crate::ffmpeg::{BuildInfo, Licence};
    use core_decision::{ExpectedOutput, Picture};
    use core_mediainfo::{ColourTags, DolbyVision, Hdr, VideoTrack};
    use std::collections::BTreeSet;

    fn encoder(name: &str) -> EncoderInfo {
        *CANDIDATES.iter().find(|e| e.name == name).unwrap()
    }

    fn report(tone_map: Result<(), String>) -> SelfTest {
        let working = |name: &str, ten_bit| EncoderResult {
            info: encoder(name),
            status: EncoderStatus::Working {
                fps: 300.0,
                psnr_db: 40.0,
            },
            ten_bit,
        };
        SelfTest {
            build: BuildInfo {
                version: "9.0.2".into(),
                licence: Licence::Lgpl,
                configuration: String::new(),
                encoders: BTreeSet::new(),
                filters: BTreeSet::new(),
                muxers: BTreeSet::new(),
            },
            encoders: vec![
                working("h264_videotoolbox", false),
                working("libopenh264", false),
            ],
            tone_map,
            audio: vec![AudioCodec::Aac],
            can_package: true,
            plain_remux: Ok(()),
            dv_rewrite: Err("not tested here".into()),
            matroska_stream: Err("not tested here".into()),
            plain_matroska: Err("not tested here".into()),
        }
    }

    fn media(hdr: Hdr) -> MediaInfo {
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
                hdr,
                colour: ColourTags::default(),
            }],
            audio: vec![],
            subtitles: vec![],
        }
    }

    fn encode(codec: VideoCodec, bit_depth: u8) -> Encode {
        Encode {
            codec,
            width: 1920,
            height: 1080,
            bitrate_kbps: 8000,
            bit_depth,
        }
    }

    fn plan(video: VideoAction) -> PlaybackPlan {
        PlaybackPlan {
            status: PlanStatus::Ready,
            engine: Some("e".into()),
            version: Some("main".into()),
            delivery: Delivery::Transcode {
                container: Container::FragmentedMp4Hls,
            },
            video,
            audio: AudioAction::None,
            subtitles: SubAction::Off,
            subtitle_error: None,
            display_request: None,
            expected: ExpectedOutput {
                picture: Picture::Sdr,
                atmos: false,
                channels: 2,
            },
            ladder_step: 5,
            reasons: vec![],
            alternatives: vec![],
            decision_rules_version: 1,
        }
    }

    const PQ: Hdr = Hdr {
        transfer: Transfer::Pq,
        hdr10plus: Some(false),
        dolby_vision: None,
    };

    fn tone_map_plan() -> PlaybackPlan {
        plan(VideoAction::ToneMap {
            to: ToneMapTarget::Sdr,
            encode: encode(VideoCodec::H264, 8),
        })
    }

    #[test]
    fn a_tone_map_plan_becomes_a_job_with_hardware_first() {
        let d = tempfile::tempdir().unwrap();
        let j = Job::from_plan(
            &tone_map_plan(),
            &media(PQ),
            &report(Ok(())),
            Path::new("/m.mkv"),
            Some(1000),
            d.path(),
        )
        .unwrap();
        assert_eq!(j.encoder.name, "h264_videotoolbox");
        assert!(
            matches!(&j.tone, Tone::ToSdr { cube } if cube.ends_with("sdr-from-pq-1000-v1.cube"))
        );
    }

    #[test]
    fn profile_5_is_refused_whatever_the_plan_says() {
        let d = tempfile::tempdir().unwrap();
        let hdr = Hdr {
            transfer: Transfer::Pq,
            hdr10plus: Some(false),
            dolby_vision: Some(DolbyVision::from_config(5, 6, 0, true, false)),
        };
        let err = Job::from_plan(
            &tone_map_plan(),
            &media(hdr),
            &report(Ok(())),
            Path::new("/m.mkv"),
            None,
            d.path(),
        )
        .unwrap_err();
        assert!(matches!(err, PlanError::NeedsReshaper), "{err}");
    }

    #[test]
    fn hdr_at_8_bits_with_no_tone_map_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let p = plan(VideoAction::Transcode {
            encode: encode(VideoCodec::H264, 8),
        });
        let err = Job::from_plan(
            &p,
            &media(PQ),
            &report(Ok(())),
            Path::new("/m.mkv"),
            None,
            d.path(),
        )
        .unwrap_err();
        assert!(matches!(err, PlanError::BadMedia(_)), "{err}");
    }

    #[test]
    fn no_encoder_or_a_failed_tone_map_gives_a_route_to_report_or_a_reason() {
        let d = tempfile::tempdir().unwrap();
        let p = plan(VideoAction::Transcode {
            encode: encode(VideoCodec::Hevc, 10),
        });
        let err = Job::from_plan(
            &p,
            &media(PQ),
            &report(Ok(())),
            Path::new("/m.mkv"),
            None,
            d.path(),
        )
        .unwrap_err();
        assert_eq!(
            err.failed_route(),
            Some(FailedRoute::VideoEncode {
                codec: VideoCodec::Hevc
            })
        );
        let err = Job::from_plan(
            &tone_map_plan(),
            &media(PQ),
            &report(Err("no lut3d".into())),
            Path::new("/m.mkv"),
            None,
            d.path(),
        )
        .unwrap_err();
        assert!(matches!(err, PlanError::ToneMapBroken(_)));
    }

    #[test]
    fn plans_for_other_routes_are_not_sessions() {
        let d = tempfile::tempdir().unwrap();
        let mut p = tone_map_plan();
        p.delivery = Delivery::DirectPlay;
        assert!(matches!(
            Job::from_plan(
                &p,
                &media(PQ),
                &report(Ok(())),
                Path::new("/m.mkv"),
                None,
                d.path()
            ),
            Err(PlanError::NotATranscode)
        ));
        let mut p = tone_map_plan();
        p.video = VideoAction::ToneMap {
            to: ToneMapTarget::Hdr10,
            encode: encode(VideoCodec::Hevc, 10),
        };
        assert!(matches!(
            Job::from_plan(
                &p,
                &media(PQ),
                &report(Ok(())),
                Path::new("/m.mkv"),
                None,
                d.path()
            ),
            Err(PlanError::NotBuilt(_))
        ));
    }

    /// One run's whole command, pinned. Colour traps live in these words. Unix only, because the
    /// segment path's separator differs on Windows.
    #[cfg(unix)]
    #[test]
    fn golden_arguments_for_a_seek_with_tone_map() {
        let job = Job {
            source: "/media/film.mkv".into(),
            video_stream: 0,
            duration_ms: 60_000,
            encoder: encoder("h264_videotoolbox"),
            encode: encode(VideoCodec::H264, 8),
            tone: Tone::ToSdr {
                cube: "/c/x.cube".into(),
            },
            audio: AudioStep::Encode {
                stream: 1,
                codec: AudioCodec::Aac,
                channels: 2,
            },
            source_range: ColourRange::Limited,
        };
        let line: Vec<String> = job
            .args(Path::new("/s"), 3, 4, "r1")
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let line = line.join(" ");
        assert_eq!(
            line,
            "-hide_banner -nostdin -v error -y -progress pipe:1 -stats_period 0.5 -hwaccel videotoolbox -protocol_whitelist file,pipe -ss 12 -i /media/film.mkv -map 0:0 -map 0:1 -c:a aac -ac 2 -b:a 192k -map_metadata -1 -map_chapters -1 -vf sidedata=mode=delete:type=MASTERING_DISPLAY_METADATA,sidedata=mode=delete:type=CONTENT_LIGHT_LEVEL,sidedata=mode=delete:type=DYNAMIC_HDR_PLUS,sidedata=mode=delete:type=DOVI_METADATA,sidedata=mode=delete:type=DOVI_RPU_BUFFER,scale=1920:1080:flags=bicubic:in_color_matrix=bt2020nc:in_range=tv,format=gbrp16le,lut3d=file=/c/x.cube:interp=tetrahedral,setparams=color_primaries=bt709:color_trc=bt709:colorspace=gbr:range=pc,scale=flags=bilinear:out_color_matrix=bt709:out_range=tv,format=nv12,setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709:range=tv -c:v h264_videotoolbox -b:v 8000k -bf 0 -color_primaries bt709 -color_trc bt709 -colorspace bt709 -color_range tv -force_key_frames expr:gte(t,n_forced*4) -output_ts_offset 12 -f hls -hls_time 4 -hls_list_size 0 -hls_playlist_type event -hls_segment_type fmp4 -hls_segment_options movflags=+frag_discont -start_number 3 -hls_fmp4_init_filename init-r1.mp4 -hls_segment_filename /s/seg%05d.m4s -hls_flags independent_segments+temp_file /s/run-r1.m3u8"
        );
    }

    #[test]
    fn the_known_colour_traps_stay_out_of_the_chain() {
        let f = sdr_filter(Path::new("/c/x.cube"), 1920, 1080, "tv", "format=nv12");
        assert!(!f.contains("flags=unstable"));
        assert!(
            !f.contains("out_transfer"),
            "the scale filter's default tone-map clips"
        );
        assert!(!f.contains("tonemap"));
        assert!(f.contains("MASTERING_DISPLAY_METADATA"));
        let a = f.find("format=gbrp16le").unwrap();
        assert!(a < f.find("lut3d").unwrap());
    }

    #[test]
    fn paths_are_escaped_for_the_filter_syntax() {
        assert_eq!(escape_filter_value("/plain/path.cube"), "/plain/path.cube");
        assert_eq!(escape_filter_value("/a b,c"), "/a\\ b\\,c");
        assert_eq!(escape_filter_value("/a:b"), "/a\\\\:b");
        assert_eq!(escape_filter_value("/it's"), "/it\\\\\\'s");
    }

    #[test]
    fn the_claimed_peak_prefers_the_mastering_display() {
        let both = r#"{"frames":[{"side_data_list":[{"max_luminance":"40000000/10000"},{"max_content":1000}]}]}"#;
        assert_eq!(parse_claimed_peak(both), Some(4000));
        let cll = r#"{"frames":[{"side_data_list":[{"max_content":1200}]}]}"#;
        assert_eq!(parse_claimed_peak(cll), Some(1200));
        assert_eq!(parse_claimed_peak(r#"{"frames":[{}]}"#), None);
        assert_eq!(parse_claimed_peak("not json"), None);
    }

    #[test]
    fn hls_paths_use_forward_slashes_for_the_muxer() {
        assert_eq!(
            forward_slashes(r"C:\Users\runner\Temp\s1\run-r1.m3u8"),
            "C:/Users/runner/Temp/s1/run-r1.m3u8"
        );
        assert_eq!(forward_slashes("/s/run-r1.m3u8"), "/s/run-r1.m3u8");
        assert_eq!(forward_slashes(r"\\?\C:\s\x.m3u8"), r"\\?\C:\s\x.m3u8");
        let out = hls_path(Path::new("/s/run-r1.m3u8"));
        assert_eq!(out, OsString::from("/s/run-r1.m3u8"));
    }
}
