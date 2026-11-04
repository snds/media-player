//! Reason codes (CORE-043). The string form is the stable id. Copy belongs to design (CORE-047).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
pub enum Severity {
    /// Shown to admins only.
    Admin,
    Info,
    Notice,
    Blocking,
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
    DirectPlay = "DIRECT.PLAY", Info;
    ContainerUnsupported = "CONTAINER.UNSUPPORTED", Info;
    AudioCodecUnsupported = "AUDIO.CODEC_UNSUPPORTED", Notice;
    AudioLosslessBitstreamUnavailable = "AUDIO.LOSSLESS_BITSTREAM_UNAVAILABLE", Notice;
    AudioPassthroughUnknown = "AUDIO.PASSTHROUGH_UNKNOWN", Info;
    AudioAtmosViaMat = "AUDIO.ATMOS_VIA_MAT", Info;
    AudioAtmosLost = "AUDIO.ATMOS_LOST", Notice;
    VideoCodecUnsupported = "VIDEO.CODEC_UNSUPPORTED", Notice;
    DisplayHdrNotAccepted = "DISPLAY.HDR_NOT_ACCEPTED", Notice;
    DvProfile7Converted = "DV.PROFILE7_CONVERTED", Info;
    DvFelDropped = "DV.FEL_DROPPED", Notice;
    DvNotSupportedBaseLayer = "DV.NOT_SUPPORTED_BASE_LAYER", Notice;
    DvP5Tonemapped = "DV.P5_TONEMAPPED", Notice;
    Hdr10PlusStaticFallback = "HDR10PLUS.STATIC_FALLBACK", Info;
    SubsConvertedWebVtt = "SUBS.CONVERTED_WEBVTT", Info;
    SubsBurnInRequired = "SUBS.BURN_IN_REQUIRED", Notice;
    NetworkRemoteCap = "NETWORK.REMOTE_CAP", Notice;
    NetworkThroughputLow = "NETWORK.THROUGHPUT_LOW", Notice;
    PolicyGuestLimit = "POLICY.GUEST_LIMIT", Notice;
    PolicyAskBeforeTranscode = "POLICY.ASK_BEFORE_TRANSCODE", Blocking;
    EngineFallback = "ENGINE.FALLBACK", Notice;
    CapsAssumed = "CAPS.ASSUMED", Admin;
    RateMismatchDisplayFixed = "RATE.MISMATCH_DISPLAY_FIXED", Info;
    // New here, not yet in the plan's table.
    AudioAlternateTrack = "AUDIO.ALTERNATE_TRACK", Info;
    AudioObjectsLost = "AUDIO.OBJECTS_LOST", Notice;
    VideoLimitsExceeded = "VIDEO.LIMITS_EXCEEDED", Notice;
    DvEnhancementLayerUnknown = "DV.ENHANCEMENT_LAYER_UNKNOWN", Info;
    PolicyTranscodeForbidden = "POLICY.TRANSCODE_FORBIDDEN", Blocking;
    PolicyQualityLimit = "POLICY.QUALITY_LIMIT", Notice;
    ServerUnavailable = "SERVER.UNAVAILABLE", Blocking;
    SubsNotShown = "SUBS.NOT_SHOWN", Notice;
    UserRequested = "USER.REQUESTED", Info;
    NoPlayablePath = "PLAN.NO_PLAYABLE_PATH", Blocking;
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
