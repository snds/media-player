//! CORE-127 / CORE-128: every fake passes its adapter's contract suite, both as a device that
//! has everything and as one that has nothing; and a fake told to break a rule fails it, with
//! that rule named.

use core_sim::adapters::contract::{self, Rule, Violation};
use core_sim::adapters::fakes::*;

fn rules(found: &[Violation]) -> Vec<Rule> {
    found.iter().map(|v| v.rule).collect()
}

#[track_caller]
fn passes(found: Vec<Violation>) {
    assert!(found.is_empty(), "expected a pass, got {found:#?}");
}

#[track_caller]
fn fails_on(rule: Rule, found: Vec<Violation>) {
    assert!(
        rules(&found).contains(&rule),
        "expected a {rule:?} violation, got {found:#?}"
    );
}

const IGNORES_CAPS: Faults = Faults {
    ignores_caps: true,
    calls_back_inside: false,
    double_outcome: false,
    refuses_must_work: false,
};
const CALLS_BACK_INSIDE: Faults = Faults {
    ignores_caps: false,
    calls_back_inside: true,
    double_outcome: false,
    refuses_must_work: false,
};
const DOUBLE_OUTCOME: Faults = Faults {
    ignores_caps: false,
    calls_back_inside: false,
    double_outcome: true,
    refuses_must_work: false,
};
const REFUSES_MUST_WORK: Faults = Faults {
    ignores_caps: false,
    calls_back_inside: false,
    double_outcome: false,
    refuses_must_work: true,
};

#[test]
fn every_fake_passes_its_suite_with_everything_and_with_nothing() {
    passes(contract::player_engine(&FakePlayerEngine::full()));
    passes(contract::player_engine(&FakePlayerEngine::none()));
    passes(contract::display_caps(&FakeDisplayCaps::full()));
    passes(contract::display_caps(&FakeDisplayCaps::none()));
    passes(contract::audio_output_caps(&FakeAudioOutputCaps::full()));
    passes(contract::audio_output_caps(&FakeAudioOutputCaps::none()));
    passes(contract::media_session(&FakeMediaSession::full()));
    passes(contract::media_session(&FakeMediaSession::none()));
    passes(contract::secure_store(&FakeSecureStore::default()));
    passes(contract::file_store(&FakeFileStore::full()));
    passes(contract::file_store(&FakeFileStore::none()));
    passes(contract::network_access(&FakeNetworkAccess::full()));
    passes(contract::network_access(&FakeNetworkAccess::none()));
    passes(contract::background_work(&FakeBackgroundWork::full()));
    passes(contract::background_work(&FakeBackgroundWork::none()));
    passes(contract::launcher_integration(
        &FakeLauncherIntegration::full(),
    ));
    passes(contract::launcher_integration(
        &FakeLauncherIntegration::none(),
    ));
    passes(contract::input_model(&FakeInputModel::full()));
    passes(contract::input_model(&FakeInputModel::none()));
    passes(contract::a11y_bridge(&FakeA11yBridge::full()));
    passes(contract::a11y_bridge(&FakeA11yBridge::none()));
    passes(contract::notifications(&FakeNotifications::full()));
    passes(contract::notifications(&FakeNotifications::none()));
    passes(contract::cast_handoff(&FakeCastHandoff::full()));
    passes(contract::cast_handoff(&FakeCastHandoff::none()));
    passes(contract::entitlements(&FakeEntitlements::full()));
    passes(contract::entitlements(&FakeEntitlements::none()));
    passes(contract::telemetry_sink(&FakeTelemetrySink::full()));
    passes(contract::lifecycle(&FakeLifecycle::full()));
    passes(contract::lifecycle(&FakeLifecycle::none()));
}

#[test]
fn answering_a_call_capabilities_ruled_out_fails() {
    let f = IGNORES_CAPS;
    fails_on(
        Rule::CapsHonoured,
        contract::player_engine(&FakePlayerEngine::none().with_faults(f)),
    );
    fails_on(
        Rule::CapsHonoured,
        contract::display_caps(&FakeDisplayCaps::none().with_faults(f)),
    );
    fails_on(
        Rule::CapsHonoured,
        contract::audio_output_caps(&FakeAudioOutputCaps::none().with_faults(f)),
    );
    fails_on(
        Rule::CapsHonoured,
        contract::media_session(&FakeMediaSession::none().with_faults(f)),
    );
    fails_on(
        Rule::CapsHonoured,
        contract::network_access(&FakeNetworkAccess::none().with_faults(f)),
    );
    fails_on(
        Rule::CapsHonoured,
        contract::background_work(&FakeBackgroundWork::none().with_faults(f)),
    );
    fails_on(
        Rule::CapsHonoured,
        contract::launcher_integration(&FakeLauncherIntegration::none().with_faults(f)),
    );
    fails_on(
        Rule::CapsHonoured,
        contract::a11y_bridge(&FakeA11yBridge::none().with_faults(f)),
    );
    fails_on(
        Rule::CapsHonoured,
        contract::notifications(&FakeNotifications::none().with_faults(f)),
    );
    fails_on(
        Rule::CapsHonoured,
        contract::cast_handoff(&FakeCastHandoff::none().with_faults(f)),
    );
    // A sender listing a target kind it never claimed.
    fails_on(
        Rule::CapsHonoured,
        contract::cast_handoff(&FakeCastHandoff::full().with_faults(f)),
    );
    fails_on(
        Rule::CapsHonoured,
        contract::entitlements(&FakeEntitlements::none().with_faults(f)),
    );
    // One key with two meanings.
    fails_on(
        Rule::Specific,
        contract::input_model(&FakeInputModel::full().with_faults(f)),
    );
}

