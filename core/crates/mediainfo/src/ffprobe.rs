//! ffprobe's JSON to [`MediaInfo`]. Expects the output of
//! `ffprobe -print_format json -show_format -show_streams`, plus a `frames` list from
//! `-show_frames -read_intervals %+#1 -select_streams v:0` if the caller wants HDR10+ detection.
//! See core/scripts/capture-probe-fixtures.py. Without `frames`, `hdr10plus` is `None`.

use crate::{
    AudioCodec, AudioTrack, Container, DolbyVision, Hdr, MediaInfo, Rational, SubFormat,
    SubtitleTrack, Transfer, VideoCodec, VideoTrack,
};
use serde_json::{Map, Value};
use std::fmt;

/// A hostile file could carry huge metadata. Real files come nowhere near this.
pub const MAX_INPUT_BYTES: usize = 8 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ParseError {
    TooLarge,
    NotJson,
    /// ffprobe found nothing playable, as for an MP4 with a broken index.
    NoStreams,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ParseError::TooLarge => "probe output is too large",
            ParseError::NotJson => "probe output is not JSON",
            ParseError::NoStreams => "the file has no streams",
        })
    }
}

impl std::error::Error for ParseError {}

fn text<'a>(o: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    o.get(key)?.as_str()
}

/// ffprobe writes some numbers as strings, and others as numbers.
fn number(o: &Map<String, Value>, key: &str) -> Option<f64> {
    match o.get(key)? {
        Value::String(s) => s.parse().ok(),
        Value::Number(n) => n.as_f64(),
        _ => None,
    }
    .filter(|n: &f64| n.is_finite())
}

fn unsigned(o: &Map<String, Value>, key: &str) -> Option<u32> {
    number(o, key)
        .filter(|n| *n >= 0.0 && *n <= f64::from(u32::MAX))
        .map(|n| n as u32)
}

fn flag(o: &Map<String, Value>, key: &str) -> bool {
    number(o, key).is_some_and(|n| n != 0.0)
}

fn kbps(bits_per_second: f64) -> Option<u32> {
    let kbps = (bits_per_second / 1000.0).round();
    (kbps >= 0.0 && kbps <= f64::from(u32::MAX)).then_some(kbps as u32)
}

fn tags(stream: &Map<String, Value>) -> Option<&Map<String, Value>> {
    stream.get("tags")?.as_object()
}

/// MP4 and TS report `bit_rate`. MKV keeps it in a `BPS` tag, written by mkvmerge.
fn stream_kbps(stream: &Map<String, Value>) -> Option<u32> {
    number(stream, "bit_rate")
        .or_else(|| number(tags(stream)?, "BPS"))
        .and_then(kbps)
}

fn language(stream: &Map<String, Value>) -> Option<String> {
    let language = text(tags(stream)?, "language")?;
    (language != "und").then(|| language.to_owned())
}

fn rational(s: &str) -> Option<Rational> {
    let (num, den) = s.split_once('/')?;
    let (num, den): (u32, u32) = (num.parse().ok()?, den.parse().ok()?);
    (num > 0 && den > 0).then_some(Rational { num, den })
}

fn bit_depth(stream: &Map<String, Value>) -> u8 {
    let from_format = text(stream, "pix_fmt").and_then(|f| {
        [("16", 16), ("14", 14), ("12", 12), ("10", 10), ("9", 9)]
            .into_iter()
            .find(|(digits, _)| f.contains(digits))
            .map(|(_, depth)| depth)
    });
    from_format
        .or_else(|| unsigned(stream, "bits_per_raw_sample").and_then(|b| u8::try_from(b).ok()))
        .unwrap_or(8)
}

fn container(format: &Map<String, Value>) -> Container {
    let name = text(format, "format_name").unwrap_or("");
    let family: Vec<&str> = name.split(',').collect();
    if family.contains(&"matroska") || family.contains(&"webm") {
        // ffprobe calls both "matroska,webm". The file name tells them apart.
        let is_webm =
            text(format, "filename").is_some_and(|f| f.to_ascii_lowercase().ends_with(".webm"));
        if is_webm {
            Container::WebM
        } else {
            Container::Matroska
        }
    } else if family.contains(&"mp4") || family.contains(&"mov") {
        Container::Mp4
    } else if family.contains(&"mpegts") {
        Container::MpegTs
    } else {
        Container::Other
    }
}

fn side_data(stream: &Map<String, Value>) -> impl Iterator<Item = &Map<String, Value>> {
    stream
        .get("side_data_list")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
}

fn dolby_vision(stream: &Map<String, Value>) -> Option<DolbyVision> {
    let record = side_data(stream)
        .find(|s| text(s, "side_data_type").is_some_and(|t| t.contains("DOVI configuration")))?;
    let small = |key| unsigned(record, key).and_then(|n| u8::try_from(n).ok());
    Some(DolbyVision::from_config(
        small("dv_profile")?,
        small("dv_level").unwrap_or(0),
        small("dv_bl_signal_compatibility_id").unwrap_or(0),
        flag(record, "rpu_present_flag"),
        flag(record, "el_present_flag"),
    ))
}

/// HDR10+ shows only in frame side data, if the caller asked for frames at all.
fn hdr10plus(root: &Map<String, Value>) -> Option<bool> {
    let frames = root.get("frames")?.as_array()?;
    let found = frames.iter().filter_map(Value::as_object).any(|frame| {
        side_data(frame)
            .any(|s| text(s, "side_data_type").is_some_and(|t| t.contains("SMPTE2094-40")))
    });
    Some(found)
}

