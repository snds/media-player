//! The contract suites (core/05 section 5): what a real adapter must pass, and every fake does.
//!
//! Each suite takes the adapter as the Rust trait from `core_api`, calls everything the contract
//! names, and returns what it broke. An empty list is a pass. The rules checked:
//!
//! - [`Rule::CapsHonoured`]: a call that `capabilities()` rules out answers `NotSupported`, and
//!   a call it allows doesn't.
//! - [`Rule::NoCallbackInside`]: no event comes from inside a call the core made.
//! - [`Rule::OneOutcome`]: long work returns a number, and exactly one outcome follows, in time.
//! - [`Rule::Facts`]: fact lists name each thing once, with a name, and leave out what is No.
//! - [`Rule::MustWork`]: calls the contract says always work (`restore`, `clear`, `cancel`,
//!   `emit`, `free_mib`, a 4 KB secret) do.
//! - [`Rule::Specific`]: one adapter's own rule, such as `Started` coming first.
//!
//! Not checked yet (CORE-128): timing (`Position` at 1–4 Hz, `Ended` exactly once after real
//! playback), `restore` after a simulated crash, events the suite can't cause (`Suspending`,
//! `OsUserChanged`, route changes), a second `listen` replacing the first, and running the suites
//! on device against the Swift, Kotlin and TypeScript adapters.

use core_api::*;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

/// How long an outcome may take in a suite. Fakes take a few milliseconds.
pub const OUTCOME_WAIT: Duration = Duration::from_secs(2);
/// How long a suite waits after an outcome for a second one that shouldn't come.
const QUIET_WAIT: Duration = Duration::from_millis(50);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    CapsHonoured,
    NoCallbackInside,
    OneOutcome,
    Facts,
    MustWork,
    Specific,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Violation {
    pub rule: Rule,
    pub detail: String,
}

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// The core's side of `listen` in a suite: keeps every event, and whether it came from inside a
/// call the suite was making.
#[derive(Debug, Default)]
pub struct Recorder {
    events: Mutex<Vec<(AdapterEvent, bool)>>,
    arrived: Condvar,
    calling: Mutex<Option<ThreadId>>,
}

impl AdapterEvents for Recorder {
    fn on_event(&self, event: AdapterEvent) {
        let inside = *locked(&self.calling) == Some(std::thread::current().id());
        locked(&self.events).push((event, inside));
        self.arrived.notify_all();
    }
}

impl Recorder {
    pub fn events(&self) -> Vec<AdapterEvent> {
        locked(&self.events)
            .iter()
            .map(|(e, _)| e.clone())
            .collect()
    }

    fn count(&self, pred: &dyn Fn(&AdapterEvent) -> bool) -> usize {
        locked(&self.events).iter().filter(|(e, _)| pred(e)).count()
    }

    /// Waits until some event matches, or the time is up.
    fn wait_for(&self, pred: &dyn Fn(&AdapterEvent) -> bool, within: Duration) -> bool {
        let end = Instant::now() + within;
        let mut events = locked(&self.events);
        loop {
            if events.iter().any(|(e, _)| pred(e)) {
                return true;
            }
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            events = self
                .arrived
                .wait_timeout(events, left)
                .unwrap_or_else(|p| p.into_inner())
                .0;
        }
    }
}

/// One suite's state: the adapter's recorder and what it broke so far.
struct Suite {
    name: &'static str,
    rec: Arc<Recorder>,
    found: Vec<Violation>,
}

impl Suite {
    fn new(name: &'static str) -> Suite {
        Suite {
            name,
            rec: Arc::new(Recorder::default()),
            found: Vec::new(),
        }
    }

    fn events(&self) -> Arc<dyn AdapterEvents> {
        self.rec.clone()
    }

    fn fail(&mut self, rule: Rule, detail: String) {
        self.found.push(Violation {
            rule,
            detail: format!("{}: {detail}", self.name),
        });
    }

    /// Makes one call as the core would, noting the thread so an event from inside shows.
    fn call<T>(&self, f: impl FnOnce() -> T) -> T {
        *locked(&self.rec.calling) = Some(std::thread::current().id());
        let out = f();
        *locked(&self.rec.calling) = None;
        out
    }

