//! The ladder, per stream, on each engine. Then the best engine wins.

use crate::DECISION_RULES_VERSION;
use crate::plan::*;
use crate::reason::{Reason, ReasonCode, Severity};
use crate::rules::{Mutant, Rules};
use crate::subtitles::{SubtitleError, SubtitleNextStep, SubtitleProblem, SubtitleServiceAbility};
use core_capabilities::{
    Bitstream, DeviceCaps, DvProfileCap, DynamicRange, EngineCaps, HdrFormat, SwitchPolicy,
    ToneMapSource, Tri, lookup,
};
use core_mediainfo::{
    AudioCodec, AudioTrack, Container, DvBaseLayer, DvKind, Enhancement, MediaInfo, Primaries,
    SubFormat, SubtitleTrack, Transfer, VideoCodec, VideoTrack,
};
use std::collections::BTreeSet;

fn both(a: Tri, b: Tri) -> Tri {
    match (a, b) {
        (Tri::No, _) | (_, Tri::No) => Tri::No,
        (Tri::Unknown, _) | (_, Tri::Unknown) => Tri::Unknown,
        _ => Tri::Yes,
    }
}

/// CAPS.ASSUMED says what we couldn't confirm and who told us (core/02 section 2.2 rule 2).
fn assumed(fact: &str) -> Reason {
    Reason::new(ReasonCode::CapsAssumed).with("fact", fact)
}

fn holds_video(container: Container, codec: VideoCodec) -> bool {
    match container {
        Container::FragmentedMp4Hls => matches!(
            codec,
            VideoCodec::H264 | VideoCodec::Hevc | VideoCodec::Av1 | VideoCodec::Vp9
        ),
        Container::MpegTs => matches!(
            codec,
            VideoCodec::H264 | VideoCodec::Hevc | VideoCodec::Mpeg2
        ),
        Container::Matroska => matches!(
            codec,
            VideoCodec::H264 | VideoCodec::Hevc | VideoCodec::Av1 | VideoCodec::Vp9
        ),
        _ => false,
    }
}

/// Whether the server's output in this container can carry this sound as it is.
pub fn holds_audio(container: Container, codec: AudioCodec) -> bool {
    match container {
        Container::FragmentedMp4Hls => matches!(
            codec,
            AudioCodec::Aac
                | AudioCodec::Ac3
                | AudioCodec::Eac3
                | AudioCodec::Flac
                | AudioCodec::Opus
                | AudioCodec::Alac
                | AudioCodec::Mp3
        ),
        Container::MpegTs => matches!(
            codec,
            AudioCodec::Aac | AudioCodec::Ac3 | AudioCodec::Eac3 | AudioCodec::Mp3
        ),
        // Only what the route exists to carry. See `Ctx::repackage_target`.
        Container::Matroska => codec == AudioCodec::TrueHd,
        _ => false,
    }
}

/// What the server repackages into, best first, and writes when it re-encodes. Streamed Matroska
/// isn't here: it's only for TrueHD, which `Ctx::repackage_target` handles on its own.
const REMUX_TARGETS: [Container; 2] = [Container::FragmentedMp4Hls, Container::MpegTs];

/// What the audio has to travel in, besides whatever the picture already decided.
#[derive(Clone, Copy)]
struct Carrier<'a> {
    video: Option<&'a VideoTrack>,
    is_dv: bool,
    re_encoding: bool,
    repackaging: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum DecodeProblem {
    Codec,
    Limits,
}

fn decode_state(engine: &EngineCaps, t: &VideoTrack) -> Result<Tri, DecodeProblem> {
    let mut any_for_codec = false;
    let mut best = None;
    let fps = t.frame_rate.map_or(0.0, |r| r.nominal().as_f64());
    for f in engine.video.iter().filter(|f| f.codec == t.codec) {
        if f.state == Tri::No {
            continue;
        }
        any_for_codec = true;
        let fits = t.bit_depth <= f.max_bit_depth
            && t.width <= f.max_width
            && t.height <= f.max_height
            && fps <= f64::from(f.max_fps) + 0.5
            && match (t.level, f.max_level) {
                (Some(level), Some(max)) => level <= max,
                _ => true,
            };
        if fits && (best.is_none() || f.state == Tri::Yes) {
            best = Some(f.state);
        }
    }
    best.ok_or(if any_for_codec {
        DecodeProblem::Limits
    } else {
        DecodeProblem::Codec
    })
}

/// Everything one engine's plan needs to know.
struct Ctx<'a> {
    media: &'a MediaInfo,
    caps: &'a DeviceCaps,
    engine: &'a EngineCaps,
    request: &'a Request,
    rules: Rules,
}

/// The picture we'd like to send, before limits force a re-encode.
struct PictureOutcome {
    action: PictureAction,
    picture: Picture,
    reasons: Vec<Reason>,
    /// A picture we'd rather not send, sent because this engine has nothing better. Another
    /// engine's plan that avoids it wins, even if that plan costs more or claims a better picture.
    avoidable: bool,
}

impl PictureOutcome {
    fn new(action: PictureAction, picture: Picture, reasons: Vec<Reason>) -> PictureOutcome {
        PictureOutcome {
            action,
            picture,
            reasons,
            avoidable: false,
        }
    }

    fn avoidable(mut self) -> PictureOutcome {
        self.avoidable = true;
        self
    }
}

#[derive(Clone, Copy)]
enum PictureAction {
    Copy,
    /// Rewrite on the server, keeping the base layer.
    Rewrite,
    ClientToneMap(ToneMapTarget),
    /// Play HLG, with the engine converting the primaries.
    ClientPrimaries,
    /// The server has to re-encode to change the picture. What to is settled with the rest of
    /// re-encoding, because a bitrate limit can bring it to the same place.
    ServerToneMap,
    /// Nothing here can make a right picture from this, and sending it would show the wrong one.
    Stop(ReasonCode),
}

/// What DR-57 says about sending HDR10 to this screen.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Hdr10Route {
    /// The screen said yes.
    Accepted,
    /// Nobody knows about the screen, and the chain is known to convert for it if it's SDR.
    ChainConverts,
    /// Nobody knows about the screen or the chain. If nothing converts and the screen is SDR, the
    /// picture is washed out: 39% of the colour, hue 11 degrees off (colour spike, row 3j).
    NotKnown,
    /// The screen or the decoder said no.
    Refused,
}

impl Hdr10Route {
    fn keeps_hdr(self) -> bool {
        matches!(self, Hdr10Route::Accepted | Hdr10Route::ChainConverts)
    }
}

