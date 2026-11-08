//! If the tests can't catch a wrong rule, a green run means nothing. Each [`Mutant`] is a mistake
//! the plans warn about. Every one must fail at least one hand-worked case, and also change rows
//! in the golden table. The hand-worked cases were written from the plan, so a mutant they catch
//! is one the suite catches independently of what the code printed.

#[path = "hand_worked.rs"]
mod hand_worked;

use core_decision::*;
use hand_worked::common::devices::matrix;
use hand_worked::common::{CONTROL, Control, golden_request, media, plan_checks};

const ALL: &[Mutant] = &[
    Mutant::TranscodeForContainer,
    Mutant::TranscodeForAudio,
    Mutant::UnknownPassthroughIsYes,
    Mutant::IgnoreDisplay,
    Mutant::PassThroughP7,
    Mutant::P5HasBaseLayer,
    Mutant::IgnoreRemoteCap,
    Mutant::IgnoreTranscodeOff,
    Mutant::IgnoreFailedRoutes,
    Mutant::DropAtmosWhenRepackaging,
    Mutant::IgnoreMatroskaRoute,
    Mutant::SkipAtmosTrack,
    Mutant::AlwaysBurnBitmaps,
    Mutant::SilentFelDrop,
    Mutant::IgnoreSignalDv,
    Mutant::SkipSecondTrack,
    Mutant::RewriteP7Always,
    Mutant::AlwaysConvertSubs,
    Mutant::SendHdr10Blind,
    Mutant::StopWithoutConverter,
    Mutant::IgnoreChainFact,
    Mutant::P5RawWhenNoConverter,
    Mutant::P5ToneMapWithoutReshaper,
    Mutant::HlgToPqWithoutAbility,
    Mutant::KeepHlgAsSdrOnPqScreen,
    Mutant::SilentSubtitleFailure,
    Mutant::SubtitleFailureStopsFilm,
    Mutant::OfferUnconnectedService,
    Mutant::NoWayToTurnSubtitlesOff,
    Mutant::BelieveDvProfileOnWrongCodec,
];

fn hand_worked_failures(mutant: Mutant) -> Vec<String> {
    CONTROL.with(|c| {
        *c.borrow_mut() = Some(Control {
            mutant,
            failed: vec![],
        })
    });
    for (_, section) in hand_worked::SECTIONS {
        section();
    }
    CONTROL.with(|c| c.borrow_mut().take().unwrap().failed)
}

fn golden_changes(mutant: Mutant) -> (usize, usize) {
    let (mut changed, mut caught) = (0, 0);
    for row in media::golden_rows() {
        for profile in matrix() {
            let request = golden_request(&row, profile.caps.clone());
            let right = decide(&request);
            let wrong = decide_with_mutant(&request, mutant);
            let same = right.video == wrong.video
                && right.audio == wrong.audio
                && right.subtitles == wrong.subtitles
                && right.delivery == wrong.delivery
                && right.engine == wrong.engine
                && right.expected == wrong.expected
                && right.reasons == wrong.reasons;
            changed += usize::from(!same);
            let check = |r: &Request| decide_with_mutant(r, mutant);
            caught += usize::from(!plan_checks(&request, &wrong, check).is_empty());
        }
    }
    (changed, caught)
}

#[test]
fn every_wrong_rule_is_caught() {
    let mut escaped = Vec::new();
    eprintln!(
        "{:<26} {:>10} {:>12} {:>16}",
        "wrong rule", "hand cases", "golden rows", "indep. checks"
    );
    for mutant in ALL {
        let hand = hand_worked_failures(*mutant);
        // What the golden table can't show. It sets no policy, reports no failure, no file in the
        // library has two audio tracks that spare a conversion, and every matrix engine with DV
        // can signal it. Its server has every ability, no device there takes HDR10 and not HLG, and
        // none has a chain known to convert. Nothing there stops a subtitle being shown, and no
        // library file names a Dolby Vision profile on the wrong codec.
        let hand_only = matches!(
            mutant,
            Mutant::IgnoreRemoteCap
                | Mutant::IgnoreTranscodeOff
                | Mutant::IgnoreFailedRoutes
                | Mutant::SkipSecondTrack
                | Mutant::IgnoreSignalDv
                | Mutant::StopWithoutConverter
                | Mutant::IgnoreChainFact
                | Mutant::P5RawWhenNoConverter
                | Mutant::P5ToneMapWithoutReshaper
                | Mutant::HlgToPqWithoutAbility
                | Mutant::KeepHlgAsSdrOnPqScreen
                | Mutant::SilentSubtitleFailure
                | Mutant::SubtitleFailureStopsFilm
                | Mutant::OfferUnconnectedService
                | Mutant::NoWayToTurnSubtitlesOff
                | Mutant::BelieveDvProfileOnWrongCodec
        );
        let (changed, caught) = golden_changes(*mutant);
        eprintln!(
            "{:<26} {:>10} {:>12} {:>16}",
            format!("{mutant:?}"),
            hand.len(),
            changed,
            caught
        );
        if hand.is_empty() || (changed == 0 && !hand_only) {
            escaped.push(format!(
                "{mutant:?}: hand cases failed {}, golden rows changed {changed}",
                hand.len()
            ));
        }
    }
    assert!(
        escaped.is_empty(),
        "wrong rules that got through:\n{}",
        escaped.join("\n")
    );
}

