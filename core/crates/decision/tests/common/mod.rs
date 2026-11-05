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
        VideoAction::ClientConvertPrimaries => "client-convert-primaries".into(),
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
        // Told apart because this is the one route that isn't HLS. See engine.rs REMUX_TARGETS.
        Delivery::DirectStream {
            container: core_mediainfo::Container::Matroska,
        } => "remux-mkv",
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
    presents: Option<Vec<ReasonCode>>,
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
            presents: None,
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
    pub fn transcoding_off(mut self) -> Self {
        self.req.policy.transcode = TranscodeSetting::Off;
        self
    }
    pub fn route_failed(mut self, route: FailedRoute) -> Self {
        self.req.choice.excluded_routes.push(route);
        self
    }
    pub fn prefer_original(mut self) -> Self {
        self.req.policy.prefer_original_audio = true;
        self
    }
    pub fn no_matroska_stream(mut self) -> Self {
        self.req.server.matroska_stream = false;
        self
    }
    /// Exactly what a screen shows. Empty means it shows nothing at all.
    pub fn presents(mut self, v: &[ReasonCode]) -> Self {
        self.presents = Some(v.to_vec());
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
    pub fn server(mut self, server: ServerAbilities) -> Self {
        self.req.server = server;
        self
    }
    pub fn no_p5_reshape(mut self) -> Self {
        self.req.server.p5_reshape = false;
        self
    }
    pub fn no_hlg_to_pq(mut self) -> Self {
        self.req.server.hlg_to_pq = false;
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
        if let Some(want) = &self.presents {
            let shown: Vec<ReasonCode> = plan
                .reasons
                .iter()
                .filter(|r| r.severity.presented())
                .map(|r| r.code)
                .collect();
            if &shown != want {
                out.push(format!("presents {shown:?}, wanted {want:?}"));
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
    // Sean: nothing is presented unless playback stopped, and a stop always says why.
    let presented = plan.reasons.iter().any(|r| r.severity.presented());
    if presented != (plan.status == PlanStatus::Unplayable) {
        out.push(format!(
            "status {:?}, and something presented is {presented}",
            plan.status
        ));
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
            if container == Container::Matroska {
                // The one route that may rest on Unknowns. TrueHD passthrough may not.
                let stream = &engine.matroska_stream;
                let track = media
                    .audio
                    .iter()
                    .find(|a| Some(a.index) == plan.audio.track());
                let reasons_given = codes.contains(&ReasonCode::CapsAssumed)
                    || (stream.reads.state == Tri::Yes && stream.truehd.state == Tri::Yes);
                if !matches!(
                    plan.audio,
                    AudioAction::Passthrough {
                        bitstream: Bitstream::TrueHd,
                        ..
                    }
                ) || track.is_none()
                {
                    out.push("streams Matroska without TrueHD passthrough".to_owned());
                }
                if !request.server.matroska_stream {
                    out.push("server can't write a Matroska stream".to_owned());
                }
                if lookup(&engine.containers, &Container::Matroska).0 == Tri::No
                    || stream.reads.state == Tri::No
                    || stream.truehd.state == Tri::No
                {
                    out.push("streams Matroska to an engine that can't read it".to_owned());
                }
                if plan.expected.picture == Picture::DolbyVision
                    && stream.dolby_vision.state == Tri::No
                {
                    out.push("promises Dolby Vision through a Matroska stream it can't".to_owned());
                }
                if !reasons_given {
                    out.push("rests on an Unknown and doesn't say so".to_owned());
                }
                if plan.video.re_encodes() {
                    out.push("re-encoding never writes Matroska".to_owned());
                }
            } else {
                if lookup(&engine.containers, &container).0 != Tri::Yes {
                    out.push(format!(
                        "server sends {container:?}, which the engine can't read"
                    ));
                }
                if !matches!(container, Container::FragmentedMp4Hls | Container::MpegTs) {
                    out.push(format!("server can't write {container:?}"));
                }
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
                        | ReasonCode::DisplayHdrUnknownTonemapped
                        | ReasonCode::HlgConvertedPq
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
                            | ReasonCode::DisplayHdrUnknownTonemapped
                            | ReasonCode::HlgConvertedPq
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

    out.extend(colour_problem(request, plan));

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

/// Written apart from the engine, from the facts alone: is there anything that could turn HDR10 into
/// SDR for this request? On the device, or on a server allowed to, with an encoder that hasn't failed
/// and an engine that decodes what comes out.
pub fn hdr10_converter_exists(request: &Request) -> bool {
    use core_capabilities::*;
    use core_mediainfo::Container;
    let caps = request.caps.with_fixed_limits();
    let engines = caps.engines.iter().filter(|e| {
        !request.choice.excluded_engines.contains(&e.engine)
            && request
                .choice
                .engine
                .as_ref()
                .is_none_or(|want| want == &e.engine)
    });
    let server_up = request.network.route != Route::Offline
        && request.policy.transcode == TranscodeSetting::Allowed;
    let encoders: Vec<_> = request
        .server
        .video_encoders
        .iter()
        .filter(|codec| {
            !request
                .choice
                .excluded_routes
                .contains(&FailedRoute::VideoEncode { codec: **codec })
        })
        .collect();
    engines.into_iter().any(|e| {
        let on_device = lookup(&e.client_tone_map, &ToneMapSource::Hdr10).0 == Tri::Yes;
        let reads_output = [Container::FragmentedMp4Hls, Container::MpegTs]
            .iter()
            .any(|c| lookup(&e.containers, c).0 == Tri::Yes);
        let decodes_output = encoders.iter().any(|codec| {
            e.video
                .iter()
                .any(|f| f.codec == **codec && f.state != Tri::No && f.max_bit_depth >= 8)
        });
        on_device || (server_up && reads_output && decodes_output)
    })
}

/// DR-57, written apart from the engine, from the rule table. `None` means nothing wrong. The two
/// things it must never do: send an HDR10-family picture blind when something could have converted
/// it, and show a picture from profile 5 that never went through reshaping.
pub fn colour_problem(request: &Request, plan: &PlaybackPlan) -> Option<String> {
    use core_capabilities::*;
    if plan.status != PlanStatus::Ready {
        return None;
    }
    let caps = request.caps.with_fixed_limits();
    let engine = caps
        .engines
        .iter()
        .find(|e| Some(&e.engine) == plan.engine.as_ref())?;
    let media = &request
        .versions
        .iter()
        .find(|v| Some(&v.id) == plan.version.as_ref())?
        .media;
    let t = media.main_video()?;
    let picture = plan.expected.picture;
    let dv = t.hdr.dolby_vision;
    // Profile 5, or any other Dolby Vision whose record names no base layer to fall back on.
    let no_base =
        dv.is_some_and(|d| d.profile == 5 || !matches!(d.bl_compatibility, 1 | 2 | 4 | 6));
    if no_base && picture != Picture::DolbyVision {
        return match plan.video {
            VideoAction::ToneMap { .. } if request.server.p5_reshape => None,
            VideoAction::ToneMap { .. } => {
                Some("server tone-maps profile 5 with no reshaper".to_owned())
            }
            VideoAction::ClientToneMap { .. }
                if lookup(&engine.client_tone_map, &ToneMapSource::DvP5).0 == Tri::Yes =>
            {
                None
            }
            other => Some(format!(
                "profile 5's raw base layer reaches the screen: {other:?}"
            )),
        };
    }
    let hdr10_source = match dv {
        Some(d) => matches!(d.bl_compatibility, 1 | 6),
        None => t.hdr.transfer == core_mediainfo::Transfer::Pq,
    };
    let screen = |f: HdrFormat| lookup(&caps.display.hdr_accepted, &f).0;
    let unknown = screen(HdrFormat::Hdr10) == Tri::Unknown
        && caps.display.converts_hdr_for_sdr.state != Tri::Yes;
    let sent = matches!(picture, Picture::Hdr10 | Picture::Hdr10Plus);
    if hdr10_source && unknown && sent {
        if hdr10_converter_exists(request) {
            return Some(format!(
                "{picture:?} sent to an Unknown screen, with a converter available"
            ));
        }
        if !plan
            .reasons
            .iter()
            .any(|r| r.code == ReasonCode::CapsAssumed)
        {
            return Some("HDR10 sent blind, and CAPS.ASSUMED doesn't say so".to_owned());
        }
    }
    // HLG rewritten as PQ needs someone who can do that.
    let hlg_source = dv.map_or(t.hdr.transfer == core_mediainfo::Transfer::Hlg, |d| {
        d.bl_compatibility == 4
    });
    if hlg_source && picture == Picture::Hdr10 {
        let able = match plan.video {
            VideoAction::ToneMap { .. } => request.server.hlg_to_pq,
            VideoAction::ClientToneMap { .. } => engine.client_hlg_to_pq.state == Tri::Yes,
            _ => false,
        };
        if !able {
            return Some("HLG shown as HDR10 with nobody able to rewrite it".to_owned());
        }
    }
    None
}

/// What [`colour_sweep`] found.
#[derive(Debug, Default)]
pub struct ColourSweep {
    /// Plans for an HDR10-family source, on an Unknown screen with an Unknown chain.
    pub hdr10_plans: usize,
    pub hdr10_converted: usize,
    pub hdr10_sent_blind: usize,
    /// Plans for a source with no usable base layer.
    pub p5_plans: usize,
    pub p5_stopped: usize,
    pub p5_converted: usize,
    pub p5_dolby_vision: usize,
    pub problems: Vec<String>,
}

/// Every way a server can be, or be unable to be, what's needed.
fn server_variants(base: &Request) -> Vec<(&'static str, Request)> {
    let mut out = vec![("full", base.clone())];
    let mut today = base.clone();
    today.server = ServerAbilities::today();
    out.push(("today", today));
    let mut no_reshaper = base.clone();
    no_reshaper.server.p5_reshape = false;
    out.push(("no-reshaper", no_reshaper));
    let mut no_encoder = base.clone();
    no_encoder.server.video_encoders.clear();
    out.push(("no-encoder", no_encoder));
    let mut off = base.clone();
    off.policy.transcode = TranscodeSetting::Off;
    out.push(("converting-off", off));
    let mut offline = base.clone();
    offline.network.route = Route::Offline;
    out.push(("offline", offline));
    let mut failed = base.clone();
    failed.choice.excluded_routes = vec![
        FailedRoute::VideoEncode {
            codec: core_mediainfo::VideoCodec::Hevc,
        },
        FailedRoute::VideoEncode {
            codec: core_mediainfo::VideoCodec::H264,
        },
    ];
    out.push(("encoders-failed", failed));
    let mut capped = base.clone();
    capped.policy.user_cap_kbps = Some(2_000);
    out.push(("capped", capped));
    let mut no_reshaper_capped = base.clone();
    no_reshaper_capped.server.p5_reshape = false;
    no_reshaper_capped.policy.user_cap_kbps = Some(2_000);
    out.push(("no-reshaper-capped", no_reshaper_capped));
    let mut asked = base.clone();
    asked.choice.convert_video = true;
    asked.server.p5_reshape = false;
    out.push(("asked-to-convert", asked));
    out
}

/// Generated files, beside the golden rows: each HDR10-family and base-less picture, in each file
/// type, including profile 5 files whose tags and records claim something else.
fn colour_medias() -> Vec<MediaInfo> {
    use core_mediainfo::Transfer;
    use media::*;
    let mut videos = vec![
        hdr10_4k(),
        hdr10_1080(),
        hdr10plus_4k(),
        dv_81(),
        dv_7(Enhancement::Mel),
        dv_7(Enhancement::Fel),
        dv_7(Enhancement::Unknown),
        dv_5(),
        dv_10_no_base(),
    ];
    for compat in [0, 1, 4, 6] {
        for transfer in [Transfer::Pq, Transfer::Hlg, Transfer::Sdr] {
            videos.push(dv_5_claiming(compat, transfer));
        }
    }
    let mut medias: Vec<MediaInfo> = golden_rows_media();
    for video in videos {
        medias.push(mkv(video.clone(), [aac_51()]));
        medias.push(mp4(video.clone(), [eac3_51()]));
        medias.push(with_subs(mkv(video, [truehd_71()]), forced_pgs()));
    }
    medias
}

fn golden_rows_media() -> Vec<MediaInfo> {
    media::golden_rows().into_iter().map(|r| r.media).collect()
}

/// The two DR-57 properties, across the golden rows and generated files, on every device. Each
/// plan's alternatives are checked too: what a person can pick is held to the same rule.
pub fn colour_sweep(redo: impl Fn(&Request) -> PlaybackPlan) -> ColourSweep {
    use core_capabilities::*;
    let mut sweep = ColourSweep::default();
    let screens = |caps: &DeviceCaps, state: Tri| {
        let mut caps = caps.clone();
        caps.display.hdr_accepted = [
            HdrFormat::Hdr10,
            HdrFormat::Hdr10Plus,
            HdrFormat::Hlg,
            HdrFormat::DolbyVision,
        ]
        .map(|f| Fact::new(f, state, Provenance::Probe))
        .to_vec();
        caps.display.converts_hdr_for_sdr = Fact::not_checked();
        caps
    };
    for media in colour_medias() {
        let Some(t) = media.main_video() else {
            continue;
        };
        let dv = t.hdr.dolby_vision;
        let no_base =
            dv.is_some_and(|d| d.profile == 5 || !matches!(d.bl_compatibility, 1 | 2 | 4 | 6));
        let hdr10 = !no_base
            && match dv {
                Some(d) => matches!(d.bl_compatibility, 1 | 6),
                None => t.hdr.transfer == core_mediainfo::Transfer::Pq,
            };
        if !no_base && !hdr10 {
            continue;
        }
        for profile in devices::matrix() {
            let reported = profile.caps.clone();
            let unknown = screens(&profile.caps, Tri::Unknown);
            let refused = screens(&profile.caps, Tri::No);
            for (screen, caps) in [
                ("reported", reported),
                ("unknown", unknown),
                ("no", refused),
            ] {
                let base = request(media.clone(), caps);
                for (server, r) in server_variants(&base) {
                    let plan = redo(&r);
                    let label = format!("{:?} on {} {screen} screen, {server}", t.hdr, profile.id);
                    if let Some(problem) = colour_problem(&r, &plan) {
                        sweep.problems.push(format!("{label}: {problem}"));
                    }
                    for alternative in &plan.alternatives {
                        let mut picked = r.clone();
                        picked.choice = alternative.choice.clone();
                        if let Some(problem) = colour_problem(&picked, &redo(&picked)) {
                            sweep.problems.push(format!(
                                "{label}, alternative {:?}: {problem}",
                                alternative.kind
                            ));
                        }
                    }
                    if no_base {
                        sweep.p5_plans += 1;
                        if plan.status == PlanStatus::Unplayable {
                            sweep.p5_stopped += 1;
                            let shown = plan.reasons.iter().filter(|r| r.severity.presented());
                            if shown.count() == 0 {
                                sweep.problems.push(format!("{label}: stopped in silence"));
                            }
                        } else if plan.expected.picture == Picture::DolbyVision {
                            sweep.p5_dolby_vision += 1;
                        } else {
                            sweep.p5_converted += 1;
                        }
                    } else if screen == "unknown" && plan.status == PlanStatus::Ready {
                        sweep.hdr10_plans += 1;
                        if matches!(plan.expected.picture, Picture::Hdr10 | Picture::Hdr10Plus) {
                            sweep.hdr10_sent_blind += 1;
                        } else {
                            sweep.hdr10_converted += 1;
                        }
                    }
                }
            }
        }
    }
    sweep
}

/// Written apart from the engine, from the facts alone: could some engine on this device keep both
/// Dolby Vision and Atmos for this file? An Unknown passthrough doesn't count (core/02 section 2.2
/// rule 1). An Unknown about the Matroska stream or the decoder does: those get tried.
pub fn both_are_possible(request: &Request) -> bool {
    use core_capabilities::*;
    use core_mediainfo::{AudioCodec, Container, DvKind};
    let caps = request.caps.with_fixed_limits();
    let media = &request.versions[0].media;
    let Some(video) = media.main_video() else {
        return false;
    };
    let Some(dv) = video.hdr.dolby_vision else {
        return false;
    };
    let Some(default) = media.default_audio() else {
        return false;
    };
    let atmos: Vec<_> = media
        .audio
        .iter()
        .filter(|a| a.atmos && !a.commentary && a.language == default.language)
        .collect();
    if lookup(&caps.display.hdr_accepted, &HdrFormat::DolbyVision).0 != Tri::Yes {
        return false;
    }
    let passthrough = |b: Bitstream| lookup(&caps.audio_out.passthrough, &b).0;
    caps.engines.iter().any(|e| {
        let fps = video.frame_rate.map_or(0.0, |r| r.nominal().as_f64());
        let decodes = e.video.iter().any(|f| {
            f.codec == video.codec
                && f.state != Tri::No
                && video.bit_depth <= f.max_bit_depth
                && video.width <= f.max_width
                && video.height <= f.max_height
                && fps <= f64::from(f.max_fps) + 0.5
        });
        if !decodes || e.can_signal_dv.state != Tri::Yes {
            return false;
        }
        let has = |p: DvProfileCap| lookup(&e.dv_profiles, &p).0;
        let as_it_is = match dv.kind {
            DvKind::P5 => has(DvProfileCap::P5) != Tri::No,
            DvKind::P7 => has(DvProfileCap::P7) != Tri::No,
            DvKind::P8_1 => has(DvProfileCap::P8_1) != Tri::No,
            DvKind::P8_4 => has(DvProfileCap::P8_4) != Tri::No,
            DvKind::P10 => has(DvProfileCap::P10) != Tri::No,
            DvKind::P8_2 | DvKind::Other => false,
        };
        let rewrites = dv.kind == DvKind::P7
            && has(DvProfileCap::P8_1) == Tri::Yes
            && request.server.dv_rewrite;
        if !as_it_is && !rewrites {
            return false;
        }
        let dv_survives = |c: Container| e.dv_containers.is_empty() || e.dv_containers.contains(&c);
        let reads_source = lookup(&e.containers, &media.container).0 != Tri::No
            && dv_survives(media.container)
            && !e.refused_pairs.contains(&(media.container, video.codec));
        let direct = as_it_is && reads_source;
        let hls_like = request.server.remux
            && [Container::FragmentedMp4Hls, Container::MpegTs]
                .into_iter()
                .any(|c| {
                    lookup(&e.containers, &c).0 == Tri::Yes
                        && dv_survives(c)
                        && !e.refused_pairs.contains(&(c, video.codec))
                        && (c == Container::FragmentedMp4Hls
                            || matches!(video.codec, VideoCodec::Hevc))
                });
        let stream = &e.matroska_stream;
        let matroska = request.server.remux
            && request.server.matroska_stream
            && lookup(&e.containers, &Container::Matroska).0 != Tri::No
            && dv_survives(Container::Matroska)
            && stream.reads.state != Tri::No
            && stream.dolby_vision.state != Tri::No
            && stream.truehd.state != Tri::No;
        atmos.iter().any(|track| match track.codec {
            AudioCodec::TrueHd => {
                passthrough(Bitstream::TrueHd) == Tri::Yes && (direct || matroska)
            }
            AudioCodec::Eac3 => {
                let decodes = lookup(&e.audio_decode, &AudioCodec::Eac3).0 != Tri::No;
                let reaches = passthrough(Bitstream::Eac3Joc) == Tri::Yes
                    || (decodes
                        && caps.audio_out.mat_available.state == Tri::Yes
                        && e.can_emit_mat.state == Tri::Yes)
                    || (decodes && caps.audio_out.spatial.state == Tri::Yes);
                reaches && (direct || hls_like)
            }
            _ => false,
        })
    })
}

/// What's wrong with this plan by Sean's rule, or `None`. Only for a plain request, with no choice
/// or limit that could be why Atmos or Dolby Vision went.
pub fn keeps_both_problem(request: &Request, plan: &PlaybackPlan) -> Option<String> {
    let possible = both_are_possible(request);
    let lost = plan
        .reasons
        .iter()
        .any(|r| r.code == ReasonCode::AudioAtmosLost);
    if !possible {
        return None;
    }
    if plan.expected.picture != Picture::DolbyVision {
        return Some(format!(
            "both possible, picture is {:?}",
            plan.expected.picture
        ));
    }
    if !plan.expected.atmos {
        return Some("both possible, Atmos dropped".to_owned());
    }
    lost.then(|| "both kept, and it says Atmos was lost".to_owned())
}