impl Ctx<'_> {
    fn offline(&self) -> bool {
        self.request.network.route == Route::Offline
    }

    fn already_failed(&self, route: FailedRoute) -> bool {
        !self.rules.wrong(Mutant::IgnoreFailedRoutes)
            && self.request.choice.excluded_routes.contains(&route)
    }

    fn transcoding_off(&self) -> bool {
        self.request.policy.transcode == TranscodeSetting::Off
            && !self.rules.wrong(Mutant::IgnoreTranscodeOff)
    }

    /// The server can re-encode the picture at all, and is allowed to.
    fn can_encode(&self) -> bool {
        !self.offline()
            && !self.transcoding_off()
            && self
                .request
                .server
                .video_encoders
                .iter()
                .any(|codec| !self.already_failed(FailedRoute::VideoEncode { codec: *codec }))
    }

    /// The server can re-encode this file for this engine, at this depth, right now.
    fn server_can_re_encode(&self, bit_depth: u8) -> bool {
        let limit = self.bitrate_limit().map(|(limit, _)| limit);
        self.can_encode()
            && self.transcode_container().is_some()
            && self
                .encode_target(self.media.main_video(), bit_depth, limit)
                .is_some()
    }

    /// The server can apply profile 5's reshaping and write the result. Without reshaping, a
    /// tone-map keeps the wrong hues, so one is never offered (colour spike, row O3).
    fn can_reshape(&self) -> bool {
        let server = &self.request.server;
        (server.p5_reshape || self.rules.wrong(Mutant::P5ToneMapWithoutReshaper))
            && !server.video_encoders.is_empty()
    }

    /// The server can rewrite this file's HLG as PQ, and the screen wants that.
    fn server_hlg_to_pq(&self) -> bool {
        let ability =
            self.request.server.hlg_to_pq || self.rules.wrong(Mutant::HlgToPqWithoutAbility);
        ability && self.wants_pq_for_hlg() && self.server_can_re_encode(10)
    }

    /// The screen takes HDR10 and not HLG.
    fn wants_pq_for_hlg(&self) -> bool {
        !self.rules.wrong(Mutant::KeepHlgAsSdrOnPqScreen)
            && self.accepts(HdrFormat::Hlg) == Tri::No
            && self.accepts(HdrFormat::Hdr10) == Tri::Yes
    }

    /// Why nothing can play, once a failed route may be the cause.
    fn no_path(&self) -> ReasonCode {
        let film_failed = self
            .request
            .choice
            .excluded_routes
            .iter()
            .any(|route| !route.is_subtitle());
        if film_failed {
            ReasonCode::TranscodeFailed
        } else {
            ReasonCode::NoPlayablePath
        }
    }

    /// The screen and this engine both take this HDR format.
    fn accepts(&self, format: HdrFormat) -> Tri {
        let screen = lookup(&self.caps.display.hdr_accepted, &format).0;
        let decoder = lookup(&self.engine.hdr_decode, &format).0;
        if self.rules.wrong(Mutant::IgnoreDisplay) {
            return decoder;
        }
        both(screen, decoder)
    }

    /// DR-57's test. The rule is about the screen: if the screen said yes and only the decoder is in
    /// doubt, that's the usual "try, with a fallback ready" (core/02 section 2.2 rule 1).
    fn hdr10_route(&self) -> Hdr10Route {
        match self.accepts(HdrFormat::Hdr10) {
            Tri::Yes => Hdr10Route::Accepted,
            Tri::No => Hdr10Route::Refused,
            Tri::Unknown => {
                let screen = lookup(&self.caps.display.hdr_accepted, &HdrFormat::Hdr10).0;
                let chain = self.caps.display.converts_hdr_for_sdr.state;
                if screen == Tri::Yes {
                    Hdr10Route::Accepted
                } else if chain == Tri::Yes && !self.rules.wrong(Mutant::IgnoreChainFact) {
                    Hdr10Route::ChainConverts
                } else {
                    Hdr10Route::NotKnown
                }
            }
        }
    }

    /// Dolby Vision of this profile really reaches the screen. An Unknown screen or signal path
    /// counts as No, and the file falls back. That's not free: an HDR10 base layer is only as safe
    /// as HDR10 is on that screen, and profile 5 has no usable base layer at all (colour spike).
    fn dv_state(&self, profile: DvProfileCap) -> Tri {
        let decoder = lookup(&self.engine.dv_profiles, &profile).0;
        if self.rules.wrong(Mutant::IgnoreDisplay) {
            return decoder;
        }
        if self.request.choice.prefer_base_layer {
            return Tri::No;
        }
        let screen = lookup(&self.caps.display.hdr_accepted, &HdrFormat::DolbyVision).0;
        let signal = if self.rules.wrong(Mutant::IgnoreSignalDv) {
            Tri::Yes
        } else {
            self.engine.can_signal_dv.state
        };
        if screen != Tri::Yes || signal != Tri::Yes {
            return Tri::No;
        }
        decoder
    }

    fn tone_map_to_sdr(&self, source: ToneMapSource, reasons: Vec<Reason>) -> PictureOutcome {
        let action = if lookup(&self.engine.client_tone_map, &source).0 == Tri::Yes {
            PictureAction::ClientToneMap(ToneMapTarget::Sdr)
        } else {
            PictureAction::ServerToneMap
        };
        PictureOutcome::new(action, Picture::Sdr, reasons)
    }

    /// DR-57, first row and last row. A screen that answered isn't affected. Nothing here is
    /// presented: tone-mapping is recorded silently (DR-55).
    fn hdr10_path(&self, mut reasons: Vec<Reason>, picture: Picture) -> PictureOutcome {
        match self.hdr10_route() {
            Hdr10Route::Accepted => {
                if self.accepts(HdrFormat::Hdr10) == Tri::Unknown {
                    reasons.push(assumed("engine decodes HDR10"));
                }
                PictureOutcome::new(PictureAction::Copy, picture, reasons)
            }
            Hdr10Route::ChainConverts => {
                reasons.push(assumed("screen takes HDR10, or the chain converts it"));
                PictureOutcome::new(PictureAction::Copy, picture, reasons)
            }
            Hdr10Route::Refused => {
                reasons.push(Reason::new(ReasonCode::DisplayHdrNotAccepted));
                self.tone_map_to_sdr(ToneMapSource::Hdr10, reasons)
            }
            Hdr10Route::NotKnown if self.rules.wrong(Mutant::SendHdr10Blind) => {
                reasons.push(assumed("screen takes HDR10"));
                PictureOutcome::new(PictureAction::Copy, picture, reasons)
            }
            Hdr10Route::NotKnown => {
                let client = lookup(&self.engine.client_tone_map, &ToneMapSource::Hdr10).0;
                let converter = client == Tri::Yes
                    || self.server_can_re_encode(8)
                    || self.rules.wrong(Mutant::StopWithoutConverter);
                if converter {
                    reasons.push(assumed("screen doesn't take HDR10"));
                    reasons.push(Reason::new(ReasonCode::DisplayHdrUnknownTonemapped));
                    return self.tone_map_to_sdr(ToneMapSource::Hdr10, reasons);
                }
                // A picture beats no picture, even though this one may be washed out.
                reasons.push(assumed(
                    "screen takes HDR10, and nothing here can convert it",
                ));
                PictureOutcome::new(PictureAction::Copy, picture, reasons).avoidable()
            }
        }
    }

    /// HLG to send as it is: with the primaries converted, if they need it and this engine can.
    fn hlg_as_it_is(&self) -> PictureAction {
        let wide = self
            .media
            .main_video()
            .is_some_and(|t| t.colour.primaries != Primaries::Bt709);
        if wide && self.engine.client_primaries_to_709.state == Tri::Yes {
            PictureAction::ClientPrimaries
        } else {
            PictureAction::Copy
        }
    }

    /// DR-57, second row, and HLG on a screen that takes HDR10 and not HLG.
    fn hlg_path(&self, mut reasons: Vec<Reason>) -> PictureOutcome {
        match self.accepts(HdrFormat::Hlg) {
            Tri::Yes => PictureOutcome::new(PictureAction::Copy, Picture::Hlg, reasons),
            Tri::Unknown => {
                reasons.push(assumed("screen takes HLG"));
                let chain = self.caps.display.converts_hdr_for_sdr.state;
                let action = if chain == Tri::Yes {
                    PictureAction::Copy
                } else {
                    self.hlg_as_it_is()
                };
                PictureOutcome::new(action, Picture::Hlg, reasons)
            }
            Tri::No
                if self.wants_pq_for_hlg() && self.engine.client_hlg_to_pq.state == Tri::Yes =>
            {
                reasons.push(Reason::new(ReasonCode::HlgConvertedPq));
                PictureOutcome::new(
                    PictureAction::ClientToneMap(ToneMapTarget::Hdr10),
                    Picture::Hdr10,
                    reasons,
                )
            }
            Tri::No if self.server_hlg_to_pq() => {
                reasons.push(Reason::new(ReasonCode::HlgConvertedPq));
                PictureOutcome::new(PictureAction::ServerToneMap, Picture::Hdr10, reasons)
            }
            // HLG on a screen that doesn't know it looks normal, but less saturated and a little
            // dark: 77% of the colour, hue 9 degrees off on BT.709 (colour spike, row 2e). It's
            // survivable, and it isn't the right picture, so a route that keeps the range wins.
            Tri::No => {
                reasons.push(Reason::new(ReasonCode::DisplayHdrNotAccepted));
                let screen = |format| lookup(&self.caps.display.hdr_accepted, &format).0;
                let outcome = PictureOutcome::new(self.hlg_as_it_is(), Picture::HlgAsSdr, reasons);
                if screen(HdrFormat::Hdr10) == Tri::Yes && screen(HdrFormat::Hlg) == Tri::No {
                    outcome.avoidable()
                } else {
                    outcome
                }
            }
        }
    }

    /// DR-57, third row, and any other Dolby Vision with no usable base layer. Only a reshaper makes
    /// a right picture from this, wherever the screen stands. With none, stop.
    fn p5_like_path(&self) -> PictureOutcome {
        if self.rules.wrong(Mutant::P5HasBaseLayer) {
            return self.hdr10_path(vec![], Picture::Hdr10);
        }
        let mut reasons = vec![Reason::new(ReasonCode::DvP5Tonemapped)];
        let route = self.hdr10_route();
        let server = self.can_reshape();
        if route.keeps_hdr() && server {
            if route == Hdr10Route::ChainConverts {
                reasons.push(assumed("screen takes HDR10, or the chain converts it"));
            }
            return PictureOutcome::new(PictureAction::ServerToneMap, Picture::Hdr10, reasons);
        }
        if server || lookup(&self.engine.client_tone_map, &ToneMapSource::DvP5).0 == Tri::Yes {
            if route == Hdr10Route::NotKnown {
                reasons.push(assumed("screen doesn't take HDR10"));
                reasons.push(Reason::new(ReasonCode::DisplayHdrUnknownTonemapped));
            }
            return self.tone_map_to_sdr(ToneMapSource::DvP5, reasons);
        }
        if self.rules.wrong(Mutant::P5RawWhenNoConverter) {
            return PictureOutcome::new(PictureAction::Copy, Picture::Hdr10, reasons);
        }
        PictureOutcome::new(
            PictureAction::Stop(ReasonCode::DvP5NoConverter),
            Picture::None,
            vec![],
        )
    }

    fn base_layer_path(&self, base: DvBaseLayer, source_is_dv: bool) -> PictureOutcome {
        let note = || {
            if source_is_dv {
                vec![Reason::new(ReasonCode::DvNotSupportedBaseLayer)]
            } else {
                vec![]
            }
        };
        match base {
            DvBaseLayer::None => self.p5_like_path(),
            DvBaseLayer::Hdr10 => self.hdr10_path(note(), Picture::Hdr10),
            DvBaseLayer::Hlg => self.hlg_path(vec![]),
            DvBaseLayer::Sdr => PictureOutcome::new(PictureAction::Copy, Picture::Sdr, note()),
        }
    }

    fn dv_copy(&self, state: Tri) -> PictureOutcome {
        let reasons = if state == Tri::Unknown {
            vec![assumed("engine decodes this Dolby Vision profile")]
        } else {
            vec![]
        };
        PictureOutcome::new(PictureAction::Copy, Picture::DolbyVision, reasons)
    }

    /// The Dolby Vision table, core/02 section 6.
    fn picture_for_dv(&self, dv: core_mediainfo::DolbyVision) -> PictureOutcome {
        let profile = match dv.kind {
            DvKind::P5 => Some(DvProfileCap::P5),
            DvKind::P7 => Some(DvProfileCap::P7),
            DvKind::P8_1 => Some(DvProfileCap::P8_1),
            DvKind::P8_4 => Some(DvProfileCap::P8_4),
            DvKind::P10 => Some(DvProfileCap::P10),
            DvKind::P8_2 | DvKind::Other => None,
        };
        if self.rules.wrong(Mutant::PassThroughP7) && dv.kind == DvKind::P7 {
            return self.dv_copy(Tri::Yes);
        }
        if let Some(profile) = profile {
            let state = self.dv_state(profile);
            if state != Tri::No {
                return self.dv_copy(state);
            }
        }
        if dv.kind == DvKind::P7 {
            let can_show_81 = self.dv_state(DvProfileCap::P8_1) == Tri::Yes
                || self.rules.wrong(Mutant::RewriteP7Always);
            let can_rewrite =
                self.request.server.dv_rewrite && !self.already_failed(FailedRoute::DvRewrite);
            if can_show_81 && can_rewrite && !self.offline() {
                let mut reasons = vec![Reason::new(ReasonCode::DvProfile7Converted)];
                match dv.enhancement {
                    Enhancement::Fel if !self.rules.wrong(Mutant::SilentFelDrop) => {
                        reasons.push(Reason::new(ReasonCode::DvFelDropped));
                    }
                    Enhancement::Unknown if !self.rules.wrong(Mutant::SilentFelDrop) => {
                        reasons.push(Reason::new(ReasonCode::DvEnhancementLayerUnknown));
                    }
                    _ => {}
                }
                return PictureOutcome::new(PictureAction::Rewrite, Picture::DolbyVision, reasons);
            }
        }
        self.base_layer_path(dv.base_layer(), true)
    }

    fn picture(&self, t: &VideoTrack) -> PictureOutcome {
        if let Some(mut dv) = t.hdr.dolby_vision {
            // A profile on the wrong codec, such as 8.1 on AV1, can't be what the stream is. The
            // parser already calls it `Other`. This covers facts that never went through it.
            if !dv.fits(t.codec) && !self.rules.wrong(Mutant::BelieveDvProfileOnWrongCodec) {
                dv.kind = DvKind::Other;
            }
            return self.picture_for_dv(dv);
        }
        let mut outcome = match t.hdr.transfer {
            Transfer::Sdr => PictureOutcome::new(PictureAction::Copy, Picture::Sdr, vec![]),
            Transfer::Hlg => self.hlg_path(vec![]),
            Transfer::Pq if t.hdr.hdr10plus == Some(true) => {
                if self.accepts(HdrFormat::Hdr10Plus) == Tri::Yes {
                    PictureOutcome::new(PictureAction::Copy, Picture::Hdr10Plus, vec![])
                } else {
                    let mut outcome = self.hdr10_path(vec![], Picture::Hdr10);
                    if matches!(outcome.action, PictureAction::Copy) {
                        outcome
                            .reasons
                            .push(Reason::new(ReasonCode::Hdr10PlusStaticFallback));
                    }
                    outcome
                }
            }
            Transfer::Pq => self.hdr10_path(vec![], Picture::Hdr10),
        };
        if t.colour.pq_inferred {
            outcome
                .reasons
                .push(Reason::new(ReasonCode::MediaPqInferred));
        }
        outcome
    }

    fn source_kbps(&self) -> Option<u32> {
        self.media.bit_rate_kbps.or_else(|| {
            let video = self.media.main_video().and_then(|v| v.bit_rate_kbps);
            let audio = self.media.default_audio().and_then(|a| a.bit_rate_kbps);
            match (video, audio) {
                (None, None) => None,
                (v, a) => Some(v.unwrap_or(0).saturating_add(a.unwrap_or(0))),
            }
        })
    }

    /// The tightest bitrate limit that applies, and which code explains it.
    fn bitrate_limit(&self) -> Option<(u32, ReasonCode)> {
        let policy = &self.request.policy;
        let network = &self.request.network;
        let mut limits: Vec<(u32, ReasonCode)> = Vec::new();
        if let Some(limit) = self
            .engine
            .max_bitrate_kbps
            .as_ref()
            .filter(|f| f.state == Tri::Yes)
        {
            limits.push((limit.value, ReasonCode::VideoLimitsExceeded));
        }
        if network.route != Route::Offline {
            if network.route == Route::Remote && !self.rules.wrong(Mutant::IgnoreRemoteCap) {
                limits.extend(
                    policy
                        .remote_cap_kbps
                        .map(|c| (c, ReasonCode::NetworkRemoteCap)),
                );
            }
            limits.extend(
                policy
                    .role_cap_kbps
                    .map(|c| (c, ReasonCode::PolicyGuestLimit)),
            );
            limits.extend(
                policy
                    .user_cap_kbps
                    .map(|c| (c, ReasonCode::PolicyQualityLimit)),
            );
            let chosen = self.request.choice.quality_cap_kbps;
            limits.extend(chosen.map(|c| (c, ReasonCode::PolicyQualityLimit)));
            // 1.1 times the bitrate: the test in core/02 section 9.2.
            limits.extend(
                network
                    .measured_kbps
                    .map(|m| (m / 11 * 10, ReasonCode::NetworkThroughputLow)),
            );
        }
        limits.into_iter().min_by_key(|(limit, _)| *limit)
    }

    /// The best codec this engine can play and the server can make, at the largest size that
    /// the source, the policy, the bitrate limit and the decoder all allow.
    fn encode_target(
        &self,
        t: Option<&VideoTrack>,
        bit_depth: u8,
        limit: Option<u32>,
    ) -> Option<Encode> {
        let source_height = t.map_or(1080, |t| t.height).max(1);
        let source_width = t.map_or(1920, |t| t.width).max(1);
        let mut height = source_height;
        if let Some(max) = self.request.policy.role_max_height {
            height = height.min(max);
        }
        if let Some(limit) = limit {
            height = height.min(height_for_bitrate(limit));
        }
        // A codec known to work beats one nobody can vouch for. Unknown means try (section 2.2).
        for state in [Tri::Yes, Tri::Unknown] {
            for codec in &self.request.server.video_encoders {
                if self.already_failed(FailedRoute::VideoEncode { codec: *codec }) {
                    continue;
                }
                let decoder_height = self
                    .engine
                    .video
                    .iter()
                    .filter(|f| {
                        f.codec == *codec && f.state == state && f.max_bit_depth >= bit_depth
                    })
                    .map(|f| f.max_height)
                    .max();
                let Some(decoder_height) = decoder_height else {
                    continue;
                };
                let height = height.min(decoder_height);
                let width = u64::from(source_width) * u64::from(height) / u64::from(source_height);
                // Leave room for sound. A working number, as is the ladder of sizes below.
                let room = limit.map_or(u32::MAX, |l| l.saturating_sub(640).max(l / 2));
                let source = self.source_kbps().filter(|k| *k > 0).unwrap_or(u32::MAX);
                return Some(Encode {
                    codec: *codec,
                    width: u32::try_from(width).unwrap_or(source_width),
                    height,
                    bitrate_kbps: room.min(source).min(bitrate_for_height(height)),
                    bit_depth,
                });
            }
        }
        None
    }

    fn bitstream_for(t: &AudioTrack) -> Option<Bitstream> {
        match t.codec {
            AudioCodec::Ac3 => Some(Bitstream::Ac3),
            AudioCodec::Eac3 if t.atmos => Some(Bitstream::Eac3Joc),
            AudioCodec::Eac3 => Some(Bitstream::Eac3),
            AudioCodec::Dts | AudioCodec::DtsHdHra => Some(Bitstream::Dts),
            AudioCodec::DtsHdMa => Some(Bitstream::DtsHdMa),
            AudioCodec::TrueHd => Some(Bitstream::TrueHd),
            _ => None,
        }
    }

    fn pcm_channels(&self) -> u8 {
        let fact = &self.caps.audio_out.pcm_max_channels;
        if fact.state == Tri::Yes {
            fact.value
        } else {
            2
        }
    }

    /// The order in core/02 section 7.1, for one track. `None` means this engine can't play it.
    fn audio_for_track(&self, t: &AudioTrack) -> Option<AudioOutcome> {
        let out = &self.caps.audio_out;
        let choice = &self.request.choice;
        let bitstream = Self::bitstream_for(t);
        let mut reasons = Vec::new();
        let passthrough = bitstream.map_or(Tri::No, |b| lookup(&out.passthrough, &b).0);
        let believes = passthrough == Tri::Yes
            || (passthrough == Tri::Unknown && self.rules.wrong(Mutant::UnknownPassthroughIsYes));
        if believes && !choice.convert_audio {
            return Some(AudioOutcome {
                action: AudioAction::Passthrough {
                    track: t.index,
                    bitstream: bitstream?,
                },
                codec: Some(t.codec),
                atmos: t.atmos,
                channels: t.channels,
                reasons,
                needs_server: false,
            });
        }
        if passthrough == Tri::Unknown {
            reasons.push(Reason::new(ReasonCode::AudioPassthroughUnknown));
            reasons.push(assumed("receiver takes this bitstream"));
        }
        let decode = lookup(&self.engine.audio_decode, &t.codec).0;
        if decode != Tri::No && !choice.convert_audio {
            if decode == Tri::Unknown {
                reasons.push(assumed("engine decodes this audio"));
            }
            let mat = t.codec == AudioCodec::Eac3
                && t.atmos
                && out.mat_available.state == Tri::Yes
                && self.engine.can_emit_mat.state == Tri::Yes;
            if mat {
                reasons.push(Reason::new(ReasonCode::AudioAtmosViaMat));
                return Some(AudioOutcome {
                    action: AudioAction::Copy { track: t.index },
                    codec: Some(t.codec),
                    atmos: true,
                    channels: t.channels,
                    reasons,
                    needs_server: false,
                });
            }
            let spatial = out.spatial.state == Tri::Yes;
            // TrueHD and the DTS family are ours to decode. Everything else the platform plays.
            let decoded_here = matches!(
                t.codec,
                AudioCodec::TrueHd | AudioCodec::Dts | AudioCodec::DtsHdHra | AudioCodec::DtsHdMa
            );
            // The track leaves whole for a chain nobody can see into, as on TV web (2.2 rule 4).
            // We can't promise Atmos there, and we can't say it was lost.
            let fate_unknown = !decoded_here && passthrough == Tri::Unknown;
            if t.atmos && (decoded_here || (!spatial && !fate_unknown)) {
                reasons.push(Reason::new(ReasonCode::AudioAtmosLost));
            }
            if t.dts_x {
                reasons.push(Reason::new(ReasonCode::AudioObjectsLost));
            }
            let channels = t.channels.min(self.pcm_channels().max(2));
            if decoded_here {
                reasons.push(Reason::new(ReasonCode::AudioLosslessBitstreamUnavailable));
                return Some(AudioOutcome {
                    action: AudioAction::ClientDecodeToPcm {
                        track: t.index,
                        channels,
                    },
                    codec: None,
                    atmos: false,
                    channels,
                    reasons,
                    needs_server: false,
                });
            }
            return Some(AudioOutcome {
                action: AudioAction::Copy { track: t.index },
                codec: Some(t.codec),
                atmos: t.atmos && spatial,
                channels,
                reasons,
                needs_server: false,
            });
        }
        self.server_audio(t, reasons)
    }

    fn server_audio(&self, t: &AudioTrack, mut reasons: Vec<Reason>) -> Option<AudioOutcome> {
        if self.offline() {
            return None;
        }
        let server = &self.request.server;
        // E-AC-3 keeps 5.1 and works almost everywhere. Browsers take AAC or Opus (section 7.1).
        // A codec known to work beats one nobody can vouch for.
        let order = [
            AudioCodec::Eac3,
            AudioCodec::Aac,
            AudioCodec::Opus,
            AudioCodec::Ac3,
        ];
        let mut found = None;
        for state in [Tri::Yes, Tri::Unknown] {
            found = order.into_iter().find(|codec| {
                lookup(&self.engine.audio_decode, codec).0 == state
                    && server.audio_encoders.contains(codec)
                    && !self.already_failed(FailedRoute::AudioEncode { codec: *codec })
            });
            if found.is_some() {
                if state == Tri::Unknown {
                    reasons.push(assumed("engine decodes what the server converts to"));
                }
                break;
            }
        }
        let codec = found?;
        let most = 6;
        if self.request.choice.convert_audio {
            reasons.push(Reason::new(ReasonCode::UserRequested));
        } else {
            reasons.push(Reason::new(ReasonCode::AudioCodecUnsupported));
        }
        if t.atmos {
            reasons.push(Reason::new(ReasonCode::AudioAtmosLost));
        }
        if t.dts_x {
            reasons.push(Reason::new(ReasonCode::AudioObjectsLost));
        }
        let channels = t.channels.min(most);
        Some(AudioOutcome {
            action: AudioAction::Transcode {
                track: t.index,
                codec,
                channels,
            },
            codec: Some(codec),
            atmos: false,
            channels,
            reasons,
            needs_server: true,
        })
    }

    /// The track arrives untouched, in whatever the picture has to travel in.
    fn carried_as_is(&self, carrier: Carrier, outcome: &AudioOutcome) -> bool {
        if outcome.needs_server {
            return false;
        }
        if !carrier.re_encoding && !carrier.repackaging {
            return true;
        }
        let Some(codec) = outcome.codec else {
            return false;
        };
        if outcome.atmos && self.rules.wrong(Mutant::DropAtmosWhenRepackaging) {
            return false;
        }
        let target = if carrier.re_encoding {
            self.transcode_container()
        } else {
            self.repackage_target(carrier.video, carrier.is_dv, Some(codec))
        };
        target.is_some_and(|target| holds_audio(target, codec))
    }

    /// Picks the track. Atmos comes first: the track the file would play, if it gets through whole,
    /// then another Atmos track in the file. After that, any track that spares a conversion.
    fn audio(&self, carrier: Carrier) -> Result<AudioOutcome, ()> {
        let choice = &self.request.choice;
        let picked = match choice.audio_track {
            Some(index) => self.media.audio.iter().find(|a| a.index == index),
            None => self.media.default_audio(),
        };
        let Some(track) = picked else {
            return Ok(AudioOutcome {
                action: AudioAction::None,
                codec: None,
                atmos: false,
                channels: 0,
                reasons: vec![],
                needs_server: false,
            });
        };
        let first = self.audio_for_track(track);
        let keeps_atmos =
            |o: &AudioOutcome| o.atmos && !o.needs_server && self.carried_as_is(carrier, o);
        if first.as_ref().is_some_and(keeps_atmos) {
            return first.ok_or(());
        }
        let may_swap = choice.audio_track.is_none()
            && !choice.convert_audio
            && !self.request.policy.prefer_original_audio;
        let others = || {
            self.media
                .audio
                .iter()
                .filter(|a| a.index != track.index && !a.commentary && a.language == track.language)
        };
        let swapped = |mut outcome: AudioOutcome, other: &AudioTrack| {
            if track.atmos && !other.atmos {
                outcome
                    .reasons
                    .push(Reason::new(ReasonCode::AudioAtmosLost));
            }
            outcome
                .reasons
                .push(Reason::new(ReasonCode::AudioAlternateTrack).with("track", other.index));
            outcome
        };
        if may_swap && !self.rules.wrong(Mutant::SkipAtmosTrack) {
            for other in others().filter(|a| a.atmos) {
                if let Some(outcome) = self.audio_for_track(other).filter(keeps_atmos) {
                    return Ok(swapped(outcome, other));
                }
            }
        }
        let would_convert = first
            .as_ref()
            .is_none_or(|o| !self.carried_as_is(carrier, o));
        if may_swap && would_convert && !self.rules.wrong(Mutant::SkipSecondTrack) {
            // An Atmos track first, even one we can't promise: it can't do worse than a plain one.
            for other in others()
                .filter(|a| a.atmos)
                .chain(others().filter(|a| !a.atmos))
            {
                let unconverted = self
                    .audio_for_track(other)
                    .filter(|o| self.carried_as_is(carrier, o));
                if let Some(outcome) = unconverted {
                    return Ok(swapped(outcome, other));
                }
            }
        }
        first.ok_or(())
    }

    fn wanted_subtitle(&self) -> WantedSubtitle<'_> {
        let subs = &self.media.subtitles;
        match self.request.choice.subtitles {
            SubtitleChoice::Off => WantedSubtitle::Nothing,
            SubtitleChoice::Track(index) => subs
                .iter()
                .find(|s| s.index == index)
                .map_or(WantedSubtitle::Missing(index), WantedSubtitle::Track),
            SubtitleChoice::Automatic => subs
                .iter()
                .find(|s| s.forced)
                .map_or(WantedSubtitle::Nothing, WantedSubtitle::Track),
        }
    }

    /// Re-encoding this picture would give the wrong colours, so it never comes up.
    fn wrong_if_re_encoded(&self) -> bool {
        self.media
            .main_video()
            .and_then(|t| t.hdr.dolby_vision)
            .is_some_and(|dv| dv.base_layer() == DvBaseLayer::None)
            && !self.can_reshape()
    }

    /// Every way of showing this track that's left, best first. A failed one isn't tried again.
    fn subtitle_ways(&self, t: &SubtitleTrack) -> Vec<SubOutcome> {
        let track = t.index;
        let client = |reasons| SubOutcome {
            action: SubAction::ClientRender {
                track,
                format: t.format,
            },
            reasons,
        };
        let mut ways = Vec::new();
        let render = lookup(&self.engine.subtitle_render, &t.format).0;
        let can_draw = !self.already_failed(FailedRoute::SubtitleRender { track });
        let bitmap = !t.format.is_text();
        let burn_anyway = bitmap && self.rules.wrong(Mutant::AlwaysBurnBitmaps);
        let convert_anyway =
            !bitmap && t.format != SubFormat::WebVtt && self.rules.wrong(Mutant::AlwaysConvertSubs);
        if can_draw && render == Tri::Yes && !burn_anyway && !convert_anyway {
            ways.push(client(vec![]));
        }
        let unknown = can_draw && render == Tri::Unknown;
        let unknown_way = || client(vec![assumed("engine draws this subtitle format")]);
        if self.offline() {
            // Unknown means try (core/02 section 2.2 rule 1), and drawing it needs no server.
            if unknown {
                ways.push(unknown_way());
            }
            return ways;
        }
        let vtt = lookup(&self.engine.subtitle_render, &SubFormat::WebVtt).0;
        if !bitmap
            && vtt != Tri::No
            && t.format != SubFormat::Other
            && !self.already_failed(FailedRoute::SubtitleConvert { track })
        {
            let mut reasons = vec![
                Reason::new(ReasonCode::SubsConvertedWebVtt)
                    .with("styling_lost", t.format == SubFormat::Ass),
            ];
            if vtt == Tri::Unknown {
                reasons.push(assumed("engine draws WebVTT"));
            }
            ways.push(SubOutcome {
                action: SubAction::ConvertToWebVtt { track },
                reasons,
            });
        }
        if unknown {
            ways.push(unknown_way());
        }
        if self.can_encode()
            && !self.wrong_if_re_encoded()
            && !self.already_failed(FailedRoute::SubtitleBurnIn { track })
        {
            ways.push(SubOutcome {
                action: SubAction::BurnIn { track },
                reasons: vec![Reason::new(ReasonCode::SubsBurnInRequired)],
            });
        }
        ways
    }

    /// Why no way of showing this track is left. What the person could change comes first, then
    /// what was tried and failed, then what was never possible.
    fn why_not_shown(&self, track: u32) -> SubtitleProblem {
        let routes = &self.request.choice.excluded_routes;
        let encoders = &self.request.server.video_encoders;
        let all_encoders_failed = !encoders.is_empty()
            && encoders
                .iter()
                .all(|codec| routes.contains(&FailedRoute::VideoEncode { codec: *codec }));
        if self.offline() {
            SubtitleProblem::Offline
        } else if self.transcoding_off() {
            SubtitleProblem::TranscodingOff
        } else if all_encoders_failed || routes.contains(&FailedRoute::SubtitleBurnIn { track }) {
            SubtitleProblem::BurnInFailed
        } else if routes.contains(&FailedRoute::SubtitleRender { track })
            || routes.contains(&FailedRoute::SubtitleConvert { track })
        {
            SubtitleProblem::LoadFailed
        } else {
            SubtitleProblem::FormatUnsupported
        }
    }

    fn container_state(&self, t: Option<&VideoTrack>, is_dv: bool) -> Tri {
        let source = self.media.container;
        let state = lookup(&self.engine.containers, &source).0;
        if state == Tri::No {
            return Tri::No;
        }
        if let Some(t) = t {
            if self.engine.refused_pairs.contains(&(source, t.codec)) {
                return Tri::No;
            }
            if is_dv
                && !self.engine.dv_containers.is_empty()
                && !self.engine.dv_containers.contains(&source)
            {
                return Tri::No;
            }
        }
        state
    }

    fn remux_target(&self, t: Option<&VideoTrack>, is_dv: bool) -> Option<Container> {
        REMUX_TARGETS.into_iter().find(|target| {
            !self.already_failed(FailedRoute::Repackage { container: *target })
                && lookup(&self.engine.containers, target).0 == Tri::Yes
                && t.is_none_or(|t| {
                    holds_video(*target, t.codec)
                        && !self.engine.refused_pairs.contains(&(*target, t.codec))
                })
                && (!is_dv
                    || self.engine.dv_containers.is_empty()
                    || self.engine.dv_containers.contains(target))
        })
    }

    /// Streamed Matroska is on offer. Unknown means try, as for decode (2.2 rule 1): if it fails,
    /// `FailedRoute::Repackage` brings the next way. TrueHD still has to be a confirmed
    /// passthrough before anything gets here, because a wrong guess there gives silence.
    fn matroska_stream_allowed(&self, t: Option<&VideoTrack>, is_dv: bool) -> bool {
        let caps = &self.engine.matroska_stream;
        let target = Container::Matroska;
        !self.rules.wrong(Mutant::IgnoreMatroskaRoute)
            && self.request.server.matroska_stream
            && !self.already_failed(FailedRoute::Repackage { container: target })
            && lookup(&self.engine.containers, &target).0 != Tri::No
            && caps.reads.state != Tri::No
            && caps.truehd.state != Tri::No
            && t.is_none_or(|t| {
                holds_video(target, t.codec)
                    && !self.engine.refused_pairs.contains(&(target, t.codec))
            })
            && (!is_dv
                || (caps.dolby_vision.state != Tri::No
                    && (self.engine.dv_containers.is_empty()
                        || self.engine.dv_containers.contains(&target))))
    }

    /// Where the server should repackage this: the usual place if it can hold the audio, then
    /// Matroska for TrueHD. Failing both, the usual place anyway, with the audio converted.
    fn repackage_target(
        &self,
        t: Option<&VideoTrack>,
        is_dv: bool,
        audio: Option<AudioCodec>,
    ) -> Option<Container> {
        let usual = self.remux_target(t, is_dv);
        let holds = |target: Container, codec: AudioCodec| holds_audio(target, codec);
        match audio {
            Some(codec) if !usual.is_some_and(|target| holds(target, codec)) => {
                let matroska =
                    codec == AudioCodec::TrueHd && self.matroska_stream_allowed(t, is_dv);
                if matroska {
                    Some(Container::Matroska)
                } else {
                    usual
                }
            }
            _ => usual,
        }
    }

    /// What the Matroska route rests on that nobody has confirmed.
    fn matroska_assumptions(&self, is_dv: bool) -> Vec<Reason> {
        let caps = &self.engine.matroska_stream;
        let mut out = Vec::new();
        if caps.reads.state == Tri::Unknown {
            out.push(assumed("engine reads a Matroska stream"));
        }
        if is_dv && caps.dolby_vision.state == Tri::Unknown {
            out.push(assumed("engine plays Dolby Vision from a Matroska stream"));
        }
        if caps.truehd.state == Tri::Unknown {
            out.push(assumed("engine reads TrueHD from a Matroska stream"));
        }
        out
    }

    fn transcode_container(&self) -> Option<Container> {
        REMUX_TARGETS.into_iter().find(|target| {
            !self.already_failed(FailedRoute::Repackage { container: *target })
                && lookup(&self.engine.containers, target).0 == Tri::Yes
        })
    }
}

