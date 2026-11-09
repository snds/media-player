//! CORE-031 through the facade, against the fake server: `Catalogue` screens read the metadata
//! cache at once, a refresh changes a screen only when the answer changed, server events mark
//! exactly what they touch, sign-out and a server switch clear it all, and one profile never
//! sees another's cached answers. The last test runs one script on memory, SQLite and the
//! browser's key-value store and checks they show the same.

mod common;

use common::*;
use core_api::{
    Action, CatalogueQuery, Core, CoreConfig, CoreError, KvStart, KvStore, ScreenChange, ScreenId,
    TimeSource, ViewState,
};
use core_api_client::generated::PasswordSignIn;
use core_api_client::{ApiClient, PlainHttp};
use core_sim_server::{
    CHILD_PIN, CHILD_PROFILE_ID, Conditions, Scenario, SimServer, adult_profile_id,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

const LIB: &str = "lib_01J9ZZZZZZZZZZZZZZZZZZZZZZ";
const FILM: &str = "itm_01J9ZZZZZZZZZZZZZZZZZZZZZZ";

/// A clock the test moves by hand, so ages are exact.
#[derive(Clone)]
struct Clock(Arc<AtomicU64>);

impl Clock {
    fn new() -> Clock {
        Clock(Arc::new(AtomicU64::new(1_800_000_000_000)))
    }
    fn wait_secs(&self, secs: u64) {
        self.0.fetch_add(secs * 1000, Ordering::Relaxed);
    }
}

impl TimeSource for Clock {
    fn now_ms(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }
}

fn config() -> CoreConfig {
    CoreConfig {
        install_id: "tv".to_owned(),
        profile_id: "profile".to_owned(),
        app_version: "0.0.1".to_owned(),
        surface: "test".to_owned(),
    }
}

fn token(url: &str) -> String {
    ApiClient::new(url, PlainHttp::default())
        .sign_in_with_password(&PasswordSignIn {
            username: "sam".to_owned(),
            password: "a long passphrase here".to_owned(),
            device_name: "test".to_owned(),
            platform: "test".to_owned(),
            profile_id: None,
        })
        .unwrap()
        .access_token
}

fn home() -> CatalogueQuery {
    CatalogueQuery::Home
}

fn film() -> CatalogueQuery {
    CatalogueQuery::Item {
        item_id: FILM.to_owned(),
    }
}

fn films() -> CatalogueQuery {
    CatalogueQuery::LibraryItems {
        library_id: LIB.to_owned(),
        parent_id: None,
    }
}

fn hill() -> CatalogueQuery {
    CatalogueQuery::Search {
        text: "hill".to_owned(),
    }
}

/// One of each kind of screen.
fn every_query() -> Vec<CatalogueQuery> {
    vec![CatalogueQuery::Libraries, films(), film(), home(), hill()]
}

/// What a `Catalogue` screen shows.
#[derive(Clone, Debug, PartialEq)]
struct Shown {
    body: Option<Value>,
    age_secs: Option<u32>,
    stale: bool,
    problem: Option<&'static str>,
}

fn shown(core: &Core, query: CatalogueQuery) -> Shown {
    match core.snapshot(ScreenId::Catalogue { query }) {
        ViewState::Catalogue {
            body_json,
            age_secs,
            stale,
            problem,
            ..
        } => Shown {
            body: body_json.map(|b| serde_json::from_str(&b).unwrap()),
            age_secs,
            stale,
            problem: problem
                .map(|CoreError::Failed { code, .. }| core_errors::ErrorCode::from(code).id()),
        },
        other => panic!("wrong screen: {other:?}"),
    }
}

fn refresh(core: &Core, query: CatalogueQuery) {
    core.dispatch(Action::RefreshCatalogue { query });
}

/// The `Catalogue` screens named since the last call, each once, in the order first named. A
/// screen may be named twice in one call; the host reads it once.
fn catalogue_changes(core: &Core) -> Vec<CatalogueQuery> {
    let mut out: Vec<CatalogueQuery> = Vec::new();
    for ScreenChange { screen, .. } in core.take_changes() {
        if let ScreenId::Catalogue { query } = screen
            && !out.contains(&query)
        {
            out.push(query);
        }
    }
    out
}

/// Whether the body shows the example film anywhere.
fn shows_film(body: &Option<Value>) -> bool {
    body.as_ref().is_some_and(|b| b.to_string().contains(FILM))
}

fn home_with_title(title: &str) -> Value {
    let mut item = core_sim_server::Spec::embedded().example("Item").unwrap();
    item["title"] = json!(title);
    json!({ "continue_watching": [], "next_up": [], "recently_added": [item] })
}

fn event(kind: &str, member: &str, data: Value) -> String {
    json!({
        "type": kind,
        "version": 1,
        "id": "evt_1",
        "occurred_at_ms": 1_800_000_000_000_i64,
        "data": { member: data },
    })
    .to_string()
}

fn switch(core: &Core, profile_id: &str, pin: Option<&str>) {
    core.dispatch(Action::SwitchProfile {
        profile_id: profile_id.to_owned(),
        pin: pin.map(str::to_owned),
    });
}

#[test]
fn a_screen_reads_the_cache_at_once_with_its_age_then_a_refresh_updates_it() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let dir = TempDir::new("catalogue-first");
    let clock = Clock::new();
    let token = token(sim.url());
    {
        let core = Core::start_in(config(), Box::new(clock.clone()), &dir.0).unwrap();
        use_server(&core, sim.url(), &token);
        // Nothing kept yet.
        assert_eq!(shown(&core, home()).body, None);
        refresh(&core, home());
        assert!(catalogue_changes(&core).contains(&home()));
        assert!(shows_film(&shown(&core, home()).body));
    }
    // A restart, as the app opens again: the answer shows before anything is asked.
    clock.wait_secs(90);
    let core = Core::start_in(config(), Box::new(clock.clone()), &dir.0).unwrap();
    use_server(&core, sim.url(), &token);
    let asked = sim.api.catalogue_requests().len();
    let first = shown(&core, home());
    assert!(shows_film(&first.body), "the cached answer shows at once");
    assert_eq!(first.age_secs, Some(90), "marked with its age");
    assert!(!first.stale);
    assert_eq!(
        sim.api.catalogue_requests().len(),
        asked,
        "a read asks the server nothing"
    );

    // Then the refresh: the server's answer changed, so the screen does.
    sim.api.set_catalogue(
        &adult_profile_id(),
        "/api/v1/home",
        Some(home_with_title("The Quiet Hill, Restored")),
    );
    catalogue_changes(&core);
    refresh(&core, home());
    assert_eq!(catalogue_changes(&core), [home()]);
    let after = shown(&core, home());
    assert!(after.body.unwrap().to_string().contains("Restored"));
    assert_eq!(after.age_secs, Some(0));
    assert!(
        sim.api.violations().is_empty(),
        "{:?}",
        sim.api.violations()
    );
}

