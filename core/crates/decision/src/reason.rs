//! Reason codes (CORE-043). The string form is the stable id. Copy belongs to design (CORE-047).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
pub enum Severity {
    /// For the support bundle and admins, such as what we had to assume.
    Admin,
    /// For the session timeline and Stats. Support needs it. No screen shows it as a message.
    Diagnostic,
    /// A subtitle track that was wanted can't be shown, and the film keeps playing. DR-58's one
    /// exception to DR-55's silence. A screen shows it as a subtitle error state, never as a stop.
    SubtitleError,
    /// Playback stopped. Only these are presented as a stop (Sean, 2026-11-04: "The only time
    /// anything should be presented to the user is if a stream fails to transcode").
    Blocking,
}

impl Severity {
    /// Does this stop playback, so that a screen shows it as a stop?
    pub fn presented(self) -> bool {
        self == Severity::Blocking
    }

    /// Does a screen show this as a subtitle error state, with the film still playing?
    pub fn subtitle_error_state(self) -> bool {
        self == Severity::SubtitleError
    }
}

macro_rules! codes {
    ($($name:ident = $text:literal, $severity:ident;)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
        pub enum ReasonCode { $($name,)* }

        impl ReasonCode {
            pub const ALL: &'static [ReasonCode] = &[$(ReasonCode::$name,)*];

            pub fn as_str(self) -> &'static str {
                match self { $(ReasonCode::$name => $text,)* }
            }

            pub fn severity(self) -> Severity {
                match self { $(ReasonCode::$name => Severity::$severity,)* }
            }
        }
    };
}

codes! {
    // From core/02 section 3.3.
    DirectPlay = "DIRECT.PLAY", Diagnostic;
    ContainerUnsupported = "CONTAINER.UNSUPPORTED", Diagnostic;
    AudioCodecUnsupported = "AUDIO.CODEC_UNSUPPORTED", Diagnostic;
    AudioLosslessBitstreamUnavailable = "AUDIO.LOSSLESS_BITSTREAM_UNAVAILABLE", Diagnostic;
    AudioPassthroughUnknown = "AUDIO.PASSTHROUGH_UNKNOWN", Diagnostic;
    AudioAtmosViaMat = "AUDIO.ATMOS_VIA_MAT", Diagnostic;
    AudioAtmosLost = "AUDIO.ATMOS_LOST", Diagnostic;
    VideoCodecUnsupported = "VIDEO.CODEC_UNSUPPORTED", Diagnostic;
    DisplayHdrNotAccepted = "DISPLAY.HDR_NOT_ACCEPTED", Diagnostic;
    DvProfile7Converted = "DV.PROFILE7_CONVERTED", Diagnostic;
    DvFelDropped = "DV.FEL_DROPPED", Diagnostic;
    DvNotSupportedBaseLayer = "DV.NOT_SUPPORTED_BASE_LAYER", Diagnostic;
    DvP5Tonemapped = "DV.P5_TONEMAPPED", Diagnostic;
    Hdr10PlusStaticFallback = "HDR10PLUS.STATIC_FALLBACK", Diagnostic;
    SubsConvertedWebVtt = "SUBS.CONVERTED_WEBVTT", Diagnostic;
    SubsBurnInRequired = "SUBS.BURN_IN_REQUIRED", Diagnostic;
    NetworkRemoteCap = "NETWORK.REMOTE_CAP", Diagnostic;
    NetworkThroughputLow = "NETWORK.THROUGHPUT_LOW", Diagnostic;
    PolicyGuestLimit = "POLICY.GUEST_LIMIT", Diagnostic;
    EngineFallback = "ENGINE.FALLBACK", Diagnostic;
    CapsAssumed = "CAPS.ASSUMED", Admin;
    RateMismatchDisplayFixed = "RATE.MISMATCH_DISPLAY_FIXED", Diagnostic;
    // New here, not yet in the plan's table.
    AudioAlternateTrack = "AUDIO.ALTERNATE_TRACK", Diagnostic;
    AudioObjectsLost = "AUDIO.OBJECTS_LOST", Diagnostic;
    VideoLimitsExceeded = "VIDEO.LIMITS_EXCEEDED", Diagnostic;
    DvEnhancementLayerUnknown = "DV.ENHANCEMENT_LAYER_UNKNOWN", Diagnostic;
    PolicyQualityLimit = "POLICY.QUALITY_LIMIT", Diagnostic;
    // DR-58: a wanted subtitle track can't be shown. Params name the track and why.
    SubsNotShown = "SUBS.NOT_SHOWN", SubtitleError;
    UserRequested = "USER.REQUESTED", Diagnostic;
    // A way of playing this file failed and a retry found another.
    RouteFallback = "ROUTE.FALLBACK", Diagnostic;
    // DR-57: nobody knows what this screen takes, so the picture was tone-mapped to SDR.
    DisplayHdrUnknownTonemapped = "DISPLAY.HDR_UNKNOWN_TONEMAPPED", Diagnostic;
    // The screen takes HDR10 and not HLG, so HLG was rewritten as PQ.
    HlgConvertedPq = "HLG.CONVERTED_PQ", Diagnostic;
    // No transfer tag, but ST 2086 or MaxCLL is there, so the file was read as PQ.
    MediaPqInferred = "MEDIA.PQ_INFERRED", Diagnostic;
    // The ones that stop playback.
    // Transcoding is off in settings, and nothing else can play this.
    PolicyTranscodeOff = "POLICY.TRANSCODE_OFF", Blocking;
    // The stream failed to convert, and no other way to play it is left.
    TranscodeFailed = "TRANSCODE.FAILED", Blocking;
    ServerUnavailable = "SERVER.UNAVAILABLE", Blocking;
    NoPlayablePath = "PLAN.NO_PLAYABLE_PATH", Blocking;
    // Profile 5 has no usable picture without reshaping, and nothing here can reshape it.
    DvP5NoConverter = "DV.P5_NO_CONVERTER", Blocking;
}

/// One branch the decision took.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Reason {
    pub code: ReasonCode,
    pub severity: Severity,
    /// Details for the stream panel or the support bundle, such as a cap in kbps.
    pub params: BTreeMap<String, String>,
}

impl Reason {
    pub(crate) fn new(code: ReasonCode) -> Reason {
        Reason {
            code,
            severity: code.severity(),
            params: BTreeMap::new(),
        }
    }

    pub(crate) fn with(mut self, key: &str, value: impl ToString) -> Reason {
        self.params.insert(key.to_owned(), value.to_string());
        self
    }
}
