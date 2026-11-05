//! What one device can do (CORE-040, E4): decoders, the screen, the audio chain and each engine.
//! Every fact says Yes, No or Unknown, and where it came from (core/02 section 2).
//!
//! **An entry that isn't listed means No.** A probe that couldn't tell must list it as Unknown.
//! What Unknown means for a decision is the decision crate's job (core/02 section 2.2 rule 1).

use core_mediainfo::{AudioCodec, Container, Rational, SubFormat, VideoCodec};
use serde::{Deserialize, Serialize};

/// Bump when the wire form changes, so server and device notice.
pub const CAPS_SCHEMA_VERSION: u32 = 3;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Tri {
    Yes,
    No,
    Unknown,
}

/// Where a fact came from, weakest first.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
pub enum Provenance {
    Default,
    Probe,
    ModelTable,
    UserOverride,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Fact<T> {
    pub value: T,
    pub state: Tri,
    pub source: Provenance,
}

impl<T> Fact<T> {
    pub fn new(value: T, state: Tri, source: Provenance) -> Fact<T> {
        Fact {
            value,
            state,
            source,
        }
    }

    /// The fact that wins when two sources disagree: user override, then model table, then probe,
    /// then default (core/02 section 2.2 rule 3). A tie keeps `self`.
    pub fn stronger(self, other: Fact<T>) -> Fact<T> {
        if other.source > self.source {
            other
        } else {
            self
        }
    }
}

impl Fact<bool> {
    /// Nobody has checked this, so nobody can say. What a device report without the fact means.
    pub fn not_checked() -> Fact<bool> {
        Fact::new(false, Tri::Unknown, Provenance::Default)
    }

    /// Nobody says this is possible, which counts as No.
    pub fn not_claimed() -> Fact<bool> {
        Fact::new(false, Tri::No, Provenance::Default)
    }
}

/// The answer for `value` in a list of facts. Not listed means No, with a Default source.
pub fn lookup<T: PartialEq>(facts: &[Fact<T>], value: &T) -> (Tri, Provenance) {
    facts
        .iter()
        .find(|f| &f.value == value)
        .map_or((Tri::No, Provenance::Default), |f| (f.state, f.source))
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum DeviceClass {
    App,
    CastReceiver,
    AirPlayReceiver,
}

#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct DeviceModel {
    pub make: String,
    pub model: String,
    pub os_version: String,
}

/// What can be asked of the HDMI chain or panel. Dolby Vision here means the screen accepts it at
/// all. Which profiles an engine can feed it is [`DvProfileCap`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum HdrFormat {
    Hdr10,
    Hdr10Plus,
    Hlg,
    DolbyVision,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum DvProfileCap {
    P5,
    P7,
    P8_1,
    P8_4,
    P10,
}

/// What an engine can tone-map to SDR by itself, on the device, without the server. `DvP5` means it
/// applies the Dolby Vision reshaping first. Tone-mapping that base layer without reshaping leaves
/// hues about 85 degrees off (spikes/colour-scenarios/RESULT.md, row O3), so that doesn't count.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum ToneMapSource {
    Hdr10,
    Hlg,
    DvP5,
}

/// Compressed formats sent untouched to a receiver.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Bitstream {
    Ac3,
    Eac3,
    Eac3Joc,
    Dts,
    DtsHdMa,
    TrueHd,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum DecodePath {
    Hardware,
    Software,
}

/// One codec an engine can decode, up to these limits. `max_bit_depth` is what separates Main from
/// Main 10, VP9 profile 0 from 2, and H.264 High from High 10.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct VideoDecodeFact {
    pub codec: VideoCodec,
    pub max_bit_depth: u8,
    pub max_width: u32,
    pub max_height: u32,
    pub max_fps: u32,
    /// As the probe's `level`. `None` means no known limit.
    pub max_level: Option<i32>,
    pub path: DecodePath,
    pub state: Tri,
    pub source: Provenance,
}

/// What an engine must do to play a Matroska stream the server writes as it goes. fMP4 has no place
/// for TrueHD that players accept, so this is the route that keeps TrueHD next to a picture the
/// server had to repackage. No real device has answered these yet. Unknown means try, with the
/// fallback in core/02 section 5.3 ready.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct MatroskaStreamCaps {
    /// Keeps playing a stream with no known size and no seek index, over HTTP.
    pub reads: Fact<bool>,
    /// Finds the Dolby Vision configuration in Matroska and gives the decoder Dolby Vision samples.
    pub dolby_vision: Fact<bool>,
    /// Reads TrueHD from Matroska with its real channel count, and passes it through whole. The
    /// SRV-002 spike saw ExoPlayer report TrueHD in fMP4 as 2 channels.
    pub truehd: Fact<bool>,
}