#[test]
fn a_refresh_with_the_same_answer_changes_no_screen() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let clock = Clock::new();
    let core = Core::start(config(), Box::new(clock.clone())).unwrap();
    use_server(&core, sim.url(), &token(sim.url()));
    for query in every_query() {
        refresh(&core, query.clone());
        assert_eq!(
            catalogue_changes(&core),
            std::slice::from_ref(&query),
            "the first answer shows"
        );
        clock.wait_secs(30);
        refresh(&core, query.clone());
        assert_eq!(
            catalogue_changes(&core),
            [],
            "nothing changed for {query:?}"
        );
        assert_eq!(
            shown(&core, query).age_secs,
            Some(0),
            "but it was checked just now"
        );
    }
}

#[test]
fn each_server_event_marks_exactly_what_it_touches() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let core = Core::start(config(), Box::new(Clock::new())).unwrap();
    use_server(&core, sim.url(), &token(sim.url()));
    let fill = || {
        for query in every_query() {
            refresh(&core, query);
        }
        catalogue_changes(&core);
        for query in every_query() {
            assert!(!shown(&core, query).stale);
        }
    };
    let stale_after = |text: String| -> Vec<CatalogueQuery> {
        fill();
        core.dispatch(Action::ServerEvent { text });
        let mut changed = catalogue_changes(&core);
        let stale: Vec<CatalogueQuery> = every_query()
            .into_iter()
            .filter(|q| shown(&core, q.clone()).stale)
            .collect();
        changed.sort_by_key(|q| format!("{q:?}"));
        let mut sorted = stale.clone();
        sorted.sort_by_key(|q| format!("{q:?}"));
        assert_eq!(changed, sorted, "exactly the marked screens are told");
        // Each still shows its answer, marked.
        for query in &stale {
            assert!(shown(&core, query.clone()).body.is_some());
        }
        stale
    };
    // A renamed library: only the library list.
    let renamed = stale_after(event(
        "library.changed",
        "library",
        json!({"library_id": LIB, "change": "updated"}),
    ));
    assert_eq!(renamed, [CatalogueQuery::Libraries]);
    // A deleted one: everything in it, and the lists of everything.
    let deleted = stale_after(event(
        "library.changed",
        "library",
        json!({"library_id": LIB, "change": "deleted"}),
    ));
    assert_eq!(deleted, every_query());
    // The film brought up to date: the answers that show it, not the library list.
    let updated = stale_after(event(
        "library.items_changed",
        "items",
        json!({"library_id": LIB, "items": [{"id": FILM, "kind": "movie", "change": "updated"}]}),
    ));
    assert_eq!(updated, [films(), film(), home(), hill()]);
    // Another item added at the top: the list it joins, home and search, not the film.
    let added = stale_after(event(
        "library.items_changed",
        "items",
        json!({"library_id": LIB, "items": [{"id": "itm_new", "kind": "movie", "change": "added"}]}),
    ));
    assert_eq!(added, [films(), home(), hill()]);
    // A running scan marks nothing; one that finished marks its library.
    let running = stale_after(event(
        "library.scan_progressed",
        "scan",
        json!({"library_id": LIB, "state": "running", "files_seen": 1, "files_done": 0}),
    ));
    assert_eq!(running, []);
    let finished = stale_after(event(
        "library.scan_progressed",
        "scan",
        json!({"library_id": LIB, "state": "finished", "files_seen": 1, "files_done": 1}),
    ));
    assert_eq!(finished, every_query());
    // Another library's scan: the library list, and home and search, which show every library.
    let elsewhere = stale_after(event(
        "library.scan_progressed",
        "scan",
        json!({"library_id": "lib_other", "state": "ended", "files_seen": 1, "files_done": 1}),
    ));
    assert_eq!(elsewhere, [CatalogueQuery::Libraries, home(), hill()]);
    // Watch state: home only.
    let watched = stale_after(event(
        "watch_state.changed",
        "watch_state",
        json!({"profile_id": "prf_1", "by_device_id": "dev_2"}),
    ));
    assert_eq!(watched, [home()]);

    // A reconnect: anything may have been missed.
    fill();
    for state in [
        core_api::EventChannelState::Connected,
        core_api::EventChannelState::Reconnecting,
        core_api::EventChannelState::Connected,
    ] {
        core.dispatch(Action::EventChannel { state });
    }
    for query in every_query() {
        assert!(shown(&core, query).stale);
    }
    // A refresh makes one fresh again, and says so.
    catalogue_changes(&core);
    refresh(&core, home());
    assert_eq!(catalogue_changes(&core), [home()]);
    assert!(!shown(&core, home()).stale);
}

