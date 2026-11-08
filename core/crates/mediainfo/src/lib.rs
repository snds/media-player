//! Facts about one media file (CORE-041): codecs, codec strings, HDR and Dolby Vision, container.
//!
//! Plain data with no I/O, shared by the apps and the server. [`ffprobe::parse`] builds a
//! [`MediaInfo`] from ffprobe's JSON. Files are untrusted, so bad input gives an error or `None`,
//! never a panic.

pub mod codec_string;
pub mod ffprobe;

use serde::{Deserialize, Serialize};

pub use ffprobe::{ParseError, parse};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Container {
    Matroska,
    WebM,
    Mp4,
    MpegTs,
    /// fMP4 segments over HLS. A server output, never a library file.
    FragmentedMp4Hls,
    Other,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum VideoCodec {
    H264,
    Hevc,
    Av1,
    Vp9,
    Vp8,
    Mpeg2,
    Mpeg4,
    Vc1,
    Other,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum AudioCodec {
    Aac,
    Ac3,
    Eac3,
    TrueHd,
    Dts,
    DtsHdHra,
    DtsHdMa,
    Flac,
    Opus,
    Vorbis,
    Mp3,
    Pcm,
    Alac,
    Other,
}

impl AudioCodec {
    pub fn is_lossless(self) -> bool {
        matches!(
            self,
            AudioCodec::TrueHd
                | AudioCodec::DtsHdMa
                | AudioCodec::Flac
                | AudioCodec::Pcm
                | AudioCodec::Alac
        )
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum SubFormat {
    Srt,
    WebVtt,
    Ass,
    MovText,
    Ttml,
    Cea608,
    Pgs,
    VobSub,
    Dvb,
    Other,
}

impl SubFormat {
    /// Text can be converted to WebVTT. A picture can only be drawn or burned in.
    pub fn is_text(self) -> bool {
        matches!(
            self,
            SubFormat::Srt
                | SubFormat::WebVtt
                | SubFormat::Ass
                | SubFormat::MovText
                | SubFormat::Ttml
                | SubFormat::Cea608
        )
    }
}

/// An exact ratio. 23.976 is 24000/1001, never 24.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct Rational {
    pub num: u32,
    pub den: u32,
}

impl Rational {
    pub const fn new(num: u32, den: u32) -> Rational {
        Rational { num, den }
    }

    pub fn as_f64(self) -> f64 {
        f64::from(self.num) / f64::from(self.den.max(1))
    }

    /// The standard rate this is a noisy reading of. MKV timestamps are in milliseconds, so
    /// ffprobe reads 59.94 from MKV as 19001/317 (manifest row C-FPS-5994). Within 0.02%
    /// counts, which keeps 23.976 and 24 apart (they differ by 0.1%).
    pub fn nominal(self) -> Rational {
        const STANDARD: [Rational; 12] = [
            Rational::new(24000, 1001),
            Rational::new(24, 1),
            Rational::new(25, 1),
            Rational::new(30000, 1001),
            Rational::new(30, 1),
            Rational::new(48, 1),
            Rational::new(50, 1),
            Rational::new(60000, 1001),
            Rational::new(60, 1),
            Rational::new(100, 1),
            Rational::new(120000, 1001),
            Rational::new(120, 1),
        ];
        let rate = self.as_f64();
        STANDARD
            .into_iter()
            .find(|s| (s.as_f64() - rate).abs() / s.as_f64() <= 0.0002)
            .unwrap_or(self)
    }
}

/// How the picture's brightness is coded, from the stream's own colour tags.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Transfer {
    Sdr,
    /// PQ, which is what HDR10 uses.
    Pq,
    Hlg,
}

/// Which primaries the stream says it uses. Nothing is guessed when the tag is missing.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
pub enum Primaries {
    Bt709,
    /// BT.601, either the 625-line or the 525-line set.
    Bt601,
    Bt2020,
    /// DCI-P3 or Display P3.
    P3,
    Other,
    #[default]
    Unspecified,
}

/// Which matrix turns the stream's Y'CbCr into RGB. Nothing is guessed when the tag is missing.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
pub enum Matrix {
    Bt709,
    Bt601,
    Bt2020Ncl,
    Bt2020Cl,
    Ictcp,
    Rgb,
    Other,
    #[default]
    Unspecified,
}

/// Whether black and white sit at limited or full codes. Nothing is guessed when the tag is missing.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
pub enum ColourRange {
    Limited,
    Full,
    #[default]
    Unspecified,
}

/// The stream's colour tags as the probe found them (CORE-165). The picture's brightness coding is
/// [`Hdr::transfer`], which is the only one of these the decision has to guess about.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
pub struct ColourTags {
    pub primaries: Primaries,
    pub matrix: Matrix,
    pub range: ColourRange,
    /// There was no transfer tag, and ST 2086 or MaxCLL was there, so `transfer` was read as PQ.
    pub pq_inferred: bool,
}

/// What a device that ignores Dolby Vision sees.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum DvBaseLayer {
    /// No usable picture without Dolby Vision. Profile 5 and 10.0.
    None,
    Hdr10,
    Sdr,
    Hlg,
}

/// The Dolby Vision kinds our policy treats differently.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum DvKind {
    P5,
    P7,
    P8_1,
    P8_2,
    P8_4,
    P10,
    Other,
}

