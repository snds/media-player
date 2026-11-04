//! Holds for every combination tried, not for chosen examples.

mod common;

use common::devices::matrix;
use common::media::*;
use common::{plan_checks, request};
use core_decision::*;
use core_mediainfo::{AudioCodec, Container, MediaInfo};

/// CORE-042's acceptance, exhaustively. Find each device's pictures it can show as they are, in
/// a friendly file. Then make the file's container and audio as awkward as possible. The picture
/// must stay untouched, unless the server has nothing to put that codec in.
#[test]
fn awkward_containers_and_audio_never_touch_the_picture() {
    let pictures = [
        ("h264", h264_1080()),
        ("hevc", hevc_main10_sdr()),
        ("hdr10", hdr10_4k()),
        ("dv81", dv_81()),
        ("av1", video_like_av1()),
    ];
    let audio_tracks = [
        aac_51(),
        ac3_51(),
        eac3_51(),
        eac3_joc(),
        dts_51(),
        truehd_71(),
        truehd_atmos(),
        dtshd_ma(),
        dtsx(),
    ];
    let containers = [
        Container::Matroska,
        Container::Mp4,
        Container::MpegTs,
        Container::WebM,
        Container::Other,
    ];
    let mut tried = 0;
    let mut reached_awkward = 0;
    for profile in matrix() {
        for (name, picture) in &pictures {
            let friendly = request(mp4(picture.clone(), [aac_51()]), profile.caps.clone());
            if decide(&friendly).video.re_encodes() {
                continue; // The device can't show this anyway, so this test has nothing to say.
            }
            for container in containers {
                for track in &audio_tracks {
                    let mut media: MediaInfo = mp4(picture.clone(), [track.clone()]);
                    media.container = container;
                    let plan = decide(&request(media, profile.caps.clone()));
                    tried += 1;
                    reached_awkward += usize::from(plan.delivery != Delivery::DirectPlay);
                    assert!(
                        !plan.video.re_encodes(),
                        "{} {name} in {container:?} with {:?}: {plan:#?}",
                        profile.id,
                        track.codec
                    );
                }
            }
        }
    }
    assert!(
        tried > 1000 && reached_awkward > 300,
        "tried {tried}, awkward {reached_awkward}"
    );
    eprintln!("{tried} combinations, {reached_awkward} needed the server");
}

fn video_like_av1() -> core_mediainfo::VideoTrack {
    let mut t = h264_1080();
    t.codec = VideoCodec::Av1;
    t.bit_depth = 10;
    t
}

/// Rule 1: however the receiver is reported, an Unknown never becomes a bitstream.
#[test]
fn an_unknown_receiver_never_gets_a_bitstream() {
    use core_capabilities::{Bitstream, Fact, Provenance, Tri};
    for profile in matrix() {
        let mut caps = profile.caps.clone();
        for f in &mut caps.audio_out.passthrough {
            f.state = Tri::Unknown;
        }
        caps.audio_out.passthrough.push(Fact::new(
            Bitstream::TrueHd,
            Tri::Unknown,
            Provenance::Probe,
        ));
        for track in [
            ac3_51(),
            eac3_51(),
            eac3_joc(),
            dts_51(),
            truehd_71(),
            dtshd_ma(),
        ] {
            let plan = decide(&request(mkv(h264_1080(), [track]), caps.clone()));
            assert!(
                !matches!(plan.audio, AudioAction::Passthrough { .. }),
                "{}",
                profile.id
            );
        }
    }
}

/// E7: no plan, on any device, in any words, lays claim to FEL.
#[test]
fn nothing_ever_claims_fel() {
    for profile in matrix() {
        for layer in [Enhancement::Fel, Enhancement::Mel, Enhancement::Unknown] {
            let plan = decide(&request(mkv(dv_7(layer), [aac_51()]), profile.caps.clone()));
            let json = serde_json::to_string(&plan).unwrap().to_lowercase();
            // The only mention allowed is the code saying it was dropped.
            let without = json
                .replace("dv.fel_dropped", "")
                .replace("dvfeldropped", "");
            assert!(!without.contains("fel"), "{}: {json}", profile.id);
            if plan.expected.picture == Picture::DolbyVision && layer == Enhancement::Fel {
                assert!(
                    plan.reasons
                        .iter()
                        .any(|r| r.code == ReasonCode::DvFelDropped),
                    "{}",
                    profile.id
                );
            }
        }
    }
}

/// CORE-043: reasons on every plan, and alternatives wherever a server is in reach.
#[test]
fn every_plan_has_reasons_and_online_plans_have_alternatives() {
    for row in golden_rows() {
        for profile in matrix() {
            let plan = decide(&common::golden_request(&row, profile.caps.clone()));
            assert!(!plan.reasons.is_empty(), "{} on {}", row.id, profile.id);
            assert!(
                !plan.alternatives.is_empty(),
                "{} on {}: {plan:#?}",
                row.id,
                profile.id
            );
        }
    }
}

