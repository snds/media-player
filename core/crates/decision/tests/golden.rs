//! CORE-046: the reference library crossed with the device matrix.
//!
//! **What the table proves.** `tests/golden/decisions.csv` is written by this code, so it can only
//! show that something changed. Nothing in it is correct merely by being there. What checks
//! correctness: `plan_checks` below (rules written apart from the engine, on every row),
//! tests/hand_worked.rs (from the plan's tables) and tests/negative_controls.rs (wrong rules must
//! get caught). Nobody who knows playback has reviewed it yet, and no row ran on a real device.
//!
//! After a deliberate change: `UPDATE_GOLDEN=1 cargo test -p core-decision --test golden`,
//! then read the diff, and bump `DECISION_RULES_VERSION`.

mod common;

use common::devices::{assumed_facts, matrix};
use common::{audio_label, delivery_label, plan_checks, subs_label, video_label};
use core_decision::*;
use std::collections::BTreeMap;
use std::path::PathBuf;

fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

fn table() -> Vec<String> {
    let mut lines = vec![
        "media,facts,device,device_label,status,engine,delivery,step,video,audio,subs,picture,atmos,reasons,alternatives"
            .to_owned(),
    ];
    for row in common::media::golden_rows() {
        for profile in matrix() {
            let request = common::golden_request(&row, profile.caps.clone());
            let plan = decide(&request);
            let reasons: Vec<&str> = plan.reasons.iter().map(|r| r.code.as_str()).collect();
            let alternatives: Vec<String> = plan
                .alternatives
                .iter()
                .map(|a| format!("{:?}", a.kind))
                .collect();
            lines.push(format!(
                "{},{},{},{},{:?},{},{},{},{},{},{},{:?},{},{},{}",
                row.id,
                row.facts,
                profile.id,
                profile.label,
                plan.status,
                plan.engine.as_deref().unwrap_or("-"),
                delivery_label(plan.delivery),
                plan.ladder_step,
                video_label(plan.video),
                audio_label(plan.audio),
                subs_label(plan.subtitles),
                plan.expected.picture,
                plan.expected.atmos,
                reasons.join(" "),
                alternatives.join(" "),
            ));
        }
    }
    lines
}

fn devices_table() -> Vec<String> {
    let mut lines = vec!["device,label,facts_resting_on_our_guess,source".to_owned()];
    for p in matrix() {
        lines.push(format!(
            "{},{},{},{}",
            p.id,
            p.label,
            assumed_facts(&p.caps),
            p.source
        ));
    }
    lines
}

/// What each device would do with each kind of HDR file, with the most a server can do today:
/// no video encoder at all, no reshaper, no rewrite. Once as the device reports its screen, and once
/// with the screen Unknown. Written by this code, like the other table, so it only spots changes.
fn today_table() -> Vec<String> {
    use core_capabilities::{Fact, HdrFormat, Provenance, Tri};
    const SOURCES: &[&str] = &[
        "H-HDR10",
        "H-HDR10P",
        "DV-P81",
        "DV-P7-MEL-PLUMB",
        "H-HLG",
        "DV-P84",
        "DV-P5",
    ];
    let mut lines =
        vec!["media,device,screen,status,engine,delivery,video,picture,presented".to_owned()];
    for row in common::media::golden_rows() {
        if !SOURCES.contains(&row.id.as_str()) {
            continue;
        }
        for profile in matrix() {
            let mut unknown = profile.caps.clone();
            unknown.display.hdr_accepted = [
                HdrFormat::Hdr10,
                HdrFormat::Hdr10Plus,
                HdrFormat::Hlg,
                HdrFormat::DolbyVision,
            ]
            .map(|f| Fact::new(f, Tri::Unknown, Provenance::Probe))
            .to_vec();
            for (screen, caps) in [("reported", profile.caps.clone()), ("unknown", unknown)] {
                let mut request = common::golden_request(&row, caps);
                request.server = ServerAbilities::today();
                let plan = decide(&request);
                let presented: Vec<&str> = plan
                    .reasons
                    .iter()
                    .filter(|r| r.severity.presented())
                    .map(|r| r.code.as_str())
                    .collect();
                lines.push(format!(
                    "{},{},{screen},{:?},{},{},{},{:?},{}",
                    row.id,
                    profile.id,
                    plan.status,
                    plan.engine.as_deref().unwrap_or("-"),
                    delivery_label(plan.delivery),
                    video_label(plan.video),
                    plan.expected.picture,
                    presented.join(" "),
                ));
            }
        }
    }
    lines
}