#[test]
fn a_missing_item_is_forgotten_and_its_problem_shows() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let core = Core::start(config(), Box::new(Clock::new())).unwrap();
    use_server(&core, sim.url(), &token(sim.url()));
    refresh(&core, film());
    assert!(shown(&core, film()).body.is_some());
    sim.api
        .set_catalogue(&adult_profile_id(), &format!("/api/v1/items/{FILM}"), None);
    refresh(&core, film());
    let gone = shown(&core, film());
    assert_eq!(gone.body, None);
    assert_eq!(gone.problem, Some("ITEM.NOT_FOUND"));
    // A failure that isn't "gone" keeps the answer: the server is the truth, but it's away.
    refresh(&core, home());
    drop(sim);
    refresh(&core, home());
    let away = shown(&core, home());
    assert!(away.body.is_some(), "the cached answer still shows");
    assert_eq!(away.problem, Some("NET.SERVER_UNREACHABLE"));
}

#[test]
fn signing_out_clears_every_cached_answer_on_disk_too() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let dir = TempDir::new("catalogue-sign-out");
    let token = token(sim.url());
    let core = Core::start_in(config(), Box::new(Clock::new()), &dir.0).unwrap();
    use_server(&core, sim.url(), &token);
    for query in every_query() {
        refresh(&core, query);
    }
    catalogue_changes(&core);
    core.dispatch(Action::SignOut {
        forget_unsent: true,
    });
    let mut told = catalogue_changes(&core);
    told.sort_by_key(|q| format!("{q:?}"));
    let mut all = every_query();
    all.sort_by_key(|q| format!("{q:?}"));
    assert_eq!(told, all, "every screen shown is told to read again");
    let again = token_after_sign_out(sim.url());
    use_server(&core, sim.url(), &again);
    for query in every_query() {
        assert_eq!(shown(&core, query.clone()).body, None, "{query:?}");
    }
    drop(core);
    // And nothing comes back with a restart.
    let core = Core::start_in(config(), Box::new(Clock::new()), &dir.0).unwrap();
    use_server(&core, sim.url(), &again);
    for query in every_query() {
        assert_eq!(shown(&core, query).body, None);
    }
    let file = std::fs::read(dir.0.join("sync.sqlite3")).unwrap();
    let needle = FILM.as_bytes();
    assert!(
        !file.windows(needle.len()).any(|w| w == needle),
        "no cached answer is left in the file"
    );
}