/// Profile 7's second layer. ffprobe's configuration record says a layer exists, not which kind:
/// telling them apart needs reading the frame metadata, which nothing in the repo does yet. So a
/// plain probe gives `Unknown`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Enhancement {
    None,
    Unknown,
    Mel,
    Fel,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct DolbyVision {
    pub kind: DvKind,
    pub profile: u8,
    pub level: u8,
    pub bl_compatibility: u8,
    pub rpu_present: bool,
    pub enhancement: Enhancement,
}

impl DolbyVision {
    pub fn from_config(
        profile: u8,
        level: u8,
        bl_compatibility: u8,
        rpu_present: bool,
        el_present: bool,
    ) -> DolbyVision {
        let kind = match (profile, bl_compatibility) {
            (5, _) => DvKind::P5,
            (7, _) => DvKind::P7,
            (8, 1) => DvKind::P8_1,
            (8, 2) => DvKind::P8_2,
            (8, 4) => DvKind::P8_4,
            (10, _) => DvKind::P10,
            _ => DvKind::Other,
        };
        DolbyVision {
            kind,
            profile,
            level,
            bl_compatibility,
            rpu_present,
            enhancement: if el_present {
                Enhancement::Unknown
            } else {
                Enhancement::None
            },
        }
    }

    /// Each Dolby Vision profile is defined on one codec (Dolby's public profile list): 4, 5, 7, 8
    /// and 20 on HEVC, 9 on H.264, 10 on AV1. A record that names a profile on the wrong codec is
    /// a broken or hand-edited file, so the parser keeps the record but calls it `Other`.
    pub fn fits(&self, codec: VideoCodec) -> bool {
        match self.profile {
            4 | 5 | 7 | 8 | 20 => codec == VideoCodec::Hevc,
            9 => codec == VideoCodec::H264,
            10 => codec == VideoCodec::Av1,
            _ => false,
        }
    }

