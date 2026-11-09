//! Sync after a profile switch (sync rules, section 19), against the shared fake server, which
//! refuses another profile's events with `SYNC.WRONG_PROFILE` as the server does. Each test
//! runs on memory, a SQLite file and the browser's key-value store; the ones that restart the
//! app run on the two that keep anything.
//!
//! The rule: unsent changes go to the server before the switch; what can't go is set aside
//! under its own profile, never sent as another's, and sent when that profile is on again. The
//! log and the cursor start again for each profile; the device number and clock stay.

mod common;

use common::*;
use core_api::{Action, CatalogueQuery, Core, CoreConfig, CoreError, KvStart, KvStore, TimeSource};
use core_api_client::generated::PasswordSignIn;
use core_api_client::{ApiClient, PlainHttp};
use core_sim_server::{CHILD_PIN, CHILD_PROFILE_ID, FakeApi, FakeServer, Reply, Scenario, Seen};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// The grown-up's and the child's numbers in sync events, on the fake.
const ADULT: u64 = 1;
const CHILD: u64 = 7;

#[derive(Clone, Copy, Debug)]
enum Kind {
    Memory,
    Sqlite,
    Kv,
}

const EVERY_STORE: [Kind; 3] = [Kind::Memory, Kind::Sqlite, Kind::Kv];
const STORES_THAT_KEEP: [Kind; 2] = [Kind::Sqlite, Kind::Kv];

fn config(install: &str) -> CoreConfig {
    CoreConfig {
        install_id: install.to_owned(),
        profile_id: "profile".to_owned(),
        app_version: "0.0.1".to_owned(),
        surface: "test".to_owned(),
    }
}

/// The fake's logic behind a network the test can break in two ways.
struct Server {
    api: Arc<FakeApi>,
    server: FakeServer,
    /// Pushes are hung up on, unanswered and unstored.
    cut_pushes: Arc<AtomicBool>,
    /// Asking for a sync device number is hung up on, so a first round can't bind.
    cut_device_ids: Arc<AtomicBool>,
    /// A profile switch is carried out, then its answer lost on the way back.
    lose_switch_answers: Arc<AtomicBool>,
}

impl Server {
    fn start() -> Server {
        let api = Arc::new(FakeApi::new(Scenario::SignedIn));
        let cut_pushes = Arc::new(AtomicBool::new(false));
        let cut_device_ids = Arc::new(AtomicBool::new(false));
        let lose_switch_answers = Arc::new(AtomicBool::new(false));
        let (a, cut, cut_ids, lose) = (
            Arc::clone(&api),
            Arc::clone(&cut_pushes),
            Arc::clone(&cut_device_ids),
            Arc::clone(&lose_switch_answers),
        );
        let server = FakeServer::start(move |_, seen: &Seen| {
            let path = seen.target.split('?').next().unwrap_or_default();
            if cut.load(Ordering::SeqCst) && seen.method == "POST" && path == "/api/v1/sync/events"
            {
                return Reply::HangUp;
            }
            if cut_ids.load(Ordering::SeqCst) && path == "/api/v1/sync/device-ids" {
                return Reply::HangUp;
            }
            let answer = a.answer(seen).into_reply();
            if lose.load(Ordering::SeqCst) && path == "/api/v1/auth/session/profile" {
                return Reply::HangUp;
            }
            answer
        });
        Server {
            api,
            server,
            cut_pushes,
            cut_device_ids,
            lose_switch_answers,
        }
    }

    fn url(&self) -> &str {
        &self.server.url
    }

    /// How many pushes have reached the server so far.
    fn pushes(&self) -> usize {
        self.server
            .seen()
            .iter()
            .filter(|s| s.method == "POST" && s.target.starts_with("/api/v1/sync/events"))
            .count()
    }

    fn token(&self) -> String {
        ApiClient::new(self.url(), PlainHttp::default())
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

    /// Every stored event for `item`, as `(profile number, position)`.
    fn stored(&self, item: &str) -> Vec<(u64, u64)> {
        self.api
            .sync_log()
            .iter()
            .filter(|e| e["item_id"] == item && e["kind"] == "progress")
            .map(|e: &Value| {
                (
                    e["profile_sync_id"].as_u64().unwrap(),
                    e["position_secs"].as_u64().unwrap(),
                )
            })
            .collect()
    }
}

/// Where one device keeps its state between starts.
enum Keeps {
    Nothing,
    Folder(TempDir),
    Map(BTreeMap<String, String>),
}

/// One app on one device, signed in to the server.
struct Device {
    keeps: Keeps,
    core: Option<Core>,
    url: String,
    token: String,
}

impl Device {
    fn new(kind: Kind, server: &Server) -> Device {
        let keeps = match kind {
            Kind::Memory => Keeps::Nothing,
            Kind::Sqlite => Keeps::Folder(TempDir::new("profile-switch")),
            Kind::Kv => Keeps::Map(BTreeMap::new()),
        };
        let mut device = Device {
            keeps,
            core: None,
            url: server.url().to_owned(),
            token: server.token(),
        };
        device.start();
        device
    }