/// DR-58: what each subtitle row does when something stands in the way. The other tables hardly reach
/// this: their server has every ability. Written by this code too, so it only spots changes.
fn subtitle_errors_table() -> Vec<String> {
    let mut lines =
        vec!["media,device,case,status,engine,subs,video,error_track,why,next_steps".to_owned()];
    let connected = vec![
        ConnectedSubtitleService {
            id: "lib".to_owned(),
            name: "Library".to_owned(),
            kind: SubtitleServiceKind::Library,
            abilities: vec![SubtitleServiceAbility::Search],
        },
        ConnectedSubtitleService {
            id: "ai".to_owned(),
            name: "Generator".to_owned(),
            kind: SubtitleServiceKind::AiGenerator,
            abilities: vec![
                SubtitleServiceAbility::GenerateNow,
                SubtitleServiceAbility::AddToQueue,
            ],
        },
    ];
    for row in common::media::golden_rows() {
        if !row.id.starts_with("S-") {
            continue;
        }
        let track = row.media.subtitles.first().map_or(0, |s| s.index);
        for profile in matrix() {
            let base = common::golden_request(&row, profile.caps.clone());
            let changed = |change: &dyn Fn(&mut Request)| {
                let mut r = base.clone();
                change(&mut r);
                r
            };
            let cases = [
                (
                    "server-today",
                    changed(&|r| r.server = ServerAbilities::today()),
                ),
                (
                    "transcoding-off",
                    changed(&|r| r.policy.transcode = TranscodeSetting::Off),
                ),
                ("offline", changed(&|r| r.network.route = Route::Offline)),
                (
                    "drawing-failed",
                    changed(&|r| {
                        r.choice.excluded_routes = vec![FailedRoute::SubtitleRender { track }]
                    }),
                ),
                (
                    "every-way-failed",
                    changed(&|r| {
                        r.choice.excluded_routes = vec![
                            FailedRoute::SubtitleRender { track },
                            FailedRoute::SubtitleConvert { track },
                            FailedRoute::SubtitleBurnIn { track },
                        ]
                    }),
                ),
                (
                    "every-way-failed-services",
                    changed(&|r| {
                        r.choice.excluded_routes = vec![
                            FailedRoute::SubtitleRender { track },
                            FailedRoute::SubtitleConvert { track },
                            FailedRoute::SubtitleBurnIn { track },
                        ];
                        r.subtitle_settings.services.clone_from(&connected);
                    }),
                ),
            ];
            for (name, request) in cases {
                let plan = decide(&request);
                let error = plan.subtitle_error.as_ref();
                let steps: Vec<String> = error
                    .iter()
                    .flat_map(|e| e.next_steps.iter().map(common::next_step_label))
                    .collect();
                lines.push(format!(
                    "{},{},{name},{:?},{},{},{},{},{},{}",
                    row.id,
                    profile.id,
                    plan.status,
                    plan.engine.as_deref().unwrap_or("-"),
                    subs_label(plan.subtitles),
                    video_label(plan.video),
                    error.map_or("-".to_owned(), |e| e.track.to_string()),
                    error.map_or("-", |e| e.problem.as_str()),
                    steps.join(" "),
                ));
            }
        }
    }
    lines
}

fn compare_or_update(name: &str, lines: &[String]) {
    let path = golden_dir().join(name);
    let text = lines.join("\n") + "\n";
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::create_dir_all(golden_dir()).unwrap();
        std::fs::write(&path, text).unwrap();
        return;
    }
    let saved = std::fs::read_to_string(&path).unwrap_or_default();
    let changed: Vec<String> = saved
        .lines()
        .zip(lines)
        .filter(|(a, b)| a != b)
        .take(5)
        .map(|(a, b)| format!("- {a}\n+ {b}"))
        .collect();
    assert!(
        saved == text,
        "{name} differs ({} saved lines, {} now). Read tests/golden.rs before updating.\n{}",
        saved.lines().count(),
        lines.len(),
        changed.join("\n")
    );
}

#[test]
fn table_matches_what_is_saved() {
    compare_or_update("decisions.csv", &table());
    compare_or_update("devices.csv", &devices_table());
    compare_or_update("today.csv", &today_table());
    compare_or_update("subtitle_errors.csv", &subtitle_errors_table());
}