    /// From the compatibility id in the configuration record. 6 is the UHD Blu-ray HDR10 base.
    /// Profile 5 has no usable base layer whatever its record or frame tags say: its frames come
    /// back tagged as ordinary PQ BT.2020, with the wrong colours (colour spike, row O1).
    pub fn base_layer(&self) -> DvBaseLayer {
        if self.kind == DvKind::P5 {
            return DvBaseLayer::None;
        }
        match self.bl_compatibility {
            1 | 6 => DvBaseLayer::Hdr10,
            2 => DvBaseLayer::Sdr,
            4 => DvBaseLayer::Hlg,
            _ => DvBaseLayer::None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Hdr {
    pub transfer: Transfer,
    /// SMPTE ST 2094-40 frames. `None` means nobody looked: it only shows in frame data.
    pub hdr10plus: Option<bool>,
    pub dolby_vision: Option<DolbyVision>,
}

impl Hdr {
    pub const SDR: Hdr = Hdr {
        transfer: Transfer::Sdr,
        hdr10plus: Some(false),
        dolby_vision: None,
    };
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct VideoTrack {
    pub index: u32,
    pub codec: VideoCodec,
    /// As the probe spelled it, such as `Main 10`.
    pub profile: Option<String>,
    pub level: Option<i32>,
    pub width: u32,
    pub height: u32,
    pub bit_depth: u8,
    pub frame_rate: Option<Rational>,
    pub bit_rate_kbps: Option<u32>,
    pub hdr: Hdr,
    #[serde(default)]
    pub colour: ColourTags,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct AudioTrack {
    pub index: u32,
    pub codec: AudioCodec,
    pub profile: Option<String>,
    pub channels: u8,
    pub sample_rate_hz: Option<u32>,
    pub bit_rate_kbps: Option<u32>,
    /// E-AC-3 JOC or TrueHD Atmos.
    pub atmos: bool,
    pub dts_x: bool,
    pub language: Option<String>,
    pub default: bool,
    pub commentary: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct SubtitleTrack {
    pub index: u32,
    pub format: SubFormat,
    pub language: Option<String>,
    pub default: bool,
    pub forced: bool,
    pub hearing_impaired: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct MediaInfo {
    pub container: Container,
    pub duration_ms: Option<u64>,
    pub bit_rate_kbps: Option<u32>,
    pub video: Vec<VideoTrack>,
    pub audio: Vec<AudioTrack>,
    pub subtitles: Vec<SubtitleTrack>,
}

impl MediaInfo {
    /// The picture to plan for. Cover art never gets here: the parser leaves it out.
    pub fn main_video(&self) -> Option<&VideoTrack> {
        self.video.first()
    }

    /// The first audio track flagged as default, else the first that isn't commentary.
    pub fn default_audio(&self) -> Option<&AudioTrack> {
        self.audio
            .iter()
            .find(|a| a.default && !a.commentary)
            .or_else(|| self.audio.iter().find(|a| !a.commentary))
            .or_else(|| self.audio.first())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nominal_rate_undoes_mkv_millisecond_noise_but_keeps_real_differences() {
        assert_eq!(
            Rational::new(19001, 317).nominal(),
            Rational::new(60000, 1001)
        );
        assert_eq!(
            Rational::new(24000, 1001).nominal(),
            Rational::new(24000, 1001)
        );
        assert_eq!(Rational::new(24, 1).nominal(), Rational::new(24, 1));
        assert_eq!(
            Rational::new(2997, 125).nominal(),
            Rational::new(24000, 1001)
        );
        // Not a standard rate: stays what it is.
        assert_eq!(Rational::new(15, 1).nominal(), Rational::new(15, 1));
        assert_eq!(Rational::new(0, 0).nominal(), Rational::new(0, 0));
    }

    #[test]
    fn dv_kinds_and_base_layers_follow_profile_and_compatibility() {
        let cases = [
            (5, 0, DvKind::P5, DvBaseLayer::None),
            (5, 1, DvKind::P5, DvBaseLayer::None),
            (5, 6, DvKind::P5, DvBaseLayer::None),
            (7, 6, DvKind::P7, DvBaseLayer::Hdr10),
            (8, 1, DvKind::P8_1, DvBaseLayer::Hdr10),
            (8, 2, DvKind::P8_2, DvBaseLayer::Sdr),
            (8, 4, DvKind::P8_4, DvBaseLayer::Hlg),
            (10, 0, DvKind::P10, DvBaseLayer::None),
            (10, 1, DvKind::P10, DvBaseLayer::Hdr10),
            (10, 4, DvKind::P10, DvBaseLayer::Hlg),
            (8, 0, DvKind::Other, DvBaseLayer::None),
            (4, 2, DvKind::Other, DvBaseLayer::Sdr),
        ];
        for (profile, compat, kind, base) in cases {
            let dv = DolbyVision::from_config(profile, 6, compat, true, false);
            assert_eq!(
                (dv.kind, dv.base_layer()),
                (kind, base),
                "{profile}.{compat}"
            );
        }
    }
}
