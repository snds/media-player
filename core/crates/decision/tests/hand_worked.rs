//! Cases worked out by hand from the plan tables, before the engine existed. Each names the line
//! of engineering/core/02-playback-core.md it comes from. If one of these fails, either the code
//! or the plan is wrong. Don't "fix" one by copying what the code printed.
//!
//! The table in tests/golden/ is the opposite: it records what the code does, so it can only spot
//! changes. This file and tests/negative_controls.rs are what check the logic.

pub mod common;

use common::devices::{device, device_with};
use common::media::*;
use common::{Case, run};
use core_capabilities::{DvProfileCap, Fact, HdrFormat, Provenance, Tri};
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
    // Ask first: nothing starts, and "Play anyway" is on offer.
    run(&case(
        "ask-vc1",
        "3.3 POLICY.ASK_BEFORE_TRANSCODE",
        mkv(vc1_1080(), [ac3_51()]),
        "safari-iphone",
    )
    .ask_first()
    .status(PlanStatus::NeedsConsent)
    .has(&[ReasonCode::PolicyAskBeforeTranscode])
    .offers(AlternativeKind::PlayAnyway));
    run(&case(
        "asked-yes",
        "3.1 user choice",
        mkv(vc1_1080(), [ac3_51()]),
        "safari-iphone",
    )
    .ask_first()
    .play_anyway()
    .status(PlanStatus::Ready)
    .video("transcode"));
    // Ask-first has no effect where nothing needs converting.
    run(&case(
        "ask-no-need",
        "CORE-045",
        mkv(hevc_main10_sdr(), [eac3_51()]),
        "shield",
    )
    .ask_first()
    .status(PlanStatus::Ready)
    .lacks(&[ReasonCode::PolicyAskBeforeTranscode]));
    // Working call: an audio conversion doesn't ask. Only re-encoding the picture does.
    run(&case(
        "ask-audio",
        "CORE-045, working call",
        mkv(h264_1080(), [dts_51()]),
        "samsung-2025",
    )
    .ask_first()
    .status(PlanStatus::Ready)
    .video("copy"));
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
    // An owner who forbids converting gets a refusal with a reason, not a silent failure.
    run(&case(
        "forbid",
        "plans/02 5.3",
        mkv(vc1_1080(), [ac3_51()]),
        "safari-iphone",
    )
    .forbid_transcode()
    .status(PlanStatus::Unplayable)
    .has(&[ReasonCode::PolicyTranscodeForbidden]));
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
    // The plan's own examples: "Play the 1080p version", "Convert audio only", "Play anyway".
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

/// Every test above, for tests/negative_controls.rs to run against wrong rules.
pub const SECTIONS: &[(&str, fn())] = &[
    (
        "an_engine_that_cannot_signal_dv_doesnt_promise_it",
        an_engine_that_cannot_signal_dv_doesnt_promise_it,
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
];
