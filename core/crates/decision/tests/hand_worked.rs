//! Cases worked out by hand from the plan tables, before the engine existed. Each names the line
//! of engineering/core/02-playback-core.md it comes from. If one of these fails, either the code
//! or the plan is wrong. Don't "fix" one by copying what the code printed.
//!
//! The table in tests/golden/ is the opposite: it records what the code does, so it can only spot
//! changes. This file and tests/negative_controls.rs are what check the logic.

pub mod common;

use common::devices::{device, device_with};
use common::media::*;
use common::{CONTROL, Case, run};
use core_capabilities::{Bitstream, DvProfileCap, Fact, HdrFormat, Provenance, ToneMapSource, Tri};
use core_decision::*;

fn case(
    id: &'static str,
    doc: &'static str,
    media: core_mediainfo::MediaInfo,
    on: &'static str,
) -> Case {
    Case::new(id, doc, media, device(on))
}

#[test]
pub fn the_ladder_section_3_2() {
    run(&case(
        "step1-shield",
        "3.2 step 1",
        mkv(dv_81(), [eac3_51()]),
        "shield",
    )
    .delivery("direct-play")
    .video("copy")
    .audio("passthrough:Eac3")
    .picture(Picture::DolbyVision)
    .has(&[ReasonCode::DirectPlay]));
    run(&case(
        "step2-apple-truehd",
        "3.2 step 2; 7.2",
        mkv(hevc_main10_sdr(), [truehd_71()]),
        "apple-tv-4k",
    )
    .engine("native-pipeline")
    .delivery("direct-play")
    .video("copy")
    .audio("pcm:8")
    .has(&[ReasonCode::AudioLosslessBitstreamUnavailable]));
    run(&case(
        "step3-cast",
        "3.2 step 3",
        mkv(h264_1080(), [aac_51()]),
        "chromecast-gtv",
    )
    .delivery("remux")
    .video("copy")
    .audio("copy")
    .has(&[ReasonCode::ContainerUnsupported])
    .lacks(&[ReasonCode::VideoCodecUnsupported]));
    run(&case(
        "step3-safari",
        "3.2 step 3",
        mkv(h264_1080(), [aac_51()]),
        "safari-iphone",
    )
    .delivery("remux")
    .video("copy")
    .has(&[ReasonCode::ContainerUnsupported]));
    run(&case(
        "step4-apple-p7",
        "3.2 step 4",
        mkv(dv_7(Enhancement::Mel), [aac_51()]),
        "apple-tv-4k",
    )
    .delivery("remux")
    .video("dv-rewrite-8.1")
    .picture(Picture::DolbyVision)
    .has(&[ReasonCode::DvProfile7Converted])
    .lacks(&[ReasonCode::DvFelDropped]));
    run(&case(
        "step5-browser-truehd",
        "3.2 step 5",
        mkv(h264_1080(), [truehd_71()]),
        "chrome-windows",
    )
    .delivery("remux")
    .video("copy")
    .audio("transcode:Aac")
    .has(&[ReasonCode::AudioCodecUnsupported]));
    run(&case(
        "step5-samsung-dts",
        "3.2 step 5",
        mkv(hevc_main10_sdr(), [dts_51()]),
        "samsung-2025",
    )
    .delivery("remux")
    .video("copy")
    .audio("transcode:Eac3")
    .has(&[ReasonCode::AudioCodecUnsupported])
    .lacks(&[ReasonCode::DirectPlay]));
    run(&case(
        "step6-cast-srt",
        "3.2 step 6",
        with_subs(mp4(h264_1080(), [aac_51()]), srt()),
        "chromecast-gtv",
    )
    .choose_first_subtitle()
    .delivery("remux")
    .video("copy")
    .subs("webvtt")
    .has(&[ReasonCode::SubsConvertedWebVtt]));
    run(&case(
        "step6-cast-ass",
        "3.2 step 6",
        with_subs(mp4(h264_1080(), [aac_51()]), ass()),
        "chromecast-gtv",
    )
    .choose_first_subtitle()
    .video("copy")
    .subs("webvtt")
    .has(&[ReasonCode::SubsConvertedWebVtt]));
    run(&case(
        "step7-vc1-browser",
        "3.2 step 7",
        mkv(vc1_1080(), [ac3_51()]),
        "safari-iphone",
    )
    .delivery("transcode")
    .video("transcode")
    .has(&[ReasonCode::VideoCodecUnsupported]));
    run(&case(
        "step7-remote-cap",
        "3.2 step 7; 3.3",
        mkv_at(hevc_main10_sdr(), [eac3_51()], 30_000),
        "shield",
    )
    .remote_cap(8_000)
    .delivery("transcode")
    .video("transcode")
    .has(&[ReasonCode::NetworkRemoteCap]));
    run(&case(
        "step8-forced-pgs-cast",
        "3.2 step 8",
        with_subs(mp4(h264_1080(), [aac_51()]), forced_pgs()),
        "chromecast-gtv",
    )
    .delivery("transcode")
    .video("transcode")
    .subs("burn-in")
    .has(&[ReasonCode::SubsBurnInRequired])
    .offers(AlternativeKind::TurnSubtitlesOff));
}

#[test]
pub fn native_apps_render_their_own_subtitles_d7() {
    for on in ["apple-tv-4k", "shield", "windows-mpv", "android-phone"] {
        for subs in [pgs(), ass(), vobsub()] {
            run(&case(
                "d7",
                "plans/02 5.3; D7",
                with_subs(mkv(h264_1080(), [aac_51()]), subs),
                on,
            )
            .choose_first_subtitle()
            .video("copy")
            .subs("client")
            .lacks(&[
                ReasonCode::SubsBurnInRequired,
                ReasonCode::SubsConvertedWebVtt,
            ]));
        }
    }
}

/// Every cell of the Dolby Vision table. Columns: supports DV, HDR10 and no DV, SDR only.
#[test]
pub fn dolby_vision_table_section_6() {
    const DV: &str = "apple-tv-4k";
    const HDR10: &str = "samsung-2025";
    const SDR: &str = "sdr-android-stick";

    run(&case("p5-dv", "6 P5", mkv(dv_5(), [aac_51()]), DV)
        .video("copy")
        .delivery("direct-play")
        .picture(Picture::DolbyVision));
    run(&case("p5-hdr10", "6 P5", mkv(dv_5(), [aac_51()]), HDR10)
        .video("tone-map-Hdr10")
        .delivery("transcode")
        .picture(Picture::Hdr10)
        .has(&[ReasonCode::DvP5Tonemapped]));
    run(&case("p5-sdr", "6 P5", mkv(dv_5(), [aac_51()]), SDR)
        .video("tone-map-Sdr")
        .delivery("transcode")
        .picture(Picture::Sdr)
        .has(&[ReasonCode::DvP5Tonemapped]));

    run(&case(
        "p7mel-dv",
        "6 P7 MEL",
        mkv(dv_7(Enhancement::Mel), [aac_51()]),
        DV,
    )
    .video("dv-rewrite-8.1")
    .delivery("remux")
    .picture(Picture::DolbyVision)
    .has(&[ReasonCode::DvProfile7Converted])
    .lacks(&[ReasonCode::DvFelDropped]));
    run(&case(
        "p7mel-hdr10",
        "6 P7 MEL",
        mkv(dv_7(Enhancement::Mel), [aac_51()]),
        HDR10,
    )
    .video("copy")
    .picture(Picture::Hdr10)
    .lacks(&[ReasonCode::DvProfile7Converted]));
    run(&case(
        "p7mel-sdr",
        "6 P7 MEL",
        mkv(dv_7(Enhancement::Mel), [aac_51()]),
        SDR,
    )
    .video("tone-map-Sdr")
    .picture(Picture::Sdr));

    run(&case(
        "p7fel-dv",
        "6 P7 FEL",
        mkv(dv_7(Enhancement::Fel), [aac_51()]),
        DV,
    )
    .video("dv-rewrite-8.1")
    .picture(Picture::DolbyVision)
    .has(&[ReasonCode::DvProfile7Converted, ReasonCode::DvFelDropped]));
    run(&case(
        "p7fel-hdr10",
        "6 P7 FEL",
        mkv(dv_7(Enhancement::Fel), [aac_51()]),
        HDR10,
    )
    .video("copy")
    .picture(Picture::Hdr10));
    run(&case(
        "p7fel-sdr",
        "6 P7 FEL",
        mkv(dv_7(Enhancement::Fel), [aac_51()]),
        SDR,
    )
    .video("tone-map-Sdr")
    .picture(Picture::Sdr));

    run(&case("p81-dv", "6 P8.1", mkv(dv_81(), [aac_51()]), DV)
        .video("copy")
        .delivery("direct-play")
        .picture(Picture::DolbyVision));
    run(
        &case("p81-hdr10", "6 P8.1", mkv(dv_81(), [aac_51()]), HDR10)
            .video("copy")
            .delivery("direct-play")
            .picture(Picture::Hdr10)
            .has(&[ReasonCode::DvNotSupportedBaseLayer]),
    );
    run(&case("p81-sdr", "6 P8.1", mkv(dv_81(), [aac_51()]), SDR)
        .video("tone-map-Sdr")
        .picture(Picture::Sdr));

    run(&case("p84-dv", "6 P8.4", mkv(dv_84(), [aac_51()]), DV)
        .video("copy")
        .picture(Picture::DolbyVision));
    run(
        &case("p84-hdr10", "6 P8.4", mkv(dv_84(), [aac_51()]), HDR10)
            .video("copy")
            .picture(Picture::Hlg),
    );
    run(&case(
        "p84-sdr",
        "6 P8.4: HLG is SDR-compatible",
        mkv(dv_84(), [aac_51()]),
        SDR,
    )
    .video("copy")
    .picture(Picture::HlgAsSdr));

    // P10: no real device in the table claims it yet, so the first column uses a changed device.
    let p10 = device_with("shield-av1-p10", |caps| {
        let media3 = &mut caps.engines[0];
        media3.video.push(common::devices::video_fact(
            VideoCodec::Av1,
            10,
            3840,
            2160,
            60,
        ));
        media3
            .dv_profiles
            .push(Fact::new(DvProfileCap::P10, Tri::Yes, Provenance::Probe));
    });
    run(&Case::new("p10-dv", "6 P10", mkv(dv_10(), [aac_51()]), p10)
        .video("copy")
        .picture(Picture::DolbyVision));
    run(&case("p10-hdr10", "6 P10", mkv(dv_10(), [aac_51()]), HDR10)
        .video("copy")
        .picture(Picture::Hdr10));
}

/// CORE-041: each Dolby Vision profile belongs to one codec, and profile 10 is AV1. A profile 10
/// record on an HEVC stream is broken, so even a device that claims profile 10 gets the HDR10 base
/// layer, never a Dolby Vision promise the stream can't keep.
#[test]
pub fn a_dolby_vision_profile_on_the_wrong_codec_plays_the_base_layer() {
    let p10 = device_with("shield-p10", |caps| {
        caps.engines[0]
            .dv_profiles
            .push(Fact::new(DvProfileCap::P10, Tri::Yes, Provenance::Probe));
    });
    let mut broken = dv_10();
    broken.codec = VideoCodec::Hevc;
    broken.profile = Some("Main 10".to_owned());
    run(
        &Case::new("p10-on-hevc", "6 P10", mkv(broken, [aac_51()]), p10)
            .video("copy")
            .picture(Picture::Hdr10)
            .has(&[ReasonCode::DvNotSupportedBaseLayer]),
    );
}

/// core/02 section 6: decoding to pixels loses Dolby Vision, so the decoder's word isn't enough.
#[test]
pub fn an_engine_that_cannot_signal_dv_doesnt_promise_it() {
    let pixels = device_with("shield-decodes-to-pixels", |caps| {
        caps.engines.truncate(1);
        caps.engines[0].can_signal_dv = Fact::new(false, Tri::No, Provenance::Probe);
    });
    run(
        &Case::new("no-signal", "6 rules", mkv(dv_81(), [aac_51()]), pixels)
            .video("copy")
            .picture(Picture::Hdr10)
            .has(&[ReasonCode::DvNotSupportedBaseLayer]),
    );
}

