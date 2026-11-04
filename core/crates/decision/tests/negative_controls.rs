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
    Mutant::IgnoreAskFirst,
    Mutant::AlwaysBurnBitmaps,
    Mutant::SilentFelDrop,
    Mutant::IgnoreSignalDv,
    Mutant::SkipSecondTrack,
    Mutant::RewriteP7Always,
    Mutant::AlwaysConvertSubs,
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
        // What the golden table can't show. It sets no policy, no file in the library has two
        // audio tracks, and every matrix engine with DV can signal it.
        let hand_only = matches!(
            mutant,
            Mutant::IgnoreRemoteCap
                | Mutant::IgnoreAskFirst
                | Mutant::SkipSecondTrack
                | Mutant::IgnoreSignalDv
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
