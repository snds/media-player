//! Stand-in for core `decision`: the ladder from core/02 section 3.2 with reason codes.
use crate::capabilities::*;
use crate::mediainfo::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const DECISION_RULES_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, PartialOrd, Ord)]
#[allow(non_camel_case_types)]
pub enum ReasonCode {
    DIRECT_PLAY, CONTAINER_UNSUPPORTED, AUDIO_CODEC_UNSUPPORTED, AUDIO_LOSSLESS_BITSTREAM_UNAVAILABLE, AUDIO_PASSTHROUGH_UNKNOWN,
    AUDIO_ATMOS_LOST, VIDEO_CODEC_UNSUPPORTED, VIDEO_LEVEL_TOO_HIGH, VIDEO_DEPTH_UNSUPPORTED, VIDEO_RESOLUTION_TOO_HIGH, VIDEO_INTERLACED,
    DISPLAY_HDR_NOT_ACCEPTED, DV_PROFILE7_CONVERTED, DV_FEL_DROPPED, DV_NOT_SUPPORTED_BASE_LAYER, DV_P5_TONEMAPPED, HDR10PLUS_STATIC_FALLBACK,
    SUBS_CONVERTED_WEBVTT, SUBS_BURN_IN_REQUIRED, SUBS_CLIENT_RENDER, NETWORK_REMOTE_CAP, NETWORK_THROUGHPUT_LOW, POLICY_GUEST_LIMIT,
    POLICY_ASK_BEFORE_TRANSCODE, ENGINE_FALLBACK, CAPS_ASSUMED, RATE_MISMATCH_DISPLAY_FIXED,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Severity { Info, Warn, Blocking }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reason { pub code: ReasonCode, pub severity: Severity, pub params: BTreeMap<String, String> }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Delivery { DirectPlay { url: String }, DirectStream { container: Container, url: String }, Transcode { url: String } }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum VideoAction { Copy, DvRewrite { to_profile: u8 }, ToneMap { to: HdrFormat }, Transcode { codec: VideoCodec, width: u32, height: u32, bitrate: u64 } }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum AudioAction { Copy, Passthrough { bitstream: Bitstream }, ClientDecodeToPcm { channels: u8 }, Transcode { codec: AudioCodec, channels: u8 } }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum SubAction { ClientRender { format: SubFormat }, ConvertToWebVtt, BurnIn, Off }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DisplayRequest { pub refresh: Rational, pub range: HdrFormat }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExpectedOutput { pub video: String, pub audio: String, pub width: u32, pub height: u32 }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Alternative { PlayOtherVersion { height: u32 }, ConvertAudioOnly, PlayAnyway, SwitchEngine { engine: EngineId } }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlaybackPlan {
    pub engine: EngineId, pub delivery: Delivery, pub video: VideoAction, pub audio: AudioAction, pub subtitles: SubAction,
    pub selected_audio: Option<u32>, pub selected_sub: Option<u32>, pub display_request: Option<DisplayRequest>,
    pub expected: ExpectedOutput, pub reasons: Vec<Reason>, pub alternatives: Vec<Alternative>, pub decision_rules_version: u32, pub step: u8,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct Policy { pub remote_cap: Option<u64>, pub guest_max_height: Option<u32>, pub ask_before_transcode: bool, pub allow_burn_in: bool }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct UserChoice { pub audio: Option<u32>, pub sub: Option<u32>, pub play_anyway: bool, pub item_url: String, pub preferred_langs: Vec<String>, pub sub_langs: Vec<String>, pub subs_always: bool }

struct R(Vec<Reason>);
impl R {
    fn push(&mut self, code: ReasonCode, severity: Severity, params: &[(&str, String)]) {
        self.0.push(Reason { code, severity, params: params.iter().map(|(k, v)| ((*k).to_owned(), v.clone())).collect() });
    }
}

fn fact_ok<T: PartialEq>(list: &[Fact<T>], v: &T) -> Tri {
    list.iter().find(|f| &f.value == v).map(|f| f.state).unwrap_or(Tri::No)
}

fn video_problem(e: &EngineCaps, v: &VideoStream, r: &mut R) -> bool {
    let Some(f) = e.video.iter().find(|f| f.codec == v.codec && f.state != Tri::No) else {
        r.push(ReasonCode::VIDEO_CODEC_UNSUPPORTED, Severity::Warn, &[("codec", format!("{:?}", v.codec))]);
        return true;
    };
    if v.width > f.max_width || v.height > f.max_height || v.frame_rate.fps() > f.max_fps as f64 + 0.5 {
        r.push(ReasonCode::VIDEO_RESOLUTION_TOO_HIGH, Severity::Warn, &[("w", v.width.to_string()), ("h", v.height.to_string())]);
        return true;
    }
    if v.bit_depth > f.max_depth { r.push(ReasonCode::VIDEO_DEPTH_UNSUPPORTED, Severity::Warn, &[("depth", v.bit_depth.to_string())]); return true; }
    if let (Some(max), Some(l)) = (f.max_level, v.level) { if l > max { r.push(ReasonCode::VIDEO_LEVEL_TOO_HIGH, Severity::Warn, &[("level", l.to_string())]); return true; } }
    if f.state == Tri::Unknown { r.push(ReasonCode::CAPS_ASSUMED, Severity::Info, &[("fact", format!("{:?}", v.codec))]); }
    if v.interlaced { r.push(ReasonCode::VIDEO_INTERLACED, Severity::Info, &[]); }
    false
}

struct HdrPlan { action: VideoAction, label: HdrFormat }
fn hdr_plan(caps: &DeviceCaps, e: &EngineCaps, v: &VideoStream, r: &mut R) -> HdrPlan {
    let accepted = |f: HdrFormat| fact_ok(&caps.display.hdr_accepted, &f) == Tri::Yes && fact_ok(&e.hdr_decode, &f) == Tri::Yes;
    if let Some(dv) = &v.dv {
        let dv_ok = accepted(HdrFormat::DolbyVision) && e.can_signal_dv.value;
        if dv_ok && e.dv_profiles.contains(&dv.profile) { return HdrPlan { action: VideoAction::Copy, label: HdrFormat::DolbyVision }; }
        if dv.profile == 7 {
            if dv.el { r.push(ReasonCode::DV_FEL_DROPPED, Severity::Info, &[]); }
            if dv_ok && e.dv_profiles.contains(&8) {
                r.push(ReasonCode::DV_PROFILE7_CONVERTED, Severity::Info, &[]);
                return HdrPlan { action: VideoAction::DvRewrite { to_profile: 8 }, label: HdrFormat::DolbyVision };
            }
        }
        if dv.profile == 5 {
            r.push(ReasonCode::DV_P5_TONEMAPPED, Severity::Warn, &[]);
            let to = if accepted(HdrFormat::Hdr10) { HdrFormat::Hdr10 } else { HdrFormat::Sdr };
            return HdrPlan { action: VideoAction::ToneMap { to }, label: to };
        }
        r.push(ReasonCode::DV_NOT_SUPPORTED_BASE_LAYER, Severity::Info, &[]);
    }
    if v.hdr.contains(&HdrFormat::Hdr10Plus) {
        if accepted(HdrFormat::Hdr10Plus) { return HdrPlan { action: VideoAction::Copy, label: HdrFormat::Hdr10Plus }; }
        r.push(ReasonCode::HDR10PLUS_STATIC_FALLBACK, Severity::Info, &[]);
    }
    for f in [HdrFormat::Hdr10, HdrFormat::Hlg] {
        if v.hdr.contains(&f) {
            if accepted(f) { return HdrPlan { action: VideoAction::Copy, label: f }; }
            r.push(ReasonCode::DISPLAY_HDR_NOT_ACCEPTED, Severity::Warn, &[("format", format!("{f:?}"))]);
            return HdrPlan { action: VideoAction::ToneMap { to: HdrFormat::Sdr }, label: HdrFormat::Sdr };
        }
    }
    HdrPlan { action: VideoAction::Copy, label: HdrFormat::Sdr }
}

fn bitstream_for(a: &AudioStream) -> Option<Bitstream> {
    match (a.codec, a.objects) {
        (AudioCodec::Ac3, _) => Some(Bitstream::Ac3), (AudioCodec::Eac3, true) => Some(Bitstream::Eac3Joc), (AudioCodec::Eac3, false) => Some(Bitstream::Eac3),
        (AudioCodec::Dts, _) => Some(Bitstream::Dts), (AudioCodec::DtsHdMa, _) | (AudioCodec::DtsX, _) => Some(Bitstream::DtsHdMa), (AudioCodec::TrueHd, _) => Some(Bitstream::TrueHd), _ => None,
    }
}

fn audio_plan(caps: &DeviceCaps, e: &EngineCaps, a: &AudioStream, r: &mut R) -> AudioAction {
    if let Some(b) = bitstream_for(a) {
        match fact_ok(&caps.audio_out.passthrough, &b) {
            Tri::Yes => return AudioAction::Passthrough { bitstream: b },
            Tri::Unknown => r.push(ReasonCode::AUDIO_PASSTHROUGH_UNKNOWN, Severity::Info, &[("bitstream", format!("{b:?}"))]),
            Tri::No => {}
        }
    }
    match fact_ok(&e.audio_decode, &a.codec) {
        Tri::Yes => {
            if a.objects && !matches!(a.codec, AudioCodec::Eac3) { r.push(ReasonCode::AUDIO_ATMOS_LOST, Severity::Info, &[]); }
            AudioAction::Copy
        }
        Tri::Unknown => { r.push(ReasonCode::CAPS_ASSUMED, Severity::Info, &[("fact", format!("{:?}", a.codec))]); AudioAction::Copy }
        Tri::No => {
            r.push(ReasonCode::AUDIO_CODEC_UNSUPPORTED, Severity::Info, &[("codec", format!("{:?}", a.codec))]);
            if a.objects { r.push(ReasonCode::AUDIO_ATMOS_LOST, Severity::Info, &[]); }
            let target = if fact_ok(&e.audio_decode, &AudioCodec::Eac3) == Tri::Yes && a.channels > 2 { AudioCodec::Eac3 } else { AudioCodec::Aac };
            AudioAction::Transcode { codec: target, channels: a.channels.min(if target == AudioCodec::Aac { 2 } else { 6 }) }
        }
    }
}

fn sub_plan(e: &EngineCaps, s: Option<&SubStream>, policy: &Policy, r: &mut R) -> (SubAction, bool) {
    let Some(s) = s else { return (SubAction::Off, false) };
    if fact_ok(&e.subtitle_render, &s.format) == Tri::Yes { return (SubAction::ClientRender { format: s.format }, false); }
    match s.format {
        SubFormat::Srt | SubFormat::Ass | SubFormat::Ttml | SubFormat::Cea608 => {
            r.push(ReasonCode::SUBS_CONVERTED_WEBVTT, Severity::Info, &[]);
            (SubAction::ConvertToWebVtt, false)
        }
        _ if policy.allow_burn_in => { r.push(ReasonCode::SUBS_BURN_IN_REQUIRED, Severity::Warn, &[]); (SubAction::BurnIn, true) }
        _ => (SubAction::Off, false),
    }
}

pub fn decide(caps: &DeviceCaps, m: &MediaFacts, policy: &Policy, choice: &UserChoice) -> Result<PlaybackPlan, String> {
    let e = caps.engines.first().ok_or("no engines")?;
    let v = m.video.first();
    let mut r = R(vec![]);
    let audio_idx = crate::tracks::pick_audio(&m.audio, choice);
    let sub_idx = crate::tracks::pick_sub(&m.subs, audio_idx.and_then(|i| m.audio.iter().find(|a| a.index == i)), choice);
    let audio = audio_idx.and_then(|i| m.audio.iter().find(|a| a.index == i));
    let sub = sub_idx.and_then(|i| m.subs.iter().find(|s| s.index == i));

    let mut transcode_video = false;
    let (mut vaction, mut label) = (VideoAction::Copy, HdrFormat::Sdr);
    let (mut ow, mut oh) = (0, 0);
    if let Some(v) = v {
        ow = v.width; oh = v.height;
        transcode_video = video_problem(e, v, &mut r);
        let hp = hdr_plan(caps, e, v, &mut r);
        vaction = hp.action; label = hp.label;
    }
    let aaction = audio.map(|a| audio_plan(caps, e, a, &mut r)).unwrap_or(AudioAction::Copy);
    let (saction, burn) = sub_plan(e, sub, policy, &mut r);
    transcode_video |= burn;

    // Bandwidth and policy caps sit above everything else.
    let mut cap = None;
    if caps.network.remote { if let Some(c) = policy.remote_cap { if m.bitrate > c { cap = Some(c); r.push(ReasonCode::NETWORK_REMOTE_CAP, Severity::Warn, &[("limit", c.to_string())]); } } }
    if let Some(t) = caps.network.throughput { if m.bitrate as f64 > t as f64 * 0.8 { let c = (t as f64 * 0.8) as u64; cap = Some(cap.map_or(c, |x: u64| x.min(c))); r.push(ReasonCode::NETWORK_THROUGHPUT_LOW, Severity::Warn, &[("have", t.to_string())]); } }
    if let Some(mx) = policy.guest_max_height { if oh > mx { ow = ow * mx / oh.max(1); oh = mx; transcode_video = true; r.push(ReasonCode::POLICY_GUEST_LIMIT, Severity::Info, &[("height", mx.to_string())]); } }
    if let Some(_c) = cap { transcode_video = true; }

    let container_ok = fact_ok(&e.containers, &m.container) == Tri::Yes;
    if !container_ok { r.push(ReasonCode::CONTAINER_UNSUPPORTED, Severity::Info, &[("container", format!("{:?}", m.container))]); }

    let mut alternatives = vec![];
    if transcode_video {
        let target = e.video.iter().find(|f| f.codec == VideoCodec::Hevc && f.state == Tri::Yes).map(|_| VideoCodec::Hevc).unwrap_or(VideoCodec::H264);
        let bitrate = cap.unwrap_or_else(|| ladder_bitrate(oh, target));
        vaction = VideoAction::Transcode { codec: target, width: ow, height: oh, bitrate };
        if policy.ask_before_transcode && !choice.play_anyway {
            r.push(ReasonCode::POLICY_ASK_BEFORE_TRANSCODE, Severity::Blocking, &[]);
            alternatives.push(Alternative::PlayAnyway);
        }
        if oh > 1080 { alternatives.push(Alternative::PlayOtherVersion { height: 1080 }); }
    }
    let needs_server_audio = matches!(aaction, AudioAction::Transcode { .. });
    let needs_server_subs = matches!(saction, SubAction::ConvertToWebVtt | SubAction::BurnIn);
    let needs_rewrite = matches!(vaction, VideoAction::DvRewrite { .. } | VideoAction::ToneMap { .. });
    let (delivery, step) = if transcode_video || matches!(vaction, VideoAction::ToneMap { .. }) {
        (Delivery::Transcode { url: format!("{}/hls/transcode.m3u8", choice.item_url) }, if burn { 8 } else { 7 })
    } else if !container_ok || needs_server_audio || needs_server_subs || needs_rewrite {
        let step = if needs_rewrite { 4 } else if needs_server_audio { 5 } else if needs_server_subs { 6 } else { 3 };
        (Delivery::DirectStream { container: Container::FmP4Hls, url: format!("{}/hls/remux.m3u8", choice.item_url) }, step)
    } else {
        r.push(ReasonCode::DIRECT_PLAY, Severity::Info, &[]);
        (Delivery::DirectPlay { url: format!("{}/file", choice.item_url) }, 1)
    };

    let display_request = v.map(|v| DisplayRequest { refresh: v.frame_rate.normalised(), range: label });
    if let Some(v) = v { if caps.display.switching == SwitchPolicy::None && (v.frame_rate.fps() - caps.display.current.refresh.fps()).abs() > 0.5 && !caps.display.match_rate {
        r.push(ReasonCode::RATE_MISMATCH_DISPLAY_FIXED, Severity::Info, &[("fps", format!("{:.3}", v.frame_rate.fps()))]);
    } }
    r.0.sort_by_key(|x| x.code);
    r.0.dedup_by_key(|x| x.code);
    Ok(PlaybackPlan {
        engine: e.engine, delivery, video: vaction, audio: aaction.clone(), subtitles: saction, selected_audio: audio_idx, selected_sub: sub_idx, display_request,
        expected: ExpectedOutput { video: format!("{label:?}"), audio: audio.map(|a| format!("{:?} {}ch ({:?})", a.codec, a.channels, aaction)).unwrap_or_default(), width: ow, height: oh },
        reasons: r.0, alternatives, decision_rules_version: DECISION_RULES_VERSION, step,
    })
}

fn ladder_bitrate(height: u32, codec: VideoCodec) -> u64 {
    let base = match height { 0..=480 => 2_000_000u64, 481..=720 => 4_000_000, 721..=1080 => 8_000_000, 1081..=1440 => 16_000_000, _ => 25_000_000 };
    if codec == VideoCodec::Hevc { base * 7 / 10 } else { base }
}