fn height_for_bitrate(kbps: u32) -> u32 {
    match kbps {
        16_000.. => 2160,
        6_000.. => 1080,
        3_000.. => 720,
        1_500.. => 480,
        _ => 360,
    }
}

fn bitrate_for_height(height: u32) -> u32 {
    match height {
        1441.. => 20_000,
        721.. => 8_000,
        481.. => 4_000,
        361.. => 2_000,
        _ => 1_000,
    }
}

struct AudioOutcome {
    action: AudioAction,
    /// What travels in the container, if the server repackages. `None` once decoded here.
    codec: Option<AudioCodec>,
    atmos: bool,
    channels: u8,
    reasons: Vec<Reason>,
    needs_server: bool,
}

struct SubOutcome {
    action: SubAction,
    reasons: Vec<Reason>,
}

/// Which subtitle track this play is after, if any.
enum WantedSubtitle<'a> {
    Nothing,
    Track(&'a SubtitleTrack),
    /// The person chose a track this file doesn't have.
    Missing(u32),
}

/// One engine's plan, with what's needed to compare it to another's.
struct Candidate {
    plan: PlaybackPlan,
    engine_rank: usize,
    assumptions: usize,
    avoidable: bool,
}

impl Candidate {
    /// Smaller is better: playable first, then showing the subtitles that were wanted, then a
    /// picture we don't have to apologise for, then no re-encoding, then the best picture and sound,
    /// then fewer guesses, then the lowest rung, then the engine the surface prefers.
    fn score(
        &self,
    ) -> (
        u8,
        bool,
        bool,
        bool,
        std::cmp::Reverse<Picture>,
        std::cmp::Reverse<u8>,
        usize,
        u8,
        usize,
    ) {
        let p = &self.plan;
        (
            match p.status {
                PlanStatus::Ready => 0,
                PlanStatus::Unplayable => 1,
            },
            p.subtitle_error.is_some(),
            self.avoidable,
            p.video.re_encodes(),
            std::cmp::Reverse(p.expected.picture),
            std::cmp::Reverse(audio_rank(p)),
            self.assumptions,
            p.ladder_step,
            self.engine_rank,
        )
    }
}

