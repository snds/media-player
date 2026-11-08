//! Finding a plan this server can really run (SRV-060, decision 5).
//!
//! `core_decision::decide` plans for what the engine knows about. It can name routes the server hasn't
//! built: subtitles carried through a server output, converted or burned in (SRV-100), and the corners of
//! a plain copy that aren't built. A plain remux into HLS is built for H.264 and HEVC with no Dolby Vision,
//! the sound copied or converted (SRV-074, SRV-079). Plain streamed Matroska is built for H.264 and HEVC,
//! Dolby Vision copied as it is included, with the TrueHD copied (SRV-283). Not into MPEG-TS, not other
//! codecs, not a file with no picture, not Dolby Vision copied into HLS without a rewrite, and not Dolby
//! Vision whose second layer is a track of its own into Matroska. Those are found here, before anything
//! starts, and reported back through `excluded_routes`, as `SessionError::failed_route` does for one that
//! fails at start. Then it decides again.
//!
//! **One step past that, and why.** `FailedRoute::Repackage` also stops the engine writing that container
//! when it re-encodes (`Ctx::transcode_container`). So reporting a plain remux as failed can leave nothing,
//! even on a server with a working encoder: an AV1 film in Matroska on a device that reads only HLS would be
//! "unplayable". So once the plain-remux reports have left nothing, those reports are taken back and the
//! plan is asked for with `convert_video`. That re-encodes a picture that didn't need it, which costs
//! quality, and [`ServerNote`] tells the client. `USER.REQUESTED` comes out of the reasons, because nobody
//! asked for it. A plain remux that was started and failed is handled the same way.

use core_decision::{
    Delivery, FailedRoute, PlanStatus, PlaybackPlan, ReasonCode, Request, SubAction, VideoAction,
    decide,
};
use core_mediainfo::{Container, MediaInfo, VideoCodec};

/// How many plans to look at before giving up (working number). Each one that's turned down has to rule out
/// a route, and a real file has few. The bound is for what nobody foresaw.
pub(crate) const MOST_PLANS: usize = 16;

/// Something the response says because the server had to steer around what it hasn't built. Not a
/// decision-engine reason: core's list has no such code, and `core/` stays out of this.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ServerNote {
    /// Repackaging this file without touching the picture isn't built: its codec, its target, or Dolby
    /// Vision with no rewrite.
    PlainRemuxNotBuilt,
    /// Streaming Matroska without a Dolby Vision rewrite isn't built for this file: its codec, no
    /// picture, or a second layer in a track of its own.
    PlainMatroskaNotBuilt,
    /// The picture is being converted only because a plain remux wasn't built for this file, or was tried
    /// and failed.
    ConvertedForLackOfRemux,
    /// Carrying this subtitle track through the server's output isn't built.
    SubtitlesNotCarried {
        /// The track.
        track: u32,
    },
}

/// What this server has no way of doing in this plan, if anything: the route to report. `media` is the
/// version the plan plays.
///
/// Subtitles come first. A plan that repackages only to convert subtitles shouldn't lose its repackaging
/// over it: with that way ruled out, it may not need the server at all.
pub(crate) fn not_built(plan: &PlaybackPlan, media: Option<&MediaInfo>) -> Option<FailedRoute> {
    let through_server = plan.delivery != Delivery::DirectPlay;
    match plan.subtitles {
        SubAction::BurnIn { track } => return Some(FailedRoute::SubtitleBurnIn { track }),
        SubAction::ConvertToWebVtt { track } => {
            return Some(FailedRoute::SubtitleConvert { track });
        }
        // No server output maps subtitle tracks, so the engine would have nothing to draw.
        SubAction::ClientRender { track, .. } if through_server => {
            return Some(FailedRoute::SubtitleRender { track });
        }
        _ => {}
    }
    match plan.delivery {
        Delivery::DirectStream { container }
            if !matches!(plan.video, VideoAction::DvRewrite { .. })
                && !plain_remux_built(container, plan.video, media) =>
        {
            Some(FailedRoute::Repackage { container })
        }
        _ => None,
    }
}