fn token_after_sign_out(url: &str) -> String {
    token(url)
}

#[test]
fn another_server_never_shows_the_first_servers_answers() {
    let first = SimServer::start(Scenario::SignedIn, Conditions::none());
    let second = SimServer::start(Scenario::EmptyLibrary, Conditions::none());
    let dir = TempDir::new("catalogue-server-switch");
    let core = Core::start_in(config(), Box::new(Clock::new()), &dir.0).unwrap();
    use_server(&core, first.url(), &token(first.url()));
    refresh(&core, home());
    assert!(shows_film(&shown(&core, home()).body));
    drop(core);
    // Never synced, so the core takes the other server: the first one's answers go.
    let core = Core::start_in(config(), Box::new(Clock::new()), &dir.0).unwrap();
    let second_token = token(second.url());
    use_server(&core, second.url(), &second_token);
    assert_eq!(shown(&core, home()).body, None);
    drop(core);
    let core = Core::start_in(config(), Box::new(Clock::new()), &dir.0).unwrap();
    use_server(&core, first.url(), &token(first.url()));
    assert_eq!(shown(&core, home()).body, None, "cleared, not just hidden");

    // Bound by a sync round, then forgotten: the same.
    core.dispatch(Action::SyncNow);
    refresh(&core, home());
    assert!(shows_film(&shown(&core, home()).body));
    core.dispatch(Action::ForgetServer);
    use_server(&core, second.url(), &second_token);
    assert_eq!(shown(&core, home()).body, None);
}

#[test]
fn a_child_never_sees_a_grown_ups_cached_answers() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let dir = TempDir::new("catalogue-profiles");
    let core = Core::start_in(config(), Box::new(Clock::new()), &dir.0).unwrap();
    let token = token(sim.url());
    use_server(&core, sim.url(), &token);
    for query in every_query() {
        refresh(&core, query);
    }
    assert!(shows_film(&shown(&core, home()).body));
    catalogue_changes(&core);

    switch(&core, CHILD_PROFILE_ID, None);
    assert_eq!(sim.api.profile_of(&token), CHILD_PROFILE_ID);
    let mut told = catalogue_changes(&core);
    told.dedup();
    assert!(told.contains(&home()) && told.contains(&film()));
    for query in every_query() {
        assert_eq!(shown(&core, query.clone()).body, None, "{query:?}");
    }
    // The child's own answers, which don't have the film.
    for query in every_query() {
        refresh(&core, query);
    }
    assert!(!shows_film(&shown(&core, home()).body));
    assert!(shown(&core, home()).body.is_some());
    assert_eq!(shown(&core, film()).body, None);
    assert_eq!(shown(&core, film()).problem, Some("ITEM.NOT_FOUND"));

    // A restart on the child's profile shows the child's answers, not the grown-up's.
    drop(core);
    let core = Core::start_in(config(), Box::new(Clock::new()), &dir.0).unwrap();
    use_server(&core, sim.url(), &token);
    for query in every_query() {
        assert!(!shows_film(&shown(&core, query).body));
    }

    // Leaving needs the PIN. A wrong one changes nothing.
    switch(&core, &adult_profile_id(), Some("0000"));
    assert_eq!(problem_code(&core), Some("AUTH.BAD_CREDENTIALS"));
    assert_eq!(sim.api.profile_of(&token), CHILD_PROFILE_ID);
    assert!(
        shown(&core, home()).body.is_some(),
        "still the child's own answer"
    );
    assert!(!shows_film(&shown(&core, home()).body));
    // The right one goes back to the grown-up's answers, marked stale.
    switch(&core, &adult_profile_id(), Some(CHILD_PIN));
    let back = shown(&core, home());
    assert!(shows_film(&back.body));
    assert!(back.stale, "events for it may have been missed");
    let logs = core.logs_json_lines();
    assert!(!logs.contains(CHILD_PIN), "the PIN never reaches the log");
}