fn audio_rank(p: &PlaybackPlan) -> u8 {
    if p.expected.atmos {
        return 4;
    }
    match p.audio {
        AudioAction::Passthrough { .. } | AudioAction::ClientDecodeToPcm { .. } => 3,
        AudioAction::Copy { .. } | AudioAction::None => 2,
        AudioAction::Transcode { .. } => 1,
    }
}

fn no_expected() -> ExpectedOutput {
    ExpectedOutput {
        picture: Picture::None,
        atmos: false,
        channels: 0,
    }
}

fn dedupe(reasons: &mut Vec<Reason>) {
    let mut seen = BTreeSet::new();
    reasons.retain(|r| seen.insert((r.code, r.params.clone())));
}

fn route_label(route: FailedRoute) -> String {
    match route {
        FailedRoute::VideoEncode { codec } => format!("video-encode:{codec:?}"),
        FailedRoute::AudioEncode { codec } => format!("audio-encode:{codec:?}"),
        FailedRoute::DvRewrite => "dv-rewrite".to_owned(),
        FailedRoute::Repackage { container } => format!("repackage:{container:?}"),
        FailedRoute::SubtitleRender { track } => format!("subtitle-render:{track}"),
        FailedRoute::SubtitleConvert { track } => format!("subtitle-convert:{track}"),
        FailedRoute::SubtitleBurnIn { track } => format!("subtitle-burn-in:{track}"),
    }
}

