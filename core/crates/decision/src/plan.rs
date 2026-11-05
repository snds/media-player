//! The decision's inputs and output (core/02 section 3.1).

use crate::reason::Reason;
use crate::subtitles::{SubtitleError, SubtitleSettings};
use core_capabilities::{Bitstream, DeviceCaps, DvProfileCap, DynamicRange};
use core_mediainfo::{AudioCodec, Container, MediaInfo, Rational, SubFormat, VideoCodec};
use serde::{Deserialize, Serialize};

/// One file of an item. The first in the list is what plays unless the person picks another.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Version {
    pub id: String,
    pub media: MediaInfo,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Route {
    /// On the same network as the server.
    Lan,
    /// Away from home. The owner's remote cap applies.
    Remote,
    /// A downloaded file with no server in reach. Anything server-side is out.
    Offline,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Network {
    pub route: Route,
    pub measured_kbps: Option<u32>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum TranscodeSetting {
    /// Transcoding just happens, with nothing to show the person watching.
    #[default]
    Allowed,
    /// Never re-encode the picture. If only that would work, playback stops and says why. Audio
    /// conversion and repackaging aren't affected: neither touches the picture (E5).
    Off,
}

/// Limits from the owner and the viewer (CORE-045). All are optional.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct Policy {
    /// Owner's cap for streams away from home.
    pub remote_cap_kbps: Option<u32>,
    /// Limits for this person's role, such as a guest.
    pub role_cap_kbps: Option<u32>,
    pub role_max_height: Option<u32>,
    /// The viewer's own quality setting.
    pub user_cap_kbps: Option<u32>,
    pub transcode: TranscodeSetting,
    /// "Prefer original audio": don't swap to another track to avoid converting.
    pub prefer_original_audio: bool,
}

/// What this server can do. SRV-249 isn't built, so a real server today says `dv_rewrite: false`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct ServerAbilities {
    pub remux: bool,
    pub dv_rewrite: bool,
    /// Can write a Matroska stream as it goes, for TrueHD that fMP4 can't carry. Not built yet,
    /// so a real server today says `false`.
    pub matroska_stream: bool,
    /// Tone mapping and re-encoding the picture, into these codecs.
    pub video_encoders: Vec<VideoCodec>,
    pub audio_encoders: Vec<AudioCodec>,
    /// Can apply Dolby Vision profile 5's reshaping before it re-encodes. Without it the output has
    /// the wrong colours, SDR or not. SRV-265 isn't built, so a real server today says `false`.
    #[serde(default)]
    pub p5_reshape: bool,
    /// Can rewrite HLG as PQ. SRV-268 isn't built, so a real server today says `false`.
    #[serde(default)]
    pub hlg_to_pq: bool,
}

impl ServerAbilities {
    /// A server with everything working.
    pub fn full() -> ServerAbilities {
        ServerAbilities {
            remux: true,
            dv_rewrite: true,
            matroska_stream: true,
            video_encoders: vec![VideoCodec::Hevc, VideoCodec::H264],
            audio_encoders: vec![
                AudioCodec::Eac3,
                AudioCodec::Aac,
                AudioCodec::Opus,
                AudioCodec::Ac3,
            ],
            p5_reshape: true,
            hlg_to_pq: true,
        }
    }

    /// The most a server could say today, from the LGPL FFmpeg build in spikes/server-media: it can
    /// repackage and convert audio, and has no video encoder at all. server/ has no streaming code
    /// yet, so this is what the build could do, not a route that ships.
    pub fn today() -> ServerAbilities {
        ServerAbilities {
            remux: true,
            dv_rewrite: false,
            matroska_stream: false,
            video_encoders: vec![],
            audio_encoders: vec![AudioCodec::Eac3, AudioCodec::Aac, AudioCodec::Ac3],
            p5_reshape: false,
            hlg_to_pq: false,
        }
    }
}

/// Which subtitle track, if any.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum SubtitleChoice {
    /// A forced track if the file has one, otherwise none. Fuller rules are CORE-050.
    #[default]
    Automatic,
    Off,
    Track(u32),
}

/// A way of playing this file that already failed. Report it in `excluded_routes` and the decision
/// looks for any other way. Nothing is shown unless none is left (core/02 section 5.3).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum FailedRoute {
    /// The server couldn't re-encode the picture to this codec.
    VideoEncode { codec: VideoCodec },
    /// The server couldn't convert the audio to this codec.
    AudioEncode { codec: AudioCodec },
    /// The server couldn't rewrite Dolby Vision profile 7.
    DvRewrite,
    /// The server couldn't repackage into this, or the engine couldn't play what came out.
    Repackage { container: Container },
    /// The engine couldn't load or draw this subtitle track as it is.
    SubtitleRender { track: u32 },
    /// The server couldn't convert this subtitle track to WebVTT, or what came out didn't load.
    SubtitleConvert { track: u32 },
    /// The server couldn't draw this subtitle track into the picture.
    SubtitleBurnIn { track: u32 },
}

impl FailedRoute {
    /// A failure about one subtitle track. The film itself is still fine.
    pub fn is_subtitle(self) -> bool {
        matches!(
            self,
            FailedRoute::SubtitleRender { .. }
                | FailedRoute::SubtitleConvert { .. }
                | FailedRoute::SubtitleBurnIn { .. }
        )
    }
}

