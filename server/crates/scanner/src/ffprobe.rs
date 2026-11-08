//! The real probe: runs `ffprobe` as a separate process, once per file.
//!
//! Media files are untrusted, so a bad one can only crash this child, and it can't reach the
//! network: the protocol allow-list holds to local files, even with an owner-supplied build.
//! SRV-248 plans a long-lived helper to remove the start-up cost of one process per file.

use std::path::{Path, PathBuf};
use std::process::Stdio;

use mp_db::NewStream;
use mp_metadata::EmbeddedTags;
use serde::Deserialize;
use tokio::io::AsyncReadExt;
use tokio::process::Command;

use crate::{Probe, ProbeError, ProbeReport};

/// Stored when a probe outlasts its time limit.
pub(crate) const TIMEOUT_CODE: &str = "timeout";
const UNREADABLE_CODE: &str = "unreadable";
const BAD_OUTPUT_CODE: &str = "bad_output";
const TOO_MUCH_OUTPUT_CODE: &str = "output_too_large";

/// A hostile file could carry huge metadata. Real files come nowhere near this.
const MAX_OUTPUT_BYTES: u64 = 8 * 1024 * 1024;

/// Probes files with an `ffprobe` program at a configured path.
pub struct FfprobeProbe {
    program: PathBuf,
}

impl FfprobeProbe {
    /// `program` comes from the `scan.ffprobe_path` setting. The PATH is never searched.
    pub fn new(program: PathBuf) -> Self {
        Self { program }
    }
}

#[async_trait::async_trait]
impl Probe for FfprobeProbe {
    async fn probe(&self, path: &Path) -> Result<ProbeReport, ProbeError> {
        let mut command = Command::new(&self.program);
        command
            .args([
                "-v",
                "error",
                "-print_format",
                "json",
                "-show_format",
                "-show_streams",
            ])
            .args(["-protocol_whitelist", "file", "-i"])
            .arg(path)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            // stderr quotes the file name and could fill a pipe, so it goes nowhere.
            .stderr(Stdio::null())
            // Dropping the future, which is how timeouts work, kills the process.
            .kill_on_drop(true);
        // Don't hand server settings, such as a database password, to a child.
        for (name, _) in std::env::vars_os() {
            if name.to_string_lossy().starts_with(mp_config::ENV_PREFIX) {
                command.env_remove(name);
            }
        }
        let mut child = command.spawn().map_err(|_| ProbeError::ToolUnavailable)?;
        let stdout = child.stdout.take().ok_or(ProbeError::ToolUnavailable)?;
        let mut output = Vec::new();
        stdout
            .take(MAX_OUTPUT_BYTES + 1)
            .read_to_end(&mut output)
            .await
            .map_err(|_| ProbeError::File(UNREADABLE_CODE))?;
        if output.len() as u64 > MAX_OUTPUT_BYTES {
            return Err(ProbeError::File(TOO_MUCH_OUTPUT_CODE));
        }
        let status = child
            .wait()
            .await
            .map_err(|_| ProbeError::ToolUnavailable)?;
        if !status.success() {
            return Err(ProbeError::File(UNREADABLE_CODE));
        }
        parse_output(&output)
    }
}

#[derive(Deserialize)]
struct Output {
    #[serde(default)]
    format: Format,
    #[serde(default)]
    streams: Vec<Stream>,
}

#[derive(Deserialize, Default)]
struct Format {
    format_name: Option<String>,
    duration: Option<String>,
    bit_rate: Option<String>,
    /// The container's own tags. Anything but text is ignored, so an odd value can't spoil
    /// the whole probe.
    #[serde(default)]
    tags: serde_json::Map<String, serde_json::Value>,
}

#[derive(Deserialize, Default)]
struct Stream {
    index: i64,
    codec_type: Option<String>,
    codec_name: Option<String>,
    profile: Option<String>,
    width: Option<i64>,
    height: Option<i64>,
    channels: Option<i64>,
    sample_rate: Option<String>,
    bits_per_raw_sample: Option<String>,
    pix_fmt: Option<String>,
    color_transfer: Option<String>,
    color_primaries: Option<String>,
    #[serde(default)]
    disposition: Disposition,
    #[serde(default)]
    tags: Tags,
    #[serde(default)]
    side_data_list: Vec<SideData>,
}

#[derive(Deserialize, Default)]
struct Disposition {
    #[serde(default)]
    default: i64,
    #[serde(default)]
    forced: i64,
}

#[derive(Deserialize, Default)]
struct Tags {
    language: Option<String>,
    title: Option<String>,
}

#[derive(Deserialize, Default)]
struct SideData {
    dv_profile: Option<i64>,
    dv_level: Option<i64>,
}

fn parse_output(output: &[u8]) -> Result<ProbeReport, ProbeError> {
    let parsed: Output =
        serde_json::from_slice(output).map_err(|_| ProbeError::File(BAD_OUTPUT_CODE))?;
    let tags = EmbeddedTags::from_pairs(
        parsed
            .format
            .tags
            .iter()
            .filter_map(|(name, value)| Some((name.as_str(), value.as_str()?))),
    );
    Ok(ProbeReport {
        tags,
        container: parsed.format.format_name,
        duration_ms: parsed
            .format
            .duration
            .as_deref()
            .and_then(|d| d.parse::<f64>().ok())
            .filter(|d| d.is_finite() && *d >= 0.0)
            .map(|d| (d * 1000.0).round() as i64),
        bit_rate_kbps: parsed
            .format
            .bit_rate
            .as_deref()
            .and_then(|b| b.parse::<i64>().ok())
            .map(|b| b / 1000),
        streams: parsed.streams.into_iter().map(stream_row).collect(),
    })
}

