//! The ladder, per stream, on each engine. Then the best engine wins.

use crate::DECISION_RULES_VERSION;
use crate::plan::*;
use crate::reason::{Reason, ReasonCode};
use crate::rules::{Mutant, Rules};
use core_capabilities::{
    Bitstream, DeviceCaps, DvProfileCap, DynamicRange, EngineCaps, HdrFormat, SwitchPolicy,
    ToneMapSource, Tri, lookup,
};
use core_mediainfo::{
    AudioCodec, AudioTrack, Container, DvBaseLayer, DvKind, Enhancement, MediaInfo, SubFormat,
    SubtitleTrack, Transfer, VideoCodec, VideoTrack,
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
        _ => false,
    }
}

fn holds_audio(container: Container, codec: AudioCodec) -> bool {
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
        _ => false,
    }
}

/// What the server can repackage into, best first.
const REMUX_TARGETS: [Container; 2] = [Container::FragmentedMp4Hls, Container::MpegTs];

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
}

#[derive(Clone, Copy)]
enum PictureAction {
    Copy,
    /// Rewrite on the server, keeping the base layer.
    Rewrite,
    ClientToneMap,
    /// The server has to re-encode to change the picture. What to is settled with the rest of
    /// re-encoding, because a bitrate limit can bring it to the same place.
    ServerToneMap,
}