    /// Checks a gated call against what `capabilities()` said, and gives back its answer.
    fn gated<T>(&mut self, what: &str, allowed: bool, r: Result<T, AdapterError>) -> Option<T> {
        match (allowed, r) {
            (false, Err(AdapterError::NotSupported)) => None,
            (false, _) => {
                self.fail(
                    Rule::CapsHonoured,
                    format!("{what} answered though capabilities() rules it out"),
                );
                None
            }
            (true, Err(AdapterError::NotSupported)) => {
                self.fail(
                    Rule::CapsHonoured,
                    format!("{what} said not supported though capabilities() allows it"),
                );
                None
            }
            (true, Err(AdapterError::Failed { .. })) => None,
            (true, Ok(v)) => Some(v),
        }
    }

    /// A call that must always work.
    fn must<T>(&mut self, what: &str, r: Result<T, AdapterError>) -> Option<T> {
        match r {
            Ok(v) => Some(v),
            Err(e) => {
                self.fail(Rule::MustWork, format!("{what} must always work, got {e}"));
                None
            }
        }
    }

    /// Exactly one outcome for `work`, within [`OUTCOME_WAIT`].
    fn one_outcome(&mut self, what: &str, work: u32) {
        let is_outcome = move |e: &AdapterEvent| match e {
            AdapterEvent::WorkDone { work: w }
            | AdapterEvent::WorkFailed { work: w, .. }
            | AdapterEvent::DisplaySwitched { work: w, .. } => *w == work,
            _ => false,
        };
        if !self.rec.wait_for(&is_outcome, OUTCOME_WAIT) {
            self.fail(
                Rule::OneOutcome,
                format!("{what} (work {work}) had no outcome within {OUTCOME_WAIT:?}"),
            );
            return;
        }
        std::thread::sleep(QUIET_WAIT);
        let n = self.rec.count(&is_outcome);
        if n != 1 {
            self.fail(
                Rule::OneOutcome,
                format!("{what} (work {work}) had {n} outcomes, not one"),
            );
        }
    }

    fn facts(&mut self, what: &str, facts: &[FactName]) {
        let mut seen: Vec<&str> = Vec::new();
        for f in facts {
            if f.name.is_empty() {
                self.fail(Rule::Facts, format!("{what} lists a fact with no name"));
            }
            if f.state == FactState::No {
                self.fail(
                    Rule::Facts,
                    format!("{what} lists {} as No; leave it out", f.name),
                );
            }
            if seen.contains(&f.name.as_str()) {
                self.fail(Rule::Facts, format!("{what} lists {} twice", f.name));
            }
            seen.push(&f.name);
        }
    }

    fn unique<T: PartialEq + std::fmt::Debug>(&mut self, what: &str, items: &[T]) {
        for (i, a) in items.iter().enumerate() {
            if items[..i].contains(a) {
                self.fail(Rule::Specific, format!("{what} lists {a:?} twice"));
            }
        }
    }

    /// Ends the suite: lets late events land, then checks none came from inside a call.
    fn finish(mut self) -> Vec<Violation> {
        std::thread::sleep(QUIET_WAIT);
        let inside: Vec<AdapterEvent> = locked(&self.rec.events)
            .iter()
            .filter(|(_, inside)| *inside)
            .map(|(e, _)| e.clone())
            .collect();
        for e in inside {
            self.fail(
                Rule::NoCallbackInside,
                format!("sent {e:?} from inside a call"),
            );
        }
        self.found
    }
}

pub fn player_engine(a: &dyn PlayerEngine) -> Vec<Violation> {
    let mut s = Suite::new("PlayerEngine");
    let caps = s.call(|| a.capabilities());
    if caps.engine_id.is_empty() {
        s.fail(Rule::Specific, "engine_id is empty".into());
    }
    for (what, list) in [
        ("containers", &caps.containers),
        ("video", &caps.video),
        ("audio", &caps.audio),
        ("subtitles", &caps.subtitles),
    ] {
        s.facts(what, list);
    }
    let events = s.events();
    s.call(|| a.listen(events));
    let load = s.call(|| {
        a.load(EngineLoad {
            url: "file:///fake.mkv".into(),
            start_ms: 0,
        })
    });
    if let Some(work) = s.must("load", load) {
        s.one_outcome("load", work);
    }
    let r = s.call(|| a.play());
    s.must("play", r);
    let r = s.call(|| a.seek(30_000));
    s.must("seek", r);
    let r = s.call(|| a.pause());
    s.must("pause", r);
    let r = s.call(|| a.select_audio("a1".into()));
    s.gated("select_audio", caps.select_tracks, r);
    let r = s.call(|| a.select_subtitle(None));
    s.gated("select_subtitle", caps.select_tracks, r);
    let r = s.call(|| a.set_rate(1.5));
    s.gated("set_rate", caps.set_rate, r);
    let r = s.call(|| a.stop());
    s.must("stop", r);
    s.finish()
}

