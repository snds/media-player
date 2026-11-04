//! Shared by the decision crate's tests.
#![allow(dead_code)]

pub mod devices;
pub mod media;

use core_capabilities::DeviceCaps;
use core_decision::*;
use core_mediainfo::MediaInfo;

pub fn request(media: MediaInfo, caps: DeviceCaps) -> Request {
    Request {
        versions: vec![Version {
            id: "main".to_owned(),
            media,
        }],
        caps,
        policy: Policy::default(),
        network: Network {
            route: Route::Remote,
            measured_kbps: None,
        },
        server: ServerAbilities::full(),
        choice: UserChoice::default(),
    }
}

pub fn video_label(v: VideoAction) -> String {
    match v {
        VideoAction::None => "none".into(),
        VideoAction::Copy => "copy".into(),
        VideoAction::DvRewrite { .. } => "dv-rewrite-8.1".into(),
        VideoAction::ClientToneMap { to } => format!("client-tone-map-{to:?}"),
        VideoAction::ToneMap { to, .. } => format!("tone-map-{to:?}"),
        VideoAction::Transcode { .. } => "transcode".into(),
    }
}

pub fn audio_label(a: AudioAction) -> String {
    match a {
        AudioAction::None => "none".into(),
        AudioAction::Copy { .. } => "copy".into(),
        AudioAction::Passthrough { bitstream, .. } => format!("passthrough:{bitstream:?}"),
        AudioAction::ClientDecodeToPcm { channels, .. } => format!("pcm:{channels}"),
        AudioAction::Transcode { codec, .. } => format!("transcode:{codec:?}"),
    }
}

pub fn subs_label(s: SubAction) -> String {
    match s {
        SubAction::Off => "off".into(),
        SubAction::ClientRender { .. } => "client".into(),
        SubAction::ConvertToWebVtt { .. } => "webvtt".into(),
        SubAction::BurnIn { .. } => "burn-in".into(),
    }
}

pub fn delivery_label(d: Delivery) -> &'static str {
    match d {
        Delivery::DirectPlay => "direct-play",
        Delivery::DirectStream { .. } => "remux",
        Delivery::Transcode { .. } => "transcode",
        Delivery::None => "none",
    }
}

/// One hand-worked expectation, as a small builder. Unset parts aren't checked.
#[derive(Debug)]
pub struct Case {
    id: &'static str,
    doc: &'static str,
    req: Request,
    engine: Option<&'static str>,
    delivery: Option<&'static str>,
    video: Option<&'static str>,
    audio: Option<&'static str>,
    subs: Option<&'static str>,
    picture: Option<Picture>,
    not_picture: Option<Picture>,
    atmos: Option<bool>,
    status: Option<PlanStatus>,
    max_height: Option<u32>,
    has: Vec<ReasonCode>,
    lacks: Vec<ReasonCode>,
    offers: Vec<AlternativeKind>,
}

impl Case {
    pub fn new(id: &'static str, doc: &'static str, media: MediaInfo, caps: DeviceCaps) -> Case {
        Case {
            id,
            doc,
            req: request(media, caps),
            engine: None,
            delivery: None,
            video: None,
            audio: None,
            subs: None,
            picture: None,
            not_picture: None,
            atmos: None,
            status: None,
            max_height: None,
            has: vec![],
            lacks: vec![],
            offers: vec![],
        }
    }

    pub fn engine(mut self, v: &'static str) -> Self {
        self.engine = Some(v);
        self
    }
    pub fn delivery(mut self, v: &'static str) -> Self {
        self.delivery = Some(v);
        self
    }
    pub fn video(mut self, v: &'static str) -> Self {
        self.video = Some(v);
        self
    }
    pub fn audio(mut self, v: &'static str) -> Self {
        self.audio = Some(v);
        self
    }
    pub fn subs(mut self, v: &'static str) -> Self {
        self.subs = Some(v);
        self
    }
    pub fn picture(mut self, v: Picture) -> Self {
        self.picture = Some(v);
        self
    }
    pub fn not_picture(mut self, v: Picture) -> Self {
        self.not_picture = Some(v);
        self
    }
    pub fn atmos(mut self, v: bool) -> Self {
        self.atmos = Some(v);
        self
    }
    pub fn status(mut self, v: PlanStatus) -> Self {
        self.status = Some(v);
        self
    }
    pub fn max_height(mut self, v: u32) -> Self {
        self.max_height = Some(v);
        self
    }
    pub fn has(mut self, v: &[ReasonCode]) -> Self {
        self.has.extend_from_slice(v);
        self
    }
    pub fn lacks(mut self, v: &[ReasonCode]) -> Self {
        self.lacks.extend_from_slice(v);
        self
    }
    pub fn offers(mut self, v: AlternativeKind) -> Self {
        self.offers.push(v);
        self
    }