/// Rules written apart from the engine, on every row of the cross.
#[test]
fn every_row_passes_the_independent_checks() {
    let mut rows = 0;
    let mut bad = Vec::new();
    for row in common::media::golden_rows() {
        for profile in matrix() {
            let request = common::golden_request(&row, profile.caps.clone());
            let plan = decide(&request);
            for problem in plan_checks(&request, &plan, decide) {
                bad.push(format!("{} on {}: {problem}", row.id, profile.id));
            }
            rows += 1;
        }
    }
    assert!(
        bad.is_empty(),
        "{} problems:\n{}",
        bad.len(),
        bad[..bad.len().min(40)].join("\n")
    );
    assert!(rows >= 800, "only {rows} rows");
    eprintln!("checked {rows} rows");
}

/// A manifest row that isn't here has to be excluded out loud.
#[test]
fn every_manifest_row_is_accounted_for() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../research/reference-media/manifest.csv");
    let manifest: Vec<BTreeMap<String, String>> = csv::Reader::from_path(path)
        .unwrap()
        .deserialize()
        .map(Result::unwrap)
        .collect();
    let in_table: Vec<String> = common::media::golden_rows()
        .into_iter()
        .map(|r| r.id)
        .collect();
    // No facts to plan from: real pictures not downloaded, sidecars, a broken file, music.
    const LEFT_OUT: &[&str] = &[
        "V-REAL-1080",
        "V-REAL-4K",
        "V-REAL-CREDITS",
        "V-REAL-RAW",
        "H-HDR10-REAL",
        "H-HLG-REAL",
        "H-HDR10P-REAL",
        "DV-P5-STREAM",
        "DV-VENDOR",
        "DV-P81-MASTER",
        "A-REAL-MUSIC",
        "C-BROKEN-MOOV",
        "S-CEA608-SCC",
        "S-CEA608-EMBED",
    ];
    for row in manifest {
        let id = &row["id"];
        assert!(
            in_table.contains(id) || LEFT_OUT.contains(&id.as_str()),
            "{id} is neither in the table nor left out on purpose"
        );
    }
}

#[test]
fn the_matrix_has_both_labels_and_says_what_it_guessed() {
    let profiles = matrix();
    for p in &profiles {
        assert!(matches!(p.label, "documented" | "assumed"), "{}", p.id);
        assert!(!p.source.is_empty(), "{}", p.id);
    }
    assert!(profiles.iter().any(|p| p.label == "assumed"));
    assert!(
        assumed_facts(
            &profiles
                .iter()
                .find(|p| p.id == "apple-tv-4k")
                .unwrap()
                .caps
        ) > 0
    );
}

/// Stops the reason list drifting from the plan's table.
#[test]
fn every_code_in_the_plan_exists_and_every_code_is_reached() {
    let doc = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../engineering/core/02-playback-core.md");
    let doc = std::fs::read_to_string(doc).unwrap();
    let section = doc
        .split("### 3.3 Reason codes")
        .nth(1)
        .unwrap()
        .split("### 3.4")
        .next()
        .unwrap();
    let mut found = 0;
    for line in section.lines().filter(|l| l.starts_with("| `")) {
        let code = line.trim_start_matches("| `").split('`').next().unwrap();
        assert!(
            ReasonCode::ALL.iter().any(|c| c.as_str() == code),
            "{code} isn't in the enum"
        );
        found += 1;
    }
    assert!(found >= 20, "only read {found} codes from the plan");

    let lines = table().join("\n");
    let hand_only = [
        ReasonCode::NetworkRemoteCap,
        ReasonCode::NetworkThroughputLow,
        ReasonCode::PolicyGuestLimit,
        ReasonCode::EngineFallback,
        ReasonCode::RouteFallback,
        ReasonCode::PolicyTranscodeOff,
        ReasonCode::TranscodeFailed,
        ReasonCode::PolicyQualityLimit,
        ReasonCode::ServerUnavailable,
        ReasonCode::SubsNotShown,
        ReasonCode::UserRequested,
        ReasonCode::NoPlayablePath,
        ReasonCode::RateMismatchDisplayFixed,
        ReasonCode::AudioAlternateTrack,
        ReasonCode::DvP5NoConverter,
        ReasonCode::HlgConvertedPq,
        ReasonCode::MediaPqInferred,
    ];
    let unreached: Vec<&str> = ReasonCode::ALL
        .iter()
        .filter(|c| !hand_only.contains(c) && !lines.contains(c.as_str()))
        .map(|c| c.as_str())
        .collect();
    assert!(
        unreached.is_empty(),
        "never produced by the table: {unreached:?}"
    );
}