pub fn display_caps(a: &dyn DisplayCaps) -> Vec<Violation> {
    let mut s = Suite::new("DisplayCaps");
    let caps = s.call(|| a.capabilities());
    s.facts("hdr_accepted", &caps.hdr_accepted);
    let events = s.events();
    s.call(|| a.listen(events));
    // Safe at any time: before any switch, and twice in a row.
    for what in ["restore before any request", "restore again"] {
        let r = s.call(|| a.restore());
        s.must(what, r);
    }
    let can_switch = matches!(
        caps.control,
        DisplayControl::SeamlessOnly | DisplayControl::Full
    );
    let r = s.call(|| {
        a.request(DisplayRequest {
            frame_rate_milli: Some(23_976),
            dynamic_range: Some("hdr10".into()),
        })
    });
    if let Some(work) = s.gated("request", can_switch, r) {
        s.one_outcome("request", work);
    }
    for what in ["restore after a request", "restore again"] {
        let r = s.call(|| a.restore());
        s.must(what, r);
    }
    s.finish()
}

pub fn audio_output_caps(a: &dyn AudioOutputCaps) -> Vec<Violation> {
    let mut s = Suite::new("AudioOutputCaps");
    let caps = s.call(|| a.capabilities());
    s.facts("passthrough", &caps.passthrough);
    let events = s.events();
    s.call(|| a.listen(events));
    for exclusive in [false, true] {
        let allowed = match caps.control {
            AudioControl::NoControl => false,
            AudioControl::Passthrough => !exclusive,
            AudioControl::Exclusive => true,
        };
        let what = if exclusive {
            "prepare (exclusive)"
        } else {
            "prepare"
        };
        let r = s.call(|| {
            a.prepare(AudioRequest {
                passthrough: vec!["eac3".into()],
                exclusive,
            })
        });
        if let Some(work) = s.gated(what, allowed, r) {
            s.one_outcome(what, work);
        }
    }
    s.finish()
}

pub fn media_session(a: &dyn MediaSession) -> Vec<Violation> {
    let mut s = Suite::new("MediaSession");
    let caps = s.call(|| a.capabilities());
    s.unique("commands", &caps.commands);
    let events = s.events();
    s.call(|| a.listen(events));
    let r = s.call(|| {
        a.publish(NowPlaying {
            title: "A film".into(),
            subtitle: None,
            artwork_url: None,
            position_ms: 0,
            duration_ms: Some(5_400_000),
            rate: 1.0,
        })
    });
    s.gated("publish", caps.now_playing, r);
    for what in ["clear", "clear again"] {
        let r = s.call(|| a.clear());
        s.must(what, r);
    }
    s.finish()
}

/// The core's `SecureStore` (CORE-024). It has no `capabilities()` yet: that needs a MAJOR
/// `CORE_ABI` bump, since apps already implement it.
pub fn secure_store(a: &dyn SecureStore) -> Vec<Violation> {
    let mut s = Suite::new("SecureStore");
    let key = || "mp.contract.key".to_owned();
    if a.get(key()).is_some() {
        s.fail(Rule::Specific, "get of a key never set gave a value".into());
    }
    let big = "k".repeat(4096);
    if !a.set(key(), big.clone()) {
        s.fail(Rule::MustWork, "set refused a 4 KB value".into());
    } else if a.get(key()).as_deref() != Some(big.as_str()) {
        s.fail(Rule::Specific, "a 4 KB value didn't round-trip".into());
    }
    if a.set(key(), "second".into()) && a.get(key()).as_deref() != Some("second") {
        s.fail(Rule::Specific, "set didn't replace the value".into());
    }
    a.delete(key());
    if a.get(key()).is_some() {
        s.fail(Rule::Specific, "get after delete gave a value".into());
    }
    a.delete(key());
    s.finish()
}

