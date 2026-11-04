//! Stand-in for core `capabilities`: the typed report, three-valued facts, the TV model table.
use crate::mediainfo::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tri { Yes, No, Unknown }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Provenance { Probe, ModelTable, UserOverride, Default }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fact<T> { pub value: T, pub state: Tri, pub source: Provenance }
impl<T> Fact<T> {
    pub fn yes(value: T, source: Provenance) -> Self { Fact { value, state: Tri::Yes, source } }
    pub fn no(value: T, source: Provenance) -> Self { Fact { value, state: Tri::No, source } }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SurfaceId { Tvos, Ios, Macos, AndroidTv, FireOs, AndroidMobile, Webos, Tizen, Vega, Web, Windows, Linux, CastReceiver }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EngineId { AvPlayer, NativePipeline, Media3, Mpv, Mse, Html5Video, AvPlay, Vega, Cast }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Bitstream { Ac3, Eac3, Eac3Joc, Dts, DtsHdMa, TrueHd, Mat }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AudioRoute { HdmiDirect, HdmiArc, HdmiEarc, Spdif, Bluetooth, Speaker, Headphones, Unknown }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SwitchPolicy { None, SeamlessOnly, Allowed, UserPrefOff }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VideoDecodeFact { pub codec: VideoCodec, pub max_width: u32, pub max_height: u32, pub max_fps: f32, pub max_depth: u8, pub max_level: Option<f32>, pub hw: bool, pub state: Tri, pub source: Provenance }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EngineCaps {
    pub engine: EngineId, pub containers: Vec<Fact<Container>>, pub video: Vec<VideoDecodeFact>, pub hdr_decode: Vec<Fact<HdrFormat>>,
    pub audio_decode: Vec<Fact<AudioCodec>>, pub subtitle_render: Vec<Fact<SubFormat>>, pub can_signal_dv: Fact<bool>,
    pub dv_profiles: Vec<u8>, pub max_bitrate: Option<u64>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DisplayMode { pub width: u32, pub height: u32, pub refresh: Rational, pub range: HdrFormat }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DisplayReport { pub hdr_accepted: Vec<Fact<HdrFormat>>, pub current: DisplayMode, pub modes: Vec<DisplayMode>, pub switching: SwitchPolicy, pub match_rate: bool, pub match_range: bool }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AudioReport { pub route: AudioRoute, pub passthrough: Vec<Fact<Bitstream>>, pub pcm_max_channels: u8, pub spatial: Tri }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NetworkReport { pub remote: bool, pub metered: bool, pub throughput: Option<u64> }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeviceCaps {
    pub surface: SurfaceId, pub model: String, pub model_year: u16, pub os: String, pub ram_mb: u32,
    pub engines: Vec<EngineCaps>, pub display: DisplayReport, pub audio_out: AudioReport, pub network: NetworkReport,
    pub quirks_applied: Vec<String>, pub caps_version: u32,
}

fn c(v: Container) -> Fact<Container> { Fact::yes(v, Provenance::ModelTable) }
fn a(v: AudioCodec) -> Fact<AudioCodec> { Fact::yes(v, Provenance::ModelTable) }
fn sf(v: SubFormat) -> Fact<SubFormat> { Fact::yes(v, Provenance::ModelTable) }
fn h(v: HdrFormat) -> Fact<HdrFormat> { Fact::yes(v, Provenance::ModelTable) }
fn vd(codec: VideoCodec, w: u32, he: u32, fps: f32, depth: u8) -> VideoDecodeFact {
    VideoDecodeFact { codec, max_width: w, max_height: he, max_fps: fps, max_depth: depth, max_level: None, hw: true, state: Tri::Yes, source: Provenance::ModelTable }
}

/// Model table in the shape TVW-034 will use. Rows come from research/surfaces/smart-tv.md section A.3.
pub fn model_table(surface: SurfaceId, year: u16, model: &str) -> DeviceCaps {
    let mut audio = vec![a(AudioCodec::Aac), a(AudioCodec::Ac3), a(AudioCodec::Eac3), a(AudioCodec::Mp3), a(AudioCodec::Opus), a(AudioCodec::Flac), a(AudioCodec::Pcm)];
    let mut hdr = vec![h(HdrFormat::Sdr), h(HdrFormat::Hdr10), h(HdrFormat::Hlg)];
    let mut dv_profiles = vec![];
    let mut quirks = vec![];
    let mut containers = vec![c(Container::Mp4), c(Container::FmP4Hls), c(Container::MpegTs)];
    let mut video = vec![vd(VideoCodec::H264, 3840, 2160, 60.0, 8), vd(VideoCodec::Hevc, 3840, 2160, 60.0, 10), vd(VideoCodec::Vp9, 3840, 2160, 60.0, 10)];
    let mut engine = EngineId::Html5Video;
    match surface {
        SurfaceId::Tizen => {
            engine = EngineId::AvPlay;
            hdr.push(h(HdrFormat::Hdr10Plus));
            containers.push(c(Container::Mkv));
            quirks.push("samsung.no_dv".to_owned());
            quirks.push("samsung.h264_mse_fhd".to_owned());
            if year >= 2025 { quirks.push("samsung.no_vc1".to_owned()); }
            if year < 2023 { video.retain(|v| v.codec != VideoCodec::Av1); }
            if year >= 2021 { video.push(vd(VideoCodec::Av1, 3840, 2160, 60.0, 10)); }
        }
        SurfaceId::Webos => {
            hdr.push(h(HdrFormat::DolbyVision));
            dv_profiles = vec![5, 8];
            containers.push(c(Container::Mkv));
            video.push(vd(VideoCodec::Av1, 3840, 2160, 60.0, 10));
            if year >= 2023 && (model.contains("OLED") || model.contains("QNED85")) { audio.push(Fact { value: AudioCodec::Dts, state: Tri::Unknown, source: Provenance::ModelTable }); quirks.push("lg.dts_probe".to_owned()); }
        }
        SurfaceId::Vega => {
            engine = EngineId::Vega;
            hdr.push(h(HdrFormat::Hdr10Plus));
            containers.push(c(Container::Mkv));
            containers.push(c(Container::Webm));
            video.push(vd(VideoCodec::Av1, 3840, 2160, 60.0, 10));
            quirks.push("vega.no_dv".to_owned());
        }
        _ => {}
    }
    let current = DisplayMode { width: 3840, height: 2160, refresh: Rational { n: 60, d: 1 }, range: HdrFormat::Sdr };
    DeviceCaps {
        surface, model: model.to_owned(), model_year: year, os: String::new(), ram_mb: 1536,
        engines: vec![EngineCaps {
            engine, containers, video, hdr_decode: hdr.clone(), audio_decode: audio,
            subtitle_render: vec![sf(SubFormat::WebVtt), sf(SubFormat::Ttml)],
            can_signal_dv: Fact::yes(!dv_profiles.is_empty(), Provenance::ModelTable), dv_profiles, max_bitrate: Some(120_000_000),
        }],
        display: DisplayReport { hdr_accepted: hdr, modes: vec![current.clone()], current, switching: SwitchPolicy::None, match_rate: false, match_range: true },
        audio_out: AudioReport { route: AudioRoute::Unknown, passthrough: vec![Fact { value: Bitstream::Eac3, state: Tri::Unknown, source: Provenance::ModelTable }], pcm_max_channels: 2, spatial: Tri::Unknown },
        network: NetworkReport { remote: false, metered: false, throughput: None },
        quirks_applied: quirks, caps_version: 1,
    }
}

/// core/02 section 2.2 rule 3: the model table beats the probe on TV web, Unknown stays Unknown.
pub fn merge_probe(table: &mut DeviceCaps, probe: &[(String, bool)]) {
    for (key, yes) in probe {
        match key.split_once(':') {
            Some(("video", name)) => {
                for e in &mut table.engines { for v in &mut e.video {
                    if format!("{:?}", v.codec).eq_ignore_ascii_case(name) && v.state == Tri::Unknown {
                        v.state = if *yes { Tri::Yes } else { Tri::No }; v.source = Provenance::Probe;
                    }
                }}
            }
            Some(("audio", name)) => {
                for e in &mut table.engines { for f in &mut e.audio_decode {
                    if format!("{:?}", f.value).eq_ignore_ascii_case(name) && f.state == Tri::Unknown {
                        f.state = if *yes { Tri::Yes } else { Tri::No }; f.source = Provenance::Probe;
                    }
                }}
            }
            _ => {}
        }
    }
    table.caps_version += 1;
}