    fn core(&self) -> &Core {
        self.core.as_ref().unwrap()
    }

    fn start(&mut self) {
        let time: Box<dyn TimeSource> = Box::new(SystemClock);
        let core = match &self.keeps {
            Keeps::Nothing => Core::start(config("phone"), time),
            Keeps::Folder(dir) => Core::start_in(config("phone"), time, &dir.0),
            Keeps::Map(saved) => Core::start_on_kv(
                config("phone"),
                time,
                KvStart::Saved(KvStore::load(saved.clone()).expect("the saved entries load")),
            ),
        };
        self.core = Some(core.unwrap());
        use_server(self.core(), &self.url, &self.token);
        self.written();
    }

    /// The browser's host writes what the core changed after each call.
    fn written(&mut self) {
        if let (Keeps::Map(saved), Some(core)) = (&mut self.keeps, &self.core) {
            core.take_kv_writes().apply_to(saved);
        }
    }

    /// The app closes and opens again.
    fn restart(&mut self) {
        self.written();
        self.core = None;
        self.start();
    }

    fn act(&mut self, action: Action) {
        self.core().dispatch(action);
        self.written();
    }

    fn progress(&mut self, item: &str, position_secs: u32) {
        self.act(Action::ReportProgress {
            item: item.to_owned(),
            position_secs,
        });
    }

    fn sync(&mut self) {
        self.act(Action::SyncNow);
    }

    fn switch(&mut self, profile_id: &str, pin: Option<&str>) {
        self.act(Action::SwitchProfile {
            profile_id: profile_id.to_owned(),
            pin: pin.map(str::to_owned),
        });
    }

    /// Asks the server for the home screen, which also learns which profile it is on.
    fn refresh_home(&mut self) {
        self.act(Action::RefreshCatalogue {
            query: CatalogueQuery::Home,
        });
    }

    fn switch_to_child(&mut self) {
        self.switch(CHILD_PROFILE_ID, None);
    }

    fn switch_to_adult(&mut self) {
        self.switch(&core_sim_server::adult_profile_id(), Some(CHILD_PIN));
    }

    fn position(&self, item: &str) -> u32 {
        play(self.core(), item).position_secs
    }

    fn queued(&self) -> u32 {
        status(self.core()).0
    }

    fn problem(&self) -> Option<&'static str> {
        problem_code(self.core())
    }
}

#[test]
fn a_switch_then_sync_works_and_switching_back_picks_up_where_it_was() {
    for kind in EVERY_STORE {
        let server = Server::start();
        let mut phone = Device::new(kind, &server);
        phone.progress("film", 600);
        phone.sync();
        assert_eq!((phone.queued(), phone.problem()), (0, None), "{kind:?}");

        // Not sent yet: the switch sends it first, as the grown-up's.
        phone.progress("film", 700);
        phone.switch_to_child();
        assert_eq!(phone.problem(), None, "{kind:?}");
        assert_eq!(
            server.stored("film"),
            [(ADULT, 600), (ADULT, 700)],
            "{kind:?}: sent before the switch left"
        );
        assert_eq!(
            phone.position("film"),
            0,
            "{kind:?}: the grown-up's history is gone"
        );
        phone.progress("film", 30);
        phone.sync();
        assert_eq!(
            (phone.queued(), phone.problem()),
            (0, None),
            "{kind:?}: the server takes the child's events"
        );
        assert_eq!(phone.position("film"), 30, "{kind:?}");

        phone.switch_to_adult();
        assert_eq!(phone.problem(), None, "{kind:?}");
        phone.sync();
        assert_eq!(phone.problem(), None, "{kind:?}");
        assert_eq!(phone.position("film"), 700, "{kind:?}: back where it was");
        assert_eq!(
            server.stored("film"),
            [(ADULT, 600), (ADULT, 700), (CHILD, 30)],
            "{kind:?}: each profile's own"
        );
        assert_eq!(server.api.violations(), Vec::<String>::new());
    }
}