/// Whether `mp_transcode` has a plain copy that takes this: a picture it copies, H.264 or HEVC, and then
/// HLS with no Dolby Vision (`plain_remux`), or streamed Matroska with any Dolby Vision that's all in the
/// one track (`plain_matroska`). The sound needs nothing here: the engine only converts it to what the
/// server's encoders passed, and only sends TrueHD to Matroska. Whether that route's self-test passed is
/// checked when it starts, and a failure there names the route too.
fn plain_remux_built(container: Container, video: VideoAction, media: Option<&MediaInfo>) -> bool {
    let copies_the_picture = matches!(
        video,
        VideoAction::Copy | VideoAction::ClientToneMap { .. } | VideoAction::ClientConvertPrimaries
    );
    let Some(media) = media else {
        return false;
    };
    let Some(picture) = media.main_video() else {
        return false;
    };
    let codec = matches!(picture.codec, VideoCodec::H264 | VideoCodec::Hevc);
    let dolby_vision = picture.hdr.dolby_vision.is_some();
    copies_the_picture
        && codec
        && match container {
            Container::FragmentedMp4Hls => !dolby_vision,
            Container::Matroska => !(dolby_vision && media.video.len() > 1),
            _ => false,
        }
}

/// The version a plan plays, from the request it came from.
fn media_of<'a>(plan: &PlaybackPlan, request: &'a Request) -> Option<&'a MediaInfo> {
    request
        .versions
        .iter()
        .find(|v| plan.version.as_deref() == Some(v.id.as_str()))
        .or_else(|| request.versions.first())
        .map(|v| &v.media)
}

/// Where the search has got to.
#[derive(Debug)]
pub(crate) enum Step {
    /// This plan can be started, or needs nothing started.
    Serve(PlaybackPlan),
    /// Nothing can play. A normal answer, with its reasons.
    Unplayable(PlaybackPlan),
    /// The bound ran out. That shouldn't happen, so it's a failure and not an answer about the film.
    GaveUp,
}

/// A bounded walk through plans.
pub(crate) struct PlanSearch {
    request: Request,
    looked_at: usize,
    plain_remux_ruled_out: Vec<FailedRoute>,
    converting: bool,
    served_a_conversion: bool,
    notes: Vec<ServerNote>,
}

impl PlanSearch {
    pub(crate) fn new(request: Request) -> PlanSearch {
        PlanSearch {
            request,
            looked_at: 0,
            plain_remux_ruled_out: Vec::new(),
            converting: false,
            served_a_conversion: false,
            notes: Vec::new(),
        }
    }

    fn note(&mut self, note: ServerNote) {
        if !self.notes.contains(&note) {
            self.notes.push(note);
        }
    }

    fn rule_out_unbuilt(&mut self, route: FailedRoute) {
        match route {
            FailedRoute::Repackage {
                container: Container::Matroska,
            } => self.note(ServerNote::PlainMatroskaNotBuilt),
            FailedRoute::Repackage { .. } => {
                self.note(ServerNote::PlainRemuxNotBuilt);
                self.plain_remux_ruled_out.push(route);
            }
            FailedRoute::SubtitleBurnIn { track }
            | FailedRoute::SubtitleConvert { track }
            | FailedRoute::SubtitleRender { track } => {
                self.note(ServerNote::SubtitlesNotCarried { track });
            }
            _ => {}
        }
    }

    /// The next plan worth trying.
    pub(crate) fn next(&mut self) -> Step {
        loop {
            if self.looked_at >= MOST_PLANS {
                return Step::GaveUp;
            }
            self.looked_at += 1;
            let plan = decide(&self.request);
            if plan.status == PlanStatus::Unplayable {
                if self.can_convert_instead() {
                    self.convert_instead();
                    continue;
                }
                self.served_a_conversion = false;
                return Step::Unplayable(plan);
            }
            let Some(route) = not_built(&plan, media_of(&plan, &self.request)) else {
                self.served_a_conversion = self.converting;
                return Step::Serve(plan);
            };
            if self.request.choice.excluded_routes.contains(&route) {
                // The engine planned what it was told not to. Going round again would change nothing.
                return Step::GaveUp;
            }
            self.rule_out_unbuilt(route);
            self.request.choice.excluded_routes.push(route);
        }
    }

    fn can_convert_instead(&self) -> bool {
        !self.converting && !self.plain_remux_ruled_out.is_empty()
    }

    fn convert_instead(&mut self) {
        self.converting = true;
        let ruled_out = std::mem::take(&mut self.plain_remux_ruled_out);
        self.request
            .choice
            .excluded_routes
            .retain(|route| !ruled_out.contains(route));
        self.request.choice.convert_video = true;
    }