#[test]
fn nothing_cached_shows_while_a_switch_is_on_its_way_even_on_disk() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let dir = TempDir::new("catalogue-mid-switch");
    let core = Arc::new(Core::start_in(config(), Box::new(Clock::new()), &dir.0).unwrap());
    use_server(&core, sim.url(), &token(sim.url()));
    refresh(&core, home());
    assert!(shows_film(&shown(&core, home()).body));
    catalogue_changes(&core);

    let held = sim.api.hold_next("/api/v1/auth/session/profile");
    let switching = {
        let core = Arc::clone(&core);
        std::thread::spawn(move || switch(&core, CHILD_PROFILE_ID, None))
    };
    assert!(held.wait_arrived());
    // The request is at the server, not answered: the grown-up's answer is already hidden.
    assert_eq!(shown(&core, home()).body, None);
    assert!(
        catalogue_changes(&core).contains(&home()),
        "told to read again"
    );
    // And on disk the profile is unknown, so a crash here shows nothing at the next start.
    let file = core_store::SqliteStore::open(dir.0.join("sync.sqlite3")).unwrap();
    let owner = core_store::CacheBackend::cache_owner(&file)
        .unwrap()
        .unwrap();
    assert_eq!(owner.profile, None);
    drop(file);
    held.release();
    switching.join().unwrap();
    assert_eq!(
        shown(&core, home()).body,
        None,
        "the child has nothing cached yet"
    );
}

#[test]
fn an_answer_that_crossed_a_switch_is_kept_for_neither_profile() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let core = Arc::new(Core::start(config(), Box::new(Clock::new())).unwrap());
    let token = token(sim.url());
    use_server(&core, sim.url(), &token);
    switch(&core, CHILD_PROFILE_ID, None);
    refresh(&core, home());
    assert!(!shows_film(&shown(&core, home()).body));

    // The child's refresh is on its way when the grown-up takes over. The server answers it
    // after the switch, so it answers for the grown-up: the film is in it.
    let held = sim.api.hold_next("/api/v1/home");
    let refreshing = {
        let core = Arc::clone(&core);
        std::thread::spawn(move || refresh(&core, CatalogueQuery::Home))
    };
    assert!(held.wait_arrived());
    switch(&core, &adult_profile_id(), Some(CHILD_PIN));
    assert_eq!(sim.api.profile_of(&token), adult_profile_id());
    held.release();
    refreshing.join().unwrap();
    // The late answer wasn't kept as the grown-up's either: it shows nothing new for them.
    let adult = shown(&core, home());
    assert_eq!(adult.body, None, "the late answer is thrown away, not kept");

    // Back on the child's profile, the child's cache is as it was: no film.
    switch(&core, CHILD_PROFILE_ID, None);
    let child = shown(&core, home());
    assert!(child.body.is_some());
    assert!(
        !shows_film(&child.body),
        "the grown-up's answer never reached the child"
    );
    let asked: Vec<(String, String)> = sim.api.catalogue_requests();
    assert!(
        asked.contains(&(adult_profile_id(), "/api/v1/home".to_owned())),
        "the server did answer it for the grown-up: {asked:?}"
    );
}

/// Where one run keeps its state between starts.
#[derive(Clone, Copy, Debug)]
enum Kind {
    Memory,
    Sqlite,
    Kv,
}

struct Device {
    kind: Kind,
    dir: Option<TempDir>,
    map: BTreeMap<String, String>,
    core: Option<Core>,
    clock: Clock,
    url: String,
    token: String,
}

impl Device {
    fn start(&mut self) {
        let time = Box::new(self.clock.clone());
        let core = match self.kind {
            Kind::Memory => Core::start(config(), time),
            Kind::Sqlite => Core::start_in(config(), time, &self.dir.as_ref().unwrap().0),
            Kind::Kv => Core::start_on_kv(
                config(),
                time,
                KvStart::Saved(KvStore::load(self.map.clone()).unwrap()),
            ),
        };
        self.core = Some(core.unwrap());
        self.act(Action::UseServer {
            server_url: self.url.clone(),
            access_token: self.token.clone(),
        });
    }

    fn core(&self) -> &Core {
        self.core.as_ref().unwrap()
    }

    fn act(&mut self, action: Action) {
        self.core().dispatch(action);
        self.core().take_kv_writes().apply_to(&mut self.map);
    }