/// Plan 02: "server's metadata-rewrite to 8.1 when the device supports 8.1 but not 7" (CORE-044).
#[test]
pub fn profile_7_rewrite_depends_on_what_the_device_claims() {
    // Claims 7 as well: nothing to rewrite.
    let claims_7 = device_with("shield-claims-p7", |caps| {
        caps.engines[0]
            .dv_profiles
            .push(Fact::new(DvProfileCap::P7, Tri::Yes, Provenance::Probe));
    });
    run(&Case::new(
        "p7-native",
        "plans/02 5.3",
        mkv(dv_7(Enhancement::Fel), [aac_51()]),
        claims_7,
    )
    .video("copy")
    .delivery("direct-play")
    .lacks(&[ReasonCode::DvProfile7Converted]));

    // Supports neither: nothing to gain from a rewrite.
    let no_81 = device_with("shield-no-81", |caps| {
        caps.engines[0]
            .dv_profiles
            .retain(|f| f.value != DvProfileCap::P8_1);
    });
    run(&Case::new(
        "p7-no-81",
        "plans/02 5.3",
        mkv(dv_7(Enhancement::Mel), [aac_51()]),
        no_81,
    )
    .video("copy")
    .picture(Picture::Hdr10)
    .lacks(&[ReasonCode::DvProfile7Converted]));

    // Server can't rewrite (SRV-249 isn't built): the fallback named in ADR SRV-005 section 7.
    run(&case(
        "p7-no-rewriter",
        "SRV-005 7",
        mkv(dv_7(Enhancement::Mel), [aac_51()]),
        "apple-tv-4k",
    )
    .no_rewrite()
    .video("copy")
    .picture(Picture::Hdr10)
    .has(&[ReasonCode::DvNotSupportedBaseLayer]));

    // ffprobe can't tell FEL from MEL, so we say we don't know, and never claim either.
    run(&case(
        "p7-unknown-el",
        "E7",
        mkv(dv_7(Enhancement::Unknown), [aac_51()]),
        "apple-tv-4k",
    )
    .video("dv-rewrite-8.1")
    .has(&[ReasonCode::DvEnhancementLayerUnknown])
    .lacks(&[ReasonCode::DvFelDropped]));
}

#[test]
pub fn hdr_without_dolby_vision_section_3_3() {
    run(&case(
        "hdr10-on-sdr",
        "3.3 DISPLAY.HDR_NOT_ACCEPTED",
        mkv(hdr10_4k(), [aac_51()]),
        "sdr-android-stick",
    )
    .video("tone-map-Sdr")
    .delivery("transcode")
    .has(&[ReasonCode::DisplayHdrNotAccepted]));
    run(&case(
        "hdr10plus-on-lg",
        "3.3 HDR10PLUS.STATIC_FALLBACK",
        mkv(hdr10plus_4k(), [aac_51()]),
        "lg-c-2023",
    )
    .video("copy")
    .delivery("direct-play")
    .picture(Picture::Hdr10)
    .has(&[ReasonCode::Hdr10PlusStaticFallback]));
    run(&case(
        "hdr10plus-on-samsung",
        "6.3 smart-tv table",
        mkv(hdr10plus_4k(), [aac_51()]),
        "samsung-2025",
    )
    .video("copy")
    .picture(Picture::Hdr10Plus)
    .lacks(&[ReasonCode::Hdr10PlusStaticFallback]));
    // The screen decides, not the decoder: core/02 section 1, E4.
    let hdr_off = device_with("shield-hdr-off", |caps| {
        caps.display.hdr_accepted.clear();
    });
    run(&Case::new(
        "hdr-screen-off",
        "1; 2.2 rule 4",
        mkv(hdr10_4k(), [eac3_51()]),
        hdr_off,
    )
    .video("tone-map-Sdr")
    .has(&[ReasonCode::DisplayHdrNotAccepted]));
    // Desktop mpv maps HDR to SDR itself. The server need not.
    run(&case(
        "mpv-tonemaps",
        "5.2 Desktop; 6 Windows",
        mkv(hdr10_4k(), [aac_51()]),
        "windows-mpv",
    )
    .delivery("direct-play")
    .video("client-tone-map-Sdr")
    .has(&[ReasonCode::DisplayHdrNotAccepted]));
    run(&case(
        "dv-p81-on-windows",
        "6: no general DV output",
        mkv(dv_81(), [aac_51()]),
        "windows-mpv",
    )
    .delivery("direct-play")
    .lacks(&[ReasonCode::DvP5Tonemapped])
    .not_picture(Picture::DolbyVision));
}

#[test]
pub fn apple_audio_routes_section_7_2() {
    run(&case(
        "joc-mp4",
        "7.2 row 1",
        mp4(h264_1080(), [eac3_joc()]),
        "apple-tv-4k",
    )
    .engine("avplayer")
    .delivery("direct-play")
    .atmos(true)
    .has(&[ReasonCode::AudioAtmosViaMat]));
    run(&case(
        "joc-mkv",
        "7.2; 5.2 Apple",
        mkv(h264_1080(), [eac3_joc()]),
        "apple-tv-4k",
    )
    .engine("inproc-remux")
    .atmos(true)
    .has(&[ReasonCode::AudioAtmosViaMat]));
    run(&case(
        "thd-atmos",
        "7.2 option A",
        mkv(h264_1080(), [truehd_atmos()]),
        "apple-tv-4k",
    )
    .audio("pcm:8")
    .atmos(false)
    .has(&[
        ReasonCode::AudioLosslessBitstreamUnavailable,
        ReasonCode::AudioAtmosLost,
    ]));
    run(&case(
        "dts-ma",
        "7.2",
        mkv(h264_1080(), [dtshd_ma()]),
        "apple-tv-4k",
    )
    .audio("pcm:8")
    .has(&[ReasonCode::AudioLosslessBitstreamUnavailable]));
    run(&case(
        "dtsx",
        "7.2: objects lost",
        mkv(h264_1080(), [dtsx()]),
        "apple-tv-4k",
    )
    .audio("pcm:8")
    .has(&[
        ReasonCode::AudioLosslessBitstreamUnavailable,
        ReasonCode::AudioObjectsLost,
    ]));
    run(&case(
        "plain-ac3",
        "7.2 last row",
        mp4(h264_1080(), [ac3_51()]),
        "apple-tv-4k",
    )
    .delivery("direct-play")
    .audio("copy")
    .has(&[ReasonCode::DirectPlay]));
}

#[test]
pub fn audio_order_section_7_1_and_other_surfaces_7_3() {
    run(&case(
        "shield-truehd",
        "7.1 step 1",
        mkv(h264_1080(), [truehd_atmos()]),
        "shield",
    )
    .audio("passthrough:TrueHd")
    .atmos(true)
    .delivery("direct-play"));
    run(&case(
        "windows-truehd",
        "7.3 Windows",
        mkv(h264_1080(), [truehd_atmos()]),
        "windows-mpv",
    )
    .audio("passthrough:TrueHd")
    .atmos(true));
    run(&case(
        "browser-eac3",
        "7.3 browsers",
        mp4(h264_1080(), [eac3_51()]),
        "chrome-windows",
    )
    .audio("transcode:Aac")
    .video("copy"));
    run(&case(
        "vega-truehd",
        "7.3 Vega",
        mkv(h264_1080(), [truehd_71()]),
        "vega-fire-tv",
    )
    .audio("transcode:Eac3")
    .video("copy"));
    // Step 4 of the order: a track already in the file beats converting.
    run(&case(
        "second-track",
        "7.1 step 4",
        mkv(h264_1080(), [truehd_71(), eac3_51()]),
        "samsung-2025",
    )
    .delivery("direct-play")
    .audio("copy")
    .has(&[ReasonCode::AudioAlternateTrack])
    .lacks(&[ReasonCode::AudioCodecUnsupported]));
    // Someone who picked that track gets that track.
    run(&case(
        "picked-track",
        "user choice, 3.1",
        mkv(h264_1080(), [truehd_71(), eac3_51()]),
        "samsung-2025",
    )
    .choose_audio(1)
    .audio("transcode:Eac3")
    .delivery("remux")
    .video("copy"));
}

/// Rule 1: "Unknown is not Yes." No for passthrough. Try, with a fallback, for decode.
#[test]
pub fn unknown_facts_section_2_2_rule_1() {
    run(&case(
        "unknown-passthrough",
        "2.2 rule 1; 3.3",
        mkv(h264_1080(), [eac3_51()]),
        "lg-c-2023",
    )
    .audio("copy")
    .has(&[ReasonCode::AudioPassthroughUnknown, ReasonCode::CapsAssumed])
    .delivery("direct-play"));
    // Only one engine, or the plan rightly picks mpv, which has no doubt about HEVC.
    let unknown_hevc = device_with("shield-unknown-hevc", |caps| {
        caps.engines.truncate(1);
        for v in &mut caps.engines[0].video {
            if v.codec == VideoCodec::Hevc {
                v.state = Tri::Unknown;
            }
        }
    });
    run(&Case::new(
        "unknown-decode",
        "2.2 rule 1",
        mkv(hevc_main10_sdr(), [eac3_51()]),
        unknown_hevc,
    )
    .video("copy")
    .delivery("direct-play")
    .has(&[ReasonCode::CapsAssumed]));
}

/// CORE-042's acceptance, by hand, on one device and problem at a time.
#[test]
pub fn never_transcodes_video_when_only_audio_or_container_is_the_issue() {
    run(&case(
        "audio-only",
        "CORE-042",
        mkv(h264_1080(), [truehd_71()]),
        "lg-c-2023",
    )
    .video("copy"));
    run(&case(
        "container-only",
        "CORE-042",
        mkv(hevc_main10_sdr(), [aac_51()]),
        "chromecast-gtv",
    )
    .video("copy"));
    run(&case(
        "both",
        "CORE-042",
        mkv(hevc_main10_sdr(), [dts_51()]),
        "chromecast-gtv",
    )
    .delivery("remux")
    .video("copy")
    .audio("transcode:Eac3"));
    run(&case(
        "both-browser",
        "CORE-042",
        mkv(h264_1080(), [truehd_atmos()]),
        "chrome-windows",
    )
    .delivery("remux")
    .video("copy"));
}

/// CORE-045, section 3.3: policy changes the plan as specified.
#[test]
pub fn owner_and_user_policy() {
    // The cap applies away from home, and not at home.
    run(&case(
        "cap-at-home",
        "3.3 NETWORK.REMOTE_CAP",
        mkv_at(hevc_main10_sdr(), [eac3_51()], 30_000),
        "shield",
    )
    .remote_cap(8_000)
    .on_lan()
    .delivery("direct-play")
    .video("copy"));
    run(&case(
        "under-cap",
        "3.3",
        mkv_at(hevc_main10_sdr(), [eac3_51()], 6_000),
        "shield",
    )
    .remote_cap(8_000)
    .delivery("direct-play"));
    // A guest limit lowers the picture.
    run(&case(
        "guest-1080",
        "3.3 POLICY.GUEST_LIMIT",
        mkv(hevc_4k_sdr(), [eac3_51()]),
        "shield",
    )
    .guest_height(1080)
    .video("transcode")
    .max_height(1080)
    .has(&[ReasonCode::PolicyGuestLimit]));
    run(
        &case("guest-fits", "3.3", mkv(h264_1080(), [eac3_51()]), "shield")
            .guest_height(1080)
            .video("copy")
            .lacks(&[ReasonCode::PolicyGuestLimit]),
    );
    // A slow connection: 1.1 times the bitrate is core/02 section 9.2's test.
    run(&case(
        "slow-network",
        "3.3 NETWORK.THROUGHPUT_LOW",
        mkv_at(hevc_main10_sdr(), [eac3_51()], 20_000),
        "shield",
    )
    .measured(10_000)
    .video("transcode")
    .has(&[ReasonCode::NetworkThroughputLow]));
    run(&case(
        "just-fast-enough",
        "9.2",
        mkv_at(hevc_main10_sdr(), [eac3_51()], 20_000),
        "shield",
    )
    .measured(22_000)
    .video("copy"));
}

#[test]
pub fn alternatives_section_3_1() {
    // The plan's own examples: "Play the 1080p version", "Convert audio only".
    let lower = Version {
        id: "1080p".to_owned(),
        media: mkv(h264_1080(), [aac_51()]),
    };
    run(&case(
        "other-version",
        "3.1",
        mkv_at(hevc_4k_sdr(), [aac_51()], 60_000),
        "chrome-windows",
    )
    .remote_cap(20_000)
    .also_version(lower)
    .offers(AlternativeKind::OtherVersion));
    run(&case(
        "convert-audio",
        "3.1",
        mkv(h264_1080(), [truehd_71()]),
        "apple-tv-4k",
    )
    .audio("pcm:8")
    .offers(AlternativeKind::ConvertAudioOnly));
    run(&case(
        "try-other-engine",
        "5.3",
        mkv(h264_1080(), [aac_51()]),
        "apple-tv-4k",
    )
    .offers(AlternativeKind::OtherEngine));
    run(&case(
        "p7-base-layer",
        "6",
        mkv(dv_7(Enhancement::Mel), [aac_51()]),
        "apple-tv-4k",
    )
    .offers(AlternativeKind::PlayBaseLayer));
}

#[test]
pub fn offline_downloads_section_3_4() {
    // A download that plays as it is plays offline.
    run(&case(
        "offline-direct",
        "3.4",
        mkv(hevc_main10_sdr(), [eac3_51()]),
        "shield",
    )
    .offline()
    .status(PlanStatus::Ready)
    .delivery("direct-play"));
    // One that needs the server can't, and says why.
    run(&case(
        "offline-vc1",
        "3.4",
        mkv(vc1_1080(), [ac3_51()]),
        "safari-iphone",
    )
    .offline()
    .status(PlanStatus::Unplayable)
    .has(&[ReasonCode::ServerUnavailable]));
}