/// What failed before this plan, for the session timeline.
fn routes_tried(request: &Request) -> Option<Reason> {
    let routes = &request.choice.excluded_routes;
    if routes.is_empty() {
        return None;
    }
    let failed: Vec<String> = routes.iter().map(|route| route_label(*route)).collect();
    Some(Reason::new(ReasonCode::RouteFallback).with("failed", failed.join(",")))
}

fn unplayable(code: ReasonCode, version: Option<String>, engine: Option<String>) -> PlaybackPlan {
    PlaybackPlan {
        status: PlanStatus::Unplayable,
        engine,
        version,
        delivery: Delivery::None,
        video: VideoAction::None,
        audio: AudioAction::None,
        subtitles: SubAction::Off,
        subtitle_error: None,
        display_request: None,
        expected: no_expected(),
        ladder_step: 0,
        reasons: vec![Reason::new(code)],
        alternatives: vec![],
        decision_rules_version: DECISION_RULES_VERSION,
    }
}

/// DR-58: the first way of showing the wanted subtitles that lets the film play. A way that would
/// stop the film isn't a way at all. If none is left, the film plays with a subtitle error.
fn plan_on_engine(
    media: &MediaInfo,
    version: &str,
    caps: &DeviceCaps,
    engine: &EngineCaps,
    engine_rank: usize,
    request: &Request,
    rules: Rules,
) -> Candidate {
    let ctx = Ctx {
        media,
        caps,
        engine,
        request,
        rules,
    };
    let build = |subtitles| plan_with_subtitles(&ctx, version, engine_rank, subtitles);
    let error = match ctx.wanted_subtitle() {
        WantedSubtitle::Nothing => {
            return build(SubOutcome {
                action: SubAction::Off,
                reasons: vec![],
            });
        }
        WantedSubtitle::Track(t) => {
            for way in ctx.subtitle_ways(t) {
                let candidate = build(way);
                if candidate.plan.status == PlanStatus::Ready {
                    return candidate;
                }
            }
            SubtitleError {
                track: t.index,
                format: Some(t.format),
                language: t.language.clone(),
                forced: t.forced,
                problem: ctx.why_not_shown(t.index),
                next_steps: vec![],
            }
        }
        WantedSubtitle::Missing(track) => SubtitleError {
            track,
            format: None,
            language: None,
            forced: false,
            problem: SubtitleProblem::NotInFile,
            next_steps: vec![],
        },
    };
    let silent = rules.wrong(Mutant::SilentSubtitleFailure);
    let mut reason = Reason::new(ReasonCode::SubsNotShown)
        .with("track", error.track)
        .with("why", error.problem.as_str());
    if silent {
        reason.severity = Severity::Diagnostic;
    }
    let mut candidate = build(SubOutcome {
        action: SubAction::Off,
        reasons: vec![reason],
    });
    if candidate.plan.status == PlanStatus::Ready {
        if rules.wrong(Mutant::SubtitleFailureStopsFilm) {
            candidate.plan = unplayable(
                ReasonCode::NoPlayablePath,
                Some(version.to_owned()),
                Some(engine.engine.clone()),
            );
        } else if !silent {
            candidate.plan.subtitle_error = Some(error);
        }
    }
    candidate
}