    pub fn remote_cap(mut self, kbps: u32) -> Self {
        self.req.policy.remote_cap_kbps = Some(kbps);
        self
    }
    pub fn guest_height(mut self, h: u32) -> Self {
        self.req.policy.role_max_height = Some(h);
        self
    }
    pub fn ask_first(mut self) -> Self {
        self.req.policy.transcode = TranscodePolicy::AskFirst;
        self
    }
    pub fn forbid_transcode(mut self) -> Self {
        self.req.policy.transcode = TranscodePolicy::Forbid;
        self
    }
    pub fn play_anyway(mut self) -> Self {
        self.req.choice.play_anyway = true;
        self
    }
    pub fn on_lan(mut self) -> Self {
        self.req.network.route = Route::Lan;
        self
    }
    pub fn offline(mut self) -> Self {
        self.req.network.route = Route::Offline;
        self
    }
    pub fn measured(mut self, kbps: u32) -> Self {
        self.req.network.measured_kbps = Some(kbps);
        self
    }
    pub fn no_rewrite(mut self) -> Self {
        self.req.server.dv_rewrite = false;
        self
    }
    pub fn choose_audio(mut self, track: u32) -> Self {
        self.req.choice.audio_track = Some(track);
        self
    }
    pub fn exclude_engine(mut self, e: &str) -> Self {
        self.req.choice.excluded_engines.push(e.to_owned());
        self
    }
    pub fn also_version(mut self, v: Version) -> Self {
        self.req.versions.push(v);
        self
    }
    pub fn choose_first_subtitle(mut self) -> Self {
        let first = self.req.versions[0].media.subtitles[0].index;
        self.req.choice.subtitles = SubtitleChoice::Track(first);
        self
    }

    pub fn plan(&self) -> PlaybackPlan {
        match CONTROL.with(|c| c.borrow().as_ref().map(|c| c.mutant)) {
            Some(mutant) => decide_with_mutant(&self.req, mutant),
            None => decide(&self.req),
        }
    }

    pub fn request(&self) -> &Request {
        &self.req
    }

    /// Everything this case expects that `plan` doesn't deliver.
    pub fn problems(&self, plan: &PlaybackPlan) -> Vec<String> {
        let mut out = Vec::new();
        let mut check = |what: &str, want: Option<String>, got: String| {
            if let Some(want) = want
                && want != got
            {
                out.push(format!("{what}: wanted {want}, got {got}"));
            }
        };
        check(
            "engine",
            self.engine.map(str::to_owned),
            plan.engine.clone().unwrap_or_default(),
        );
        check(
            "delivery",
            self.delivery.map(str::to_owned),
            delivery_label(plan.delivery).to_owned(),
        );
        check(
            "video",
            self.video.map(str::to_owned),
            video_label(plan.video),
        );
        check(
            "audio",
            self.audio.map(str::to_owned),
            audio_label(plan.audio),
        );
        check(
            "subs",
            self.subs.map(str::to_owned),
            subs_label(plan.subtitles),
        );
        check(
            "picture",
            self.picture.map(|p| format!("{p:?}")),
            format!("{:?}", plan.expected.picture),
        );
        check(
            "atmos",
            self.atmos.map(|a| a.to_string()),
            plan.expected.atmos.to_string(),
        );
        check(
            "status",
            self.status.map(|s| format!("{s:?}")),
            format!("{:?}", plan.status),
        );
        if self.not_picture == Some(plan.expected.picture) {
            out.push(format!("picture must not be {:?}", plan.expected.picture));
        }
        if let Some(max) = self.max_height {
            let height = match plan.video {
                VideoAction::Transcode { encode } | VideoAction::ToneMap { encode, .. } => {
                    encode.height
                }
                _ => u32::MAX,
            };
            if height > max {
                out.push(format!("height {height} is over {max}"));
            }
        }
        let codes: Vec<ReasonCode> = plan.reasons.iter().map(|r| r.code).collect();
        for code in &self.has {
            if !codes.contains(code) {
                out.push(format!("missing reason {}", code.as_str()));
            }
        }
        for code in &self.lacks {
            if codes.contains(code) {
                out.push(format!("unexpected reason {}", code.as_str()));
            }
        }
        for kind in &self.offers {
            if !plan.alternatives.iter().any(|a| a.kind == *kind) {
                out.push(format!("missing alternative {kind:?}"));
            }
        }
        out
    }