#[test]
pub fn engine_fallback_section_5_3() {
    let plain = case("before", "5.3", mkv(h264_1080(), [aac_51()]), "shield").engine("media3");
    run(&plain);
    run(&case(
        "after-failure",
        "5.3",
        mkv(h264_1080(), [aac_51()]),
        "shield",
    )
    .exclude_engine("media3")
    .engine("mpv")
    .has(&[ReasonCode::EngineFallback]));
}

#[test]
pub fn receivers_section_2_4() {
    // A Cast probe claiming MKV changes nothing: the limits are fixed.
    let lying = device_with("chromecast-gtv", |caps| {
        caps.engines[0].containers.push(Fact::new(
            core_mediainfo::Container::Matroska,
            Tri::Yes,
            Provenance::Probe,
        ));
        caps.display.hdr_accepted.push(Fact::new(
            HdrFormat::DolbyVision,
            Tri::Yes,
            Provenance::Probe,
        ));
    });
    run(&Case::new("cast-lie", "2.4", mkv(h264_1080(), [aac_51()]), lying).delivery("remux"));
    run(&case(
        "airplay",
        "2.4",
        mp4(h264_1080(), [aac_51()]),
        "airplay-apple-tv",
    )
    .delivery("remux")
    .video("copy"));
    run(&case(
        "airplay-pgs",
        "2.4: text is WebVTT or burned in",
        with_subs(mp4(h264_1080(), [aac_51()]), pgs()),
        "airplay-apple-tv",
    )
    .choose_first_subtitle()
    .subs("burn-in")
    .video("transcode"));
}

#[test]
pub fn display_requests_section_4() {
    // Exact, then an integer multiple, then leave it with a reason.
    let plan = case(
        "exact",
        "4",
        mkv(at_rate(hevc_main10_sdr(), 24000, 1001), [eac3_51()]),
        "shield",
    )
    .plan();
    assert_eq!(
        plan.display_request.unwrap().refresh,
        core_mediainfo::Rational::new(24000, 1001)
    );
    let multiple = device_with("shield-no-24", |caps| {
        caps.display
            .modes
            .retain(|m| m.refresh != core_mediainfo::Rational::new(24000, 1001));
    });
    let plan = Case::new(
        "multiple",
        "4",
        mkv(at_rate(hevc_main10_sdr(), 24000, 1001), [eac3_51()]),
        multiple,
    )
    .plan();
    assert_eq!(
        plan.display_request.unwrap().refresh,
        core_mediainfo::Rational::new(120000, 1001)
    );
    let none = device_with("shield-no-match", |caps| {
        caps.display
            .modes
            .retain(|m| m.refresh == core_mediainfo::Rational::new(60, 1));
    });
    run(&Case::new(
        "no-mode",
        "4",
        mkv(at_rate(hevc_main10_sdr(), 24000, 1001), [eac3_51()]),
        none,
    )
    .has(&[ReasonCode::RateMismatchDisplayFixed]));
    // The panel follows content by itself: nothing to ask for, and nothing to apologise for.
    let plan = case(
        "tv-follows",
        "4",
        mkv(at_rate(hevc_main10_sdr(), 24000, 1001), [eac3_51()]),
        "samsung-2025",
    )
    .plan();
    assert_eq!(plan.display_request, None);
    assert!(
        !plan
            .reasons
            .iter()
            .any(|r| r.code == ReasonCode::RateMismatchDisplayFixed)
    );
}

/// Sean: "Atmos and Vision should be able to work in the same file so long as the device supports
/// it." Worked out by hand, before the engine changed, from these facts: research/surfaces/
/// google-amazon.md 3.3 and 6.3, apple.md 3.3, smart-tv.md A.4. The order: the source's Atmos track
/// as it is, then another Atmos track in the file, and only then keep Dolby Vision and convert.
#[test]
pub fn dolby_vision_and_atmos_together_shield() {
    const DV: &str = "6; shield";
    let on = "shield";
    // Nothing needs the server: the file plays as it is.
    run(&case("sh-81-thd", DV, mkv(dv_81(), [truehd_atmos()]), on)
        .engine("media3")
        .delivery("direct-play")
        .video("copy")
        .audio("passthrough:TrueHd")
        .picture(Picture::DolbyVision)
        .atmos(true));
    // Profile 7 needs the server. Matroska carries the TrueHD that fMP4 can't.
    run(&case(
        "sh-p7-thd",
        DV,
        mkv(dv_7(Enhancement::Mel), [truehd_atmos()]),
        on,
    )
    .engine("media3")
    .delivery("remux-mkv")
    .video("dv-rewrite-8.1")
    .audio("passthrough:TrueHd")
    .picture(Picture::DolbyVision)
    .atmos(true)
    .has(&[ReasonCode::DvProfile7Converted, ReasonCode::CapsAssumed])
    .lacks(&[
        ReasonCode::AudioAtmosLost,
        ReasonCode::AudioCodecUnsupported,
    ]));
    run(&case(
        "sh-p7fel-thd",
        DV,
        mkv(dv_7(Enhancement::Fel), [truehd_atmos()]),
        on,
    )
    .delivery("remux-mkv")
    .video("dv-rewrite-8.1")
    .audio("passthrough:TrueHd")
    .atmos(true)
    .has(&[ReasonCode::DvFelDropped])
    .lacks(&[ReasonCode::AudioAtmosLost]));
    // Both Atmos tracks work: the source's own comes first, so TrueHD still wins.
    run(&case(
        "sh-p7-thd-joc",
        DV,
        mkv(dv_7(Enhancement::Mel), [truehd_atmos(), eac3_joc()]),
        on,
    )
    .delivery("remux-mkv")
    .audio("passthrough:TrueHd")
    .picture(Picture::DolbyVision)
    .atmos(true)
    .lacks(&[ReasonCode::AudioAlternateTrack, ReasonCode::AudioAtmosLost]));
    // The file's first track is plain, and the Atmos track next to it works.
    run(&case(
        "sh-81-ac3-thd",
        DV,
        mkv(dv_81(), [ac3_51(), truehd_atmos()]),
        on,
    )
    .delivery("direct-play")
    .audio("passthrough:TrueHd")
    .atmos(true)
    .has(&[ReasonCode::AudioAlternateTrack]));
    // E-AC-3 JOC fits fMP4, the better-known route, so no Matroska and nothing assumed for it.
    run(&case(
        "sh-p7-joc",
        DV,
        mkv(dv_7(Enhancement::Mel), [eac3_joc()]),
        on,
    )
    .delivery("remux")
    .video("dv-rewrite-8.1")
    .audio("passthrough:Eac3Joc")
    .picture(Picture::DolbyVision)
    .atmos(true)
    .lacks(&[ReasonCode::AudioAtmosLost, ReasonCode::CapsAssumed]));
}

/// Apple TV can't send TrueHD to a receiver, and FFmpeg's E-AC-3 encoder writes no Atmos objects,
/// so TrueHD-only Atmos really is lost there (7.2, DR-04). E-AC-3 JOC is not.
#[test]
pub fn dolby_vision_and_atmos_together_apple_tv() {
    const DV: &str = "7.2; apple.md 3.3";
    let on = "apple-tv-4k";
    // The Apple rule, unchanged.
    run(&case("at-81-thd", DV, mkv(dv_81(), [truehd_atmos()]), on)
        .engine("native-pipeline")
        .delivery("direct-play")
        .audio("pcm:8")
        .picture(Picture::DolbyVision)
        .atmos(false)
        .has(&[ReasonCode::AudioAtmosLost]));
    run(&case("at-81-joc-mp4", DV, mp4(dv_81(), [eac3_joc()]), on)
        .engine("avplayer")
        .delivery("direct-play")
        .audio("copy")
        .picture(Picture::DolbyVision)
        .atmos(true)
        .has(&[ReasonCode::AudioAtmosViaMat]));
    run(&case("at-81-joc-mkv", DV, mkv(dv_81(), [eac3_joc()]), on)
        .engine("inproc-remux")
        .delivery("direct-play")
        .picture(Picture::DolbyVision)
        .atmos(true)
        .has(&[ReasonCode::AudioAtmosViaMat]));
    run(&case(
        "at-81-thd-joc",
        DV,
        mkv(dv_81(), [truehd_atmos(), eac3_joc()]),
        on,
    )
    .engine("inproc-remux")
    .audio("copy")
    .picture(Picture::DolbyVision)
    .atmos(true)
    .has(&[ReasonCode::AudioAlternateTrack])
    .lacks(&[ReasonCode::AudioAtmosLost]));
    // Dolby Vision and E-AC-3 JOC share fMP4, which Apple's own stack reads.
    run(&case(
        "at-p7-joc",
        DV,
        mkv(dv_7(Enhancement::Mel), [eac3_joc()]),
        on,
    )
    .engine("avplayer")
    .delivery("remux")
    .video("dv-rewrite-8.1")
    .audio("copy")
    .picture(Picture::DolbyVision)
    .atmos(true)
    .has(&[ReasonCode::AudioAtmosViaMat]));
    run(&case(
        "at-p7-thd-joc",
        DV,
        mkv(dv_7(Enhancement::Mel), [truehd_atmos(), eac3_joc()]),
        on,
    )
    .engine("avplayer")
    .delivery("remux")
    .audio("copy")
    .picture(Picture::DolbyVision)
    .atmos(true)
    .lacks(&[ReasonCode::AudioAtmosLost]));
    // Profile 7 with TrueHD alone: keep Dolby Vision, convert. No route keeps both here.
    run(&case(
        "at-p7-thd",
        DV,
        mkv(dv_7(Enhancement::Mel), [truehd_atmos()]),
        on,
    )
    .engine("avplayer")
    .delivery("remux")
    .video("dv-rewrite-8.1")
    .audio("transcode:Eac3")
    .picture(Picture::DolbyVision)
    .atmos(false)
    .has(&[ReasonCode::AudioAtmosLost]));
}

/// google-amazon.md 6.3: "Atmos usually arrives as E-AC-3 JOC (verify in AND-001)". TrueHD
/// passthrough is Unknown, and rule 1 of section 2.2 says an Unknown never becomes a bitstream.
#[test]
pub fn dolby_vision_and_atmos_together_fire_tv() {
    const DV: &str = "2.2 rule 1; google-amazon.md 6.3";
    let on = "fire-tv-4k-max";
    run(&case("ft-81-joc", DV, mkv(dv_81(), [eac3_joc()]), on)
        .engine("media3")
        .delivery("direct-play")
        .audio("passthrough:Eac3Joc")
        .picture(Picture::DolbyVision)
        .atmos(true));
    run(&case(
        "ft-81-thd-joc",
        DV,
        mkv(dv_81(), [truehd_atmos(), eac3_joc()]),
        on,
    )
    .engine("media3")
    .delivery("direct-play")
    .audio("passthrough:Eac3Joc")
    .picture(Picture::DolbyVision)
    .atmos(true)
    .has(&[ReasonCode::AudioAlternateTrack])
    .lacks(&[ReasonCode::AudioAtmosLost]));
    run(&case(
        "ft-p7-thd-joc",
        DV,
        mkv(dv_7(Enhancement::Mel), [truehd_atmos(), eac3_joc()]),
        on,
    )
    .delivery("remux")
    .video("dv-rewrite-8.1")
    .audio("passthrough:Eac3Joc")
    .picture(Picture::DolbyVision)
    .atmos(true));
    // TrueHD alone: the receiver isn't known to take it, so keep Dolby Vision and convert.
    run(&case("ft-81-thd", DV, mkv(dv_81(), [truehd_atmos()]), on)
        .engine("media3")
        .delivery("remux")
        .video("copy")
        .audio("transcode:Eac3")
        .picture(Picture::DolbyVision)
        .atmos(false)
        .has(&[
            ReasonCode::AudioPassthroughUnknown,
            ReasonCode::AudioAtmosLost,
        ]));
    // Once a real probe says yes, the same device keeps both.
    let probed = device_with("fire-tv-4k-max-truehd-yes", |caps| {
        caps.audio_out
            .passthrough
            .retain(|f| f.value != Bitstream::TrueHd);
        caps.audio_out
            .passthrough
            .push(Fact::new(Bitstream::TrueHd, Tri::Yes, Provenance::Probe));
    });
    run(&Case::new(
        "ft-p7-thd-probed",
        DV,
        mkv(dv_7(Enhancement::Mel), [truehd_atmos()]),
        probed.clone(),
    )
    .delivery("remux-mkv")
    .audio("passthrough:TrueHd")
    .picture(Picture::DolbyVision)
    .atmos(true));
    run(&Case::new(
        "ft-81-thd-probed",
        DV,
        mkv(dv_81(), [truehd_atmos()]),
        probed,
    )
    .delivery("direct-play")
    .audio("passthrough:TrueHd")
    .atmos(true));
}

