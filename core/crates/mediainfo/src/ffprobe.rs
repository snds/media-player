//! ffprobe's JSON to [`MediaInfo`]. Expects the output of
//! `ffprobe -print_format json -show_format -show_streams`, plus a `frames` list from
//! `-show_frames -read_intervals %+#1 -select_streams v:0` if the caller wants HDR10+ detection.
//! See core/scripts/capture-probe-fixtures.py. Without `frames`, `hdr10plus` is `None`, and ST 2086
//! or MaxCLL can only be found if the stream itself carries them.

use crate::{
    AudioCodec, AudioTrack, ColourRange, ColourTags, Container, DolbyVision, DvKind, Hdr, Matrix,
    MediaInfo, Primaries, Rational, SubFormat, SubtitleTrack, Transfer, VideoCodec, VideoTrack,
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

/// A record naming a profile on the wrong codec, such as profile 8 on AV1, is kept as `Other`, so
/// the decision falls back to the base layer rather than promising a profile the stream can't be.
fn dolby_vision(stream: &Map<String, Value>, codec: VideoCodec) -> Option<DolbyVision> {
    let record = side_data(stream)
        .find(|s| text(s, "side_data_type").is_some_and(|t| t.contains("DOVI configuration")))?;
    let small = |key| unsigned(record, key).and_then(|n| u8::try_from(n).ok());
    let mut dv = DolbyVision::from_config(
        small("dv_profile")?,
        small("dv_level").unwrap_or(0),
        small("dv_bl_signal_compatibility_id").unwrap_or(0),
        flag(record, "rpu_present_flag"),
        flag(record, "el_present_flag"),
    );
    if !dv.fits(codec) {
        dv.kind = DvKind::Other;
    }
    Some(dv)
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

/// A number ffprobe may write as a fraction, such as `max_luminance` `10000000/10000`.
fn fraction_is_zero(o: &Map<String, Value>, key: &str) -> bool {
    let top = match o.get(key) {
        Some(Value::String(s)) => s.split('/').next().and_then(|n| n.parse::<f64>().ok()),
        Some(Value::Number(n)) => n.as_f64(),
        _ => None,
    };
    top == Some(0.0)
}

/// One side-data entry that says how bright the master or the content is. A value of zero means the
/// encoder had nothing to say, so it's no evidence of anything.
fn says_how_bright(entry: &Map<String, Value>) -> bool {
    let kind = text(entry, "side_data_type").unwrap_or("");
    if kind.contains("Mastering display metadata") {
        !fraction_is_zero(entry, "max_luminance")
    } else if kind.contains("Content light level metadata") {
        !fraction_is_zero(entry, "max_content")
    } else {
        false
    }
}

/// ST 2086 or MaxCLL, on the stream or on the first frame, if the caller asked for frames.
fn has_hdr_metadata(stream: &Map<String, Value>, root: &Map<String, Value>) -> bool {
    let frames = root.get("frames").and_then(Value::as_array);
    side_data(stream).any(says_how_bright)
        || frames
            .into_iter()
            .flatten()
            .filter_map(Value::as_object)
            .any(|frame| side_data(frame).any(says_how_bright))
}

/// The brightness coding, and whether it had to be inferred. No evidence means SDR. Bit depth is
/// never evidence: plenty of 10-bit files are SDR. A tag that says SDR is believed, whatever
/// metadata sits next to it.
fn transfer(stream: &Map<String, Value>, root: &Map<String, Value>) -> (Transfer, bool) {
    match text(stream, "color_transfer") {
        Some("smpte2084") => (Transfer::Pq, false),
        Some("arib-std-b67") => (Transfer::Hlg, false),
        None | Some("" | "unknown" | "unspecified" | "reserved")
            if has_hdr_metadata(stream, root) =>
        {
            (Transfer::Pq, true)
        }
        _ => (Transfer::Sdr, false),
    }
}

fn colour_tags(stream: &Map<String, Value>, pq_inferred: bool) -> ColourTags {
    let primaries = match text(stream, "color_primaries") {
        Some("bt709") => Primaries::Bt709,
        Some("bt470bg" | "smpte170m" | "smpte240m") => Primaries::Bt601,
        Some("bt2020") => Primaries::Bt2020,
        Some("smpte431" | "smpte432") => Primaries::P3,
        None | Some("" | "unknown" | "unspecified" | "reserved") => Primaries::Unspecified,
        Some(_) => Primaries::Other,
    };
    let matrix = match text(stream, "color_space") {
        Some("bt709") => Matrix::Bt709,
        Some("bt470bg" | "smpte170m") => Matrix::Bt601,
        Some("bt2020nc") => Matrix::Bt2020Ncl,
        Some("bt2020c") => Matrix::Bt2020Cl,
        Some("ictcp") => Matrix::Ictcp,
        Some("gbr") => Matrix::Rgb,
        None | Some("" | "unknown" | "unspecified" | "reserved") => Matrix::Unspecified,
        Some(_) => Matrix::Other,
    };
    let range = match text(stream, "color_range") {
        Some("tv") => ColourRange::Limited,
        Some("pc") => ColourRange::Full,
        _ => ColourRange::Unspecified,
    };
    ColourTags {
        primaries,
        matrix,
        range,
        pq_inferred,
    }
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
    let (transfer, pq_inferred) = transfer(stream, root);
    let codec = video_codec(text(stream, "codec_name").unwrap_or(""));
    VideoTrack {
        index,
        codec,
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
            dolby_vision: dolby_vision(stream, codec),
        },
        colour: colour_tags(stream, pq_inferred),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ColourRange, DvBaseLayer, DvKind, Matrix, Primaries};
    use serde_json::json;

    fn video(stream: Value, frames: Value) -> VideoTrack {
        let mut stream = stream;
        let fields = stream.as_object_mut().unwrap();
        fields.insert("codec_type".to_owned(), json!("video"));
        fields.insert("codec_name".to_owned(), json!("hevc"));
        fields.insert("pix_fmt".to_owned(), json!("yuv420p10le"));
        let probe = json!({"format": {}, "streams": [stream], "frames": frames});
        parse(&probe.to_string()).unwrap().video.remove(0)
    }

    fn side(kinds: &[&str]) -> Value {
        let list: Vec<Value> = kinds.iter().map(|k| json!({"side_data_type": k})).collect();
        json!(list)
    }

    const ST2086: &str = "Mastering display metadata";
    const MAXCLL: &str = "Content light level metadata";

    /// Spike rows 5k and O4: HDR10 with its transfer tag missing.
    #[test]
    fn st_2086_or_maxcll_with_no_transfer_tag_is_evidence_of_pq() {
        for kinds in [&[ST2086][..], &[MAXCLL], &[ST2086, MAXCLL]] {
            for transfer in [json!({}), json!({"color_transfer": "unknown"})] {
                // On the first frame.
                let t = video(transfer.clone(), json!([{"side_data_list": side(kinds)}]));
                assert_eq!(t.hdr.transfer, Transfer::Pq, "{kinds:?}");
                assert!(t.colour.pq_inferred);
                // On the stream.
                let mut stream = transfer.clone();
                stream["side_data_list"] = side(kinds);
                let t = video(stream, json!([]));
                assert_eq!(t.hdr.transfer, Transfer::Pq, "{kinds:?}");
                assert!(t.colour.pq_inferred);
            }
        }
    }

    /// Spike rows 5l and 5m, and what macOS does: 10-bit alone never means HDR.
    #[test]
    fn no_evidence_means_sdr() {
        let t = video(json!({}), json!([]));
        assert_eq!(t.bit_depth, 10);
        assert_eq!(t.hdr.transfer, Transfer::Sdr);
        assert!(!t.colour.pq_inferred);
        let t = video(
            json!({}),
            json!([{"side_data_list": side(&["H.26[45] User Data"])}]),
        );
        assert_eq!(t.hdr.transfer, Transfer::Sdr);
    }

    #[test]
    fn a_transfer_tag_is_believed_over_the_metadata() {
        let frames = json!([{"side_data_list": side(&[ST2086])}]);
        let t = video(json!({"color_transfer": "bt709"}), frames.clone());
        assert_eq!(t.hdr.transfer, Transfer::Sdr);
        assert!(!t.colour.pq_inferred);
        let t = video(json!({"color_transfer": "arib-std-b67"}), frames.clone());
        assert_eq!(t.hdr.transfer, Transfer::Hlg);
        assert!(!t.colour.pq_inferred);
        let t = video(json!({"color_transfer": "smpte2084"}), frames);
        assert_eq!(t.hdr.transfer, Transfer::Pq);
        assert!(!t.colour.pq_inferred);
    }

    /// An encoder that wrote zeros had nothing to say.
    #[test]
    fn metadata_full_of_zeros_is_no_evidence() {
        let empty = json!([{"side_data_list": [
            {"side_data_type": MAXCLL, "max_content": 0, "max_average": 0},
            {"side_data_type": ST2086, "max_luminance": "0/10000"},
        ]}]);
        assert_eq!(video(json!({}), empty).hdr.transfer, Transfer::Sdr);
        let real = json!([{"side_data_list": [
            {"side_data_type": ST2086, "max_luminance": "10000000/10000"},
        ]}]);
        assert_eq!(video(json!({}), real).hdr.transfer, Transfer::Pq);
    }

    #[test]
    fn primaries_matrix_and_range_are_recorded_and_never_guessed() {
        let t = video(
            json!({"color_primaries": "bt709", "color_space": "bt709", "color_range": "pc"}),
            json!([]),
        );
        assert_eq!(t.colour.primaries, Primaries::Bt709);
        assert_eq!(t.colour.matrix, Matrix::Bt709);
        assert_eq!(t.colour.range, ColourRange::Full);
        let t = video(
            json!({"color_primaries": "smpte432", "color_space": "ictcp", "color_range": "tv"}),
            json!([]),
        );
        assert_eq!(t.colour.primaries, Primaries::P3);
        assert_eq!(t.colour.matrix, Matrix::Ictcp);
        assert_eq!(t.colour.range, ColourRange::Limited);
        let t = video(
            json!({"color_primaries": "unknown", "color_space": "unknown", "color_range": "unknown"}),
            json!([]),
        );
        assert_eq!(t.colour.primaries, Primaries::Unspecified);
        assert_eq!(t.colour.matrix, Matrix::Unspecified);
        assert_eq!(t.colour.range, ColourRange::Unspecified);
    }

    /// Spike row O1: frame tags say PQ BT.2020 on profile 5, and the tags are no help. Only the
    /// profile counts, whatever else the record or the tags say, or if they say nothing.
    #[test]
    fn profile_5_comes_from_the_record_never_the_tags() {
        for tags in [
            json!({"color_transfer": "smpte2084", "color_primaries": "bt2020"}),
            json!({"color_transfer": "bt709"}),
            json!({}),
        ] {
            for compat in [0, 1, 6] {
                let mut stream = tags.clone();
                stream["side_data_list"] = json!([{
                    "side_data_type": "DOVI configuration record",
                    "dv_profile": 5,
                    "dv_bl_signal_compatibility_id": compat,
                }]);
                let dv = video(stream, json!([])).hdr.dolby_vision.unwrap();
                assert_eq!(dv.kind, DvKind::P5);
                assert_eq!(dv.base_layer(), DvBaseLayer::None);
            }
        }
    }
}