/// The control itself has to be live: with no wrong rule, no hand-worked case fails.
#[test]
fn the_shipped_rules_pass_the_same_run() {
    for (name, section) in hand_worked::SECTIONS {
        section();
        eprintln!("{name}: ok");
    }
}

/// Sean's rule has teeth: each wrong rule that drops Atmos breaks the property, and the rule that
/// ships doesn't.
#[test]
fn the_keeps_both_property_notices_atmos_being_dropped() {
    use hand_worked::common::{both_are_possible, keeps_both_problem, request};
    let rows = || {
        media::golden_rows().into_iter().flat_map(|row| {
            matrix()
                .into_iter()
                .map(move |p| (row.media.clone(), p.caps))
        })
    };
    let failures = |mutant: Option<Mutant>| {
        let mut failed = 0;
        let mut applied = 0;
        for (media, caps) in rows() {
            let r = request(media, caps);
            applied += usize::from(both_are_possible(&r));
            let plan = match mutant {
                Some(mutant) => decide_with_mutant(&r, mutant),
                None => decide(&r),
            };
            failed += usize::from(keeps_both_problem(&r, &plan).is_some());
        }
        (failed, applied)
    };
    let (shipped, applied) = failures(None);
    assert_eq!(shipped, 0);
    assert!(applied > 30, "the property only applied to {applied} rows");
    for mutant in [
        Mutant::DropAtmosWhenRepackaging,
        Mutant::IgnoreMatroskaRoute,
        Mutant::SkipAtmosTrack,
    ] {
        let (failed, _) = failures(Some(mutant));
        eprintln!("{mutant:?} fails the property on {failed} of {applied} rows");
        assert!(failed > 0, "{mutant:?} got past the property");
    }
}

/// DR-57's properties have teeth: each rule they exist to stop breaks them, on many plans, and the
/// rule that ships doesn't.
#[test]
fn the_colour_properties_notice_the_wrong_rules() {
    use hand_worked::common::colour_sweep;
    assert_eq!(colour_sweep(decide).problems, Vec::<String>::new());
    for (mutant, says) in [
        (Mutant::SendHdr10Blind, "with a converter available"),
        (Mutant::P5RawWhenNoConverter, "raw base layer"),
        (Mutant::P5HasBaseLayer, "raw base layer"),
        (Mutant::P5ToneMapWithoutReshaper, "no reshaper"),
    ] {
        let sweep = colour_sweep(|r| decide_with_mutant(r, mutant));
        let hits = sweep.problems.iter().filter(|p| p.contains(says)).count();
        eprintln!("{mutant:?} breaks the properties on {hits} plans");
        assert!(hits > 10, "{mutant:?} got past the properties: {hits}");
    }
}

/// DR-58's property has teeth: going back to silence breaks it, and so does stopping the film,
/// offering a service nobody connected, or leaving out turning subtitles off. The rule that ships
/// doesn't.
#[test]
fn the_subtitle_property_notices_the_wrong_rules() {
    use hand_worked::common::subtitle_sweep;
    assert_eq!(subtitle_sweep(decide).problems, Vec::<String>::new());
    for (mutant, says) in [
        (Mutant::SilentSubtitleFailure, "nothing says so"),
        (
            Mutant::SubtitleFailureStopsFilm,
            "stopped a film that plays without them",
        ),
        (Mutant::OfferUnconnectedService, "nobody connected"),
        (
            Mutant::NoWayToTurnSubtitlesOff,
            "no way to turn subtitles off",
        ),
        (Mutant::IgnoreFailedRoutes, "again after it failed"),
    ] {
        let sweep = subtitle_sweep(|r| decide_with_mutant(r, mutant));
        let hits = sweep.problems.iter().filter(|p| p.contains(says)).count();
        eprintln!("{mutant:?} breaks the property on {hits} plans");
        assert!(hits > 10, "{mutant:?} got past the property: {hits}");
    }
}