/// smart-tv.md A.4: no app controls passthrough on TV web, so the TV's own setting decides, and no
/// API tells us. We send the Atmos track untouched and don't promise it reaches the speakers. That
/// is "not known", which is different from "lost", so AUDIO.ATMOS_LOST would be false there.
#[test]
pub fn dolby_vision_and_atmos_together_lg() {
    const DV: &str = "2.2 rule 4; smart-tv.md A.4";
    let on = "lg-c-2023";
    run(&case("lg-81-joc", DV, mkv(dv_81(), [eac3_joc()]), on)
        .delivery("direct-play")
        .video("copy")
        .audio("copy")
        .picture(Picture::DolbyVision)
        .atmos(false)
        .has(&[ReasonCode::AudioPassthroughUnknown])
        .lacks(&[ReasonCode::AudioAtmosLost]));
    run(&case(
        "lg-p7-joc",
        DV,
        mkv(dv_7(Enhancement::Mel), [eac3_joc()]),
        on,
    )
    .delivery("remux")
    .video("dv-rewrite-8.1")
    .audio("copy")
    .picture(Picture::DolbyVision)
    .lacks(&[ReasonCode::AudioAtmosLost]));
    run(&case(
        "lg-81-thd-joc",
        DV,
        mkv(dv_81(), [truehd_atmos(), eac3_joc()]),
        on,
    )
    .delivery("direct-play")
    .audio("copy")
    .picture(Picture::DolbyVision)
    .has(&[ReasonCode::AudioAlternateTrack])
    .lacks(&[
        ReasonCode::AudioAtmosLost,
        ReasonCode::AudioCodecUnsupported,
    ]));
    // Without an E-AC-3 JOC track: LG has no TrueHD at all, so this is the one real loss.
    run(&case("lg-81-thd", DV, mkv(dv_81(), [truehd_atmos()]), on)
        .delivery("remux")
        .video("copy")
        .audio("transcode:Eac3")
        .picture(Picture::DolbyVision)
        .atmos(false)
        .has(&[ReasonCode::AudioAtmosLost]));
    // A model table or a user override that vouches for JOC: both, by name.
    let vouched = device_with("lg-c-2023-joc-yes", |caps| {
        caps.audio_out
            .passthrough
            .retain(|f| f.value != Bitstream::Eac3Joc);
        caps.audio_out.passthrough.push(Fact::new(
            Bitstream::Eac3Joc,
            Tri::Yes,
            Provenance::UserOverride,
        ));
    });
    run(
        &Case::new("lg-81-joc-vouched", DV, mkv(dv_81(), [eac3_joc()]), vouched)
            .audio("passthrough:Eac3Joc")
            .picture(Picture::DolbyVision)
            .atmos(true),
    );
}

/// Sean: "Transcoding should be a settings control and should be transparent to the user. The only
/// time anything should be presented to the user is if a stream fails to transcode."
#[test]
pub fn transcoding_is_a_silent_setting() {
    const WORDS: &str = "Sean, 2026-11-04";
    // Allowed is the default, and transcoding just happens.
    run(&case(
        "silent-vc1",
        WORDS,
        mkv(vc1_1080(), [ac3_51()]),
        "safari-iphone",
    )
    .status(PlanStatus::Ready)
    .video("transcode")
    .delivery("transcode")
    .has(&[ReasonCode::VideoCodecUnsupported])
    .presents(&[]));
    // Whatever gets lost along the way stays in the plan for Stats, and shows nothing.
    run(&case(
        "silent-atmos",
        WORDS,
        mkv(dv_7(Enhancement::Fel), [truehd_atmos()]),
        "apple-tv-4k",
    )
    .has(&[
        ReasonCode::AudioAtmosLost,
        ReasonCode::DvFelDropped,
        ReasonCode::AudioCodecUnsupported,
    ])
    .presents(&[]));
    run(&case(
        "silent-dtsx",
        WORDS,
        mkv(h264_1080(), [dtsx()]),
        "apple-tv-4k",
    )
    .has(&[ReasonCode::AudioObjectsLost])
    .presents(&[]));
    run(&case(
        "silent-cap",
        WORDS,
        mkv_at(hevc_main10_sdr(), [eac3_51()], 30_000),
        "shield",
    )
    .remote_cap(8_000)
    .has(&[ReasonCode::NetworkRemoteCap])
    .presents(&[]));
    // Off changes nothing where nothing would re-encode.
    run(&case(
        "off-no-need",
        WORDS,
        mkv(hevc_main10_sdr(), [eac3_51()]),
        "shield",
    )
    .transcoding_off()
    .status(PlanStatus::Ready)
    .presents(&[]));
    // Working call, kept from CORE-045: audio conversion and repackaging aren't transcoding.
    run(&case(
        "off-audio",
        WORDS,
        mkv(h264_1080(), [dts_51()]),
        "samsung-2025",
    )
    .transcoding_off()
    .status(PlanStatus::Ready)
    .video("copy")
    .audio("transcode:Eac3")
    .presents(&[]));
    // Off, and only a re-encode would work: a stop with its own plain reason, and the why for
    // support.
    run(&case(
        "off-vc1",
        WORDS,
        mkv(vc1_1080(), [ac3_51()]),
        "safari-iphone",
    )
    .transcoding_off()
    .status(PlanStatus::Unplayable)
    .delivery("none")
    .has(&[ReasonCode::VideoCodecUnsupported])
    .presents(&[ReasonCode::PolicyTranscodeOff]));
    run(&case(
        "off-cap",
        WORDS,
        mkv_at(hevc_main10_sdr(), [eac3_51()], 30_000),
        "shield",
    )
    .transcoding_off()
    .remote_cap(8_000)
    .status(PlanStatus::Unplayable)
    .has(&[ReasonCode::NetworkRemoteCap])
    .presents(&[ReasonCode::PolicyTranscodeOff]));
    // Off, and the owner's limits still hold: a guest's limit doesn't melt because of it.
    run(&case(
        "off-guest",
        WORDS,
        mkv(hevc_4k_sdr(), [eac3_51()]),
        "shield",
    )
    .transcoding_off()
    .guest_height(1080)
    .status(PlanStatus::Unplayable)
    .presents(&[ReasonCode::PolicyTranscodeOff]));
    // Off, with something else that plays: the other file.
    let lower = Version {
        id: "1080p".to_owned(),
        media: mkv(h264_1080(), [aac_51()]),
    };
    let plan = case(
        "off-other-file",
        WORDS,
        mkv(vc1_1080(), [ac3_51()]),
        "safari-iphone",
    )
    .transcoding_off()
    .also_version(lower);
    let got = plan.plan();
    if common::CONTROL.with(|c| c.borrow().is_none()) {
        assert_eq!(got.version.as_deref(), Some("1080p"), "{got:#?}");
    }
    run(&plan
        .status(PlanStatus::Ready)
        .video("copy")
        .has(&[ReasonCode::RouteFallback])
        .presents(&[]));
    // Off, with a burn-in as the only need: the film plays, without those subtitles.
    run(&case(
        "off-burn-in",
        WORDS,
        with_subs(mp4(h264_1080(), [aac_51()]), forced_pgs()),
        "chromecast-gtv",
    )
    .transcoding_off()
    .status(PlanStatus::Ready)
    .video("copy")
    .subs("off")
    .has(&[ReasonCode::SubsNotShown])
    .presents(&[]));
}

/// A stream failed to transcode. Nothing shows until no other way is left.
#[test]
pub fn a_failed_stream_tries_everything_else_first() {
    const WORDS: &str = "Sean, 2026-11-04; 5.3";
    let hevc = FailedRoute::VideoEncode {
        codec: VideoCodec::Hevc,
    };
    let h264 = FailedRoute::VideoEncode {
        codec: VideoCodec::H264,
    };
    // Another encoder. Nothing presented, and support can see what happened.
    let vc1 = || {
        case(
            "retry-codec",
            WORDS,
            mkv(vc1_1080(), [ac3_51()]),
            "safari-iphone",
        )
    };
    let before = vc1().plan();
    if common::CONTROL.with(|c| c.borrow().is_none()) {
        assert!(matches!(
            before.video,
            VideoAction::Transcode {
                encode: Encode {
                    codec: VideoCodec::Hevc,
                    ..
                }
            }
        ));
    }
    let retried = vc1().route_failed(hevc);
    let plan = retried.plan();
    if common::CONTROL.with(|c| c.borrow().is_none()) {
        assert!(
            matches!(
                plan.video,
                VideoAction::Transcode {
                    encode: Encode {
                        codec: VideoCodec::H264,
                        ..
                    }
                }
            ),
            "{plan:#?}"
        );
    }
    run(&retried
        .status(PlanStatus::Ready)
        .has(&[ReasonCode::RouteFallback])
        .lacks(&[ReasonCode::TranscodeFailed])
        .presents(&[]));
    // Nothing left: the one time something shows.
    run(&vc1()
        .route_failed(hevc)
        .route_failed(h264)
        .status(PlanStatus::Unplayable)
        .presents(&[ReasonCode::TranscodeFailed]));
    // The other engine: on Shield, mpv decodes VC-1 itself, so media3's failure costs nothing.
    run(
        &case("retry-engine", WORDS, mkv(vc1_1080(), [ac3_51()]), "shield")
            .route_failed(hevc)
            .route_failed(h264)
            .engine("mpv")
            .status(PlanStatus::Ready)
            .video("copy")
            .presents(&[]),
    );
    // The base layer. This engine can only keep Dolby Vision by re-encoding, which fails or is off,
    // and the HDR10 base layer in the same file needs no re-encoding.
    let dv_only_by_encoding = || {
        device_with("shield-dv-needs-hls", |caps| {
            caps.engines.truncate(1);
            caps.engines[0].containers.retain(|f| {
                f.value == core_mediainfo::Container::Matroska
                    || f.value == core_mediainfo::Container::Mp4
            });
            caps.engines[0].dv_containers = vec![core_mediainfo::Container::FragmentedMp4Hls];
        })
    };
    run(&Case::new(
        "retry-base-layer",
        WORDS,
        mkv(dv_81(), [eac3_51()]),
        dv_only_by_encoding(),
    )
    .route_failed(hevc)
    .route_failed(h264)
    .status(PlanStatus::Ready)
    .delivery("direct-play")
    .video("copy")
    .picture(Picture::Hdr10)
    .has(&[
        ReasonCode::DvNotSupportedBaseLayer,
        ReasonCode::RouteFallback,
    ])
    .presents(&[]));
    run(&Case::new(
        "off-base-layer",
        WORDS,
        mkv(dv_81(), [eac3_51()]),
        dv_only_by_encoding(),
    )
    .transcoding_off()
    .status(PlanStatus::Ready)
    .picture(Picture::Hdr10)
    .presents(&[]));
    // A profile 7 rewrite failed: the base layer again.
    run(&case(
        "retry-rewrite",
        WORDS,
        mkv(dv_7(Enhancement::Mel), [aac_51()]),
        "apple-tv-4k",
    )
    .route_failed(FailedRoute::DvRewrite)
    .status(PlanStatus::Ready)
    .video("copy")
    .picture(Picture::Hdr10)
    .lacks(&[ReasonCode::DvProfile7Converted])
    .presents(&[]));
    // An audio encoder failed: the next one.
    run(&case(
        "retry-audio",
        WORDS,
        mkv(hevc_main10_sdr(), [dts_51()]),
        "samsung-2025",
    )
    .route_failed(FailedRoute::AudioEncode {
        codec: core_mediainfo::AudioCodec::Eac3,
    })
    .status(PlanStatus::Ready)
    .video("copy")
    .audio("transcode:Aac")
    .presents(&[]));
    // Failed to burn in: plays without. Better than nothing, and in the plan for support.
    run(&case(
        "retry-burn-in",
        WORDS,
        with_subs(mp4(h264_1080(), [aac_51()]), forced_pgs()),
        "chromecast-gtv",
    )
    .route_failed(hevc)
    .route_failed(h264)
    .status(PlanStatus::Ready)
    .subs("off")
    .has(&[ReasonCode::SubsNotShown])
    .presents(&[]));
    // Everything the server could try on the only thing it could repackage into.
    run(&case(
        "retry-repackage",
        WORDS,
        mkv(h264_1080(), [aac_51()]),
        "chromecast-gtv",
    )
    .route_failed(FailedRoute::Repackage {
        container: core_mediainfo::Container::FragmentedMp4Hls,
    })
    .route_failed(FailedRoute::Repackage {
        container: core_mediainfo::Container::MpegTs,
    })
    .status(PlanStatus::Unplayable)
    .presents(&[ReasonCode::TranscodeFailed]));
}

