//! Holds for every combination tried, not for chosen examples.

mod common;

use common::devices::matrix;
use common::media::*;
use common::{plan_checks, request};
use core_decision::*;
use core_mediainfo::{AudioCodec, AudioTrack, Container, MediaInfo};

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

/// Sean: "Atmos and Vision should be able to work in the same file so long as the device supports
/// it." For every device and media row, and every shape of file that holds both: if the facts allow
/// both, the plan keeps both, and it never says Atmos was lost.
#[test]
fn if_the_facts_allow_dolby_vision_and_atmos_the_plan_keeps_both() {
    let videos = [
        dv_5(),
        dv_7(Enhancement::Mel),
        dv_7(Enhancement::Fel),
        dv_7(Enhancement::Unknown),
        dv_81(),
        dv_84(),
        dv_10(),
    ];
    let tracks: [&[AudioTrack]; 6] = [
        &[eac3_joc()],
        &[truehd_atmos()],
        &[truehd_atmos(), eac3_joc()],
        &[eac3_joc(), truehd_atmos()],
        &[ac3_51(), truehd_atmos()],
        &[truehd_71(), eac3_joc()],
    ];
    let mut medias: Vec<MediaInfo> = golden_rows().into_iter().map(|r| r.media).collect();
    for video in &videos {
        for set in tracks {
            for mut media in [
                mkv(video.clone(), [aac_51()]),
                mp4(video.clone(), [aac_51()]),
            ] {
                media.audio = set
                    .iter()
                    .enumerate()
                    .map(|(i, t)| {
                        let mut t = t.clone();
                        t.index = u32::try_from(i).unwrap() + 1;
                        t
                    })
                    .collect();
                medias.push(media);
            }
        }
    }
    let mut applied = 0;
    let mut per_device = std::collections::BTreeMap::new();
    let mut bad = Vec::new();
    for profile in matrix() {
        let mut kept = 0;
        for media in &medias {
            let r = request(media.clone(), profile.caps.clone());
            if !common::both_are_possible(&r) {
                continue;
            }
            applied += 1;
            kept += 1;
            let plan = decide(&r);
            if let Some(problem) = common::keeps_both_problem(&r, &plan) {
                bad.push(format!("{} {:?}: {problem}", profile.id, media.audio.len()));
            }
        }
        per_device.insert(profile.id, kept);
    }
    eprintln!("the facts allow both on: {per_device:#?}");
    assert!(
        bad.is_empty(),
        "{}:\n{}",
        bad.len(),
        bad[..bad.len().min(30)].join("\n")
    );
    // Don't let the property go quiet: these devices do keep both, and these can't.
    for keeps in [
        "shield",
        "apple-tv-4k",
        "fire-tv-4k-max",
        "google-tv-streamer",
    ] {
        assert!(per_device[keeps] > 0, "{keeps} never applied");
    }
    for cannot in [
        "samsung-2025",
        "vega-fire-tv",
        "windows-mpv",
        "chrome-windows",
    ] {
        assert_eq!(per_device[cannot], 0, "{cannot} applied");
    }
    assert!(applied > 100, "only {applied}");
}

/// The audit, written out. A new code has to choose, here, whether it stops playback.
#[test]
fn only_codes_that_stop_playback_are_presented() {
    for code in ReasonCode::ALL {
        let stops = matches!(
            code,
            ReasonCode::PolicyTranscodeOff
                | ReasonCode::TranscodeFailed
                | ReasonCode::ServerUnavailable
                | ReasonCode::NoPlayablePath
                | ReasonCode::DvP5NoConverter
        );
        assert_eq!(code.severity().presented(), stops, "{}", code.as_str());
        // DR-58's one exception to DR-55's silence, and it isn't a stop.
        assert_eq!(
            code.severity().subtitle_error_state(),
            *code == ReasonCode::SubsNotShown,
            "{}",
            code.as_str()
        );
        assert_eq!(
            code.severity() == Severity::Admin,
            *code == ReasonCode::CapsAssumed,
            "{}",
            code.as_str()
        );
    }
}