    pub fn id(&self) -> &'static str {
        self.id
    }
}

/// Set while a negative control runs: cases use the wrong rule and collect failures.
#[derive(Debug)]
pub struct Control {
    pub mutant: Mutant,
    pub failed: Vec<String>,
}

thread_local! {
    pub static CONTROL: std::cell::RefCell<Option<Control>> = const { std::cell::RefCell::new(None) };
}

pub fn run(case: &Case) {
    let plan = case.plan();
    let problems = case.problems(&plan);
    let collected = CONTROL.with(|c| {
        c.borrow_mut().as_mut().map(|c| {
            if !problems.is_empty() {
                c.failed.push(case.id.to_owned());
            }
        })
    });
    if collected.is_some() {
        return;
    }
    assert!(
        problems.is_empty(),
        "{} ({}): {problems:#?}\nplan: {plan:#?}",
        case.id,
        case.doc
    );
}

/// A LAN request, with no limits. Subtitle rows turn their first track on, or they'd test nothing.
pub fn golden_request(row: &media::GoldenRow, caps: DeviceCaps) -> Request {
    let mut request = request(row.media.clone(), caps);
    request.network.route = Route::Lan;
    if let Some(first) = row.media.subtitles.first()
        && row.id.starts_with("S-")
    {
        request.choice.subtitles = SubtitleChoice::Track(first.index);
    }
    request
}