fn plan_with_subtitles(
    ctx: &Ctx,
    version: &str,
    engine_rank: usize,
    subtitles: SubOutcome,
) -> Candidate {
    let Ctx {
        media,
        caps,
        engine,
        request,
        rules,
    } = *ctx;
    let t = media.main_video();
    // Step one, the picture: what would we like to send, and can this engine take the source?
    let outcome = t.map(|t| ctx.picture(t));
    let avoidable = outcome.as_ref().is_some_and(|o| o.avoidable);
    let finish = |plan: PlaybackPlan| {
        let assumptions = plan
            .reasons
            .iter()
            .filter(|r| r.code == ReasonCode::CapsAssumed)
            .count();
        // Re-encoding for some other reason already changed the picture.
        let avoidable = avoidable && !plan.video.re_encodes();
        Candidate {
            plan,
            engine_rank,
            assumptions,
            avoidable,
        }
    };
    // Anything that isn't presented goes after the reason that is, for support to read.
    let stop = |code, why: Vec<Reason>| {
        let mut plan = unplayable(code, Some(version.to_owned()), Some(engine.engine.clone()));
        plan.reasons.extend(why);
        plan.reasons.extend(routes_tried(request));
        dedupe(&mut plan.reasons);
        finish(plan)
    };
    let fail = |code| stop(code, vec![]);
    let offline = ctx.offline();
    let mut reasons: Vec<Reason> = Vec::new();

    if let Some(PictureAction::Stop(code)) = outcome.as_ref().map(|o| o.action) {
        return fail(code);
    }
    let mut picture = outcome.as_ref().map_or(Picture::None, |o| o.picture);
    let action = outcome.as_ref().map(|o| o.action);
    if let Some(o) = outcome {
        reasons.extend(o.reasons);
    }
    let mut re_encode_because: Vec<Reason> = Vec::new();
    let keeps_dv = picture == Picture::DolbyVision;

    if let Some(t) = t {
        match decode_state(engine, t) {
            Ok(Tri::Unknown) => reasons.push(assumed("engine decodes this video")),
            Ok(_) => {}
            Err(DecodeProblem::Codec) => {
                re_encode_because.push(Reason::new(ReasonCode::VideoCodecUnsupported));
            }
            Err(DecodeProblem::Limits) => {
                re_encode_because.push(Reason::new(ReasonCode::VideoLimitsExceeded));
            }
        }
    }

    // Limits: the owner's, the viewer's, the network's and the engine's.
    let limit = ctx.bitrate_limit();
    let source_kbps = ctx.source_kbps();
    if let Some((limit_kbps, code)) = limit {
        match source_kbps {
            Some(kbps) if kbps > limit_kbps => {
                re_encode_because.push(Reason::new(code).with("limit_kbps", limit_kbps));
            }
            Some(_) => {}
            None => reasons.push(assumed("this file fits the bitrate limit")),
        }
    }
    if let (false, Some(max), Some(t)) = (offline, request.policy.role_max_height, t)
        && t.height > max
    {
        re_encode_because.push(Reason::new(ReasonCode::PolicyGuestLimit).with("max_height", max));
    }
    if request.choice.convert_video {
        re_encode_because.push(Reason::new(ReasonCode::UserRequested));
    }

    // Step two, the subtitles and the container: neither may touch the picture on its own.
    // What the base layer would be, if the picture has to be re-encoded.
    let base = t.map_or(DvBaseLayer::Sdr, |t| match t.hdr.dolby_vision {
        Some(dv) => dv.base_layer(),
        None => match t.hdr.transfer {
            Transfer::Pq => DvBaseLayer::Hdr10,
            Transfer::Hlg => DvBaseLayer::Hlg,
            Transfer::Sdr => DvBaseLayer::Sdr,
        },
    });
    let wrong_if_re_encoded = ctx.wrong_if_re_encoded();
    let is_dv_copy = keeps_dv;
    let container_state = ctx.container_state(t, is_dv_copy);
    if container_state == Tri::Unknown {
        reasons.push(assumed("engine reads this container"));
    }
    let wrong_container = container_state == Tri::No;
    let rewrite = matches!(action, Some(PictureAction::Rewrite));
    let burn_in = matches!(subtitles.action, SubAction::BurnIn { .. });
    let convert_subs = matches!(subtitles.action, SubAction::ConvertToWebVtt { .. });
    let server_tone_map = matches!(action, Some(PictureAction::ServerToneMap));
    if wrong_container && rules.wrong(Mutant::TranscodeForContainer) {
        re_encode_because.push(Reason::new(ReasonCode::VideoCodecUnsupported));
    }

    // Step three, the audio, knowing what it will travel in.
    let carrier = Carrier {
        video: t,
        is_dv: is_dv_copy,
        re_encoding: t.is_some() && (!re_encode_because.is_empty() || server_tone_map || burn_in),
        repackaging: wrong_container || rewrite || convert_subs,
    };
    let audio = match ctx.audio(carrier) {
        Ok(audio) => audio,
        Err(()) if offline => return fail(ReasonCode::ServerUnavailable),
        Err(()) => {
            return stop(
                ctx.no_path(),
                vec![Reason::new(ReasonCode::AudioCodecUnsupported)],
            );
        }
    };
    let needs_remux = carrier.repackaging || audio.needs_server;
    let remux_target = ctx.repackage_target(t, is_dv_copy, audio.codec);
    if needs_remux && remux_target.is_none() && t.is_some() {
        // Nothing the server can repackage this into, so only re-encoding can reach this engine.
        re_encode_because.push(Reason::new(ReasonCode::VideoCodecUnsupported));
    }
    if audio.needs_server && rules.wrong(Mutant::TranscodeForAudio) {
        re_encode_because.push(Reason::new(ReasonCode::VideoCodecUnsupported));
    }

    let re_encoding = t.is_some() && (!re_encode_because.is_empty() || server_tone_map || burn_in);

    let mut video = match (t, action) {
        (None, _) | (_, None) => VideoAction::None,
        (_, Some(PictureAction::Copy)) => VideoAction::Copy,
        (_, Some(PictureAction::Rewrite)) => VideoAction::DvRewrite {
            to: DvProfileCap::P8_1,
        },
        (_, Some(PictureAction::ClientToneMap(to))) => VideoAction::ClientToneMap { to },
        (_, Some(PictureAction::ClientPrimaries)) => VideoAction::ClientConvertPrimaries,
        // Filled in below, with the rest of re-encoding.
        (_, Some(PictureAction::ServerToneMap)) => VideoAction::Copy,
        // Returned above.
        (_, Some(PictureAction::Stop(_))) => VideoAction::None,
    };

    let mut delivery = if needs_remux {
        match remux_target {
            Some(container) => Delivery::DirectStream { container },
            None => Delivery::None,
        }
    } else {
        Delivery::DirectPlay
    };

    if re_encoding {
        if wrong_if_re_encoded {
            reasons.extend(re_encode_because);
            return stop(ReasonCode::DvP5NoConverter, reasons);
        }
        if offline {
            return fail(ReasonCode::ServerUnavailable);
        }
        if ctx.transcoding_off() {
            reasons.extend(re_encode_because);
            return stop(ReasonCode::PolicyTranscodeOff, reasons);
        }
        // Re-encoding loses Dolby Vision, whichever reason brought us here. What's left is the
        // base layer, and HDR only survives where the screen really takes it.
        let limit_kbps = limit.map(|(l, _)| l);
        let Some(container) = ctx.transcode_container() else {
            return fail(ctx.no_path());
        };
        // (shown if HDR is kept, whether keeping it takes tone mapping, kept format)
        let hdr_kept = match base {
            DvBaseLayer::None if ctx.hdr10_route().keeps_hdr() => Some((Picture::Hdr10, true)),
            DvBaseLayer::Hdr10 if ctx.hdr10_route().keeps_hdr() => Some((Picture::Hdr10, false)),
            DvBaseLayer::Hlg if ctx.accepts(HdrFormat::Hlg) == Tri::Yes => {
                Some((Picture::Hlg, false))
            }
            DvBaseLayer::Hlg if ctx.server_hlg_to_pq() => Some((Picture::Hdr10, true)),
            _ => None,
        };
        let keeping = hdr_kept.and_then(|(shown, tone_map)| {
            Some((ctx.encode_target(t, 10, limit_kbps)?, shown, tone_map))
        });
        let (next_video, next_picture) = match keeping {
            Some((encode, shown, true)) => (
                VideoAction::ToneMap {
                    to: ToneMapTarget::Hdr10,
                    encode,
                },
                shown,
            ),
            Some((encode, shown, false)) => (VideoAction::Transcode { encode }, shown),
            None => {
                let Some(encode) = ctx.encode_target(t, 8, limit_kbps) else {
                    reasons.extend(re_encode_because);
                    return stop(ctx.no_path(), reasons);
                };
                if base == DvBaseLayer::Sdr {
                    (VideoAction::Transcode { encode }, Picture::Sdr)
                } else {
                    (
                        VideoAction::ToneMap {
                            to: ToneMapTarget::Sdr,
                            encode,
                        },
                        Picture::Sdr,
                    )
                }
            }
        };
        video = next_video;
        picture = next_picture;
        if let VideoAction::Transcode { encode } | VideoAction::ToneMap { encode, .. } = video {
            let vouched = engine.video.iter().any(|f| {
                f.codec == encode.codec
                    && f.state == Tri::Yes
                    && f.max_bit_depth >= encode.bit_depth
            });
            if !vouched {
                reasons.push(assumed("engine decodes what the server converts to"));
            }
        }
        if base == DvBaseLayer::None {
            reasons.push(Reason::new(ReasonCode::DvP5Tonemapped));
        }
        // A rewrite that would have happened no longer does.
        reasons.retain(|r| r.code != ReasonCode::DvProfile7Converted);
        delivery = Delivery::Transcode { container };
    } else if needs_remux && delivery == Delivery::None {
        return fail(ctx.no_path());
    }

    // Going through the server means the audio has to fit what the server writes.
    let mut audio_action = audio.action;
    let mut audio_atmos = audio.atmos;
    let mut channels = audio.channels;
    let mut audio_reasons = audio.reasons;
    if let Delivery::DirectStream { container } | Delivery::Transcode { container } = delivery {
        let drop_atmos = audio.atmos && rules.wrong(Mutant::DropAtmosWhenRepackaging);
        let fits = !drop_atmos && audio.codec.is_some_and(|c| holds_audio(container, c));
        if !fits && !matches!(audio_action, AudioAction::None) {
            let track = media
                .audio
                .iter()
                .find(|a| Some(a.index) == audio_action.track());
            let converted = track.and_then(|t| ctx.server_audio(t, Vec::new()));
            let Some(converted) = converted else {
                return fail(ctx.no_path());
            };
            audio_reasons.retain(|r| r.code != ReasonCode::AudioLosslessBitstreamUnavailable);
            audio_reasons.extend(converted.reasons);
            audio_action = converted.action;
            audio_atmos = converted.atmos;
            channels = converted.channels;
        }
    }

    if needs_remux && offline {
        return fail(ReasonCode::ServerUnavailable);
    }
    if needs_remux && !request.server.remux && !re_encoding {
        return fail(ctx.no_path());
    }
    if delivery
        == (Delivery::DirectStream {
            container: Container::Matroska,
        })
    {
        reasons.extend(ctx.matroska_assumptions(is_dv_copy));
    }

    reasons.extend(re_encode_because);
    if wrong_container {
        reasons.push(Reason::new(ReasonCode::ContainerUnsupported));
    }
    reasons.extend(audio_reasons);
    reasons.extend(subtitles.reasons);

    let ladder_step = if burn_in {
        8
    } else if re_encoding {
        7
    } else if convert_subs {
        6
    } else if matches!(audio_action, AudioAction::Transcode { .. }) {
        5
    } else if rewrite {
        4
    } else if needs_remux {
        3
    } else if matches!(audio_action, AudioAction::ClientDecodeToPcm { .. }) {
        2
    } else {
        1
    };
    if delivery == Delivery::DirectPlay {
        reasons.push(Reason::new(ReasonCode::DirectPlay));
    }

    if !request.choice.excluded_engines.is_empty() {
        reasons.push(
            Reason::new(ReasonCode::EngineFallback)
                .with("failed", request.choice.excluded_engines.join(",")),
        );
    }

    reasons.extend(routes_tried(request));

    let display_request = display_request(t, caps, picture, &mut reasons);
    dedupe(&mut reasons);
    finish(PlaybackPlan {
        status: PlanStatus::Ready,
        engine: Some(engine.engine.clone()),
        version: Some(version.to_owned()),
        delivery,
        video,
        audio: audio_action,
        subtitles: subtitles.action,
        subtitle_error: None,
        display_request,
        expected: ExpectedOutput {
            picture,
            atmos: audio_atmos,
            channels,
        },
        ladder_step,
        reasons,
        alternatives: vec![],
        decision_rules_version: DECISION_RULES_VERSION,
    })
}