/// Sean: nothing shows unless playback stopped. Every plan, every device, every shape of request.
#[test]
fn only_a_stop_presents_anything() {
    let mut stops = 0;
    for row in golden_rows() {
        for profile in matrix() {
            let good = common::golden_request(&row, profile.caps.clone());
            let mut off = good.clone();
            off.policy.transcode = TranscodeSetting::Off;
            let mut failed = good.clone();
            failed.choice.excluded_routes = vec![
                FailedRoute::VideoEncode {
                    codec: VideoCodec::Hevc,
                },
                FailedRoute::VideoEncode {
                    codec: VideoCodec::H264,
                },
            ];
            let mut away = good.clone();
            away.network.route = Route::Offline;
            for r in [good, off, failed, away] {
                let plan = decide(&r);
                let shown = plan.reasons.iter().filter(|r| r.severity.presented());
                if plan.status == PlanStatus::Ready {
                    assert_eq!(shown.count(), 0, "{} on {}", row.id, profile.id);
                } else {
                    stops += 1;
                    assert!(shown.count() > 0, "{} on {}: {plan:#?}", row.id, profile.id);
                }
            }
        }
    }
    assert!(stops > 100, "only {stops} stops");
}

/// DR-58, for every combination tried: a wanted track that isn't shown has a subtitle error naming
/// it, and playback never stops because of it. A plan is presented as a stop exactly when it can't
/// play (the rule above), and a subtitle error is a different thing.
#[test]
fn a_wanted_subtitle_is_shown_or_has_an_error_and_never_stops_the_film() {
    let sweep = common::subtitle_sweep(decide);
    eprintln!(
        "{} plans: {} shown, {} with a subtitle error ({} offering a service), {} stopped for the film's own reasons",
        sweep.plans, sweep.shown, sweep.errors, sweep.with_service_offers, sweep.stopped
    );
    assert!(
        sweep.problems.is_empty(),
        "{}:\n{}",
        sweep.problems.len(),
        sweep.problems[..sweep.problems.len().min(30)].join("\n")
    );
    // Don't let the property go quiet.
    for (what, seen) in [
        ("shown", sweep.shown),
        ("subtitle errors", sweep.errors),
        ("service offers", sweep.with_service_offers),
        ("stops", sweep.stopped),
    ] {
        assert!(seen > 100, "{what} only happened {seen} times");
    }
}

/// Every subtitle error offers turning subtitles off (Sean, 2026-11-05), on all the sweep's plans and
/// also on files with no other track and nothing connected, or asking for a track that isn't there.
/// `subtitle_problems` says what picking it must do: no error, and the same picture and sound.
#[test]
fn every_subtitle_error_offers_turning_subtitles_off() {
    let sweep = common::subtitle_sweep(decide);
    assert_eq!(sweep.with_off_offer, sweep.errors);
    assert!(sweep.errors > 100, "only {} errors", sweep.errors);

    let (mut errors, mut only_way_out) = (0, 0);
    for row in golden_rows() {
        for profile in matrix() {
            let mut base = common::golden_request(&row, profile.caps.clone());
            base.subtitle_settings.services.clear();
            let tracks: Vec<u32> = row.media.subtitles.iter().map(|s| s.index).collect();
            // A track the file has when it has just the one, otherwise one it doesn't.
            base.choice.subtitles = match tracks.as_slice() {
                [only] => SubtitleChoice::Track(*only),
                _ => SubtitleChoice::Track(99),
            };
            let SubtitleChoice::Track(wanted) = base.choice.subtitles else {
                unreachable!();
            };
            for (name, r) in common::subtitle_variants(&base, wanted) {
                let plan = decide(&r);
                let Some(error) = &plan.subtitle_error else {
                    continue;
                };
                errors += 1;
                let where_ = format!("{} on {}, {name}", row.id, profile.id);
                let last = error.next_steps.last();
                assert!(
                    matches!(last, Some(SubtitleNextStep::TurnSubtitlesOff { .. })),
                    "{where_}: {:?}",
                    error.next_steps
                );
                only_way_out += usize::from(error.next_steps.len() == 1);
                let problems = common::subtitle_problems(&r, &plan, &decide);
                assert_eq!(problems, Vec::<String>::new(), "{where_}");
            }
        }
    }
    // Don't let the property go quiet, and be sure the dead end was really reached.
    assert!(errors > 100, "only {errors} errors");
    assert!(only_way_out > 10, "only {only_way_out} had nothing else");
    eprintln!("{errors} errors with no other track or service, {only_way_out} with only this");
}