/// Rules checked from the outside, written apart from the engine: whatever the plan says, can this
/// device really do it? Empty means no problem found.
pub fn plan_checks(
    request: &Request,
    plan: &PlaybackPlan,
    redo: impl Fn(&Request) -> PlaybackPlan,
) -> Vec<String> {
    use core_capabilities::*;
    use core_mediainfo::{Container, DvBaseLayer, DvKind};
    let mut out = Vec::new();
    if plan.reasons.is_empty() {
        out.push("no reason at all".to_owned());
    }
    if plan.decision_rules_version != DECISION_RULES_VERSION {
        out.push("wrong rules version".to_owned());
    }
    if plan.status == PlanStatus::Unplayable {
        return out;
    }
    let caps = request.caps.with_fixed_limits();
    let Some(engine) = caps
        .engines
        .iter()
        .find(|e| Some(&e.engine) == plan.engine.as_ref())
    else {
        out.push("plan names no engine of this device".to_owned());
        return out;
    };
    let version = request
        .versions
        .iter()
        .find(|v| Some(&v.id) == plan.version.as_ref())
        .unwrap();
    let media = &version.media;
    let codes: Vec<ReasonCode> = plan.reasons.iter().map(|r| r.code).collect();

    // Delivery: the engine must read whatever arrives.
    match plan.delivery {
        Delivery::DirectPlay => {
            if lookup(&engine.containers, &media.container).0 == Tri::No {
                out.push(format!(
                    "direct play of {:?}, which the engine can't read",
                    media.container
                ));
            }
            if !codes.contains(&ReasonCode::DirectPlay) {
                out.push("direct play without DIRECT.PLAY".to_owned());
            }
        }
        Delivery::DirectStream { container } | Delivery::Transcode { container } => {
            if lookup(&engine.containers, &container).0 != Tri::Yes {
                out.push(format!(
                    "server sends {container:?}, which the engine can't read"
                ));
            }
            if !matches!(container, Container::FragmentedMp4Hls | Container::MpegTs) {
                out.push(format!("server can't write {container:?}"));
            }
        }
        Delivery::None => out.push("playable plan with no delivery".to_owned()),
    }
    if plan.video.re_encodes() != matches!(plan.delivery, Delivery::Transcode { .. }) {
        out.push("delivery and video action disagree about re-encoding".to_owned());
    }

    // Video: copied pictures must be decodable, and re-encoding must have a picture reason.
    if let Some(t) = media.main_video() {
        let fps = t.frame_rate.map_or(0.0, |r| r.nominal().as_f64());
        let usable = engine.video.iter().any(|f| {
            f.codec == t.codec
                && f.state != Tri::No
                && t.bit_depth <= f.max_bit_depth
                && t.width <= f.max_width
                && t.height <= f.max_height
                && fps <= f64::from(f.max_fps) + 0.5
        });
        if !plan.video.re_encodes() && !usable {
            out.push(format!(
                "copies {:?} {}-bit, which the engine can't decode",
                t.codec, t.bit_depth
            ));
        }
        if let VideoAction::Transcode { encode } | VideoAction::ToneMap { encode, .. } = plan.video
        {
            let target = engine.video.iter().any(|f| {
                f.codec == encode.codec && f.state != Tri::No && encode.bit_depth <= f.max_bit_depth
            });
            if !target {
                out.push(format!(
                    "re-encodes to {:?}, which the engine can't decode",
                    encode.codec
                ));
            }
            // E5: the container and the audio are never a reason to touch the picture.
            let picture_reason = codes.iter().any(|c| {
                matches!(
                    c,
                    ReasonCode::VideoCodecUnsupported
                        | ReasonCode::VideoLimitsExceeded
                        | ReasonCode::DisplayHdrNotAccepted
                        | ReasonCode::DvP5Tonemapped
                        | ReasonCode::SubsBurnInRequired
                        | ReasonCode::NetworkRemoteCap
                        | ReasonCode::NetworkThroughputLow
                        | ReasonCode::PolicyGuestLimit
                        | ReasonCode::PolicyQualityLimit
                        | ReasonCode::UserRequested
                )
            });
            if !picture_reason {
                out.push("re-encodes with no picture-related reason".to_owned());
            }
            if usable
                && !codes.iter().any(|c| {
                    matches!(
                        c,
                        ReasonCode::DisplayHdrNotAccepted
                            | ReasonCode::DvP5Tonemapped
                            | ReasonCode::SubsBurnInRequired
                            | ReasonCode::NetworkRemoteCap
                            | ReasonCode::NetworkThroughputLow
                            | ReasonCode::PolicyGuestLimit
                            | ReasonCode::PolicyQualityLimit
                            | ReasonCode::UserRequested
                    )
                })
                && lookup(&engine.containers, &Container::FragmentedMp4Hls).0 == Tri::Yes
                && matches!(
                    t.codec,
                    core_mediainfo::VideoCodec::H264
                        | core_mediainfo::VideoCodec::Hevc
                        | core_mediainfo::VideoCodec::Av1
                        | core_mediainfo::VideoCodec::Vp9
                )
            {
                out.push("re-encodes a picture it could copy into a remux".to_owned());
            }
        }

        // Dolby Vision: E7.
        let screen = |f: HdrFormat| lookup(&caps.display.hdr_accepted, &f).0;
        if plan.expected.picture == Picture::DolbyVision {
            if screen(HdrFormat::DolbyVision) != Tri::Yes {
                out.push("promises Dolby Vision on a screen not known to take it".to_owned());
            }
            if engine.can_signal_dv.state != Tri::Yes {
                out.push("promises Dolby Vision on an engine that can't signal it".to_owned());
            }
        }
        if plan.expected.picture == Picture::Hdr10 && screen(HdrFormat::Hdr10) == Tri::No {
            out.push("promises HDR10 on a screen that refuses it".to_owned());
        }
        if let Some(dv) = t.hdr.dolby_vision {
            let has = |p: DvProfileCap| lookup(&engine.dv_profiles, &p).0;
            if matches!(plan.video, VideoAction::DvRewrite { .. }) {
                if dv.kind != DvKind::P7 {
                    out.push("rewrites something that isn't profile 7".to_owned());
                }
                if has(DvProfileCap::P8_1) != Tri::Yes {
                    out.push("rewrites to 8.1 for an engine without 8.1".to_owned());
                }
            }
            if dv.kind == DvKind::P7
                && plan.video == VideoAction::Copy
                && plan.expected.picture == Picture::DolbyVision
                && has(DvProfileCap::P7) != Tri::Yes
            {
                out.push("passes profile 7 through as Dolby Vision".to_owned());
            }
            if dv.base_layer() == DvBaseLayer::None
                && plan.video == VideoAction::Copy
                && plan.expected.picture != Picture::DolbyVision
            {
                out.push(
                    "copies a picture with no base layer to a device without Dolby Vision"
                        .to_owned(),
                );
            }
            if codes.contains(&ReasonCode::DvFelDropped) && dv.enhancement != Enhancement::Fel {
                out.push("says FEL was dropped for a file not known to have one".to_owned());
            }
            if dv.enhancement == Enhancement::Fel
                && matches!(plan.video, VideoAction::DvRewrite { .. })
                && !codes.contains(&ReasonCode::DvFelDropped)
            {
                out.push("drops an enhancement layer silently".to_owned());
            }
        }
    }

    // Audio: never trust an Unknown receiver.
    match plan.audio {
        AudioAction::Passthrough { bitstream, .. } => {
            if lookup(&caps.audio_out.passthrough, &bitstream).0 != Tri::Yes {
                out.push(format!(
                    "passes {bitstream:?} to a receiver not known to take it"
                ));
            }
        }
        AudioAction::Copy { track } | AudioAction::ClientDecodeToPcm { track, .. } => {
            let t = media.audio.iter().find(|a| a.index == track).unwrap();
            if lookup(&engine.audio_decode, &t.codec).0 == Tri::No {
                out.push(format!(
                    "plays {:?} on an engine that can't decode it",
                    t.codec
                ));
            }
        }
        AudioAction::Transcode { codec, .. } => {
            if lookup(&engine.audio_decode, &codec).0 == Tri::No {
                out.push(format!(
                    "converts audio to {codec:?}, which the engine can't decode"
                ));
            }
            if plan.delivery == Delivery::DirectPlay {
                out.push("converts audio during direct play".to_owned());
            }
        }
        AudioAction::None => {
            if !media.audio.is_empty() {
                out.push("file has sound, and the plan has none".to_owned());
            }
        }
    }
    if plan.expected.atmos && !media.audio.iter().any(|a| a.atmos) {
        out.push("promises Atmos for a file without it".to_owned());
    }

    // Subtitles: D7.
    match plan.subtitles {
        SubAction::ClientRender { format, .. } => {
            if lookup(&engine.subtitle_render, &format).0 == Tri::No {
                out.push(format!(
                    "asks the engine to draw {format:?}, which it can't"
                ));
            }
        }
        SubAction::ConvertToWebVtt { track } => {
            if lookup(&engine.subtitle_render, &core_mediainfo::SubFormat::WebVtt).0 == Tri::No {
                out.push("converts to WebVTT for an engine without it".to_owned());
            }
            let t = media.subtitles.iter().find(|s| s.index == track).unwrap();
            if !t.format.is_text() {
                out.push("converts a bitmap subtitle to text".to_owned());
            }
            if lookup(&engine.subtitle_render, &t.format).0 == Tri::Yes {
                out.push(format!(
                    "converts {:?}, which the engine can draw",
                    t.format
                ));
            }
        }
        SubAction::BurnIn { track } => {
            let t = media.subtitles.iter().find(|s| s.index == track).unwrap();
            if lookup(&engine.subtitle_render, &t.format).0 == Tri::Yes {
                out.push(format!(
                    "burns in {:?}, which the engine can draw",
                    t.format
                ));
            }
            if !plan.video.re_encodes() {
                out.push("burn-in with no re-encode".to_owned());
            }
        }
        SubAction::Off => {}
    }

    // CORE-043: every alternative does what it says when picked.
    for alternative in &plan.alternatives {
        let mut changed = request.clone();
        changed.choice = alternative.choice.clone();
        let picked = redo(&changed);
        if picked.delivery != alternative.delivery || picked.expected != alternative.expected {
            out.push(format!("{:?} doesn't do what it says", alternative.kind));
        }
        if picked.status == PlanStatus::Unplayable {
            out.push(format!("{:?} can't play", alternative.kind));
        }
    }
    out
}