/// What the person chose. Each [`Alternative`] carries the choice that gives it.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct UserChoice {
    pub version: Option<String>,
    pub audio_track: Option<u32>,
    pub subtitles: SubtitleChoice,
    pub engine: Option<String>,
    /// Engines that already failed on this file (core/02 section 5.3).
    pub excluded_engines: Vec<String>,
    /// Ways of playing it that already failed, whichever engine they were for.
    pub excluded_routes: Vec<FailedRoute>,
    pub prefer_base_layer: bool,
    pub convert_audio: bool,
    pub convert_video: bool,
    /// "Lower quality", for this play only.
    pub quality_cap_kbps: Option<u32>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Request {
    /// At least one. An empty list gives an unplayable plan, with a reason.
    pub versions: Vec<Version>,
    pub caps: DeviceCaps,
    pub policy: Policy,
    pub network: Network,
    pub server: ServerAbilities,
    pub choice: UserChoice,
    /// What's connected decides what the subtitle error state offers. The plan never runs it.
    #[serde(default)]
    pub subtitle_settings: SubtitleSettings,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum PlanStatus {
    Ready,
    /// At least one reason says why, with a severity a screen presents.
    Unplayable,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Delivery {
    /// The engine reads the original file.
    DirectPlay,
    /// The server repackages without re-encoding the picture.
    DirectStream {
        container: Container,
    },
    /// The server re-encodes the picture.
    Transcode {
        container: Container,
    },
    None,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum ToneMapTarget {
    Hdr10,
    Sdr,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Encode {
    pub codec: VideoCodec,
    pub width: u32,
    pub height: u32,
    pub bitrate_kbps: u32,
    pub bit_depth: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum VideoAction {
    None,
    Copy,
    /// Copy the base layer and rewrite the metadata, during the remux, on the server.
    DvRewrite {
        to: DvProfileCap,
    },
    /// The engine maps the picture itself. No re-encoding.
    ClientToneMap {
        to: ToneMapTarget,
    },
    /// The engine plays HLG and converts BT.2020 primaries to BT.709 itself. No re-encoding.
    ClientConvertPrimaries,
    /// The server re-encodes with tone mapping.
    ToneMap {
        to: ToneMapTarget,
        encode: Encode,
    },
    Transcode {
        encode: Encode,
    },
}

impl VideoAction {
    pub fn re_encodes(self) -> bool {
        matches!(
            self,
            VideoAction::ToneMap { .. } | VideoAction::Transcode { .. }
        )
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum AudioAction {
    None,
    /// The engine plays this track as it is.
    Copy {
        track: u32,
    },
    Passthrough {
        track: u32,
        bitstream: Bitstream,
    },
    ClientDecodeToPcm {
        track: u32,
        channels: u8,
    },
    Transcode {
        track: u32,
        codec: AudioCodec,
        channels: u8,
    },
}

impl AudioAction {
    pub fn track(self) -> Option<u32> {
        match self {
            AudioAction::None => None,
            AudioAction::Copy { track }
            | AudioAction::Passthrough { track, .. }
            | AudioAction::ClientDecodeToPcm { track, .. }
            | AudioAction::Transcode { track, .. } => Some(track),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum SubAction {
    Off,
    ClientRender { track: u32, format: SubFormat },
    ConvertToWebVtt { track: u32 },
    BurnIn { track: u32 },
}

/// What the screen shows. There is no value for FEL: E7 says we never claim it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub enum Picture {
    None,
    Sdr,
    /// HLG shown on a screen that doesn't know it. Looks normal, but less saturated and a little
    /// dark: about 77% of the colour and 9 degrees of hue shift on BT.709 (colour spike, row 2e,
    /// arithmetic only). Survivable, not correct.
    HlgAsSdr,
    Hlg,
    Hdr10,
    Hdr10Plus,
    DolbyVision,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct ExpectedOutput {
    pub picture: Picture,
    pub atmos: bool,
    pub channels: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct DisplayRequest {
    pub refresh: Rational,
    pub dynamic_range: DynamicRange,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum AlternativeKind {
    OtherVersion,
    OtherAudioTrack,
    ConvertAudioOnly,
    TurnSubtitlesOff,
    OtherEngine,
    PlayBaseLayer,
    ConvertOnServer,
    LowerQuality,
}

/// Something the person can pick instead. Each has been run through the decision, so what it says
/// is what it does.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Alternative {
    pub kind: AlternativeKind,
    /// Send this back in the request to get this plan.
    pub choice: UserChoice,
    pub delivery: Delivery,
    pub expected: ExpectedOutput,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct PlaybackPlan {
    pub status: PlanStatus,
    pub engine: Option<String>,
    pub version: Option<String>,
    pub delivery: Delivery,
    pub video: VideoAction,
    pub audio: AudioAction,
    pub subtitles: SubAction,
    /// Set when a wanted subtitle track can't be shown. The film still plays (DR-58).
    pub subtitle_error: Option<SubtitleError>,
    pub display_request: Option<DisplayRequest>,
    pub expected: ExpectedOutput,
    /// Which rung of core/02 section 3.2 this reached, 1 to 8. 0 if nothing can play.
    pub ladder_step: u8,
    pub reasons: Vec<Reason>,
    pub alternatives: Vec<Alternative>,
    pub decision_rules_version: u32,
}