#[test]
fn the_same_inputs_give_the_same_plan_and_requests_survive_json() {
    for profile in matrix() {
        let req = request(mkv(dv_7(Enhancement::Fel), [truehd_atmos()]), profile.caps);
        assert_eq!(decide(&req), decide(&req));
        let json = serde_json::to_string(&req).unwrap();
        let back: Request = serde_json::from_str(&json).unwrap();
        assert_eq!(back, req);
        let plan = decide(&req);
        let json = serde_json::to_string(&plan).unwrap();
        assert_eq!(serde_json::from_str::<PlaybackPlan>(&json).unwrap(), plan);
    }
}

/// Bad data can't panic the decision. It runs in the app and on the server.
#[test]
fn nonsense_input_gives_a_reasoned_plan_not_a_panic() {
    let weird_video = |t: &mut core_mediainfo::VideoTrack| {
        t.width = 0;
        t.height = 0;
        t.frame_rate = Some(core_mediainfo::Rational::new(0, 0));
        t.level = Some(i32::MAX);
        t.bit_depth = 255;
    };
    let caps = common::devices::device("shield");
    // No versions at all.
    let mut r = request(mkv(h264_1080(), [aac_51()]), caps.clone());
    r.versions.clear();
    let plan = decide(&r);
    assert_eq!(plan.status, PlanStatus::Unplayable);
    assert!(!plan.reasons.is_empty());
    // A choice that matches nothing.
    let mut r = request(mkv(h264_1080(), [aac_51()]), caps.clone());
    r.choice.version = Some("missing".to_owned());
    assert_eq!(decide(&r).status, PlanStatus::Unplayable);
    let mut r = request(mkv(h264_1080(), [aac_51()]), caps.clone());
    r.choice.audio_track = Some(99);
    r.choice.subtitles = SubtitleChoice::Track(99);
    assert_eq!(decide(&r).status, PlanStatus::Ready);
    // A device with no engines.
    let mut empty = caps.clone();
    empty.engines.clear();
    assert_eq!(
        decide(&request(mkv(h264_1080(), [aac_51()]), empty)).status,
        PlanStatus::Unplayable
    );
    // Impossible numbers, on every device.
    for profile in matrix() {
        let mut media = mkv(h264_1080(), [aac_51()]);
        weird_video(&mut media.video[0]);
        media.bit_rate_kbps = Some(u32::MAX);
        media.audio[0].channels = 0;
        let mut r = request(media, profile.caps);
        r.policy.remote_cap_kbps = Some(0);
        r.network.measured_kbps = Some(0);
        assert!(!decide(&r).reasons.is_empty());
    }
    // Sound only, like music.
    let mut music = mkv(h264_1080(), [aac_51()]);
    music.video.clear();
    let plan = decide(&request(music, caps));
    assert_eq!(plan.video, VideoAction::None);
    assert_eq!(plan.expected.picture, Picture::None);
    assert!(matches!(
        plan.audio,
        AudioAction::Copy { .. } | AudioAction::Passthrough { .. }
    ));
}

/// The server's list of abilities gets respected, whatever the device wants.
#[test]
fn a_server_that_cannot_do_it_is_not_asked_to() {
    let caps = common::devices::device("chrome-windows");
    let mut r = request(mkv(common::media::vc1_1080(), [truehd_71()]), caps);
    r.server.video_encoders.clear();
    assert_eq!(decide(&r).status, PlanStatus::Unplayable);
    let mut r = request(
        mp4(h264_1080(), [truehd_71()]),
        common::devices::device("chrome-windows"),
    );
    r.server.audio_encoders = vec![AudioCodec::Opus];
    let plan = decide(&r);
    assert!(matches!(
        plan.audio,
        AudioAction::Transcode {
            codec: AudioCodec::Opus,
            ..
        }
    ));
    let mut r = request(
        mkv(h264_1080(), [aac_51()]),
        common::devices::device("chrome-windows"),
    );
    r.server.remux = false;
    assert_eq!(decide(&r).status, PlanStatus::Unplayable);
}

#[test]
fn prefer_original_audio_stops_the_track_swap() {
    let mut r = request(
        mkv(h264_1080(), [truehd_71(), eac3_51()]),
        common::devices::device("samsung-2025"),
    );
    r.policy.prefer_original_audio = true;
    let plan = decide(&r);
    assert!(
        matches!(plan.audio, AudioAction::Transcode { track: 1, .. }),
        "{plan:#?}"
    );
    assert!(
        plan.alternatives
            .iter()
            .any(|a| a.kind == AlternativeKind::OtherAudioTrack)
    );
}

/// Sanity for plan_checks itself: it must object to a plan that is obviously wrong.
#[test]
fn the_independent_checks_object_to_bad_plans() {
    let r = request(
        mkv(h264_1080(), [truehd_71()]),
        common::devices::device("chrome-windows"),
    );
    let good = decide(&r);
    assert_eq!(plan_checks(&r, &good, decide), Vec::<String>::new());
    let mut bad = good.clone();
    bad.delivery = Delivery::DirectPlay;
    assert!(!plan_checks(&r, &bad, decide).is_empty());
    let mut bad = good.clone();
    bad.audio = AudioAction::Copy { track: 1 };
    assert!(!plan_checks(&r, &bad, decide).is_empty());
    let mut bad = good;
    bad.expected.picture = Picture::DolbyVision;
    assert!(!plan_checks(&r, &bad, decide).is_empty());
}