/// core/02 section 4: exact rate, then an integer multiple, then leave it, and say so.
fn display_request(
    t: Option<&VideoTrack>,
    caps: &DeviceCaps,
    picture: Picture,
    reasons: &mut Vec<Reason>,
) -> Option<DisplayRequest> {
    let display = &caps.display;
    if display.switching == SwitchPolicy::None {
        return None;
    }
    let rate = t?.frame_rate?.nominal();
    if rate.num == 0 || rate.den == 0 {
        return None;
    }
    let exact = |a: core_mediainfo::Rational| {
        u64::from(a.num) * u64::from(rate.den) == u64::from(rate.num) * u64::from(a.den)
    };
    let is_multiple = |mode: core_mediainfo::Rational| {
        let (a, b) = (
            u64::from(mode.num) * u64::from(rate.den),
            u64::from(rate.num) * u64::from(mode.den),
        );
        b != 0 && a % b == 0
    };
    let current_fits = is_multiple(display.current.refresh);
    let dynamic_range = match picture {
        Picture::DolbyVision => DynamicRange::DolbyVision,
        Picture::Hdr10 | Picture::Hdr10Plus => DynamicRange::Hdr10,
        Picture::Hlg => DynamicRange::Hlg,
        _ => DynamicRange::Sdr,
    };
    if display.switching == SwitchPolicy::UserPrefOff {
        if !current_fits {
            reasons.push(Reason::new(ReasonCode::RateMismatchDisplayFixed));
        }
        return None;
    }
    let refreshes = || display.modes.iter().map(|m| m.refresh);
    let found = refreshes().find(|r| exact(*r)).or_else(|| {
        refreshes()
            .filter(|r| is_multiple(*r))
            .min_by_key(|r| u64::from(r.num) * 1000 / u64::from(r.den.max(1)))
    });
    match found {
        Some(refresh) => Some(DisplayRequest {
            refresh,
            dynamic_range,
        }),
        None => {
            if !current_fits {
                reasons.push(Reason::new(ReasonCode::RateMismatchDisplayFixed));
            }
            None
        }
    }
}