impl Ctx<'_> {
    fn offline(&self) -> bool {
        self.request.network.route == Route::Offline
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

    /// Dolby Vision of this profile really reaches the screen. An Unknown screen or signal path
    /// counts as No: the base layer is safe, and a wrong guess shows the wrong colours.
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
        if lookup(&self.engine.client_tone_map, &source).0 == Tri::Yes {
            return PictureOutcome {
                action: PictureAction::ClientToneMap,
                picture: Picture::Sdr,
                reasons,
            };
        }
        PictureOutcome {
            action: PictureAction::ServerToneMap,
            picture: Picture::Sdr,
            reasons,
        }
    }

    fn hdr10_path(&self, mut reasons: Vec<Reason>, picture: Picture) -> PictureOutcome {
        match self.accepts(HdrFormat::Hdr10) {
            Tri::Yes => PictureOutcome {
                action: PictureAction::Copy,
                picture,
                reasons,
            },
            Tri::Unknown => {
                reasons.push(assumed("screen takes HDR10"));
                PictureOutcome {
                    action: PictureAction::Copy,
                    picture,
                    reasons,
                }
            }
            Tri::No => {
                reasons.push(Reason::new(ReasonCode::DisplayHdrNotAccepted));
                self.tone_map_to_sdr(ToneMapSource::Hdr10, reasons)
            }
        }
    }

    fn hlg_path(&self, mut reasons: Vec<Reason>) -> PictureOutcome {
        match self.accepts(HdrFormat::Hlg) {
            Tri::Yes => PictureOutcome {
                action: PictureAction::Copy,
                picture: Picture::Hlg,
                reasons,
            },
            Tri::Unknown => {
                reasons.push(assumed("screen takes HLG"));
                PictureOutcome {
                    action: PictureAction::Copy,
                    picture: Picture::Hlg,
                    reasons,
                }
            }
            // HLG is made to look right on a screen that doesn't know it.
            Tri::No => {
                reasons.push(Reason::new(ReasonCode::DisplayHdrNotAccepted));
                PictureOutcome {
                    action: PictureAction::Copy,
                    picture: Picture::HlgAsSdr,
                    reasons,
                }
            }
        }
    }

    fn p5_like_path(&self) -> PictureOutcome {
        let mut reasons = vec![Reason::new(ReasonCode::DvP5Tonemapped)];
        if self.accepts(HdrFormat::Hdr10) == Tri::Unknown {
            reasons.push(assumed("screen doesn't take HDR10"));
        }
        if self.rules.wrong(Mutant::P5HasBaseLayer) {
            return self.hdr10_path(vec![], Picture::Hdr10);
        }
        // An Unknown screen gets SDR: HDR10 on the wrong screen looks worse than SDR does.
        if self.accepts(HdrFormat::Hdr10) == Tri::Yes {
            PictureOutcome {
                action: PictureAction::ServerToneMap,
                picture: Picture::Hdr10,
                reasons,
            }
        } else {
            self.tone_map_to_sdr(ToneMapSource::DvP5, reasons)
        }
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
            DvBaseLayer::Sdr => PictureOutcome {
                action: PictureAction::Copy,
                picture: Picture::Sdr,
                reasons: note(),
            },
        }
    }

    fn dv_copy(&self, state: Tri) -> PictureOutcome {
        PictureOutcome {
            action: PictureAction::Copy,
            picture: Picture::DolbyVision,
            reasons: if state == Tri::Unknown {
                vec![assumed("engine decodes this Dolby Vision profile")]
            } else {
                vec![]
            },
        }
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
            if can_show_81 && self.request.server.dv_rewrite && !self.offline() {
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
                return PictureOutcome {
                    action: PictureAction::Rewrite,
                    picture: Picture::DolbyVision,
                    reasons,
                };
            }
        }
        self.base_layer_path(dv.base_layer(), true)
    }

    fn picture(&self, t: &VideoTrack) -> PictureOutcome {
        if let Some(dv) = t.hdr.dolby_vision {
            return self.picture_for_dv(dv);
        }
        match t.hdr.transfer {
            Transfer::Sdr => PictureOutcome {
                action: PictureAction::Copy,
                picture: Picture::Sdr,
                reasons: vec![],
            },
            Transfer::Hlg => self.hlg_path(vec![]),
            Transfer::Pq if t.hdr.hdr10plus == Some(true) => {
                if self.accepts(HdrFormat::Hdr10Plus) == Tri::Yes {
                    PictureOutcome {
                        action: PictureAction::Copy,
                        picture: Picture::Hdr10Plus,
                        reasons: vec![],
                    }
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
        }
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
            if t.atmos && !spatial {
                reasons.push(Reason::new(ReasonCode::AudioAtmosLost));
            }
            if t.dts_x {
                reasons.push(Reason::new(ReasonCode::AudioObjectsLost));
            }
            // TrueHD and the DTS family are ours to decode. Everything else the platform plays.
            let channels = t.channels.min(self.pcm_channels().max(2));
            if matches!(
                t.codec,
                AudioCodec::TrueHd | AudioCodec::Dts | AudioCodec::DtsHdHra | AudioCodec::DtsHdMa
            ) {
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

    /// Picks the track, and looks for a better one in the file before converting.
    fn audio(&self) -> Result<AudioOutcome, ()> {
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
        let would_convert = first.as_ref().is_none_or(|o| o.needs_server);
        let may_swap = would_convert
            && choice.audio_track.is_none()
            && !choice.convert_audio
            && !self.request.policy.prefer_original_audio
            && !self.rules.wrong(Mutant::SkipSecondTrack);
        if may_swap {
            let candidates = self.media.audio.iter().filter(|a| {
                a.index != track.index && !a.commentary && a.language == track.language
            });
            for other in candidates {
                if let Some(mut outcome) = self.audio_for_track(other).filter(|o| !o.needs_server) {
                    outcome.reasons.push(
                        Reason::new(ReasonCode::AudioAlternateTrack).with("track", other.index),
                    );
                    return Ok(outcome);
                }
            }
        }
        first.ok_or(())
    }

    fn subtitle_track(&self) -> Option<&SubtitleTrack> {
        let subs = &self.media.subtitles;
        match self.request.choice.subtitles {
            SubtitleChoice::Off => None,
            SubtitleChoice::Track(index) => subs.iter().find(|s| s.index == index),
            SubtitleChoice::Automatic => subs.iter().find(|s| s.forced),
        }
    }

    fn subtitles(&self, can_encode: bool) -> SubOutcome {
        let Some(t) = self.subtitle_track() else {
            return SubOutcome {
                action: SubAction::Off,
                reasons: vec![],
            };
        };
        let render = lookup(&self.engine.subtitle_render, &t.format).0;
        let bitmap = !t.format.is_text();
        let burn_anyway = bitmap && self.rules.wrong(Mutant::AlwaysBurnBitmaps);
        let convert_anyway =
            !bitmap && t.format != SubFormat::WebVtt && self.rules.wrong(Mutant::AlwaysConvertSubs);
        if render == Tri::Yes && !burn_anyway && !convert_anyway {
            return SubOutcome {
                action: SubAction::ClientRender {
                    track: t.index,
                    format: t.format,
                },
                reasons: vec![],
            };
        }
        if self.offline() {
            return SubOutcome {
                action: SubAction::Off,
                reasons: vec![Reason::new(ReasonCode::SubsNotShown)],
            };
        }
        let vtt = lookup(&self.engine.subtitle_render, &SubFormat::WebVtt).0;
        if !bitmap && vtt != Tri::No && t.format != SubFormat::Other {
            let mut reasons = vec![
                Reason::new(ReasonCode::SubsConvertedWebVtt)
                    .with("styling_lost", t.format == SubFormat::Ass),
            ];
            if vtt == Tri::Unknown {
                reasons.push(assumed("engine draws WebVTT"));
            }
            return SubOutcome {
                action: SubAction::ConvertToWebVtt { track: t.index },
                reasons,
            };
        }
        if render == Tri::Unknown {
            return SubOutcome {
                action: SubAction::ClientRender {
                    track: t.index,
                    format: t.format,
                },
                reasons: vec![assumed("engine draws this subtitle format")],
            };
        }
        if can_encode {
            return SubOutcome {
                action: SubAction::BurnIn { track: t.index },
                reasons: vec![Reason::new(ReasonCode::SubsBurnInRequired)],
            };
        }
        SubOutcome {
            action: SubAction::Off,
            reasons: vec![Reason::new(ReasonCode::SubsNotShown)],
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
            lookup(&self.engine.containers, target).0 == Tri::Yes
                && t.is_none_or(|t| {
                    holds_video(*target, t.codec)
                        && !self.engine.refused_pairs.contains(&(*target, t.codec))
                })
                && (!is_dv
                    || self.engine.dv_containers.is_empty()
                    || self.engine.dv_containers.contains(target))
        })
    }

    fn transcode_container(&self) -> Option<Container> {
        REMUX_TARGETS
            .into_iter()
            .find(|target| lookup(&self.engine.containers, target).0 == Tri::Yes)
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

/// One engine's plan, with what's needed to compare it to another's.
struct Candidate {
    plan: PlaybackPlan,
    engine_rank: usize,
    assumptions: usize,
}

impl Candidate {
    /// Smaller is better: playable first, then no re-encoding, then the best picture and sound,
    /// then fewer guesses, then the lowest rung, then the engine the surface prefers.
    fn score(
        &self,
    ) -> (
        u8,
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
                PlanStatus::Ready | PlanStatus::NeedsConsent => 0,
                PlanStatus::Unplayable => 1,
            },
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

fn unplayable(code: ReasonCode, version: Option<String>, engine: Option<String>) -> PlaybackPlan {
    PlaybackPlan {
        status: PlanStatus::Unplayable,
        engine,
        version,
        delivery: Delivery::None,
        video: VideoAction::None,
        audio: AudioAction::None,
        subtitles: SubAction::Off,
        display_request: None,
        expected: no_expected(),
        ladder_step: 0,
        reasons: vec![Reason::new(code)],
        alternatives: vec![],
        decision_rules_version: DECISION_RULES_VERSION,
    }
}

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
    let finish = |plan: PlaybackPlan| {
        let assumptions = plan
            .reasons
            .iter()
            .filter(|r| r.code == ReasonCode::CapsAssumed)
            .count();
        Candidate {
            plan,
            engine_rank,
            assumptions,
        }
    };
    let fail = |code| {
        finish(unplayable(
            code,
            Some(version.to_owned()),
            Some(engine.engine.clone()),
        ))
    };
    let offline = ctx.offline();
    let t = media.main_video();
    let mut reasons: Vec<Reason> = Vec::new();

    // Step one, the picture: what would we like to send, and can this engine take the source?
    let outcome = t.map(|t| ctx.picture(t));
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

    // Step two, the audio and subtitles: neither may touch the picture on its own.
    let audio = match ctx.audio() {
        Ok(audio) => audio,
        Err(()) => {
            return fail(if offline {
                ReasonCode::ServerUnavailable
            } else {
                ReasonCode::AudioCodecUnsupported
            });
        }
    };
    let can_encode = !offline && !request.server.video_encoders.is_empty();
    let subtitles = ctx.subtitles(can_encode);

    // Step three, the container.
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
    let needs_remux = wrong_container || rewrite || audio.needs_server || convert_subs;
    let remux_target = ctx.remux_target(t, is_dv_copy);
    if needs_remux && remux_target.is_none() && t.is_some() {
        // Nothing the server can repackage this into, so only re-encoding can reach this engine.
        re_encode_because.push(Reason::new(ReasonCode::VideoCodecUnsupported));
    }
    if wrong_container && rules.wrong(Mutant::TranscodeForContainer) {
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
        (_, Some(PictureAction::ClientToneMap)) => VideoAction::ClientToneMap {
            to: ToneMapTarget::Sdr,
        },
        // Filled in below, with the rest of re-encoding.
        (_, Some(PictureAction::ServerToneMap)) => VideoAction::Copy,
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
        if offline {
            return fail(ReasonCode::ServerUnavailable);
        }
        // Re-encoding loses Dolby Vision, whichever reason brought us here. What's left is the
        // base layer, and HDR only survives where the screen really takes it.
        let limit_kbps = limit.map(|(l, _)| l);
        let Some(container) = ctx.transcode_container() else {
            return fail(ReasonCode::NoPlayablePath);
        };
        let base = t.map_or(DvBaseLayer::Sdr, |t| match t.hdr.dolby_vision {
            Some(dv) => dv.base_layer(),
            None => match t.hdr.transfer {
                Transfer::Pq => DvBaseLayer::Hdr10,
                Transfer::Hlg => DvBaseLayer::Hlg,
                Transfer::Sdr => DvBaseLayer::Sdr,
            },
        });
        // (shown if HDR is kept, whether keeping it takes tone mapping, kept format)
        let hdr_kept = match base {
            DvBaseLayer::None if ctx.accepts(HdrFormat::Hdr10) == Tri::Yes => {
                Some((Picture::Hdr10, true))
            }
            DvBaseLayer::Hdr10 if ctx.accepts(HdrFormat::Hdr10) == Tri::Yes => {
                Some((Picture::Hdr10, false))
            }
            DvBaseLayer::Hlg if ctx.accepts(HdrFormat::Hlg) == Tri::Yes => {
                Some((Picture::Hlg, false))
            }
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
                    return fail(ReasonCode::NoPlayablePath);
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
        return fail(ReasonCode::NoPlayablePath);
    }

    // Going through the server means the audio has to fit what the server writes.
    let mut audio_action = audio.action;
    let mut audio_atmos = audio.atmos;
    let mut channels = audio.channels;
    let mut audio_reasons = audio.reasons;
    if let Delivery::DirectStream { container } | Delivery::Transcode { container } = delivery {
        let fits = audio.codec.is_some_and(|c| holds_audio(container, c));
        if !fits && !matches!(audio_action, AudioAction::None) {
            let track = media
                .audio
                .iter()
                .find(|a| Some(a.index) == audio_action.track());
            let converted = track.and_then(|t| ctx.server_audio(t, Vec::new()));
            let Some(converted) = converted else {
                return fail(ReasonCode::NoPlayablePath);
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
        return fail(ReasonCode::NoPlayablePath);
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

    // Policy last, so "Play anyway?" describes the real plan.
    let mut status = PlanStatus::Ready;
    if video.re_encodes() {
        match request.policy.transcode {
            TranscodePolicy::Allow => {}
            TranscodePolicy::AskFirst if rules.wrong(Mutant::IgnoreAskFirst) => {}
            TranscodePolicy::AskFirst => {
                if !request.choice.play_anyway {
                    status = PlanStatus::NeedsConsent;
                    reasons.push(Reason::new(ReasonCode::PolicyAskBeforeTranscode));
                }
            }
            TranscodePolicy::Forbid => {
                status = PlanStatus::Unplayable;
                reasons.push(Reason::new(ReasonCode::PolicyTranscodeForbidden));
            }
        }
    }

    if !request.choice.excluded_engines.is_empty() {
        reasons.push(
            Reason::new(ReasonCode::EngineFallback)
                .with("failed", request.choice.excluded_engines.join(",")),
        );
    }

    let display_request = display_request(t, caps, picture, &mut reasons);
    dedupe(&mut reasons);
    finish(PlaybackPlan {
        status,
        engine: Some(engine.engine.clone()),
        version: Some(version.to_owned()),
        delivery,
        video,
        audio: audio_action,
        subtitles: subtitles.action,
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

fn plan_once(request: &Request, rules: Rules) -> PlaybackPlan {
    let wanted = request.choice.version.as_deref();
    let version = match wanted {
        Some(id) => request.versions.iter().find(|v| v.id == id),
        None => request.versions.first(),
    };
    let Some(version) = version else {
        return unplayable(ReasonCode::NoPlayablePath, None, None);
    };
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
    if plan.status == PlanStatus::NeedsConsent {
        add(AlternativeKind::PlayAnyway, &|c| c.play_anyway = true);
    }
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
            c.play_anyway = true;
        });
    }
    out
}

pub(crate) fn decide(request: &Request, rules: Rules, with_alternatives: bool) -> PlaybackPlan {
    let mut plan = plan_once(request, rules);
    if with_alternatives {
        plan.alternatives = alternatives(request, rules, &plan);
    }
    plan
}