pub fn file_store(a: &dyn FileStore) -> Vec<Violation> {
    let mut s = Suite::new("FileStore");
    let caps = s.call(|| a.capabilities());
    if caps.database.durability == Durability::Temporary {
        s.fail(
            Rule::Specific,
            "the database location is Temporary; it must last at least until purged".into(),
        );
    }
    let events = s.events();
    s.call(|| a.listen(events));
    let r = s.call(|| a.free_mib());
    s.must("free_mib", r);
    s.finish()
}

pub fn network_access(a: &dyn NetworkAccess) -> Vec<Violation> {
    let mut s = Suite::new("NetworkAccess");
    let caps = s.call(|| a.capabilities());
    let events = s.events();
    s.call(|| a.listen(events));
    let r = s.call(|| a.local_network_status());
    if let Some(status) = s.must("local_network_status", r)
        && !caps.local_network_prompt
        && status != LocalNetworkStatus::NotNeeded
    {
        s.fail(
            Rule::Specific,
            format!("no local-network prompt, but the status is {status:?}, not NotNeeded"),
        );
    }
    let r = s.call(|| a.request_local_network());
    if let Some(work) = s.gated("request_local_network", caps.local_network_prompt, r) {
        s.one_outcome("request_local_network", work);
    }
    let r = s.call(|| a.reachability());
    s.must("reachability", r);
    s.finish()
}

pub fn background_work(a: &dyn BackgroundWork) -> Vec<Violation> {
    let mut s = Suite::new("BackgroundWork");
    let caps = s.call(|| a.capabilities());
    s.unique("kinds", &caps.kinds);
    let events = s.events();
    s.call(|| a.listen(events));
    let mut last = None;
    for kind in [BgKind::Download, BgKind::SyncPush, BgKind::Housekeeping] {
        let what = format!("schedule {kind:?}");
        let r = s.call(|| {
            a.schedule(BgTask {
                kind,
                wifi_only: false,
                charging: false,
                deadline_ms: None,
            })
        });
        if let Some(work) = s.gated(&what, caps.kinds.contains(&kind), r) {
            s.one_outcome(&what, work);
            last = Some(work);
        }
    }
    // Cancel is safe for work that already ended, and for a number never given.
    if let Some(work) = last {
        let r = s.call(|| a.cancel(work));
        s.must("cancel of ended work", r);
    }
    let r = s.call(|| a.cancel(u32::MAX));
    s.must("cancel of unknown work", r);
    s.finish()
}

fn feed() -> BrowseFeed {
    BrowseFeed {
        rows: vec![BrowseRow {
            kind: BrowseRowKind::ContinueWatching,
            items: (0..8)
                .map(|i| BrowseItem {
                    id: format!("item-{i}"),
                    title: format!("Film {i}"),
                    image_url: None,
                    progress: Some(0.5),
                    deep_link: format!("mp://item/{i}"),
                })
                .collect(),
        }],
    }
}

pub fn launcher_integration(a: &dyn LauncherIntegration) -> Vec<Violation> {
    let mut s = Suite::new("LauncherIntegration");
    let caps = s.call(|| a.capabilities());
    let names: Vec<&str> = caps.hooks.iter().map(|h| h.name.as_str()).collect();
    s.unique("hooks", &names);
    let events = s.events();
    s.call(|| a.listen(events));
    // More items than Engage's limit: the adapter trims, it doesn't fail.
    let r = s.call(|| a.publish(feed()));
    s.gated("publish", !caps.hooks.is_empty(), r);
    s.finish()
}

pub fn input_model(a: &dyn InputModel) -> Vec<Violation> {
    let mut s = Suite::new("InputModel");
    let caps = s.call(|| a.capabilities());
    let r = s.call(|| a.key_map());
    if let Some(keys) = s.must("key_map", r) {
        let codes: Vec<u32> = keys.iter().map(|k| k.code).collect();
        s.unique("key_map codes", &codes);
        if caps.back_key.state == FactState::Yes && !keys.iter().any(|k| k.verb == InputVerb::Back)
        {
            s.fail(
                Rule::Specific,
                "back_key is Yes but no key maps to Back".into(),
            );
        }
    }
    let r = s.call(|| a.text_entry_routes());
    if let Some(routes) = s.must("text_entry_routes", r) {
        s.unique("text_entry_routes", &routes);
    }
    s.finish()
}