    /// A route that was started failed, and says which. `false` means it had been ruled out already, so
    /// nothing would change. That's a real failure, and the caller stops.
    ///
    /// A plain remux that failed is treated as one that isn't built: if nothing else is left, the picture is
    /// converted, as the top of this file says.
    pub(crate) fn failed(&mut self, route: FailedRoute) -> bool {
        if self.request.choice.excluded_routes.contains(&route) {
            return false;
        }
        if let FailedRoute::Repackage { container } = route
            && container != Container::Matroska
            && !self.converting
        {
            self.plain_remux_ruled_out.push(route);
        }
        self.request.choice.excluded_routes.push(route);
        true
    }

    /// What the client should know about how the search went.
    pub(crate) fn notes(&self) -> Vec<ServerNote> {
        let mut notes = self.notes.clone();
        if self.served_a_conversion {
            notes.push(ServerNote::ConvertedForLackOfRemux);
        }
        notes
    }

    /// Whether the client asked for the conversion itself. If it didn't, a `USER.REQUESTED` reason in the
    /// plan is the server's doing and comes out.
    pub(crate) fn tidy(&self, plan: &mut PlaybackPlan, client_asked_to_convert: bool) {
        if self.served_a_conversion && !client_asked_to_convert {
            plan.reasons.retain(|r| r.code != ReasonCode::UserRequested);
        }
    }

    /// The request as it now stands, for checking the alternatives against.
    pub(crate) fn request(&self) -> &Request {
        &self.request
    }
}