/// Claims `announce`, but is the fake that has nothing, so it refuses.
struct ClaimsAnnounce(FakeA11yBridge);

impl core_api::A11yBridge for ClaimsAnnounce {
    fn capabilities(&self) -> core_api::A11yCaps {
        core_api::A11yCaps {
            announce: true,
            ..self.0.capabilities()
        }
    }
    fn listen(&self, events: std::sync::Arc<dyn core_api::AdapterEvents>) {
        self.0.listen(events);
    }
    fn settings(&self) -> Result<core_api::A11ySettings, core_api::AdapterError> {
        self.0.settings()
    }
    fn announce(
        &self,
        text: String,
        politeness: core_api::Politeness,
    ) -> Result<(), core_api::AdapterError> {
        self.0.announce(text, politeness)
    }
}

#[test]
fn saying_not_supported_for_a_call_capabilities_allow_fails() {
    let found = contract::a11y_bridge(&ClaimsAnnounce(FakeA11yBridge::none()));
    assert_eq!(rules(&found), vec![Rule::CapsHonoured], "{found:#?}");
    assert!(found[0].detail.contains("announce"), "{found:#?}");
}

#[test]
fn an_event_from_inside_a_call_fails() {
    let f = CALLS_BACK_INSIDE;
    fails_on(
        Rule::NoCallbackInside,
        contract::player_engine(&FakePlayerEngine::full().with_faults(f)),
    );
    fails_on(
        Rule::NoCallbackInside,
        contract::display_caps(&FakeDisplayCaps::full().with_faults(f)),
    );
    fails_on(
        Rule::NoCallbackInside,
        contract::audio_output_caps(&FakeAudioOutputCaps::full().with_faults(f)),
    );
    fails_on(
        Rule::NoCallbackInside,
        contract::network_access(&FakeNetworkAccess::full().with_faults(f)),
    );
    fails_on(
        Rule::NoCallbackInside,
        contract::background_work(&FakeBackgroundWork::full().with_faults(f)),
    );
    fails_on(
        Rule::NoCallbackInside,
        contract::cast_handoff(&FakeCastHandoff::full().with_faults(f)),
    );
    fails_on(
        Rule::NoCallbackInside,
        contract::lifecycle(&FakeLifecycle::full().with_faults(f)),
    );
}

#[test]
fn a_second_outcome_for_the_same_work_fails() {
    let f = DOUBLE_OUTCOME;
    fails_on(
        Rule::OneOutcome,
        contract::player_engine(&FakePlayerEngine::full().with_faults(f)),
    );
    fails_on(
        Rule::OneOutcome,
        contract::display_caps(&FakeDisplayCaps::full().with_faults(f)),
    );
    fails_on(
        Rule::OneOutcome,
        contract::audio_output_caps(&FakeAudioOutputCaps::full().with_faults(f)),
    );
    fails_on(
        Rule::OneOutcome,
        contract::network_access(&FakeNetworkAccess::full().with_faults(f)),
    );
    fails_on(
        Rule::OneOutcome,
        contract::background_work(&FakeBackgroundWork::full().with_faults(f)),
    );
    fails_on(
        Rule::OneOutcome,
        contract::cast_handoff(&FakeCastHandoff::full().with_faults(f)),
    );
    // Lifecycle: Started twice.
    fails_on(
        Rule::Specific,
        contract::lifecycle(&FakeLifecycle::full().with_faults(f)),
    );
}

#[test]
fn refusing_a_call_that_must_always_work_fails() {
    let f = REFUSES_MUST_WORK;
    // restore on a display the app can't control must still work.
    fails_on(
        Rule::MustWork,
        contract::display_caps(&FakeDisplayCaps::none().with_faults(f)),
    );
    fails_on(
        Rule::MustWork,
        contract::media_session(&FakeMediaSession::none().with_faults(f)),
    );
    fails_on(
        Rule::MustWork,
        contract::file_store(&FakeFileStore::full().with_faults(f)),
    );
    fails_on(
        Rule::MustWork,
        contract::background_work(&FakeBackgroundWork::none().with_faults(f)),
    );
    fails_on(
        Rule::MustWork,
        contract::telemetry_sink(&FakeTelemetrySink::full().with_faults(f)),
    );
    fails_on(
        Rule::MustWork,
        contract::secure_store(&FakeSecureStore::with_faults(f)),
    );
}

#[test]
fn bad_facts_and_bad_answers_fail() {
    use core_api::{Durability, FactName, FactSource, FactState, LocalNetworkStatus};
    let mut engine = FakePlayerEngine::full();
    engine.caps.audio.push(FactName {
        name: "dts".into(),
        state: FactState::No,
        source: FactSource::Probe,
    });
    engine.caps.video.push(engine.caps.video[0].clone());
    let found = contract::player_engine(&engine);
    assert_eq!(rules(&found), vec![Rule::Facts, Rule::Facts], "{found:#?}");

    let mut store = FakeFileStore::full();
    store.caps.database.durability = Durability::Temporary;
    fails_on(Rule::Specific, contract::file_store(&store));

    // The full fake answers NotAsked, which a device with no prompt mustn't.
    let mut net = FakeNetworkAccess::full();
    net.caps.local_network_prompt = false;
    let found = contract::network_access(&net);
    assert!(
        found.iter().any(|v| v.rule == Rule::Specific
            && v.detail
                .contains(&format!("{:?}", LocalNetworkStatus::NotAsked))),
        "{found:#?}"
    );
}