    /// A restart; memory has none, so it carries on.
    fn restart(&mut self) {
        if matches!(self.kind, Kind::Memory) {
            return;
        }
        self.core = None;
        self.start();
    }

    fn screens(&self) -> Vec<Shown> {
        let screens = every_query()
            .into_iter()
            .map(|q| shown(self.core(), q))
            .collect();
        self.core().take_kv_writes();
        screens
    }
}

/// One script: refreshes, events, profile switches, restarts and a sign-out, on `kind`.
fn script(kind: Kind) -> Vec<(String, Vec<Shown>)> {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let clock = Clock::new();
    let mut d = Device {
        kind,
        dir: matches!(kind, Kind::Sqlite).then(|| TempDir::new("catalogue-cross")),
        map: BTreeMap::new(),
        core: None,
        clock: clock.clone(),
        url: sim.url().to_owned(),
        token: token(sim.url()),
    };
    d.start();
    let mut seen = Vec::new();
    let mut step = |d: &mut Device, what: &str| {
        clock.wait_secs(7);
        seen.push((what.to_owned(), d.screens()));
    };
    for query in every_query() {
        d.act(Action::RefreshCatalogue { query });
    }
    step(&mut d, "filled");
    d.restart();
    step(&mut d, "restarted");
    d.act(Action::ServerEvent {
        text: event(
            "library.items_changed",
            "items",
            json!({"library_id": LIB, "items": [{"id": FILM, "kind": "movie", "change": "updated"}]}),
        ),
    });
    step(&mut d, "film updated");
    d.restart();
    step(&mut d, "restarted stale");
    sim.api.set_catalogue(
        &adult_profile_id(),
        "/api/v1/home",
        Some(home_with_title("Changed")),
    );
    d.act(Action::RefreshCatalogue { query: home() });
    step(&mut d, "home refreshed");
    d.act(Action::SwitchProfile {
        profile_id: CHILD_PROFILE_ID.to_owned(),
        pin: None,
    });
    step(&mut d, "child");
    for query in every_query() {
        d.act(Action::RefreshCatalogue { query });
    }
    step(&mut d, "child filled");
    d.restart();
    step(&mut d, "child restarted");
    d.act(Action::SwitchProfile {
        profile_id: adult_profile_id(),
        pin: Some(CHILD_PIN.to_owned()),
    });
    step(&mut d, "grown-up again");
    d.act(Action::SignOut {
        forget_unsent: true,
    });
    d.token = token(sim.url());
    let token = d.token.clone();
    d.act(Action::UseServer {
        server_url: sim.url().to_owned(),
        access_token: token,
    });
    step(&mut d, "signed out");
    d.restart();
    step(&mut d, "restarted after sign-out");
    assert!(
        sim.api.violations().is_empty(),
        "{:?}",
        sim.api.violations()
    );
    seen
}

#[test]
fn memory_sqlite_and_the_browsers_store_show_the_same() {
    let memory = script(Kind::Memory);
    let sqlite = script(Kind::Sqlite);
    let kv = script(Kind::Kv);
    assert_eq!(memory.len(), sqlite.len());
    assert_eq!(sqlite, kv, "SQLite and the key-value store differ");
    // Memory has no restart: it carries on, so it still shows the last refresh's problem where
    // the others started again without it. Problems aside, all three show the same.
    let answers = |run: &[(String, Vec<Shown>)]| -> Vec<(String, Vec<Shown>)> {
        run.iter()
            .map(|(what, screens)| {
                let screens = screens
                    .iter()
                    .map(|s| Shown {
                        problem: None,
                        ..s.clone()
                    })
                    .collect();
                (what.clone(), screens)
            })
            .collect()
    };
    for (m, s) in answers(&memory).iter().zip(&answers(&sqlite)) {
        assert_eq!(m, s, "memory and the stores on disk differ after {}", m.0);
    }
    // And the script did what it says.
    let at = |what: &str| &memory.iter().find(|(w, _)| w == what).unwrap().1;
    assert!(shows_film(&at("filled")[3].body));
    assert!(at("film updated")[2].stale);
    assert!(
        at("restarted stale")[2].stale,
        "stale marks survive a restart"
    );
    assert_eq!(at("child")[3].body, None);
    assert!(!shows_film(&at("child filled")[3].body));
    assert!(at("grown-up again")[3].stale);
    assert!(at("signed out").iter().all(|s| s.body.is_none()));
    assert!(
        at("restarted after sign-out")
            .iter()
            .all(|s| s.body.is_none())
    );
}
