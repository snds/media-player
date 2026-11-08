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
    /// Transcode even though the setting is off.
    IgnoreTranscodeOff,
    /// Try again the same way that just failed.
    IgnoreFailedRoutes,
    /// Convert Atmos whenever the server repackages. Sean's question: a packaging rule, not the
    /// formats, was what lost it.
    DropAtmosWhenRepackaging,
    /// Forget that Matroska can carry TrueHD. The rule the plan used to have.
    IgnoreMatroskaRoute,
    /// Don't look for another Atmos track in the file before losing Atmos.
    SkipAtmosTrack,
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
    /// Send HDR10 to an Unknown screen with a converter right there. The rule DR-57 replaced.
    SendHdr10Blind,
    /// Stop when nothing can convert HDR10 for an Unknown screen. DR-57: a picture beats none.
    StopWithoutConverter,
    /// Don't believe a chain that's known to convert, and tone-map anyway.
    IgnoreChainFact,
    /// Send profile 5's raw base layer when nothing can convert it. Wrong hues: colour spike 1a.
    P5RawWhenNoConverter,
    /// Offer a server tone-map for profile 5 with no reshaper. SDR doesn't rescue it: spike O3.
    P5ToneMapWithoutReshaper,
    /// Plan the HLG to PQ rewrite on a server that can't do it. SRV-268 isn't built.
    HlgToPqWithoutAbility,
    /// Send HLG as SDR to a screen that takes HDR10. The rule the colour spike's 2d replaced.
    KeepHlgAsSdrOnPqScreen,
    /// Drop a wanted subtitle with no error state. The rule DR-58 replaced.
    SilentSubtitleFailure,
    /// Stop the film because a subtitle can't be shown. DR-58: the film keeps playing.
    SubtitleFailureStopsFilm,
    /// Offer a service nobody connected. DR-58: nothing implies sound leaves the server until then.
    OfferUnconnectedService,
    /// Leave turning subtitles off out of the error state. With nothing else to offer, that's a dead
    /// end (Sean, 2026-11-05).
    NoWayToTurnSubtitlesOff,
    /// Believe a Dolby Vision profile on a codec it isn't defined on, such as profile 10 on HEVC.
    /// The device is then promised a Dolby Vision stream that can't exist (CORE-041).
    BelieveDvProfileOnWrongCodec,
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