/// Connecting a service changes what the error state offers, and nothing about how the film plays.
/// No plan acts on a service, so nothing leaves the server because one is connected.
#[test]
fn connecting_a_service_changes_only_the_offers() {
    let services = vec![ConnectedSubtitleService {
        id: "ai".to_owned(),
        name: "Generator".to_owned(),
        kind: SubtitleServiceKind::AiGenerator,
        abilities: vec![SubtitleServiceAbility::GenerateNow],
    }];
    let mut errors = 0;
    for row in golden_rows() {
        for profile in matrix() {
            let mut plain = common::golden_request(&row, profile.caps.clone());
            plain.server = ServerAbilities::today();
            let mut connected = plain.clone();
            connected.subtitle_settings.services.clone_from(&services);
            let (a, mut b) = (decide(&plain), decide(&connected));
            errors += usize::from(a.subtitle_error.is_some());
            // Without an error there's nothing to offer, whatever is connected.
            if a.subtitle_error.is_none() {
                assert_eq!(a, b, "{} on {}", row.id, profile.id);
                continue;
            }
            b.subtitle_error
                .as_mut()
                .unwrap()
                .next_steps
                .clone_from(&a.subtitle_error.as_ref().unwrap().next_steps);
            assert_eq!(a, b, "{} on {}", row.id, profile.id);
        }
    }
    assert!(errors > 10, "only {errors} errors");
}

/// A request from before DR-58, with no settings in it, still reads.
#[test]
fn a_request_without_subtitle_settings_still_reads() {
    let r = request(
        mkv(h264_1080(), [aac_51()]),
        common::devices::device("shield"),
    );
    let mut json = serde_json::to_value(&r).unwrap();
    json.as_object_mut().unwrap().remove("subtitle_settings");
    let back: Request = serde_json::from_value(json).unwrap();
    assert_eq!(back, r);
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

/// DR-57's two promises, for every combination tried: with an Unknown screen and an Unknown chain,
/// no HDR10-family source goes out unconverted when a converter exists. And on any screen, no plan
/// for profile 5 delivers its raw base layer.
#[test]
fn hdr10_is_never_sent_blind_and_profile_5_is_never_raw() {
    let sweep = common::colour_sweep(decide);
    eprintln!(
        "HDR10 family on an Unknown screen: {} plans, {} converted, {} sent because nothing could convert",
        sweep.hdr10_plans, sweep.hdr10_converted, sweep.hdr10_sent_blind
    );
    eprintln!(
        "No base layer: {} plans, {} converted, {} on Dolby Vision, {} stopped",
        sweep.p5_plans, sweep.p5_converted, sweep.p5_dolby_vision, sweep.p5_stopped
    );
    assert!(
        sweep.problems.is_empty(),
        "{}:\n{}",
        sweep.problems.len(),
        sweep.problems[..sweep.problems.len().min(30)].join("\n")
    );
    // Don't let the properties go quiet. Each outcome has to be reached a good many times.
    for (what, seen) in [
        ("converted HDR10", sweep.hdr10_converted),
        ("HDR10 with nothing to convert it", sweep.hdr10_sent_blind),
        ("profile 5 stopped", sweep.p5_stopped),
        ("profile 5 converted", sweep.p5_converted),
        ("profile 5 on Dolby Vision", sweep.p5_dolby_vision),
    ] {
        assert!(seen > 100, "{what} only happened {seen} times");
    }
}

/// CORE-164: nothing says the chain converts until the device check passes on that platform.
#[test]
fn no_device_claims_the_chain_converts() {
    use core_capabilities::Tri;
    for profile in matrix() {
        let fact = profile.caps.display.converts_hdr_for_sdr;
        assert_eq!(fact.state, Tri::Unknown, "{}", profile.id);
    }
}

/// Sanity for colour_problem itself: it must object to the plans the rule forbids.
#[test]
fn the_colour_check_objects_to_bad_plans() {
    use common::colour_problem;
    let unknown = common::devices::device("unknown-everything");
    let r = request(mkv(hdr10_4k(), [aac_51()]), unknown);
    let good = decide(&r);
    assert_eq!(colour_problem(&r, &good), None);
    let mut blind = good.clone();
    blind.video = VideoAction::Copy;
    blind.expected.picture = Picture::Hdr10;
    assert!(colour_problem(&r, &blind).is_some());

    let r = request(
        mkv(dv_5(), [aac_51()]),
        common::devices::device("samsung-2025"),
    );
    let good = decide(&r);
    assert_eq!(colour_problem(&r, &good), None);
    let mut raw = good.clone();
    raw.video = VideoAction::Copy;
    assert!(colour_problem(&r, &raw).is_some());
    let mut unreshaped = r.clone();
    unreshaped.server.p5_reshape = false;
    assert!(colour_problem(&unreshaped, &good).is_some());
    let mut hlg = request(mkv(hlg_4k(), [aac_51()]), common::devices::device("shield"));
    hlg.server = ServerAbilities::today();
    let mut pq = decide(&hlg);
    pq.expected.picture = Picture::Hdr10;
    assert!(colour_problem(&hlg, &pq).is_some());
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