/// The best engine for one file.
fn plan_version(version: &Version, request: &Request, rules: Rules) -> PlaybackPlan {
    let caps = request.caps.with_fixed_limits();
    let candidates: Vec<Candidate> = caps
        .engines
        .iter()
        .enumerate()
        .filter(|(_, e)| !request.choice.excluded_engines.contains(&e.engine))
        .filter(|(_, e)| {
            request
                .choice
                .engine
                .as_ref()
                .is_none_or(|want| want == &e.engine)
        })
        .map(|(rank, e)| {
            plan_on_engine(&version.media, &version.id, &caps, e, rank, request, rules)
        })
        .collect();
    candidates
        .into_iter()
        .min_by_key(Candidate::score)
        .map_or_else(
            || unplayable(ReasonCode::NoPlayablePath, Some(version.id.clone()), None),
            |c| c.plan,
        )
}

/// If this file stopped because re-encoding can't happen, its base layer may not need it.
fn base_layer_instead(
    version: &Version,
    stopped: &PlaybackPlan,
    request: &Request,
    rules: Rules,
) -> Option<PlaybackPlan> {
    let stopped_on_transcoding = stopped.reasons.iter().any(|r| {
        matches!(
            r.code,
            ReasonCode::TranscodeFailed | ReasonCode::PolicyTranscodeOff
        )
    });
    let has_base = version
        .media
        .main_video()
        .and_then(|t| t.hdr.dolby_vision)
        .is_some_and(|dv| dv.base_layer() != DvBaseLayer::None);
    if !stopped_on_transcoding || !has_base || request.choice.prefer_base_layer {
        return None;
    }
    let mut changed = request.clone();
    changed.choice.prefer_base_layer = true;
    let mut plan = plan_version(version, &changed, rules);
    if plan.status == PlanStatus::Unplayable {
        return None;
    }
    plan.reasons
        .push(Reason::new(ReasonCode::RouteFallback).with("next", "base-layer"));
    Some(plan)
}

/// Every other way of playing this gets its turn before anyone is told: the base layer, then the
/// item's other files. A version the person picked is the only one tried.
fn plan_once(request: &Request, rules: Rules) -> PlaybackPlan {
    let wanted = request.choice.version.as_deref();
    let versions: Vec<&Version> = match wanted {
        Some(id) => request.versions.iter().filter(|v| v.id == id).collect(),
        None => request.versions.iter().collect(),
    };
    let mut first_stop = None;
    for version in versions {
        let plan = plan_version(version, request, rules);
        if plan.status != PlanStatus::Unplayable {
            return with_next_version_noted(plan, first_stop.is_some());
        }
        if let Some(base) = base_layer_instead(version, &plan, request, rules) {
            return with_next_version_noted(base, first_stop.is_some());
        }
        first_stop.get_or_insert(plan);
    }
    first_stop.unwrap_or_else(|| unplayable(ReasonCode::NoPlayablePath, None, None))
}

fn with_next_version_noted(mut plan: PlaybackPlan, moved_on: bool) -> PlaybackPlan {
    if moved_on {
        plan.reasons
            .push(Reason::new(ReasonCode::RouteFallback).with("next", "other-version"));
    }
    plan
}

/// Runs a changed choice through the decision, and keeps it if it does something different.
fn try_alternative(
    request: &Request,
    rules: Rules,
    current: &PlaybackPlan,
    kind: AlternativeKind,
    change: impl FnOnce(&mut UserChoice),
) -> Option<Alternative> {
    let mut changed = request.clone();
    change(&mut changed.choice);
    if changed.choice == request.choice {
        return None;
    }
    let plan = plan_once(&changed, rules);
    let same = plan.video == current.video
        && plan.audio == current.audio
        && plan.subtitles == current.subtitles
        && plan.delivery == current.delivery
        && plan.engine == current.engine
        && plan.version == current.version
        && plan.status == current.status;
    if plan.status == PlanStatus::Unplayable || same {
        return None;
    }
    Some(Alternative {
        kind,
        choice: changed.choice,
        delivery: plan.delivery,
        expected: plan.expected,
    })
}

fn alternatives(request: &Request, rules: Rules, plan: &PlaybackPlan) -> Vec<Alternative> {
    let mut out = Vec::new();
    let mut add = |kind, change: &dyn Fn(&mut UserChoice)| {
        out.extend(try_alternative(request, rules, plan, kind, |c| change(c)));
    };
    for version in &request.versions {
        if Some(&version.id) != plan.version.as_ref() {
            add(AlternativeKind::OtherVersion, &|c| {
                c.version = Some(version.id.clone())
            });
        }
    }
    if let Some(version) = request
        .versions
        .iter()
        .find(|v| Some(&v.id) == plan.version.as_ref())
    {
        for track in &version.media.audio {
            if Some(track.index) != plan.audio.track() && !track.commentary {
                add(AlternativeKind::OtherAudioTrack, &|c| {
                    c.audio_track = Some(track.index)
                });
            }
        }
    }
    if matches!(
        plan.audio,
        AudioAction::ClientDecodeToPcm { .. }
            | AudioAction::Copy { .. }
            | AudioAction::Passthrough { .. }
    ) {
        add(AlternativeKind::ConvertAudioOnly, &|c| {
            c.convert_audio = true
        });
    }
    if matches!(
        plan.subtitles,
        SubAction::BurnIn { .. } | SubAction::ConvertToWebVtt { .. }
    ) {
        add(AlternativeKind::TurnSubtitlesOff, &|c| {
            c.subtitles = SubtitleChoice::Off
        });
    }
    for engine in &request.caps.engines {
        if Some(&engine.engine) != plan.engine.as_ref() {
            add(AlternativeKind::OtherEngine, &|c| {
                c.engine = Some(engine.engine.clone())
            });
        }
    }
    let has_base = request
        .versions
        .iter()
        .find(|v| Some(&v.id) == plan.version.as_ref())
        .is_some_and(|v| {
            v.media
                .main_video()
                .and_then(|t| t.hdr.dolby_vision)
                .is_some_and(|dv| dv.base_layer() != DvBaseLayer::None)
        });
    if plan.expected.picture == Picture::DolbyVision && has_base {
        add(AlternativeKind::PlayBaseLayer, &|c| {
            c.prefer_base_layer = true
        });
    }
    if let VideoAction::Transcode { encode } | VideoAction::ToneMap { encode, .. } = plan.video {
        let lower = encode.bitrate_kbps / 2;
        if lower >= 100 {
            add(AlternativeKind::LowerQuality, &|c| {
                c.quality_cap_kbps = Some(lower);
            });
        }
    }
    if !plan.video.re_encodes() {
        add(AlternativeKind::ConvertOnServer, &|c| {
            c.convert_video = true;
        });
    }
    out
}

/// What the subtitle error state offers. Other tracks have been run through the decision, so one
/// is only offered if it really shows. Services are only offered, never run, and only if someone
/// connected them. Settings and services both need the server, so offline there's neither. Turning
/// subtitles off needs nothing, so it's always there, last. Only `subtitles` changes in its choice.
fn subtitle_next_steps(
    request: &Request,
    rules: Rules,
    plan: &PlaybackPlan,
    failed_track: u32,
) -> Vec<SubtitleNextStep> {
    let mut out = Vec::new();
    let version = request
        .versions
        .iter()
        .find(|v| Some(&v.id) == plan.version.as_ref());
    for other in version.iter().flat_map(|v| &v.media.subtitles) {
        if other.index == failed_track {
            continue;
        }
        let mut changed = request.clone();
        changed.choice.subtitles = SubtitleChoice::Track(other.index);
        changed.choice.version = plan.version.clone();
        let picked = plan_once(&changed, rules);
        if picked.status == PlanStatus::Ready && picked.subtitle_error.is_none() {
            out.push(SubtitleNextStep::OtherTrack {
                track: other.index,
                choice: changed.choice,
            });
        }
    }
    if request.network.route != Route::Offline {
        out.extend(subtitle_service_steps(request, rules));
    }
    if !rules.wrong(Mutant::NoWayToTurnSubtitlesOff) {
        let mut choice = request.choice.clone();
        choice.subtitles = SubtitleChoice::Off;
        out.push(SubtitleNextStep::TurnSubtitlesOff { choice });
    }
    out
}

/// Each connected service's abilities, or a way to connect one if there's nothing to offer.
fn subtitle_service_steps(request: &Request, rules: Rules) -> Vec<SubtitleNextStep> {
    let mut out = Vec::new();
    let mut offered_service = false;
    for service in &request.subtitle_settings.services {
        let mut seen = Vec::new();
        for ability in &service.abilities {
            if seen.contains(ability) {
                continue;
            }
            seen.push(*ability);
            offered_service = true;
            out.push(SubtitleNextStep::UseService {
                service_id: service.id.clone(),
                ability: *ability,
                sends_audio: ability.sends_audio(),
            });
        }
    }
    if rules.wrong(Mutant::OfferUnconnectedService) && !offered_service {
        offered_service = true;
        out.push(SubtitleNextStep::UseService {
            service_id: "not-connected".to_owned(),
            ability: SubtitleServiceAbility::GenerateNow,
            sends_audio: true,
        });
    }
    if !offered_service {
        out.push(SubtitleNextStep::ConnectService);
    }
    out
}

pub(crate) fn decide(request: &Request, rules: Rules, with_alternatives: bool) -> PlaybackPlan {
    let mut plan = plan_once(request, rules);
    if with_alternatives {
        plan.alternatives = alternatives(request, rules, &plan);
        let steps = plan
            .subtitle_error
            .as_ref()
            .map(|error| subtitle_next_steps(request, rules, &plan, error.track));
        if let (Some(error), Some(steps)) = (&mut plan.subtitle_error, steps) {
            error.next_steps = steps;
        }
    }
    plan
}