fn stream_row(stream: Stream) -> NewStream {
    let dv = stream
        .side_data_list
        .iter()
        .find(|s| s.dv_profile.is_some());
    NewStream {
        stream_index: stream.index,
        kind: stream.codec_type.unwrap_or_else(|| "unknown".to_string()),
        codec: stream.codec_name,
        profile: stream.profile,
        language: stream.tags.language.filter(|l| l != "und"),
        title: stream.tags.title,
        width: stream.width,
        height: stream.height,
        channels: stream.channels,
        sample_rate_hz: stream.sample_rate.and_then(|r| r.parse().ok()),
        bit_depth: stream
            .bits_per_raw_sample
            .and_then(|b| b.parse().ok())
            .or_else(|| {
                stream
                    .pix_fmt
                    .as_deref()
                    .and_then(bit_depth_from_pixel_format)
            }),
        color_transfer: stream.color_transfer,
        color_primaries: stream.color_primaries,
        dv_profile: dv.and_then(|d| d.dv_profile),
        dv_level: dv.and_then(|d| d.dv_level),
        is_default: stream.disposition.default != 0,
        is_forced: stream.disposition.forced != 0,
    }
}

/// `yuv420p10le` gives 10. Formats with no number after the `p` give `None`.
fn bit_depth_from_pixel_format(format: &str) -> Option<i64> {
    let trimmed = format
        .strip_suffix("le")
        .or_else(|| format.strip_suffix("be"))
        .unwrap_or(format);
    let digits: String = trimmed
        .chars()
        .rev()
        .take_while(char::is_ascii_digit)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let before = trimmed.len().checked_sub(digits.len() + 1)?;
    (trimmed.as_bytes().get(before) == Some(&b'p'))
        .then(|| digits.parse().ok())
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tracks_hdr_and_dolby_vision() {
        let json = br#"{
          "streams": [
            {"index":0,"codec_type":"video","codec_name":"hevc","profile":"Main 10","width":3840,
             "height":2160,"pix_fmt":"yuv420p10le","color_transfer":"smpte2084",
             "color_primaries":"bt2020","disposition":{"default":1,"forced":0},
             "side_data_list":[{"side_data_type":"DOVI configuration record","dv_profile":8,"dv_level":6}]},
            {"index":1,"codec_type":"audio","codec_name":"truehd","channels":6,"sample_rate":"48000",
             "tags":{"language":"eng","title":"Main"},"disposition":{"default":1,"forced":0}},
            {"index":2,"codec_type":"subtitle","codec_name":"subrip",
             "tags":{"language":"und"},"disposition":{"default":0,"forced":1}}
          ],
          "format": {"format_name":"matroska,webm","duration":"60.040000","bit_rate":"52000000",
                     "tags":{"TITLE":"Low Tide","LAW_RATING":"TV-14","odd":7,"ENCODER":"x"}}
        }"#;
        let report = parse_output(json).unwrap();
        assert_eq!(report.tags.title.as_deref(), Some("Low Tide"));
        assert_eq!(report.tags.rating.as_deref(), Some("TV-14"));
        assert_eq!(report.container.as_deref(), Some("matroska,webm"));
        assert_eq!(report.duration_ms, Some(60_040));
        assert_eq!(report.bit_rate_kbps, Some(52_000));
        let video = &report.streams[0];
        assert_eq!((video.dv_profile, video.dv_level), (Some(8), Some(6)));
        assert_eq!(video.bit_depth, Some(10));
        assert_eq!(video.color_transfer.as_deref(), Some("smpte2084"));
        assert!(video.is_default);
        let audio = &report.streams[1];
        assert_eq!(
            (audio.channels, audio.sample_rate_hz),
            (Some(6), Some(48_000))
        );
        assert_eq!(audio.language.as_deref(), Some("eng"));
        let subtitle = &report.streams[2];
        assert_eq!(subtitle.language, None, "und means no language");
        assert!(subtitle.is_forced);
    }

    #[test]
    fn garbage_output_is_a_file_error_and_missing_fields_are_fine() {
        assert!(matches!(
            parse_output(b"not json"),
            Err(ProbeError::File(BAD_OUTPUT_CODE))
        ));
        assert_eq!(parse_output(b"{}").unwrap(), ProbeReport::default());
        let weird = br#"{"format":{"duration":"N/A","bit_rate":"x"},"streams":[{"index":0}]}"#;
        let report = parse_output(weird).unwrap();
        assert_eq!(report.duration_ms, None);
        assert_eq!(report.streams[0].kind, "unknown");
    }

    #[test]
    fn bit_depth_comes_from_pixel_format_names() {
        assert_eq!(bit_depth_from_pixel_format("yuv420p10le"), Some(10));
        assert_eq!(bit_depth_from_pixel_format("yuv420p12be"), Some(12));
        assert_eq!(bit_depth_from_pixel_format("yuv420p"), None);
        assert_eq!(bit_depth_from_pixel_format("nv12"), None);
    }

    #[tokio::test]
    async fn a_missing_program_is_a_tool_error_and_not_a_file_error() {
        let probe = FfprobeProbe::new(PathBuf::from("/no/such/program"));
        let result = probe.probe(Path::new("/tmp/a.mkv")).await;
        assert!(matches!(result, Err(ProbeError::ToolUnavailable)));
    }
}