/// The next step down, once a route has failed or the server can't do it. Worked out by hand.
#[test]
pub fn when_the_matroska_route_is_not_there() {
    const DV: &str = "Sean's order, step 2 and 3";
    let matroska_failed = FailedRoute::Repackage {
        container: core_mediainfo::Container::Matroska,
    };
    // Step 2: another Atmos track in the file.
    run(&case(
        "mk-gone-joc",
        DV,
        mkv(dv_7(Enhancement::Mel), [truehd_atmos(), eac3_joc()]),
        "shield",
    )
    .route_failed(matroska_failed)
    .delivery("remux")
    .audio("passthrough:Eac3Joc")
    .picture(Picture::DolbyVision)
    .atmos(true)
    .has(&[ReasonCode::AudioAlternateTrack, ReasonCode::RouteFallback])
    .lacks(&[ReasonCode::AudioAtmosLost])
    .presents(&[]));
    // Step 3: keep Dolby Vision, convert, and offer what keeps Atmos instead.
    let last_step = case(
        "mk-gone-convert",
        DV,
        mkv(dv_7(Enhancement::Mel), [truehd_atmos()]),
        "shield",
    )
    .route_failed(matroska_failed)
    .delivery("remux")
    .video("dv-rewrite-8.1")
    .audio("transcode:Eac3")
    .picture(Picture::DolbyVision)
    .atmos(false)
    .has(&[ReasonCode::AudioAtmosLost])
    .offers(AlternativeKind::PlayBaseLayer)
    .presents(&[]);
    run(&last_step);
    let plan = last_step.plan();
    let base = plan
        .alternatives
        .iter()
        .find(|a| a.kind == AlternativeKind::PlayBaseLayer);
    if let (Some(base), true) = (base, common::CONTROL.with(|c| c.borrow().is_none())) {
        assert!(base.expected.atmos, "{base:#?}");
        assert_eq!(base.expected.picture, Picture::Hdr10);
        assert_eq!(base.delivery, Delivery::DirectPlay);
    }
    // A server that can't write it gets the same plan, with nothing to report.
    run(&case(
        "mk-unbuilt",
        DV,
        mkv(dv_7(Enhancement::Mel), [truehd_atmos()]),
        "shield",
    )
    .no_matroska_stream()
    .delivery("remux")
    .audio("transcode:Eac3")
    .picture(Picture::DolbyVision)
    .lacks(&[ReasonCode::RouteFallback]));
    // One engine fact said No: the same.
    let no_stream = device_with("shield-no-live-mkv", |caps| {
        for engine in &mut caps.engines {
            engine.matroska_stream.reads = Fact::new(false, Tri::No, Provenance::Probe);
        }
    });
    run(&Case::new(
        "mk-refused",
        DV,
        mkv(dv_7(Enhancement::Mel), [truehd_atmos()]),
        no_stream,
    )
    .delivery("remux")
    .audio("transcode:Eac3")
    .atmos(false));
    // Confirmed by a probe: the same route with nothing assumed for it.
    let confirmed = device_with("shield-live-mkv-yes", |caps| {
        caps.engines.truncate(1);
        let yes = || Fact::new(true, Tri::Yes, Provenance::Probe);
        caps.engines[0].matroska_stream = core_capabilities::MatroskaStreamCaps {
            reads: yes(),
            dolby_vision: yes(),
            truehd: yes(),
        };
    });
    run(&Case::new(
        "mk-confirmed",
        DV,
        mkv(dv_7(Enhancement::Mel), [truehd_atmos()]),
        confirmed,
    )
    .delivery("remux-mkv")
    .atmos(true)
    .lacks(&[ReasonCode::CapsAssumed]));
    // Someone who picked the other track gets it, and no second-guessing.
    run(&case(
        "mk-picked",
        DV,
        mkv(dv_7(Enhancement::Mel), [eac3_joc(), truehd_atmos()]),
        "shield",
    )
    .choose_audio(1)
    .delivery("remux")
    .audio("passthrough:Eac3Joc"));
    // "Prefer original audio": the file's own default, even over another Atmos track.
    run(&case(
        "mk-original",
        DV,
        mkv(dv_81(), [truehd_atmos(), eac3_joc()]),
        "fire-tv-4k-max",
    )
    .prefer_original()
    .audio("transcode:Eac3")
    .atmos(false));
}

/// The rule from DR-57 (product/00-product-plan.md 12.0), one source at a time. Every expectation
/// below comes from that rule table, not from what the code printed.
const DR57: &str = "DR-57; colour spike (b)";

fn every_screen_fact(state: Tri) -> Vec<Fact<HdrFormat>> {
    [
        HdrFormat::Hdr10,
        HdrFormat::Hdr10Plus,
        HdrFormat::Hlg,
        HdrFormat::DolbyVision,
    ]
    .map(|f| Fact::new(f, state, Provenance::Probe))
    .to_vec()
}

/// This device's first engine, on a screen nobody knows anything about.
fn unknown_screen(on: &str) -> core_capabilities::DeviceCaps {
    device_with(on, |caps| {
        caps.engines.truncate(1);
        caps.display.hdr_accepted = every_screen_fact(Tri::Unknown);
    })
}

fn chain_converts(mut caps: core_capabilities::DeviceCaps) -> core_capabilities::DeviceCaps {
    caps.display.converts_hdr_for_sdr = Fact::new(true, Tri::Yes, Provenance::ModelTable);
    caps
}