impl MatroskaStreamCaps {
    /// Nobody says this engine can, which counts as No.
    pub fn not_claimed() -> MatroskaStreamCaps {
        let no = || Fact::new(false, Tri::No, Provenance::Default);
        MatroskaStreamCaps {
            reads: no(),
            dolby_vision: no(),
            truehd: no(),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct EngineCaps {
    /// `avplayer`, `mpv`, `media3` and so on (core/02 section 5).
    pub engine: String,
    pub containers: Vec<Fact<Container>>,
    pub matroska_stream: MatroskaStreamCaps,
    /// Pairs this engine refuses even though it takes each half alone: HEVC in TS on Cast.
    pub refused_pairs: Vec<(Container, VideoCodec)>,
    pub video: Vec<VideoDecodeFact>,
    /// What the decoder can read. The screen's side is in [`DisplayCapsReport`].
    pub hdr_decode: Vec<Fact<HdrFormat>>,
    pub dv_profiles: Vec<Fact<DvProfileCap>>,
    /// Containers Dolby Vision survives in. Empty means any this engine reads.
    pub dv_containers: Vec<Container>,
    /// Compressed DV samples reach HDMI. On Apple: enqueue, don't decode.
    pub can_signal_dv: Fact<bool>,
    pub client_tone_map: Vec<Fact<ToneMapSource>>,
    /// Rewrites HLG as PQ on the device, for a screen that takes HDR10 and not HLG.
    #[serde(default = "Fact::not_claimed")]
    pub client_hlg_to_pq: Fact<bool>,
    /// Converts BT.2020 primaries to BT.709 on the device, keeping the rest of the signal.
    #[serde(default = "Fact::not_claimed")]
    pub client_primaries_to_709: Fact<bool>,
    pub audio_decode: Vec<Fact<AudioCodec>>,
    /// This engine's audio path can make Dolby MAT, which on Apple means AVFoundation.
    pub can_emit_mat: Fact<bool>,
    pub subtitle_render: Vec<Fact<SubFormat>>,
    pub max_bitrate_kbps: Option<Fact<u32>>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum DynamicRange {
    Sdr,
    Hdr10,
    Hlg,
    DolbyVision,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct DisplayMode {
    pub width: u32,
    pub height: u32,
    pub refresh: Rational,
    pub dynamic_range: DynamicRange,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum SwitchPolicy {
    /// No app can switch modes. The TV may follow the content by itself.
    None,
    SeamlessOnly,
    Allowed,
    UserPrefOff,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum DisplaySource {
    HdmiEdid,
    BuiltInPanel,
    OsReported,
    Unknown,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct DisplayCapsReport {
    /// What the screen accepts right now, given the OS settings.
    pub hdr_accepted: Vec<Fact<HdrFormat>>,
    /// Something between the player and the screen turns HDR into a proper SDR picture when the
    /// screen is SDR (CORE-164, DR-57). Stays Unknown until the device check D1 passes on that
    /// platform (spikes/colour-scenarios/RESULT.md). A report without this fact says Unknown.
    #[serde(default = "Fact::not_checked")]
    pub converts_hdr_for_sdr: Fact<bool>,
    pub current: DisplayMode,
    pub modes: Vec<DisplayMode>,
    pub switching: SwitchPolicy,
    pub peak_nits: Option<Fact<u16>>,
    pub source: DisplaySource,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum AudioRoute {
    HdmiDirect,
    HdmiArc,
    HdmiEarc,
    Spdif,
    Bluetooth,
    AirPlay,
    Speaker,
    Headphones,
    CastReceiver,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct AudioOutputReport {
    pub route: AudioRoute,
    pub passthrough: Vec<Fact<Bitstream>>,
    pub pcm_max_channels: Fact<u8>,
    /// Head-tracked or virtual Atmos on phones, AirPods and Mac speakers.
    pub spatial: Fact<bool>,
    /// The route takes Dolby MAT. It only helps with an engine that [can make it](EngineCaps).
    pub mat_available: Fact<bool>,
    pub latency_ms: Option<u16>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct DeviceCaps {
    pub schema_version: u32,
    /// `tvos`, `android-tv`, `webos` and so on, from core/05.
    pub surface: String,
    pub device_class: DeviceClass,
    pub model: DeviceModel,
    /// In order of preference.
    pub engines: Vec<EngineCaps>,
    pub display: DisplayCapsReport,
    pub audio_out: AudioOutputReport,
    pub quirks_applied: Vec<String>,
    pub probed_at_ms: u64,
    /// Goes up whenever a re-probe changes something.
    pub caps_version: u32,
}

impl DeviceCaps {
    /// Apply the limits a receiver has whatever a probe says (core/02 section 2.4). The decision
    /// engine calls this first, so a probe can't talk a Cast device into MKV.
    pub fn with_fixed_limits(&self) -> DeviceCaps {
        let mut caps = self.clone();
        match caps.device_class {
            DeviceClass::App => {}
            DeviceClass::CastReceiver => {
                for engine in &mut caps.engines {
                    let containers = [
                        Container::Mp4,
                        Container::WebM,
                        Container::MpegTs,
                        Container::FragmentedMp4Hls,
                    ];
                    engine.containers.retain(|f| containers.contains(&f.value));
                    if !engine
                        .refused_pairs
                        .contains(&(Container::MpegTs, VideoCodec::Hevc))
                    {
                        engine
                            .refused_pairs
                            .push((Container::MpegTs, VideoCodec::Hevc));
                    }
                    let subtitles = [SubFormat::WebVtt, SubFormat::Ttml, SubFormat::Cea608];
                    engine
                        .subtitle_render
                        .retain(|f| subtitles.contains(&f.value));
                    engine.dv_profiles.retain(|f| f.value == DvProfileCap::P5);
                    engine.dv_containers = vec![Container::Mp4, Container::FragmentedMp4Hls];
                    engine.matroska_stream = MatroskaStreamCaps::not_claimed();
                }
            }
            DeviceClass::AirPlayReceiver => {
                for engine in &mut caps.engines {
                    engine
                        .containers
                        .retain(|f| f.value == Container::FragmentedMp4Hls);
                    engine
                        .subtitle_render
                        .retain(|f| f.value == SubFormat::WebVtt);
                    engine.matroska_stream = MatroskaStreamCaps::not_claimed();
                }
            }
        }
        caps
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fact<T>(value: T, state: Tri) -> Fact<T> {
        Fact::new(value, state, Provenance::Probe)
    }

    fn caps(class: DeviceClass) -> DeviceCaps {
        let mode = DisplayMode {
            width: 3840,
            height: 2160,
            refresh: Rational::new(60, 1),
            dynamic_range: DynamicRange::Sdr,
        };
        DeviceCaps {
            schema_version: CAPS_SCHEMA_VERSION,
            surface: "test".to_owned(),
            device_class: class,
            model: DeviceModel::default(),
            engines: vec![EngineCaps {
                engine: "e".to_owned(),
                containers: vec![
                    fact(Container::Matroska, Tri::Yes),
                    fact(Container::Mp4, Tri::Yes),
                    fact(Container::FragmentedMp4Hls, Tri::Yes),
                ],
                matroska_stream: MatroskaStreamCaps {
                    reads: fact(true, Tri::Yes),
                    dolby_vision: fact(true, Tri::Yes),
                    truehd: fact(true, Tri::Yes),
                },
                refused_pairs: vec![],
                video: vec![VideoDecodeFact {
                    codec: VideoCodec::Hevc,
                    max_bit_depth: 10,
                    max_width: 3840,
                    max_height: 2160,
                    max_fps: 60,
                    max_level: None,
                    path: DecodePath::Hardware,
                    state: Tri::Yes,
                    source: Provenance::Probe,
                }],
                hdr_decode: vec![fact(HdrFormat::Hdr10, Tri::Yes)],
                dv_profiles: vec![
                    fact(DvProfileCap::P5, Tri::Yes),
                    fact(DvProfileCap::P8_1, Tri::Yes),
                ],
                dv_containers: vec![],
                can_signal_dv: fact(true, Tri::Yes),
                client_tone_map: vec![],
                client_hlg_to_pq: Fact::not_claimed(),
                client_primaries_to_709: Fact::not_claimed(),
                audio_decode: vec![fact(AudioCodec::Aac, Tri::Yes)],
                can_emit_mat: fact(false, Tri::No),
                subtitle_render: vec![
                    fact(SubFormat::Ass, Tri::Yes),
                    fact(SubFormat::WebVtt, Tri::Yes),
                ],
                max_bitrate_kbps: Some(fact(100_000, Tri::Yes)),
            }],
            display: DisplayCapsReport {
                hdr_accepted: vec![fact(HdrFormat::DolbyVision, Tri::Yes)],
                converts_hdr_for_sdr: Fact::not_checked(),
                current: mode,
                modes: vec![mode],
                switching: SwitchPolicy::Allowed,
                peak_nits: None,
                source: DisplaySource::HdmiEdid,
            },
            audio_out: AudioOutputReport {
                route: AudioRoute::HdmiDirect,
                passthrough: vec![fact(Bitstream::TrueHd, Tri::Unknown)],
                pcm_max_channels: fact(8, Tri::Yes),
                spatial: fact(false, Tri::No),
                mat_available: fact(false, Tri::No),
                latency_ms: None,
            },
            quirks_applied: vec![],
            probed_at_ms: 0,
            caps_version: 1,
        }
    }

    #[test]
    fn the_schema_survives_a_json_round_trip() {
        let c = caps(DeviceClass::App);
        let json = serde_json::to_string(&c).unwrap();
        assert_eq!(serde_json::from_str::<DeviceCaps>(&json).unwrap(), c);
    }

    /// An older device doesn't send the DR-57 facts. Missing them must never read as Yes.
    #[test]
    fn a_report_without_the_new_facts_claims_nothing() {
        let mut json = serde_json::to_value(caps(DeviceClass::App)).unwrap();
        let display = json["display"].as_object_mut().unwrap();
        display.remove("converts_hdr_for_sdr");
        let engine = json["engines"][0].as_object_mut().unwrap();
        engine.remove("client_hlg_to_pq");
        engine.remove("client_primaries_to_709");
        let back: DeviceCaps = serde_json::from_value(json).unwrap();
        assert_eq!(back.display.converts_hdr_for_sdr.state, Tri::Unknown);
        assert_eq!(back.engines[0].client_hlg_to_pq.state, Tri::No);
        assert_eq!(back.engines[0].client_primaries_to_709.state, Tri::No);
    }

    #[test]
    fn unlisted_means_no_and_unknown_stays_unknown() {
        let c = caps(DeviceClass::App);
        assert_eq!(
            lookup(&c.audio_out.passthrough, &Bitstream::Dts),
            (Tri::No, Provenance::Default)
        );
        assert_eq!(
            lookup(&c.audio_out.passthrough, &Bitstream::TrueHd),
            (Tri::Unknown, Provenance::Probe)
        );
    }

    #[test]
    fn stronger_source_wins_in_the_planned_order() {
        let of = |source| Fact::new(1, Tri::Yes, source);
        let order = [
            Provenance::Default,
            Provenance::Probe,
            Provenance::ModelTable,
            Provenance::UserOverride,
        ];
        for pair in order.windows(2) {
            assert_eq!(of(pair[0]).stronger(of(pair[1])).source, pair[1]);
            assert_eq!(of(pair[1]).stronger(of(pair[0])).source, pair[1]);
        }
    }

    #[test]
    fn a_probe_cannot_talk_a_cast_receiver_into_mkv_or_ass() {
        let e = &caps(DeviceClass::CastReceiver).with_fixed_limits().engines[0].clone();
        assert_eq!(lookup(&e.containers, &Container::Matroska).0, Tri::No);
        assert_eq!(lookup(&e.containers, &Container::Mp4).0, Tri::Yes);
        assert_eq!(lookup(&e.subtitle_render, &SubFormat::Ass).0, Tri::No);
        assert_eq!(e.matroska_stream, MatroskaStreamCaps::not_claimed());
        assert_eq!(lookup(&e.dv_profiles, &DvProfileCap::P8_1).0, Tri::No);
        assert_eq!(lookup(&e.dv_profiles, &DvProfileCap::P5).0, Tri::Yes);
        assert!(
            e.refused_pairs
                .contains(&(Container::MpegTs, VideoCodec::Hevc))
        );
        assert_eq!(
            e.dv_containers,
            [Container::Mp4, Container::FragmentedMp4Hls]
        );
    }

    #[test]
    fn an_airplay_receiver_takes_only_hls() {
        let e = &caps(DeviceClass::AirPlayReceiver)
            .with_fixed_limits()
            .engines[0]
            .clone();
        assert_eq!(lookup(&e.containers, &Container::Mp4).0, Tri::No);
        assert_eq!(
            lookup(&e.containers, &Container::FragmentedMp4Hls).0,
            Tri::Yes
        );
        assert_eq!(lookup(&e.subtitle_render, &SubFormat::Ass).0, Tri::No);
        assert_eq!(e.matroska_stream, MatroskaStreamCaps::not_claimed());
    }

    #[test]
    fn an_app_keeps_what_it_reported() {
        assert_eq!(
            caps(DeviceClass::App).with_fixed_limits(),
            caps(DeviceClass::App)
        );
    }
}