#[test]
fn unsent_changes_of_the_old_profile_are_neither_lost_nor_sent_as_the_new_one() {
    for kind in EVERY_STORE {
        let server = Server::start();
        let mut phone = Device::new(kind, &server);
        phone.sync();
        phone.progress("film", 600);
        server.cut_pushes.store(true, Ordering::SeqCst);
        phone.switch_to_child();
        assert_eq!(phone.problem(), None, "{kind:?}: the switch itself worked");
        assert_eq!(phone.queued(), 0, "{kind:?}: the child has nothing to send");
        assert_eq!(phone.position("film"), 0, "{kind:?}");
        assert_eq!(server.stored("film"), [], "{kind:?}");

        server.cut_pushes.store(false, Ordering::SeqCst);
        phone.progress("film", 30);
        phone.sync();
        assert_eq!(phone.problem(), None, "{kind:?}");
        assert_eq!(
            server.stored("film"),
            [(CHILD, 30)],
            "{kind:?}: the grown-up's 600 never went as the child's"
        );

        phone.switch_to_adult();
        assert_eq!(phone.queued(), 1, "{kind:?}: the grown-up's change is back");
        assert_eq!(phone.position("film"), 600, "{kind:?}: and shows at once");
        phone.sync();
        assert_eq!((phone.queued(), phone.problem()), (0, None), "{kind:?}");
        assert_eq!(
            server.stored("film"),
            [(CHILD, 30), (ADULT, 600)],
            "{kind:?}: sent as the grown-up's, once that profile was on"
        );
    }
}

#[test]
fn changes_set_aside_survive_a_restart() {
    for kind in STORES_THAT_KEEP {
        let server = Server::start();
        let mut phone = Device::new(kind, &server);
        phone.sync();
        phone.progress("film", 600);
        server.cut_pushes.store(true, Ordering::SeqCst);
        phone.switch_to_child();
        server.cut_pushes.store(false, Ordering::SeqCst);

        phone.restart();
        phone.sync();
        assert_eq!(
            phone.problem(),
            None,
            "{kind:?}: still the child, after a restart"
        );
        assert_eq!(server.stored("film"), [], "{kind:?}");

        phone.switch_to_adult();
        phone.sync();
        assert_eq!(server.stored("film"), [(ADULT, 600)], "{kind:?}");
        assert_eq!(phone.position("film"), 600, "{kind:?}");
    }
}

#[test]
fn signing_out_counts_changes_set_aside_for_another_profile() {
    for kind in EVERY_STORE {
        let server = Server::start();
        let mut phone = Device::new(kind, &server);
        phone.sync();
        phone.progress("film", 600);
        server.cut_pushes.store(true, Ordering::SeqCst);
        phone.switch_to_child();
        server.cut_pushes.store(false, Ordering::SeqCst);

        phone.act(Action::SignOut {
            forget_unsent: false,
        });
        assert_eq!(phone.problem(), Some("CORE.UNSENT_CHANGES"), "{kind:?}");
        let Some(CoreError::Failed { user_text, .. }) = status(phone.core()).1 else {
            panic!("{kind:?}: a problem");
        };
        assert!(
            user_text.contains("1 change hasn't") && user_text.contains("another profile"),
            "{kind:?}: {user_text}"
        );
    }
}

/// The switch reached the server, but its answer was lost. The core can't know which profile
/// it is on, so the next round asks before it pushes: the grown-up's change written meanwhile
/// is set aside, not sent as the child's.
#[test]
fn a_switch_whose_answer_was_lost_is_checked_before_the_next_push() {
    for kind in EVERY_STORE {
        let server = Server::start();
        let mut phone = Device::new(kind, &server);
        phone.sync();
        server.lose_switch_answers.store(true, Ordering::SeqCst);
        phone.switch_to_child();
        server.lose_switch_answers.store(false, Ordering::SeqCst);
        assert!(
            phone.problem().is_some(),
            "{kind:?}: the switch shows as failed"
        );
        assert_eq!(server.api.profile_of(&phone.token), CHILD_PROFILE_ID);

        phone.progress("film", 45);
        phone.sync();
        assert_eq!(
            phone.problem(),
            None,
            "{kind:?}: sync followed the server, so nothing was refused"
        );
        assert_eq!(server.stored("film"), [], "{kind:?}");
        assert_eq!(phone.position("film"), 0, "{kind:?}: the child's view");
    }
}

