//! The decision's inputs and output (core/02 section 3.1).

use crate::reason::Reason;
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
pub enum TranscodePolicy {
    #[default]
    Allow,
    /// "Never transcode, ask me."
    AskFirst,
    /// The owner doesn't allow it at all.
    Forbid,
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
    pub transcode: TranscodePolicy,
    /// "Prefer original audio": don't swap to another track to avoid converting.
    pub prefer_original_audio: bool,
}

/// What this server can do. SRV-249 isn't built, so a real server today says `dv_rewrite: false`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct ServerAbilities {
    pub remux: bool,
    pub dv_rewrite: bool,
    /// Tone mapping and re-encoding the picture, into these codecs.
    pub video_encoders: Vec<VideoCodec>,
    pub audio_encoders: Vec<AudioCodec>,
}

impl ServerAbilities {
    /// A server with everything working.
    pub fn full() -> ServerAbilities {
        ServerAbilities {
            remux: true,
            dv_rewrite: true,
            video_encoders: vec![VideoCodec::Hevc, VideoCodec::H264],
            audio_encoders: vec![
                AudioCodec::Eac3,
                AudioCodec::Aac,
                AudioCodec::Opus,
                AudioCodec::Ac3,
            ],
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

/// What the person chose. Each [`Alternative`] carries the choice that gives it.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct UserChoice {
    pub version: Option<String>,
    pub audio_track: Option<u32>,
    pub subtitles: SubtitleChoice,
    /// The answer to "Play anyway?".
    pub play_anyway: bool,
    pub engine: Option<String>,
    /// Engines that already failed on this file (core/02 section 5.3).
    pub excluded_engines: Vec<String>,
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
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum PlanStatus {
    Ready,
    /// Won't start until the person says yes. The rest of the plan says what would happen.
    NeedsConsent,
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
    /// HLG shown on a screen that doesn't know it. HLG is built to look right there.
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
    PlayAnyway,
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
    pub display_request: Option<DisplayRequest>,
    pub expected: ExpectedOutput,
    /// Which rung of core/02 section 3.2 this reached, 1 to 8. 0 if nothing can play.
    pub ladder_step: u8,
    pub reasons: Vec<Reason>,
    pub alternatives: Vec<Alternative>,
    pub decision_rules_version: u32,
}