pub fn a11y_bridge(a: &dyn A11yBridge) -> Vec<Violation> {
    let mut s = Suite::new("A11yBridge");
    let caps = s.call(|| a.capabilities());
    let events = s.events();
    s.call(|| a.listen(events));
    let r = s.call(|| a.settings());
    s.gated("settings", caps.settings, r);
    let r = s.call(|| a.announce("Subtitles on".into(), Politeness::Polite));
    s.gated("announce", caps.announce, r);
    s.finish()
}

pub fn notifications(a: &dyn Notifications) -> Vec<Violation> {
    let mut s = Suite::new("Notifications");
    let caps = s.call(|| a.capabilities());
    let note = || LocalNotification {
        id: "download-1".into(),
        title: "Downloaded".into(),
        body: "A film is ready to watch offline.".into(),
        deep_link: None,
    };
    for what in ["notify", "notify again with the same id"] {
        let r = s.call(|| a.notify(note()));
        s.gated(what, caps.local, r);
    }
    for what in ["cancel", "cancel of an id not showing"] {
        let r = s.call(|| a.cancel("download-1".into()));
        s.gated(what, caps.local, r);
    }
    s.finish()
}

pub fn cast_handoff(a: &dyn CastHandoff) -> Vec<Violation> {
    let mut s = Suite::new("CastHandoff");
    let caps = s.call(|| a.capabilities());
    s.unique("target_kinds", &caps.target_kinds);
    let events = s.events();
    s.call(|| a.listen(events));
    let r = s.call(|| a.targets());
    let targets = s.gated("targets", caps.sender, r).unwrap_or_default();
    for t in &targets {
        if !caps.target_kinds.contains(&t.kind) {
            s.fail(
                Rule::CapsHonoured,
                format!("target {} is a {:?}, not in target_kinds", t.id, t.kind),
            );
        }
    }
    let to = targets
        .first()
        .map_or_else(|| "nobody".into(), |t| t.id.clone());
    let r = s.call(|| a.send("session-1".into(), to.clone()));
    if let Some(work) = s.gated("send", caps.sender, r) {
        s.one_outcome("send", work);
    }
    s.finish()
}

pub fn entitlements(a: &dyn Entitlements) -> Vec<Violation> {
    let mut s = Suite::new("Entitlements");
    let caps = s.call(|| a.capabilities());
    let r = s.call(|| a.current());
    if let Some(current) = s.must("current", r)
        && !caps.store
        && current != Entitlement::Free
    {
        s.fail(
            Rule::CapsHonoured,
            format!("no store, but current() is {current:?}, not Free"),
        );
    }
    s.finish()
}

pub fn telemetry_sink(a: &dyn TelemetrySink) -> Vec<Violation> {
    let mut s = Suite::new("TelemetrySink");
    s.call(|| a.capabilities());
    let r = s.call(|| a.emit(r#"{"kind":"mark","name":"contract"}"#.into()));
    s.must("emit", r);
    s.finish()
}

pub fn lifecycle(a: &dyn Lifecycle) -> Vec<Violation> {
    let mut s = Suite::new("Lifecycle");
    s.call(|| a.capabilities());
    let events = s.events();
    s.call(|| a.listen(events));
    let started = |e: &AdapterEvent| {
        matches!(
            e,
            AdapterEvent::Lifecycle {
                event: LifecycleEvent::Started { .. }
            }
        )
    };
    if !s.rec.wait_for(&started, OUTCOME_WAIT) {
        s.fail(
            Rule::Specific,
            format!("no Started within {OUTCOME_WAIT:?} of listen"),
        );
    } else {
        std::thread::sleep(QUIET_WAIT);
        let all = s.rec.events();
        if !all.first().is_some_and(started) {
            s.fail(Rule::Specific, "the first event isn't Started".into());
        }
        let n = s.rec.count(&started);
        if n != 1 {
            s.fail(Rule::Specific, format!("Started came {n} times, not once"));
        }
    }
    s.finish()
}
