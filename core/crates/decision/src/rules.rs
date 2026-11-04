//! Wrong rules, kept so that tests can prove they notice. Each of these is a rule the plans
//! rejected or a tempting bug. Without the `rule-variants` feature, none can be turned on.

/// A deliberately wrong rule.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mutant {
    /// Re-encode the picture when only the container is wrong. E5 rejects this.
    TranscodeForContainer,
    /// Re-encode the picture when only the audio is wrong. E5 rejects this.
    TranscodeForAudio,
    /// Believe an Unknown passthrough. Gives silence on a receiver that refuses it.
    UnknownPassthroughIsYes,
    /// Ask only the decoder, not the screen. E4 rejects this "decoder-only" profile.
    IgnoreDisplay,
    /// Pass profile 7 through as it is. E7 rejects this.
    PassThroughP7,
    /// Treat profile 5 as if it had an HDR10 base. Gives wrong colours.
    P5HasBaseLayer,
    /// Ignore the owner's remote bitrate cap.
    IgnoreRemoteCap,
    /// Ignore "ask me before transcoding".
    IgnoreAskFirst,
    /// Burn in every bitmap subtitle, even where the app can draw it. D7 rejects this.
    AlwaysBurnBitmaps,
    /// Say nothing when an enhancement layer is dropped. I-2 rejects silent downgrades.
    SilentFelDrop,
    /// Assume any engine can signal Dolby Vision. Apple's decode-to-pixels path can't.
    IgnoreSignalDv,
    /// Convert the audio rather than using another track already in the file.
    SkipSecondTrack,
    /// Rewrite P7 even for a device with no profile 8.1. Plan 02 says only when it has 8.1.
    RewriteP7Always,
    /// Convert subtitles for an engine that could draw them.
    AlwaysConvertSubs,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Rules {
    #[cfg(feature = "rule-variants")]
    mutant: Option<Mutant>,
}

impl Rules {
    pub(crate) const SHIPPED: Rules = Rules {
        #[cfg(feature = "rule-variants")]
        mutant: None,
    };

    #[cfg(feature = "rule-variants")]
    pub(crate) fn mutant(mutant: Mutant) -> Rules {
        Rules {
            mutant: Some(mutant),
        }
    }

    #[cfg(feature = "rule-variants")]
    pub(crate) fn wrong(self, mutant: Mutant) -> bool {
        self.mutant == Some(mutant)
    }

    #[cfg(not(feature = "rule-variants"))]
    pub(crate) fn wrong(self, _mutant: Mutant) -> bool {
        false
    }
}