/// Only the alternatives the server could really run. Each says what its own choice gives, and core works
/// that out knowing nothing of what's not built, so each is decided again and looked at.
pub(crate) fn runnable_alternatives(plan: &mut PlaybackPlan, request: &Request) {
    plan.alternatives.retain(|alternative| {
        let mut asked = request.clone();
        asked.choice = alternative.choice.clone();
        let result = decide(&asked);
        result.status == PlanStatus::Ready
            && not_built(&result, media_of(&result, &asked)).is_none()
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_capabilities::{
        AudioOutputReport, AudioRoute, CAPS_SCHEMA_VERSION, DeviceCaps, DeviceClass, DeviceModel,
        DisplayCapsReport, DisplayMode, DisplaySource, DynamicRange, EngineCaps, Fact,
        MatroskaStreamCaps, Provenance, SwitchPolicy, Tri, VideoDecodeFact,
    };
    use core_decision::{Network, Policy, Route, ServerAbilities, UserChoice, Version};
    use core_mediainfo::{
        AudioCodec, AudioTrack, ColourTags, Hdr, MediaInfo, Rational, SubFormat, SubtitleTrack,
        VideoCodec, VideoTrack,
    };

    fn fact<T>(value: T) -> Fact<T> {
        Fact::new(value, Tri::Yes, Provenance::Probe)
    }

    fn engine(containers: Vec<Container>) -> EngineCaps {
        EngineCaps {
            engine: "test".to_owned(),
            containers: containers.into_iter().map(fact).collect(),
            matroska_stream: MatroskaStreamCaps::not_claimed(),
            refused_pairs: vec![],
            video: vec![VideoDecodeFact {
                codec: VideoCodec::H264,
                max_bit_depth: 8,
                max_width: 3840,
                max_height: 2160,
                max_fps: 60,
                max_level: None,
                path: core_capabilities::DecodePath::Hardware,
                state: Tri::Yes,
                source: Provenance::Probe,
            }],
            hdr_decode: vec![],
            dv_profiles: vec![],
            dv_containers: vec![],
            can_signal_dv: Fact::not_claimed(),
            client_tone_map: vec![],
            client_hlg_to_pq: Fact::not_claimed(),
            client_primaries_to_709: Fact::not_claimed(),
            audio_decode: vec![fact(AudioCodec::Aac)],
            can_emit_mat: Fact::not_claimed(),
            subtitle_render: vec![fact(SubFormat::WebVtt), fact(SubFormat::Srt)],
            max_bitrate_kbps: None,
        }
    }

    fn caps(containers: Vec<Container>) -> DeviceCaps {
        let mode = DisplayMode {
            width: 1920,
            height: 1080,
            refresh: Rational::new(60, 1),
            dynamic_range: DynamicRange::Sdr,
        };
        DeviceCaps {
            schema_version: CAPS_SCHEMA_VERSION,
            surface: "test".to_owned(),
            device_class: DeviceClass::App,
            model: DeviceModel::default(),
            engines: vec![engine(containers)],
            display: DisplayCapsReport {
                hdr_accepted: vec![],
                converts_hdr_for_sdr: Fact::not_checked(),
                current: mode,
                modes: vec![mode],
                switching: SwitchPolicy::None,
                peak_nits: None,
                source: DisplaySource::OsReported,
            },
            audio_out: AudioOutputReport {
                route: AudioRoute::Speaker,
                passthrough: vec![],
                pcm_max_channels: fact(2),
                spatial: Fact::not_claimed(),
                mat_available: Fact::not_claimed(),
                latency_ms: None,
            },
            quirks_applied: vec![],
            probed_at_ms: 0,
            caps_version: 1,
        }
    }

    fn h264_in_matroska(subtitles: Vec<SubtitleTrack>) -> MediaInfo {
        MediaInfo {
            container: Container::Matroska,
            duration_ms: Some(60_000),
            bit_rate_kbps: Some(4_000),
            video: vec![VideoTrack {
                index: 0,
                codec: VideoCodec::H264,
                profile: None,
                level: None,
                width: 1920,
                height: 1080,
                bit_depth: 8,
                frame_rate: Some(Rational::new(24, 1)),
                bit_rate_kbps: None,
                hdr: Hdr::SDR,
                colour: ColourTags::default(),
            }],
            audio: vec![AudioTrack {
                index: 1,
                codec: AudioCodec::Aac,
                profile: None,
                channels: 2,
                sample_rate_hz: None,
                bit_rate_kbps: None,
                atmos: false,
                dts_x: false,
                language: None,
                default: true,
                commentary: false,
            }],
            subtitles,
        }
    }

    fn request(caps: DeviceCaps, media: MediaInfo, encoders: Vec<VideoCodec>) -> Request {
        Request {
            versions: vec![Version {
                id: "file".to_owned(),
                media,
            }],
            caps,
            policy: Policy::default(),
            network: Network {
                route: Route::Lan,
                measured_kbps: None,
            },
            server: ServerAbilities {
                remux: true,
                dv_rewrite: false,
                matroska_stream: false,
                video_encoders: encoders,
                audio_encoders: vec![AudioCodec::Aac],
                p5_reshape: false,
                hlg_to_pq: false,
            },
            choice: UserChoice::default(),
            subtitle_settings: Default::default(),
        }
    }

    #[test]
    fn direct_play_is_served_as_it_is() {
        let mut search = PlanSearch::new(request(
            caps(vec![Container::Matroska]),
            h264_in_matroska(vec![]),
            vec![],
        ));
        let Step::Serve(plan) = search.next() else {
            panic!("no plan")
        };
        assert_eq!(plan.delivery, Delivery::DirectPlay);
        assert!(search.notes().is_empty());
    }

    /// The most ordinary file there is, on a device that can't read Matroska: the picture is copied into
    /// HLS, and nothing needs saying.
    #[test]
    fn h264_in_matroska_is_remuxed_with_the_picture_untouched() {
        let mut search = PlanSearch::new(request(
            caps(vec![Container::FragmentedMp4Hls]),
            h264_in_matroska(vec![]),
            vec![VideoCodec::H264],
        ));
        let Step::Serve(plan) = search.next() else {
            panic!("no plan")
        };
        assert_eq!(
            plan.delivery,
            Delivery::DirectStream {
                container: Container::FragmentedMp4Hls
            }
        );
        assert_eq!(plan.video, VideoAction::Copy);
        assert!(search.notes().is_empty(), "{:?}", search.notes());
    }

    /// No encoder is needed for a remux.
    #[test]
    fn with_no_encoder_a_plain_remux_still_plays() {
        let mut search = PlanSearch::new(request(
            caps(vec![Container::FragmentedMp4Hls]),
            h264_in_matroska(vec![]),
            vec![],
        ));
        let Step::Serve(plan) = search.next() else {
            panic!("no plan")
        };
        assert!(matches!(plan.delivery, Delivery::DirectStream { .. }));
        assert!(search.notes().is_empty());
    }

    /// A picture the plain remux isn't built for. Engines that decode AV1 exist, so the engine plans a
    /// remux. What this module's top comment says then happens: it's ruled out, nothing's left, so it
    /// converts, and says why, and doesn't blame the person.
    fn av1_device() -> DeviceCaps {
        let mut device = caps(vec![Container::FragmentedMp4Hls]);
        let mut av1 = device.engines[0].video[0].clone();
        av1.codec = VideoCodec::Av1;
        device.engines[0].video.push(av1);
        device
    }

    fn av1_in_matroska() -> MediaInfo {
        let mut film = h264_in_matroska(vec![]);
        film.video[0].codec = VideoCodec::Av1;
        film
    }

    #[test]
    fn a_picture_the_remux_isnt_built_for_becomes_a_conversion_and_says_why() {
        let wanted = request(av1_device(), av1_in_matroska(), vec![VideoCodec::H264]);
        assert!(matches!(
            decide(&wanted).delivery,
            Delivery::DirectStream { .. }
        ));
        let mut search = PlanSearch::new(wanted);
        let Step::Serve(mut plan) = search.next() else {
            panic!("no plan")
        };
        assert!(matches!(plan.delivery, Delivery::Transcode { .. }));
        assert!(plan.video.re_encodes());
        assert_eq!(
            search.notes(),
            [
                ServerNote::PlainRemuxNotBuilt,
                ServerNote::ConvertedForLackOfRemux
            ]
        );
        search.tidy(&mut plan, false);
        assert!(
            plan.reasons
                .iter()
                .all(|r| r.code != ReasonCode::UserRequested)
        );
    }

    #[test]
    fn with_no_encoder_a_remux_that_isnt_built_is_unplayable() {
        let mut search = PlanSearch::new(request(av1_device(), av1_in_matroska(), vec![]));
        let Step::Unplayable(plan) = search.next() else {
            panic!("it should stop")
        };
        assert_eq!(plan.status, PlanStatus::Unplayable);
        assert_eq!(search.notes(), [ServerNote::PlainRemuxNotBuilt]);
    }

    /// A plain remux that started and failed is out, and the conversion still comes, as for one that
    /// isn't built. It doesn't come back round to the remux.
    #[test]
    fn a_plain_remux_that_failed_at_start_becomes_a_conversion() {
        let mut search = PlanSearch::new(request(
            caps(vec![Container::FragmentedMp4Hls]),
            h264_in_matroska(vec![]),
            vec![VideoCodec::H264],
        ));
        let Step::Serve(first) = search.next() else {
            panic!("no plan")
        };
        let route = FailedRoute::Repackage {
            container: Container::FragmentedMp4Hls,
        };
        assert!(matches!(first.delivery, Delivery::DirectStream { .. }));
        assert!(search.failed(route));
        let Step::Serve(plan) = search.next() else {
            panic!("no plan")
        };
        assert!(
            matches!(plan.delivery, Delivery::Transcode { .. }),
            "{plan:?}"
        );
        assert!(
            search
                .notes()
                .contains(&ServerNote::ConvertedForLackOfRemux)
        );
    }

    /// TrueHD a device takes whole, in a file it can't read, with a picture that only needs copying.
    fn truehd_in_a_file_the_device_cant_read(codec: VideoCodec) -> Request {
        let mut film = h264_in_matroska(vec![]);
        film.container = Container::MpegTs;
        film.video[0].codec = codec;
        film.audio[0].codec = AudioCodec::TrueHd;
        film.audio[0].channels = 8;
        let mut device = caps(vec![Container::Matroska, Container::FragmentedMp4Hls]);
        let mut decodes = device.engines[0].video[0].clone();
        decodes.codec = codec;
        device.engines[0].video.push(decodes);
        device.audio_out.passthrough = vec![fact(core_capabilities::Bitstream::TrueHd)];
        device.engines[0].matroska_stream = MatroskaStreamCaps {
            reads: Fact::new(true, Tri::Unknown, Provenance::Probe),
            dolby_vision: Fact::not_claimed(),
            truehd: Fact::new(true, Tri::Unknown, Provenance::Probe),
        };
        let mut wanted = request(device, film, vec![VideoCodec::H264]);
        wanted.server.matroska_stream = true;
        let first = decide(&wanted);
        assert_eq!(
            first.delivery,
            Delivery::DirectStream {
                container: Container::Matroska
            },
            "the engine should plan what this test is about"
        );
        wanted
    }

    /// SRV-283: the engine's first idea is plain streamed Matroska, which is built, so that's served, with
    /// the sound untouched and nothing to say about routes.
    #[test]
    fn plain_matroska_is_served_with_the_sound_untouched() {
        let mut search = PlanSearch::new(truehd_in_a_file_the_device_cant_read(VideoCodec::H264));
        let Step::Serve(plan) = search.next() else {
            panic!("no plan")
        };
        assert_eq!(
            plan.delivery,
            Delivery::DirectStream {
                container: Container::Matroska
            }
        );
        assert_eq!(plan.video, VideoAction::Copy);
        assert!(matches!(
            plan.audio,
            core_decision::AudioAction::Passthrough { .. }
        ));
        assert!(search.notes().is_empty(), "{:?}", search.notes());
    }

    /// A picture the plain copy isn't built for: plain streamed Matroska is ruled out, and so is the plain
    /// remux into HLS, so the picture is converted and the sound with it, and it says so.
    #[test]
    fn plain_matroska_of_a_picture_it_isnt_built_for_is_ruled_out() {
        let mut search = PlanSearch::new(truehd_in_a_file_the_device_cant_read(VideoCodec::Av1));
        let Step::Serve(plan) = search.next() else {
            panic!("no plan")
        };
        assert_ne!(
            plan.delivery,
            Delivery::DirectStream {
                container: Container::Matroska
            }
        );
        assert!(
            search.notes().contains(&ServerNote::PlainMatroskaNotBuilt),
            "{:?}",
            search.notes()
        );
    }

    #[test]
    fn what_the_plain_remux_is_built_for() {
        let film = h264_in_matroska(vec![]);
        let hls = Container::FragmentedMp4Hls;
        assert!(plain_remux_built(hls, VideoAction::Copy, Some(&film)));
        assert!(plain_remux_built(
            hls,
            VideoAction::ClientConvertPrimaries,
            Some(&film)
        ));
        assert!(!plain_remux_built(
            Container::MpegTs,
            VideoAction::Copy,
            Some(&film)
        ));
        assert!(!plain_remux_built(hls, VideoAction::None, Some(&film)));
        assert!(!plain_remux_built(hls, VideoAction::Copy, None));
        let mut hevc = film.clone();
        hevc.video[0].codec = VideoCodec::Hevc;
        assert!(plain_remux_built(hls, VideoAction::Copy, Some(&hevc)));
        hevc.video[0].hdr.dolby_vision = Some(core_mediainfo::DolbyVision::from_config(
            8, 6, 1, true, false,
        ));
        assert!(!plain_remux_built(hls, VideoAction::Copy, Some(&hevc)));
        assert!(!plain_remux_built(
            hls,
            VideoAction::Copy,
            Some(&av1_in_matroska())
        ));
        // Streamed Matroska copies Dolby Vision as it is, as long as it's all in the one track.
        let mkv = Container::Matroska;
        assert!(plain_remux_built(mkv, VideoAction::Copy, Some(&film)));
        assert!(plain_remux_built(mkv, VideoAction::Copy, Some(&hevc)));
        assert!(!plain_remux_built(
            mkv,
            VideoAction::Copy,
            Some(&av1_in_matroska())
        ));
        assert!(!plain_remux_built(mkv, VideoAction::None, Some(&film)));
        let mut two_layers = hevc.clone();
        two_layers.video.push(two_layers.video[0].clone());
        assert!(!plain_remux_built(
            mkv,
            VideoAction::Copy,
            Some(&two_layers)
        ));
    }

    /// Subtitles that can't come through the server's output don't stop the film, and nothing claims
    /// they'll show.
    #[test]
    fn subtitles_through_the_server_turn_into_a_subtitle_error() {
        let subtitle = SubtitleTrack {
            index: 2,
            format: SubFormat::Srt,
            language: None,
            default: false,
            forced: false,
            hearing_impaired: false,
        };
        let mut wanted = request(
            caps(vec![Container::FragmentedMp4Hls]),
            h264_in_matroska(vec![subtitle]),
            vec![VideoCodec::H264],
        );
        wanted.choice.subtitles = core_decision::SubtitleChoice::Track(2);
        let mut search = PlanSearch::new(wanted);
        let Step::Serve(plan) = search.next() else {
            panic!("no plan")
        };
        assert_eq!(plan.subtitles, SubAction::Off);
        assert!(plan.subtitle_error.is_some());
        assert!(
            search
                .notes()
                .contains(&ServerNote::SubtitlesNotCarried { track: 2 })
        );
        assert!(not_built(&plan, Some(&h264_in_matroska(vec![]))).is_none());
    }

    /// The same subtitles, when the original file is what plays: they're in it, so they stay.
    #[test]
    fn subtitles_in_a_file_played_directly_are_fine() {
        let subtitle = SubtitleTrack {
            index: 2,
            format: SubFormat::Srt,
            language: None,
            default: false,
            forced: false,
            hearing_impaired: false,
        };
        let mut wanted = request(
            caps(vec![Container::Matroska]),
            h264_in_matroska(vec![subtitle]),
            vec![],
        );
        wanted.choice.subtitles = core_decision::SubtitleChoice::Track(2);
        let mut search = PlanSearch::new(wanted);
        let Step::Serve(plan) = search.next() else {
            panic!("no plan")
        };
        assert!(matches!(
            plan.subtitles,
            SubAction::ClientRender { track: 2, .. }
        ));
    }

    /// A start that fails and names a route gets another plan. One that fails the same way again can't
    /// go round for ever.
    #[test]
    fn a_failed_route_is_tried_once() {
        let mut search = PlanSearch::new(request(
            caps(vec![Container::FragmentedMp4Hls]),
            h264_in_matroska(vec![]),
            vec![VideoCodec::Hevc, VideoCodec::H264],
        ));
        let route = FailedRoute::VideoEncode {
            codec: VideoCodec::H264,
        };
        assert!(search.failed(route));
        assert!(!search.failed(route));
    }

    /// The bound itself. Every plan here is turned down with a route nobody had ruled out, as a start that
    /// keeps failing differently would be, and the search still ends.
    #[test]
    fn the_search_is_bounded() {
        let mut search = PlanSearch::new(request(
            caps(vec![Container::Matroska]),
            h264_in_matroska(vec![]),
            vec![],
        ));
        let mut plans = 0;
        let mut track = 0;
        loop {
            match search.next() {
                Step::Serve(_) => {
                    plans += 1;
                    track += 1;
                    assert!(search.failed(FailedRoute::SubtitleRender { track }));
                }
                Step::GaveUp => break,
                Step::Unplayable(_) => panic!("this film can play"),
            }
            assert!(plans <= MOST_PLANS, "it went past its bound");
        }
        assert_eq!(plans, MOST_PLANS);
    }

    #[test]
    fn alternatives_the_server_cant_run_are_left_out() {
        let asked = request(
            caps(vec![Container::Matroska, Container::FragmentedMp4Hls]),
            h264_in_matroska(vec![]),
            vec![VideoCodec::H264],
        );
        let mut plan = decide(&asked);
        // Converting the sound means a plain remux, which is built for H.264. Converting the picture is
        // too.
        let kinds =
            |plan: &PlaybackPlan| -> Vec<_> { plan.alternatives.iter().map(|a| a.kind).collect() };
        assert!(kinds(&plan).contains(&core_decision::AlternativeKind::ConvertAudioOnly));
        assert!(kinds(&plan).contains(&core_decision::AlternativeKind::ConvertOnServer));
        runnable_alternatives(&mut plan, &asked);
        assert!(kinds(&plan).contains(&core_decision::AlternativeKind::ConvertAudioOnly));
        assert!(kinds(&plan).contains(&core_decision::AlternativeKind::ConvertOnServer));

        // The same for AV1, which the remux isn't built for: only the conversion stays.
        let mut av1 = asked.clone();
        av1.caps = av1_device();
        av1.caps.engines[0]
            .containers
            .push(fact(Container::Matroska));
        av1.versions[0].media = av1_in_matroska();
        let mut plan = decide(&av1);
        if kinds(&plan).contains(&core_decision::AlternativeKind::ConvertAudioOnly) {
            runnable_alternatives(&mut plan, &av1);
            assert!(!kinds(&plan).contains(&core_decision::AlternativeKind::ConvertAudioOnly));
        }
    }
}