fn hdr10_family() -> [(&'static str, core_mediainfo::MediaInfo); 5] {
    [
        ("hdr10", mkv(hdr10_4k(), [aac_51()])),
        ("hdr10plus", mkv(hdr10plus_4k(), [aac_51()])),
        ("dv81", mkv(dv_81(), [aac_51()])),
        ("dv7mel", mkv(dv_7(Enhancement::Mel), [aac_51()])),
        ("dv7fel", mkv(dv_7(Enhancement::Fel), [aac_51()])),
    ]
}

/// First column, first row: the chain converts, so sending it is safe.
#[test]
pub fn dr57_chain_known_to_convert_sends_hdr10() {
    for (id, media) in hdr10_family() {
        run(
            &Case::new(id, DR57, media, chain_converts(unknown_screen("shield")))
                .delivery("direct-play")
                .video("copy")
                .picture(Picture::Hdr10)
                .lacks(&[ReasonCode::DisplayHdrUnknownTonemapped])
                .presents(&[]),
        );
    }
    // Re-encoding for another reason doesn't throw the HDR away.
    run(&Case::new(
        "chain-known-capped",
        DR57,
        mkv_at(hdr10_4k(), [aac_51()], 60_000),
        chain_converts(unknown_screen("shield")),
    )
    .remote_cap(20_000)
    .video("transcode")
    .picture(Picture::Hdr10));
}

/// Second column, first row: tone-map, on the client if it can, otherwise the server.
#[test]
pub fn dr57_unknown_chain_tone_maps_hdr10() {
    for (id, media) in hdr10_family() {
        run(&Case::new(id, DR57, media, unknown_screen("shield"))
            .delivery("transcode")
            .video("tone-map-Sdr")
            .picture(Picture::Sdr)
            .has(&[
                ReasonCode::DisplayHdrUnknownTonemapped,
                ReasonCode::CapsAssumed,
            ])
            .lacks(&[ReasonCode::DisplayHdrNotAccepted])
            .presents(&[]));
    }
    for (id, media) in hdr10_family() {
        run(&Case::new(id, DR57, media, unknown_screen("windows-mpv"))
            .delivery("direct-play")
            .video("client-tone-map-Sdr")
            .picture(Picture::Sdr)
            .has(&[ReasonCode::DisplayHdrUnknownTonemapped])
            .presents(&[]));
    }
    // A chain known not to convert gets the same.
    let refuses = device_with("shield", |caps| {
        caps.engines.truncate(1);
        caps.display.hdr_accepted = every_screen_fact(Tri::Unknown);
        caps.display.converts_hdr_for_sdr = Fact::new(false, Tri::No, Provenance::ModelTable);
    });
    run(
        &Case::new("chain-no", DR57, mkv(hdr10_4k(), [aac_51()]), refuses)
            .video("tone-map-Sdr")
            .picture(Picture::Sdr),
    );
    // The two real profiles that hit this.
    run(&case(
        "cast-hdr10",
        DR57,
        mp4(hdr10_4k(), [aac_51()]),
        "chromecast-gtv",
    )
    .video("tone-map-Sdr")
    .picture(Picture::Sdr)
    .presents(&[]));
    run(&case(
        "unknown-device-hdr10",
        DR57,
        mkv(hdr10_4k(), [aac_51()]),
        "unknown-everything",
    )
    .video("tone-map-Sdr")
    .picture(Picture::Sdr)
    .presents(&[]));
    // Of two engines, the one that can convert beats the one that would send it blind, even though
    // blind would claim the better picture.
    let two_engines = device_with("shield", |caps| {
        caps.display.hdr_accepted = every_screen_fact(Tri::Unknown);
        caps.engines[1].client_tone_map.push(Fact::new(
            ToneMapSource::Hdr10,
            Tri::Yes,
            Provenance::Probe,
        ));
    });
    run(&Case::new(
        "client-engine-wins",
        DR57,
        mkv(hdr10_1080(), [aac_51()]),
        two_engines,
    )
    .server(ServerAbilities::today())
    .engine("mpv")
    .video("client-tone-map-Sdr")
    .picture(Picture::Sdr));
}

/// Last row: no converter and no encoder, so HDR10 goes anyway. A picture beats no picture.
#[test]
pub fn dr57_no_converter_still_sends_hdr10() {
    let unknown = || unknown_screen("shield");
    for (id, media) in hdr10_family() {
        run(&Case::new(id, DR57, media, unknown())
            .server(ServerAbilities::today())
            .status(PlanStatus::Ready)
            .delivery("direct-play")
            .video("copy")
            .picture(Picture::Hdr10)
            .has(&[ReasonCode::CapsAssumed])
            .lacks(&[ReasonCode::DisplayHdrUnknownTonemapped])
            .presents(&[]));
    }
    let hdr10 = || mkv(hdr10_4k(), [aac_51()]);
    run(&Case::new("converting-off", DR57, hdr10(), unknown())
        .transcoding_off()
        .status(PlanStatus::Ready)
        .video("copy")
        .picture(Picture::Hdr10)
        .has(&[ReasonCode::CapsAssumed])
        .presents(&[]));
    run(&Case::new("offline", DR57, hdr10(), unknown())
        .offline()
        .status(PlanStatus::Ready)
        .video("copy")
        .picture(Picture::Hdr10)
        .has(&[ReasonCode::CapsAssumed])
        .presents(&[]));
    run(&Case::new("encoders-failed", DR57, hdr10(), unknown())
        .route_failed(FailedRoute::VideoEncode {
            codec: VideoCodec::Hevc,
        })
        .route_failed(FailedRoute::VideoEncode {
            codec: VideoCodec::H264,
        })
        .status(PlanStatus::Ready)
        .video("copy")
        .picture(Picture::Hdr10)
        .has(&[ReasonCode::CapsAssumed, ReasonCode::RouteFallback])
        .presents(&[]));
    // The server encodes, but only to something this engine can't decode.
    let mut av1_only = ServerAbilities::full();
    av1_only.video_encoders = vec![VideoCodec::Av1];
    run(&Case::new("no-usable-encoder", DR57, hdr10(), unknown())
        .server(av1_only)
        .status(PlanStatus::Ready)
        .video("copy")
        .picture(Picture::Hdr10)
        .presents(&[]));
    // HDR10+ on the same road: still says the scene data isn't used.
    run(&Case::new(
        "hdr10plus-blind",
        DR57,
        mkv(hdr10plus_4k(), [aac_51()]),
        unknown(),
    )
    .server(ServerAbilities::today())
    .video("copy")
    .picture(Picture::Hdr10)
    .has(&[ReasonCode::Hdr10PlusStaticFallback, ReasonCode::CapsAssumed]));
    // The client can still convert when the server can't.
    run(&Case::new(
        "client-without-server",
        DR57,
        hdr10(),
        unknown_screen("windows-mpv"),
    )
    .server(ServerAbilities::today())
    .video("client-tone-map-Sdr")
    .picture(Picture::Sdr));
}

/// Second row: HLG goes either way. Primaries are converted if the chain isn't known to and the
/// client can. Nothing here tone-maps, because HLG's failure is milder than HDR10's.
#[test]
pub fn dr57_hlg_on_an_unknown_screen() {
    let sources = || {
        [
            ("hlg", mkv(hlg_4k(), [aac_51()])),
            ("dv84", mkv(dv_84(), [aac_51()])),
        ]
    };
    for (id, media) in sources() {
        run(
            &Case::new(id, DR57, media, chain_converts(unknown_screen("shield")))
                .video("copy")
                .picture(Picture::Hlg)
                .has(&[ReasonCode::CapsAssumed])
                .presents(&[]),
        );
    }
    for (id, media) in sources() {
        run(&Case::new(id, DR57, media, unknown_screen("shield"))
            .video("copy")
            .delivery("direct-play")
            .picture(Picture::Hlg)
            .has(&[ReasonCode::CapsAssumed])
            .lacks(&[ReasonCode::DisplayHdrUnknownTonemapped])
            .presents(&[]));
    }
    let converts_primaries = || {
        let mut caps = unknown_screen("shield");
        caps.engines[0].client_primaries_to_709 = Fact::new(true, Tri::Yes, Provenance::Probe);
        caps
    };
    for (id, media) in sources() {
        run(&Case::new(id, DR57, media, converts_primaries())
            .delivery("direct-play")
            .video("client-convert-primaries")
            .picture(Picture::Hlg)
            .presents(&[]));
    }
    // A chain known to convert handles the primaries too, so the client leaves them alone.
    run(&Case::new(
        "chain-handles-primaries",
        DR57,
        mkv(hlg_4k(), [aac_51()]),
        chain_converts(converts_primaries()),
    )
    .video("copy")
    .picture(Picture::Hlg));
    // Already BT.709: nothing to convert. This is what recording the tag is for.
    let mut bt709 = mkv(hlg_4k(), [aac_51()]);
    bt709.video[0].colour.primaries = core_mediainfo::Primaries::Bt709;
    run(&Case::new("already-709", DR57, bt709, converts_primaries())
        .video("copy")
        .picture(Picture::Hlg));
}

/// Third row. Colour spike: the raw base layer scores about as badly as swapping red, green and
/// blue, and tone-mapping it without reshaping doesn't help (row O3).
#[test]
pub fn dr57_profile_5() {
    let p5 = || mkv(dv_5(), [aac_51()]);
    let no_converter = |id, caps: core_capabilities::DeviceCaps| {
        Case::new(id, DR57, p5(), caps)
            .status(PlanStatus::Unplayable)
            .delivery("none")
            .video("none")
            .presents(&[ReasonCode::DvP5NoConverter])
    };
    // Chain known: convert with reshaping, then send.
    run(&Case::new(
        "p5-chain",
        DR57,
        p5(),
        chain_converts(unknown_screen("shield")),
    )
    .delivery("transcode")
    .video("tone-map-Hdr10")
    .picture(Picture::Hdr10)
    .has(&[ReasonCode::DvP5Tonemapped])
    .lacks(&[ReasonCode::DisplayHdrUnknownTonemapped])
    .presents(&[]));
    run(&no_converter(
        "p5-chain-no-reshaper",
        chain_converts(unknown_screen("shield")),
    )
    .no_p5_reshape());
    // Chain not known: convert with reshaping, tone-map to SDR.
    run(
        &Case::new("p5-unknown", DR57, p5(), unknown_screen("shield"))
            .delivery("transcode")
            .video("tone-map-Sdr")
            .picture(Picture::Sdr)
            .has(&[
                ReasonCode::DvP5Tonemapped,
                ReasonCode::DisplayHdrUnknownTonemapped,
            ])
            .presents(&[]),
    );
    run(
        &Case::new("p5-client", DR57, p5(), unknown_screen("windows-mpv"))
            .server(ServerAbilities::today())
            .delivery("direct-play")
            .video("client-tone-map-Sdr")
            .picture(Picture::Sdr)
            .presents(&[]),
    );
    // With no converter: stop, plainly. Never the raw base layer.
    run(&no_converter("p5-no-reshaper", unknown_screen("shield")).no_p5_reshape());
    run(&no_converter("p5-today", unknown_screen("shield")).server(ServerAbilities::today()));
    let mut reshaper_no_encoder = ServerAbilities::today();
    reshaper_no_encoder.p5_reshape = true;
    run(
        &no_converter("p5-reshaper-no-encoder", unknown_screen("shield"))
            .server(reshaper_no_encoder),
    );
    // Known screens, with no reshaper: the same stop. A server tone-map isn't on offer.
    for on in ["samsung-2025", "sdr-android-stick", "chromecast-gtv"] {
        run(&no_converter("p5-known-no-reshaper", device(on)).no_p5_reshape());
    }
    // With a reshaper, what stops it is the setting or the network, and it says that instead.
    run(&Case::new("p5-off", DR57, p5(), unknown_screen("shield"))
        .transcoding_off()
        .status(PlanStatus::Unplayable)
        .presents(&[ReasonCode::PolicyTranscodeOff]));
    run(
        &Case::new("p5-offline", DR57, p5(), unknown_screen("shield"))
            .offline()
            .status(PlanStatus::Unplayable)
            .presents(&[ReasonCode::ServerUnavailable]),
    );
    // Stopping on one file doesn't stop the item: the other file still gets its turn.
    let other = Version {
        id: "other".to_owned(),
        media: mkv(hevc_main10_sdr(), [aac_51()]),
    };
    run(
        &Case::new("p5-other-file", DR57, p5(), unknown_screen("shield"))
            .no_p5_reshape()
            .also_version(other)
            .status(PlanStatus::Ready)
            .video("copy")
            .has(&[ReasonCode::RouteFallback])
            .presents(&[]),
    );
    // A real Dolby Vision screen needs none of this, and needs no server to get it.
    run(&case("p5-real-dv", DR57, p5(), "apple-tv-4k")
        .server(ServerAbilities::today())
        .video("copy")
        .delivery("direct-play")
        .picture(Picture::DolbyVision)
        .presents(&[]));
    // Keeping Dolby Vision, but something forces a re-encode: without reshaping that's still the
    // wrong picture, so it stops rather than sending it.
    run(&case(
        "p5-capped-no-reshaper",
        DR57,
        mkv_at(dv_5(), [aac_51()], 60_000),
        "shield",
    )
    .no_p5_reshape()
    .remote_cap(20_000)
    .status(PlanStatus::Unplayable)
    .presents(&[ReasonCode::DvP5NoConverter]));
    // A subtitle isn't worth stopping for. It's dropped rather than burned into a bad picture.
    let draws_nothing = device_with("shield-draws-no-bitmaps", |caps| {
        caps.engines.truncate(1);
        caps.engines[0]
            .subtitle_render
            .retain(|f| f.value != core_mediainfo::SubFormat::Pgs);
    });
    run(&Case::new(
        "p5-no-burn-in",
        DR57,
        with_subs(mkv(dv_5(), [aac_51()]), forced_pgs()),
        draws_nothing,
    )
    .no_p5_reshape()
    .status(PlanStatus::Ready)
    .video("copy")
    .picture(Picture::DolbyVision)
    .subs("off")
    .has(&[ReasonCode::SubsNotShown])
    .presents(&[]));
    // Profile 10 with no base layer is in the same position.
    run(&Case::new(
        "p10-no-base",
        DR57,
        mkv(dv_10_no_base(), [aac_51()]),
        unknown_screen("shield"),
    )
    .no_p5_reshape()
    .status(PlanStatus::Unplayable)
    .presents(&[ReasonCode::DvP5NoConverter]));
}

/// Decided from the Dolby Vision profile. macOS hands profile 5 back tagged as ordinary PQ BT.2020
/// (spike row O1), so the tags prove nothing, and neither does a compatibility id.
#[test]
pub fn profile_5_is_decided_from_the_profile_never_the_tags() {
    use core_mediainfo::Transfer;
    for compat in [0, 1, 4, 6] {
        for transfer in [Transfer::Pq, Transfer::Hlg, Transfer::Sdr] {
            let lying = || mkv(dv_5_claiming(compat, transfer), [aac_51()]);
            run(&case("p5-lying-today", DR57, lying(), "samsung-2025")
                .server(ServerAbilities::today())
                .status(PlanStatus::Unplayable)
                .presents(&[ReasonCode::DvP5NoConverter]));
            run(&case("p5-lying-full", DR57, lying(), "samsung-2025")
                .video("tone-map-Hdr10")
                .picture(Picture::Hdr10)
                .has(&[ReasonCode::DvP5Tonemapped]));
            run(
                &Case::new("p5-lying-unknown", DR57, lying(), unknown_screen("shield"))
                    .video("tone-map-Sdr")
                    .picture(Picture::Sdr),
            );
            run(&case("p5-lying-dv", DR57, lying(), "shield")
                .video("copy")
                .picture(Picture::DolbyVision));
        }
    }
}

/// "A screen known to accept HDR still gets HDR: this rule is only for Unknown."
#[test]
pub fn dr57_changes_nothing_on_a_screen_that_answered() {
    let hdr10 = || mkv(hdr10_4k(), [aac_51()]);
    run(&case("yes-screen", DR57, hdr10(), "shield")
        .video("copy")
        .picture(Picture::Hdr10)
        .lacks(&[
            ReasonCode::DisplayHdrUnknownTonemapped,
            ReasonCode::CapsAssumed,
        ]));
    run(&case("no-screen", DR57, hdr10(), "sdr-android-stick")
        .video("tone-map-Sdr")
        .has(&[ReasonCode::DisplayHdrNotAccepted])
        .lacks(&[ReasonCode::DisplayHdrUnknownTonemapped]));
    // Sean's setting, "this screen does HDR", settles it, and quietly.
    let told = device_with("shield-told", |caps| {
        caps.engines.truncate(1);
        caps.display.hdr_accepted = every_screen_fact(Tri::Unknown);
        caps.display.hdr_accepted[0] =
            Fact::new(HdrFormat::Hdr10, Tri::Yes, Provenance::UserOverride);
    });
    run(&Case::new("user-says-hdr", DR57, hdr10(), told)
        .video("copy")
        .delivery("direct-play")
        .picture(Picture::Hdr10)
        .presents(&[]));
    // The screen said yes and the decoder is the doubt: the rule is about the screen.
    let decoder_doubt = device_with("shield-decoder-doubt", |caps| {
        caps.engines.truncate(1);
        caps.engines[0].hdr_decode =
            vec![Fact::new(HdrFormat::Hdr10, Tri::Unknown, Provenance::Probe)];
    });
    run(&Case::new("decoder-unknown", DR57, hdr10(), decoder_doubt)
        .video("copy")
        .picture(Picture::Hdr10)
        .has(&[ReasonCode::CapsAssumed])
        .lacks(&[ReasonCode::DisplayHdrUnknownTonemapped]));
}

/// Colour spike 2d: HLG rewritten as PQ scored 0.5 on an HDR10 TV. Sending it as SDR loses range on
/// a TV that could show it. SRV-268 isn't built, so this needs an ability, and falls back without.
#[test]
pub fn hlg_goes_to_pq_when_the_screen_takes_only_hdr10() {
    const WHY: &str = "colour spike 2d; SRV-268";
    let hdr10_only = |on: &str| {
        device_with(on, |caps| {
            caps.display.hdr_accepted =
                vec![Fact::new(HdrFormat::Hdr10, Tri::Yes, Provenance::Probe)];
        })
    };
    let single = || {
        let mut caps = hdr10_only("shield");
        caps.engines.truncate(1);
        caps
    };
    for (id, media) in [
        ("hlg", mkv(hlg_4k(), [aac_51()])),
        ("dv84", mkv(dv_84(), [aac_51()])),
    ] {
        run(&Case::new(id, WHY, media.clone(), single())
            .delivery("transcode")
            .video("tone-map-Hdr10")
            .picture(Picture::Hdr10)
            .has(&[ReasonCode::HlgConvertedPq])
            .lacks(&[ReasonCode::DisplayHdrNotAccepted])
            .presents(&[]));
        // The fallback, with no ability anywhere: what a real server does today.
        run(&Case::new(id, WHY, media, single())
            .server(ServerAbilities::today())
            .delivery("direct-play")
            .video("copy")
            .picture(Picture::HlgAsSdr)
            .has(&[ReasonCode::DisplayHdrNotAccepted])
            .lacks(&[ReasonCode::HlgConvertedPq])
            .presents(&[]));
    }
    let hlg = || mkv(hlg_4k(), [aac_51()]);
    // The client's ability needs no server, and wins over the server's.
    let client_does_it = || {
        let mut caps = single();
        caps.engines[0].client_hlg_to_pq = Fact::new(true, Tri::Yes, Provenance::Probe);
        caps
    };
    run(&Case::new("client-pq", WHY, hlg(), client_does_it())
        .delivery("direct-play")
        .video("client-tone-map-Hdr10")
        .picture(Picture::Hdr10)
        .has(&[ReasonCode::HlgConvertedPq]));
    run(&Case::new("client-pq-today", WHY, hlg(), client_does_it())
        .server(ServerAbilities::today())
        .delivery("direct-play")
        .video("client-tone-map-Hdr10")
        .picture(Picture::Hdr10));
    // One ability alone: the server's gate on its own.
    run(&Case::new("no-ability", WHY, hlg(), single())
        .no_hlg_to_pq()
        .video("copy")
        .picture(Picture::HlgAsSdr));
    // Each thing that stops the server falls back, and doesn't stop playback.
    run(&Case::new("pq-off", WHY, hlg(), single())
        .transcoding_off()
        .status(PlanStatus::Ready)
        .video("copy")
        .picture(Picture::HlgAsSdr)
        .presents(&[]));
    run(&Case::new("pq-offline", WHY, hlg(), single())
        .offline()
        .status(PlanStatus::Ready)
        .video("copy")
        .picture(Picture::HlgAsSdr)
        .presents(&[]));
    run(&Case::new("pq-encoders-failed", WHY, hlg(), single())
        .route_failed(FailedRoute::VideoEncode {
            codec: VideoCodec::Hevc,
        })
        .route_failed(FailedRoute::VideoEncode {
            codec: VideoCodec::H264,
        })
        .status(PlanStatus::Ready)
        .video("copy")
        .picture(Picture::HlgAsSdr)
        .presents(&[]));
    // A second engine that would copy it as SDR doesn't win by being cheaper.
    run(&Case::new(
        "pq-beats-other-engine",
        WHY,
        mkv(hlg_1080(), [aac_51()]),
        hdr10_only("shield"),
    )
    .engine("media3")
    .video("tone-map-Hdr10")
    .picture(Picture::Hdr10));
    // Nothing else changes: a screen with HLG gets HLG, an SDR screen still gets HLG as SDR.
    run(&case("hlg-screen", WHY, hlg(), "shield")
        .video("copy")
        .picture(Picture::Hlg)
        .lacks(&[ReasonCode::HlgConvertedPq]));
    run(&case("sdr-screen", WHY, hlg(), "sdr-android-stick")
        .video("copy")
        .picture(Picture::HlgAsSdr)
        .has(&[ReasonCode::DisplayHdrNotAccepted]));
    // The client can at least fix the primaries on that fallback.
    let mut fixes_primaries = single();
    fixes_primaries.engines[0].client_primaries_to_709 =
        Fact::new(true, Tri::Yes, Provenance::Probe);
    run(
        &Case::new("fallback-primaries", WHY, hlg(), fixes_primaries)
            .server(ServerAbilities::today())
            .video("client-convert-primaries")
            .picture(Picture::HlgAsSdr),
    );
}

/// CORE-165: a file read as PQ only because of its metadata says so, for support to see.
#[test]
pub fn pq_read_from_metadata_is_recorded() {
    let mut inferred = mkv(hdr10_4k(), [aac_51()]);
    inferred.video[0].colour.pq_inferred = true;
    run(&case("inferred", "CORE-165", inferred, "shield")
        .video("copy")
        .picture(Picture::Hdr10)
        .has(&[ReasonCode::MediaPqInferred])
        .presents(&[]));
    run(
        &case("tagged", "CORE-165", mkv(hdr10_4k(), [aac_51()]), "shield")
            .lacks(&[ReasonCode::MediaPqInferred]),
    );
}

const DR58: &str = "DR-58, CORE-162";

fn render_failed(track: u32) -> FailedRoute {
    FailedRoute::SubtitleRender { track }
}

fn convert_failed(track: u32) -> FailedRoute {
    FailedRoute::SubtitleConvert { track }
}

fn burn_in_failed(track: u32) -> FailedRoute {
    FailedRoute::SubtitleBurnIn { track }
}

fn plus_track(
    mut media: core_mediainfo::MediaInfo,
    mut track: core_mediainfo::SubtitleTrack,
    index: u32,
) -> core_mediainfo::MediaInfo {
    track.index = index;
    media.subtitles.push(track);
    media
}

fn library() -> ConnectedSubtitleService {
    ConnectedSubtitleService {
        id: "lib".to_owned(),
        name: "A library".to_owned(),
        kind: SubtitleServiceKind::Library,
        abilities: vec![SubtitleServiceAbility::Search],
    }
}

fn generator() -> ConnectedSubtitleService {
    ConnectedSubtitleService {
        id: "ai".to_owned(),
        name: "A generator".to_owned(),
        kind: SubtitleServiceKind::AiGenerator,
        abilities: vec![
            SubtitleServiceAbility::GenerateNow,
            SubtitleServiceAbility::AddToQueue,
        ],
    }
}

/// Forced subtitles with transcoding off. Only a burn-in could show them on Cast. The film plays
/// untouched, and the plan names the track and why.
#[test]
pub fn dr58_forced_subtitles_with_transcoding_off() {
    run(&case(
        "dr58-forced-off",
        DR58,
        with_subs(mp4(h264_1080(), [aac_51()]), forced_pgs()),
        "chromecast-gtv",
    )
    .transcoding_off()
    .status(PlanStatus::Ready)
    .video("copy")
    .delivery("direct-play")
    .subs("off")
    .has(&[ReasonCode::SubsNotShown])
    .presents(&[])
    .subtitle_error(50, SubtitleProblem::TranscodingOff)
    .next_steps(&["connect", "off"]));
}

/// A burn-in that failed on its own, and one that failed because every encoder did.
#[test]
pub fn dr58_burn_in_failed() {
    run(&case(
        "dr58-burn-in-failed",
        DR58,
        with_subs(mp4(h264_1080(), [aac_51()]), forced_pgs()),
        "chromecast-gtv",
    )
    .route_failed(burn_in_failed(50))
    .status(PlanStatus::Ready)
    .video("copy")
    .subs("off")
    .presents(&[])
    .subtitle_error(50, SubtitleProblem::BurnInFailed)
    .next_steps(&["connect", "off"]));
    run(&case(
        "dr58-encoders-failed",
        DR58,
        with_subs(mp4(h264_1080(), [aac_51()]), forced_pgs()),
        "chromecast-gtv",
    )
    .route_failed(FailedRoute::VideoEncode {
        codec: VideoCodec::Hevc,
    })
    .route_failed(FailedRoute::VideoEncode {
        codec: VideoCodec::H264,
    })
    .status(PlanStatus::Ready)
    .video("copy")
    .subs("off")
    .presents(&[])
    .subtitle_error(50, SubtitleProblem::BurnInFailed));
}

/// Cast can't draw PGS, and the server has nothing to burn it in with. A real server today.
#[test]
pub fn dr58_unsupported_format_on_cast() {
    run(&case(
        "dr58-cast-pgs",
        DR58,
        with_subs(mp4(h264_1080(), [aac_51()]), pgs()),
        "chromecast-gtv",
    )
    .choose_first_subtitle()
    .server(ServerAbilities::today())
    .status(PlanStatus::Ready)
    .video("copy")
    .subs("off")
    .presents(&[])
    .subtitle_error(50, SubtitleProblem::FormatUnsupported)
    .next_steps(&["connect", "off"]));
    // With an encoder there's a way, so there's no error.
    run(&case(
        "dr58-cast-pgs-full-server",
        DR58,
        with_subs(mp4(h264_1080(), [aac_51()]), pgs()),
        "chromecast-gtv",
    )
    .choose_first_subtitle()
    .subs("burn-in")
    .no_subtitle_error()
    .lacks(&[ReasonCode::SubsNotShown]));
}

/// The chosen track failed at run time. The retry finds the next way, and says nothing.
#[test]
pub fn dr58_chosen_track_fails_and_retry_succeeds() {
    run(&case(
        "dr58-retry-text",
        DR58,
        with_subs(mp4(h264_1080(), [aac_51()]), srt()),
        "chromecast-gtv",
    )
    .choose_first_subtitle()
    .route_failed(convert_failed(50))
    .status(PlanStatus::Ready)
    .subs("burn-in")
    .video("transcode")
    .no_subtitle_error()
    .has(&[ReasonCode::RouteFallback])
    .lacks(&[ReasonCode::SubsNotShown])
    .presents(&[]));
    run(&case(
        "dr58-retry-client-text",
        DR58,
        with_subs(mkv(h264_1080(), [aac_51()]), srt()),
        "shield",
    )
    .choose_first_subtitle()
    .route_failed(render_failed(50))
    .status(PlanStatus::Ready)
    .subs("webvtt")
    .video("copy")
    .no_subtitle_error()
    .has(&[ReasonCode::RouteFallback])
    .presents(&[]));
    run(&case(
        "dr58-retry-client-bitmap",
        DR58,
        with_subs(mkv(h264_1080(), [aac_51()]), pgs()),
        "shield",
    )
    .choose_first_subtitle()
    .route_failed(render_failed(50))
    .status(PlanStatus::Ready)
    .subs("burn-in")
    .no_subtitle_error()
    .presents(&[]));
}

/// Every way failed. Only then is there an error, and the film still plays.
#[test]
pub fn dr58_retry_also_fails() {
    run(&case(
        "dr58-every-way-failed",
        DR58,
        with_subs(mkv(h264_1080(), [aac_51()]), srt()),
        "shield",
    )
    .choose_first_subtitle()
    .route_failed(render_failed(50))
    .route_failed(convert_failed(50))
    .route_failed(burn_in_failed(50))
    .status(PlanStatus::Ready)
    .subs("off")
    .video("copy")
    .delivery("direct-play")
    .has(&[ReasonCode::SubsNotShown, ReasonCode::RouteFallback])
    .presents(&[])
    .subtitle_error(50, SubtitleProblem::BurnInFailed)
    .next_steps(&["connect", "off"]));
    // No encoder to try, so the failure to load is what's left to say.
    run(&case(
        "dr58-load-failed",
        DR58,
        with_subs(mkv(h264_1080(), [aac_51()]), srt()),
        "shield",
    )
    .choose_first_subtitle()
    .server(ServerAbilities::today())
    .route_failed(render_failed(50))
    .route_failed(convert_failed(50))
    .status(PlanStatus::Ready)
    .subs("off")
    .video("copy")
    .presents(&[])
    .subtitle_error(50, SubtitleProblem::LoadFailed));
    // A subtitle failure says nothing about the film, so it's never called a transcoding failure.
    run(&case(
        "dr58-film-stop-keeps-its-own-reason",
        DR58,
        with_subs(mkv(vc1_1080(), [aac_51()]), srt()),
        "chromecast-gtv",
    )
    .choose_first_subtitle()
    .server(ServerAbilities::today())
    .route_failed(render_failed(50))
    .route_failed(convert_failed(50))
    .status(PlanStatus::Unplayable)
    .no_subtitle_error()
    .has(&[ReasonCode::NoPlayablePath])
    .lacks(&[ReasonCode::TranscodeFailed, ReasonCode::SubsNotShown]));
}

/// What the error state offers follows what's connected, and only what shows gets offered.
#[test]
pub fn dr58_next_steps_follow_what_is_connected() {
    let two_tracks = || {
        plus_track(
            with_subs(mp4(h264_1080(), [aac_51()]), forced_pgs()),
            subtitle_vtt(),
            51,
        )
    };
    run(&case(
        "dr58-nothing-connected",
        DR58,
        two_tracks(),
        "chromecast-gtv",
    )
    .transcoding_off()
    .subs("off")
    .subtitle_error(50, SubtitleProblem::TranscodingOff)
    .next_steps(&["track:51", "connect", "off"]));
    run(&case("dr58-library", DR58, two_tracks(), "chromecast-gtv")
        .transcoding_off()
        .connected(library())
        .subs("off")
        .next_steps(&["track:51", "lib:Search", "off"]));
    run(&case("dr58-both", DR58, two_tracks(), "chromecast-gtv")
        .transcoding_off()
        .connected(library())
        .connected(generator())
        .subs("off")
        .next_steps(&[
            "track:51",
            "lib:Search",
            "ai:GenerateNow",
            "ai:AddToQueue",
            "off",
        ]));
    // A service with nothing to offer doesn't count as a way forward.
    let mut empty = library();
    empty.abilities.clear();
    run(
        &case("dr58-no-abilities", DR58, two_tracks(), "chromecast-gtv")
            .transcoding_off()
            .connected(empty)
            .subs("off")
            .next_steps(&["track:51", "connect", "off"]),
    );
    // A second track that can't show either isn't offered.
    run(&case(
        "dr58-other-track-cannot-show",
        DR58,
        plus_track(
            with_subs(mp4(h264_1080(), [aac_51()]), forced_pgs()),
            pgs(),
            51,
        ),
        "chromecast-gtv",
    )
    .transcoding_off()
    .subs("off")
    .next_steps(&["connect", "off"]));
    // No server in reach: no service, and nowhere to connect one.
    run(&case(
        "dr58-offline",
        DR58,
        with_subs(mp4(h264_1080(), [aac_51()]), forced_pgs()),
        "chromecast-gtv",
    )
    .offline()
    .connected(generator())
    .status(PlanStatus::Ready)
    .subs("off")
    .subtitle_error(50, SubtitleProblem::Offline)
    .next_steps(&["off"]));
}

/// Generating is the only step that sends the film's sound anywhere, and the plan says so.
#[test]
pub fn dr58_only_generating_says_it_sends_audio() {
    let built = case(
        "dr58-sends-audio",
        DR58,
        with_subs(mp4(h264_1080(), [aac_51()]), forced_pgs()),
        "chromecast-gtv",
    )
    .transcoding_off()
    .connected(library())
    .connected(generator());
    run(&built);
    if CONTROL.with(|c| c.borrow().is_some()) {
        return;
    }
    let plan = built.plan();
    let steps = plan.subtitle_error.unwrap().next_steps;
    assert_eq!(steps.len(), 4);
    let (off, services) = steps.split_last().unwrap();
    assert!(matches!(off, SubtitleNextStep::TurnSubtitlesOff { .. }));
    for step in services {
        let SubtitleNextStep::UseService {
            ability,
            sends_audio,
            ..
        } = step
        else {
            panic!("{step:?}");
        };
        assert_eq!(*sends_audio, *ability != SubtitleServiceAbility::Search);
    }
}

/// Worked by hand. The file has one subtitle track, Cast can't draw it, transcoding is off so it
/// can't be burned in, and nothing is connected. Sean, 2026-11-05: that must not be a dead end. The
/// film plays with its H.264 and AAC untouched, and turning subtitles off is on offer. Online there
/// is also a way to connect a service. Offline, with no server in reach, it's the only thing left.
#[test]
pub fn dr58_no_other_tracks_and_no_services_is_not_a_dead_end() {
    run(&case(
        "dr58-one-track-online",
        DR58,
        with_subs(mp4(h264_1080(), [aac_51()]), forced_pgs()),
        "chromecast-gtv",
    )
    .transcoding_off()
    .status(PlanStatus::Ready)
    .video("copy")
    .audio("copy")
    .delivery("direct-play")
    .subs("off")
    .presents(&[])
    .subtitle_error(50, SubtitleProblem::TranscodingOff)
    .next_steps(&["connect", "off"]));
    run(&case(
        "dr58-one-track-offline",
        DR58,
        with_subs(mp4(h264_1080(), [aac_51()]), forced_pgs()),
        "chromecast-gtv",
    )
    .offline()
    .status(PlanStatus::Ready)
    .video("copy")
    .audio("copy")
    .subs("off")
    .presents(&[])
    .subtitle_error(50, SubtitleProblem::Offline)
    .next_steps(&["off"]));
    // Asked for a track the file doesn't have, and the file has no subtitles at all.
    run(&case(
        "dr58-no-tracks-at-all",
        DR58,
        mp4(h264_1080(), [aac_51()]),
        "chromecast-gtv",
    )
    .choose_subtitle(99)
    .offline()
    .status(PlanStatus::Ready)
    .subs("off")
    .subtitle_error(99, SubtitleProblem::NotInFile)
    .next_steps(&["off"]));
}

/// Picking "off" asks for what `SubtitleChoice::Off` always meant, so no error comes back, and the
/// film carries on as it was: the error plan already had subtitles off.
#[test]
pub fn dr58_turning_subtitles_off_clears_the_error_and_nothing_else() {
    let film = || with_subs(mp4(h264_1080(), [aac_51()]), forced_pgs());
    run(&case("dr58-off-asked-for", DR58, film(), "chromecast-gtv")
        .transcoding_off()
        .change(|r| r.choice.subtitles = SubtitleChoice::Off)
        .status(PlanStatus::Ready)
        .video("copy")
        .audio("copy")
        .delivery("direct-play")
        .subs("off")
        .no_subtitle_error()
        .lacks(&[ReasonCode::SubsNotShown])
        .presents(&[]));
    if CONTROL.with(|c| c.borrow().is_some()) {
        return;
    }
    let off_choice = |plan: &PlaybackPlan| {
        let error = plan.subtitle_error.as_ref().expect("a subtitle error");
        error
            .next_steps
            .iter()
            .find_map(|step| match step {
                SubtitleNextStep::TurnSubtitlesOff { choice } => Some(choice.clone()),
                _ => None,
            })
            .expect("turning subtitles off")
    };
    let same_film = |a: &PlaybackPlan, b: &PlaybackPlan| {
        assert_eq!(a.video, b.video);
        assert_eq!(a.audio, b.audio);
        assert_eq!(a.delivery, b.delivery);
        assert_eq!(a.engine, b.engine);
        assert_eq!(a.version, b.version);
        assert_eq!(a.expected, b.expected);
    };
    let build = || case("dr58-off-sent-back", DR58, film(), "chromecast-gtv").transcoding_off();
    let error_plan = build().plan();
    let choice = off_choice(&error_plan);
    assert_eq!(choice.subtitles, SubtitleChoice::Off);
    let off = build().change(|r| r.choice = choice).plan();
    assert_eq!(off.subtitle_error, None);
    same_film(&error_plan, &off);

    // The first version can't play, so the second does, with the error. Off stays on the second.
    let build = || {
        case("dr58-off-keeps-version", DR58, film(), "chromecast-gtv")
            .transcoding_off()
            .change(|r| {
                r.versions.insert(
                    0,
                    Version {
                        id: "cannot-play".to_owned(),
                        media: mkv(vc1_1080(), [aac_51()]),
                    },
                );
            })
    };
    let error_plan = build().plan();
    assert_ne!(error_plan.version.as_deref(), Some("cannot-play"));
    let choice = off_choice(&error_plan);
    let off = build().change(|r| r.choice = choice).plan();
    assert_eq!(off.subtitle_error, None);
    same_film(&error_plan, &off);
}

/// A way of showing a subtitle that would stop the film isn't a way at all.
#[test]
pub fn dr58_a_subtitle_never_stops_a_film() {
    // Converting needs a remux this server can't do. Burning in works, because it re-encodes.
    run(&case(
        "dr58-no-remux",
        DR58,
        with_subs(mp4(h264_1080(), [aac_51()]), srt()),
        "chromecast-gtv",
    )
    .choose_first_subtitle()
    .change(|r| r.server.remux = false)
    .status(PlanStatus::Ready)
    .subs("burn-in")
    .no_subtitle_error());
    // With no encoder either, the film plays as it is.
    run(&case(
        "dr58-no-remux-no-encoder",
        DR58,
        with_subs(mp4(h264_1080(), [aac_51()]), srt()),
        "chromecast-gtv",
    )
    .choose_first_subtitle()
    .change(|r| {
        r.server.remux = false;
        r.server.video_encoders.clear();
    })
    .status(PlanStatus::Ready)
    .delivery("direct-play")
    .subs("off")
    .subtitle_error(50, SubtitleProblem::FormatUnsupported));
    // The encoder this engine can't decode: burn-in has nothing to send, so it isn't tried.
    run(&case(
        "dr58-encoder-no-decoder",
        DR58,
        with_subs(mp4(h264_1080(), [aac_51()]), forced_pgs()),
        "chromecast-gtv",
    )
    .change(|r| r.server.video_encoders = vec![VideoCodec::Mpeg2])
    .status(PlanStatus::Ready)
    .delivery("direct-play")
    .subs("off")
    .subtitle_error(50, SubtitleProblem::FormatUnsupported));
}

/// A file that can't play here stops for its own reason, and there's no subtitle error on top.
#[test]
pub fn dr58_a_film_that_cannot_play_has_no_subtitle_error() {
    run(&case(
        "dr58-film-stops",
        DR58,
        with_subs(mkv(vc1_1080(), [aac_51()]), forced_pgs()),
        "chromecast-gtv",
    )
    .transcoding_off()
    .status(PlanStatus::Unplayable)
    .no_subtitle_error()
    .presents(&[ReasonCode::PolicyTranscodeOff])
    .lacks(&[ReasonCode::SubsNotShown]));
}

/// A chosen track this file doesn't have was dropped with nothing said. That's an error too.
#[test]
pub fn dr58_chosen_track_not_in_the_file() {
    run(&case(
        "dr58-no-such-track",
        DR58,
        mp4(h264_1080(), [aac_51()]),
        "shield",
    )
    .choose_subtitle(99)
    .status(PlanStatus::Ready)
    .subs("off")
    .presents(&[])
    .subtitle_error(99, SubtitleProblem::NotInFile));
}

/// If another engine on this device can draw it, that engine plays the film.
#[test]
pub fn dr58_an_engine_that_can_draw_it_wins() {
    run(&case(
        "dr58-other-engine",
        DR58,
        with_subs(mp4(h264_1080(), [aac_51()]), forced_pgs()),
        "apple-tv-4k",
    )
    .transcoding_off()
    .status(PlanStatus::Ready)
    .subs("client")
    .no_subtitle_error());
}

/// Unknown means try (core/02 section 2.2 rule 1), and that needs no server.
#[test]
pub fn dr58_offline_still_tries_an_unknown_format() {
    let caps = device_with("shield", |d| {
        d.engines.truncate(1);
        d.engines[0].subtitle_render = vec![Fact::new(
            core_mediainfo::SubFormat::Pgs,
            Tri::Unknown,
            Provenance::Probe,
        )];
    });
    run(&Case::new(
        "dr58-offline-unknown",
        DR58,
        with_subs(mp4(h264_1080(), [aac_51()]), forced_pgs()),
        caps,
    )
    .offline()
    .status(PlanStatus::Ready)
    .subs("client")
    .no_subtitle_error()
    .has(&[ReasonCode::CapsAssumed]));
}

/// Every test above, for tests/negative_controls.rs to run against wrong rules.
pub const SECTIONS: &[(&str, fn())] = &[
    (
        "dr57_chain_known_to_convert_sends_hdr10",
        dr57_chain_known_to_convert_sends_hdr10,
    ),
    (
        "dr57_unknown_chain_tone_maps_hdr10",
        dr57_unknown_chain_tone_maps_hdr10,
    ),
    (
        "dr57_no_converter_still_sends_hdr10",
        dr57_no_converter_still_sends_hdr10,
    ),
    (
        "dr57_hlg_on_an_unknown_screen",
        dr57_hlg_on_an_unknown_screen,
    ),
    ("dr57_profile_5", dr57_profile_5),
    (
        "profile_5_is_decided_from_the_profile_never_the_tags",
        profile_5_is_decided_from_the_profile_never_the_tags,
    ),
    (
        "dr57_changes_nothing_on_a_screen_that_answered",
        dr57_changes_nothing_on_a_screen_that_answered,
    ),
    (
        "hlg_goes_to_pq_when_the_screen_takes_only_hdr10",
        hlg_goes_to_pq_when_the_screen_takes_only_hdr10,
    ),
    (
        "pq_read_from_metadata_is_recorded",
        pq_read_from_metadata_is_recorded,
    ),
    (
        "an_engine_that_cannot_signal_dv_doesnt_promise_it",
        an_engine_that_cannot_signal_dv_doesnt_promise_it,
    ),
    (
        "a_dolby_vision_profile_on_the_wrong_codec_plays_the_base_layer",
        a_dolby_vision_profile_on_the_wrong_codec_plays_the_base_layer,
    ),
    ("the_ladder_section_3_2", the_ladder_section_3_2),
    (
        "native_apps_render_their_own_subtitles_d7",
        native_apps_render_their_own_subtitles_d7,
    ),
    ("dolby_vision_table_section_6", dolby_vision_table_section_6),
    (
        "profile_7_rewrite_depends_on_what_the_device_claims",
        profile_7_rewrite_depends_on_what_the_device_claims,
    ),
    (
        "hdr_without_dolby_vision_section_3_3",
        hdr_without_dolby_vision_section_3_3,
    ),
    (
        "apple_audio_routes_section_7_2",
        apple_audio_routes_section_7_2,
    ),
    (
        "audio_order_section_7_1_and_other_surfaces_7_3",
        audio_order_section_7_1_and_other_surfaces_7_3,
    ),
    (
        "unknown_facts_section_2_2_rule_1",
        unknown_facts_section_2_2_rule_1,
    ),
    (
        "never_transcodes_video_when_only_audio_or_container_is_the_issue",
        never_transcodes_video_when_only_audio_or_container_is_the_issue,
    ),
    ("owner_and_user_policy", owner_and_user_policy),
    ("alternatives_section_3_1", alternatives_section_3_1),
    (
        "offline_downloads_section_3_4",
        offline_downloads_section_3_4,
    ),
    ("engine_fallback_section_5_3", engine_fallback_section_5_3),
    ("receivers_section_2_4", receivers_section_2_4),
    ("display_requests_section_4", display_requests_section_4),
    (
        "dolby_vision_and_atmos_together_shield",
        dolby_vision_and_atmos_together_shield,
    ),
    (
        "dolby_vision_and_atmos_together_apple_tv",
        dolby_vision_and_atmos_together_apple_tv,
    ),
    (
        "dolby_vision_and_atmos_together_fire_tv",
        dolby_vision_and_atmos_together_fire_tv,
    ),
    (
        "dolby_vision_and_atmos_together_lg",
        dolby_vision_and_atmos_together_lg,
    ),
    (
        "transcoding_is_a_silent_setting",
        transcoding_is_a_silent_setting,
    ),
    (
        "a_failed_stream_tries_everything_else_first",
        a_failed_stream_tries_everything_else_first,
    ),
    (
        "when_the_matroska_route_is_not_there",
        when_the_matroska_route_is_not_there,
    ),
    (
        "dr58_forced_subtitles_with_transcoding_off",
        dr58_forced_subtitles_with_transcoding_off,
    ),
    ("dr58_burn_in_failed", dr58_burn_in_failed),
    (
        "dr58_unsupported_format_on_cast",
        dr58_unsupported_format_on_cast,
    ),
    (
        "dr58_chosen_track_fails_and_retry_succeeds",
        dr58_chosen_track_fails_and_retry_succeeds,
    ),
    ("dr58_retry_also_fails", dr58_retry_also_fails),
    (
        "dr58_next_steps_follow_what_is_connected",
        dr58_next_steps_follow_what_is_connected,
    ),
    (
        "dr58_only_generating_says_it_sends_audio",
        dr58_only_generating_says_it_sends_audio,
    ),
    (
        "dr58_no_other_tracks_and_no_services_is_not_a_dead_end",
        dr58_no_other_tracks_and_no_services_is_not_a_dead_end,
    ),
    (
        "dr58_turning_subtitles_off_clears_the_error_and_nothing_else",
        dr58_turning_subtitles_off_clears_the_error_and_nothing_else,
    ),
    (
        "dr58_a_subtitle_never_stops_a_film",
        dr58_a_subtitle_never_stops_a_film,
    ),
    (
        "dr58_a_film_that_cannot_play_has_no_subtitle_error",
        dr58_a_film_that_cannot_play_has_no_subtitle_error,
    ),
    (
        "dr58_chosen_track_not_in_the_file",
        dr58_chosen_track_not_in_the_file,
    ),
    (
        "dr58_an_engine_that_can_draw_it_wins",
        dr58_an_engine_that_can_draw_it_wins,
    ),
    (
        "dr58_offline_still_tries_an_unknown_format",
        dr58_offline_still_tries_an_unknown_format,
    ),
];