/// The same after a restart: the doubt is kept in the store, so the first round asks the
/// server before anything goes, and no push is even tried as the grown-up's.
#[test]
fn a_switch_in_doubt_is_still_checked_after_a_restart() {
    for kind in STORES_THAT_KEEP {
        let server = Server::start();
        let mut phone = Device::new(kind, &server);
        phone.sync();
        server.lose_switch_answers.store(true, Ordering::SeqCst);
        phone.switch_to_child();
        server.lose_switch_answers.store(false, Ordering::SeqCst);
        phone.progress("film", 45);
        phone.restart();

        let pushes = server.pushes();
        phone.sync();
        assert_eq!(phone.problem(), None, "{kind:?}");
        assert_eq!(
            server.pushes(),
            pushes,
            "{kind:?}: nothing to send as the child"
        );
        assert_eq!(server.stored("film"), [], "{kind:?}");

        phone.switch_to_adult();
        phone.sync();
        assert_eq!(server.stored("film"), [(ADULT, 45)], "{kind:?}");
    }
}

/// With the doubt gone (a catalogue refresh learned the profile) but sync still on the
/// grown-up's profile, the server's `SYNC.WRONG_PROFILE` is what tells the core. Nothing of
/// the refused batch is stored, and sync moves to the server's profile.
#[test]
fn a_push_refused_as_another_profiles_moves_sync_to_the_servers_profile() {
    for kind in STORES_THAT_KEEP {
        let server = Server::start();
        let mut phone = Device::new(kind, &server);
        phone.sync();
        server.lose_switch_answers.store(true, Ordering::SeqCst);
        phone.switch_to_child();
        server.lose_switch_answers.store(false, Ordering::SeqCst);
        phone.restart();
        phone.refresh_home();

        phone.progress("film", 45);
        let pushes = server.pushes();
        phone.sync();
        assert_eq!(phone.problem(), None, "{kind:?}");
        assert_eq!(server.pushes(), pushes + 1, "{kind:?}: one push, refused");
        assert_eq!(server.stored("film"), [], "{kind:?}");
        assert_eq!(server.api.violations(), Vec::<String>::new());

        // Once the grown-up is on again, the change goes as theirs.
        phone.switch_to_adult();
        phone.sync();
        assert_eq!(server.stored("film"), [(ADULT, 45)], "{kind:?}");
    }
}

/// The same with nothing to push: the first pull brings the child's events. Sync moves to
/// the child and pulls from its start before applying anything, so none is dropped.
#[test]
fn a_pull_of_another_profiles_events_moves_sync_before_applying_them() {
    for kind in STORES_THAT_KEEP {
        let server = Server::start();
        let mut phone = Device::new(kind, &server);
        phone.sync();
        let mut tv = Device::new(Kind::Memory, &server);
        tv.switch_to_child();
        tv.progress("cartoon", 99);
        tv.sync();
        assert_eq!(server.stored("cartoon"), [(CHILD, 99)]);

        server.lose_switch_answers.store(true, Ordering::SeqCst);
        phone.switch_to_child();
        server.lose_switch_answers.store(false, Ordering::SeqCst);
        phone.restart();
        phone.refresh_home();

        phone.sync();
        assert_eq!(phone.problem(), None, "{kind:?}");
        assert_eq!(
            phone.position("cartoon"),
            99,
            "{kind:?}: the child's history arrived"
        );
    }
}

/// Changes made before this device ever synced name no server profile yet. If they can't be
/// sent first, the switch is refused and nothing changes, so they can't count for the child.
#[test]
fn a_switch_is_refused_while_changes_from_before_the_first_sync_are_unsent() {
    for kind in EVERY_STORE {
        let server = Server::start();
        let mut phone = Device::new(kind, &server);
        phone.progress("film", 600);
        server.cut_device_ids.store(true, Ordering::SeqCst);
        phone.switch_to_child();
        assert_eq!(phone.problem(), Some("CORE.UNSENT_CHANGES"), "{kind:?}");
        assert_eq!(
            server.api.profile_of(&phone.token),
            core_sim_server::adult_profile_id(),
            "{kind:?}: the switch never went"
        );
        assert_eq!(phone.position("film"), 600, "{kind:?}");

        server.cut_device_ids.store(false, Ordering::SeqCst);
        phone.sync();
        assert_eq!(server.stored("film"), [(ADULT, 600)], "{kind:?}");
    }
}