fn video_codec(name: &str) -> VideoCodec {
    match name {
        "h264" => VideoCodec::H264,
        "hevc" => VideoCodec::Hevc,
        "av1" => VideoCodec::Av1,
        "vp9" => VideoCodec::Vp9,
        "vp8" => VideoCodec::Vp8,
        "mpeg2video" => VideoCodec::Mpeg2,
        "mpeg4" => VideoCodec::Mpeg4,
        "vc1" | "wmv3" => VideoCodec::Vc1,
        _ => VideoCodec::Other,
    }
}

fn video_track(stream: &Map<String, Value>, root: &Map<String, Value>, index: u32) -> VideoTrack {
    let transfer = match text(stream, "color_transfer") {
        Some("smpte2084") => Transfer::Pq,
        Some("arib-std-b67") => Transfer::Hlg,
        _ => Transfer::Sdr,
    };
    VideoTrack {
        index,
        codec: video_codec(text(stream, "codec_name").unwrap_or("")),
        profile: text(stream, "profile").map(str::to_owned),
        level: number(stream, "level")
            .map(|n| n as i32)
            .filter(|n| *n >= 0),
        width: unsigned(stream, "width").unwrap_or(0),
        height: unsigned(stream, "height").unwrap_or(0),
        bit_depth: bit_depth(stream),
        frame_rate: text(stream, "r_frame_rate").and_then(rational),
        bit_rate_kbps: stream_kbps(stream),
        hdr: Hdr {
            transfer,
            hdr10plus: hdr10plus(root),
            dolby_vision: dolby_vision(stream),
        },
    }
}

fn audio_track(
    stream: &Map<String, Value>,
    disposition: &Map<String, Value>,
    index: u32,
) -> AudioTrack {
    let profile = text(stream, "profile");
    let names = |needle: &str| profile.is_some_and(|p| p.contains(needle));
    let codec = match text(stream, "codec_name").unwrap_or("") {
        "aac" => AudioCodec::Aac,
        "ac3" => AudioCodec::Ac3,
        "eac3" => AudioCodec::Eac3,
        "truehd" => AudioCodec::TrueHd,
        "dts" if names("DTS-HD MA") => AudioCodec::DtsHdMa,
        "dts" if names("DTS-HD HRA") => AudioCodec::DtsHdHra,
        "dts" => AudioCodec::Dts,
        "flac" => AudioCodec::Flac,
        "opus" => AudioCodec::Opus,
        "vorbis" => AudioCodec::Vorbis,
        "mp3" => AudioCodec::Mp3,
        "alac" => AudioCodec::Alac,
        name if name.starts_with("pcm_") => AudioCodec::Pcm,
        _ => AudioCodec::Other,
    };
    AudioTrack {
        index,
        codec,
        profile: profile.map(str::to_owned),
        channels: unsigned(stream, "channels").map_or(0, |n| u8::try_from(n).unwrap_or(u8::MAX)),
        sample_rate_hz: unsigned(stream, "sample_rate"),
        bit_rate_kbps: stream_kbps(stream),
        atmos: names("Atmos"),
        dts_x: names("DTS:X"),
        language: language(stream),
        default: flag(disposition, "default"),
        commentary: flag(disposition, "comment"),
    }
}

fn subtitle_track(
    stream: &Map<String, Value>,
    disposition: &Map<String, Value>,
    index: u32,
) -> SubtitleTrack {
    let format = match text(stream, "codec_name").unwrap_or("") {
        "subrip" | "srt" => SubFormat::Srt,
        "webvtt" => SubFormat::WebVtt,
        "ass" | "ssa" => SubFormat::Ass,
        "mov_text" => SubFormat::MovText,
        "ttml" => SubFormat::Ttml,
        "eia_608" => SubFormat::Cea608,
        "hdmv_pgs_subtitle" => SubFormat::Pgs,
        "dvd_subtitle" => SubFormat::VobSub,
        "dvb_subtitle" => SubFormat::Dvb,
        _ => SubFormat::Other,
    };
    SubtitleTrack {
        index,
        format,
        language: language(stream),
        default: flag(disposition, "default"),
        forced: flag(disposition, "forced"),
        hearing_impaired: flag(disposition, "hearing_impaired"),
    }
}

pub fn parse(json: &str) -> Result<MediaInfo, ParseError> {
    if json.len() > MAX_INPUT_BYTES {
        return Err(ParseError::TooLarge);
    }
    let root: Value = serde_json::from_str(json).map_err(|_| ParseError::NotJson)?;
    let root = root.as_object().ok_or(ParseError::NotJson)?;
    let empty = Map::new();
    let format = root
        .get("format")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    let mut info = MediaInfo {
        container: container(format),
        duration_ms: number(format, "duration")
            .filter(|d| *d >= 0.0 && *d < 1e12)
            .map(|d| (d * 1000.0).round() as u64),
        bit_rate_kbps: number(format, "bit_rate").and_then(kbps),
        video: Vec::new(),
        audio: Vec::new(),
        subtitles: Vec::new(),
    };
    let streams = root.get("streams").and_then(Value::as_array);
    for stream in streams.into_iter().flatten().filter_map(Value::as_object) {
        let index = unsigned(stream, "index").unwrap_or(0);
        let disposition = stream
            .get("disposition")
            .and_then(Value::as_object)
            .unwrap_or(&empty);
        match text(stream, "codec_type") {
            // Cover art is a "video" stream of one picture. It isn't what the person plays.
            Some("video") if !flag(disposition, "attached_pic") => {
                info.video.push(video_track(stream, root, index));
            }
            Some("audio") => info.audio.push(audio_track(stream, disposition, index)),
            Some("subtitle") => info
                .subtitles
                .push(subtitle_track(stream, disposition, index)),
            _ => {}
        }
    }
    if info.video.is_empty() && info.audio.is_empty() && info.subtitles.is_empty() {
        return Err(ParseError::NoStreams);
    }
    Ok(info)
}
