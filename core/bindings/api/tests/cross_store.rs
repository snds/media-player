//! CORE-119 through the facade: the same seeded script of user actions, syncs, restarts and
//! sign-outs, on two devices that edit the same items, gives the same screens whichever store
//! the core keeps its state in: memory, a SQLite file, or the browser's key-value store with a
//! plain map standing in for IndexedDB. Each store runs against its own fresh fake server, so
//! the servers hand out the same device numbers.
//!
//! A restart is the app starting again: SQLite opens the same file, and the browser's store is
//! loaded from the map alone, as a page reload does. In memory a restart would lose everything
//! by design, so there the core just carries on, and the screens must still match.
//!
//! `core/sim/tests/stores.rs` does the same at the engine level, at far more seeds. CI runs a
//! few seeds here; set `CORE_CROSS_STORE_RUNS` for more.

mod common;

use common::*;
use core_api::{Action, Core, CoreConfig, KvStart, KvStore, ScreenId, TimeSource, ViewState};
use core_api_client::generated::PasswordSignIn;
use core_api_client::{ApiClient, PlainHttp};
use core_sim_server::{Conditions, Scenario, SimServer};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

const ITEMS: [&str; 3] = ["film", "episode", "song"];

/// SplitMix64, as in the simulator, so a seed gives the same script everywhere.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        (z ^ (z >> 31)) % n
    }
}

/// A clock the script moves on by a second at each step, so the stores see the same times.
#[derive(Clone)]
struct ScriptClock(Arc<AtomicU64>);

impl TimeSource for ScriptClock {
    fn now_ms(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }
}

fn config(install: &str) -> CoreConfig {
    CoreConfig {
        install_id: install.to_owned(),
        profile_id: "profile".to_owned(),
        app_version: "0.0.1".to_owned(),
        surface: "test".to_owned(),
    }
}

#[derive(Clone, Copy, Debug)]
enum Kind {
    Memory,
    Sqlite,
    Kv,
}

/// Where one device keeps its state between starts.
enum Keeps {
    Nothing,
    Folder(TempDir),
    Map(BTreeMap<String, String>),
}

struct Device {
    install: &'static str,
    keeps: Keeps,
    core: Option<Core>,
    clock: ScriptClock,
    url: String,
    token: String,
    /// The app has a server and a token for it, so it hands them to the core at each start.
    signed_in: bool,
}

impl Device {
    fn new(kind: Kind, install: &'static str, clock: &ScriptClock, url: &str) -> Device {
        let keeps = match kind {
            Kind::Memory => Keeps::Nothing,
            Kind::Sqlite => Keeps::Folder(TempDir::new("cross-store")),
            Kind::Kv => Keeps::Map(BTreeMap::new()),
        };
        let mut device = Device {
            install,
            keeps,
            core: None,
            clock: clock.clone(),
            url: url.to_owned(),
            token: token(url),
            signed_in: false,
        };
        device.start();
        device
    }

    fn core(&self) -> &Core {
        self.core.as_ref().unwrap()
    }

    fn start(&mut self) {
        let time = Box::new(self.clock.clone());
        let core = match &self.keeps {
            Keeps::Nothing => Core::start(config(self.install), time),
            Keeps::Folder(dir) => Core::start_in(config(self.install), time, &dir.0),
            Keeps::Map(saved) => Core::start_on_kv(
                config(self.install),
                time,
                KvStart::Saved(KvStore::load(saved.clone()).expect("the saved entries load")),
            ),
        };
        self.core = Some(core.unwrap());
        self.written();
    }

    /// What the browser's host does after every call: write what the core handed out.
    fn written(&mut self) {
        if let (Keeps::Map(saved), Some(core)) = (&mut self.keeps, &self.core) {
            core.take_kv_writes().apply_to(saved);
        }
    }

    fn act(&mut self, action: Action) {
        self.core().dispatch(action);
        self.written();
    }

    fn restart(&mut self) {
        if matches!(self.keeps, Keeps::Nothing) {
            return;
        }
        self.written();
        self.core = None;
        self.start();
        if self.signed_in {
            self.use_server();
        }
    }

    fn use_server(&mut self) {
        self.act(Action::UseServer {
            server_url: self.url.clone(),
            access_token: self.token.clone(),
        });
        self.signed_in = true;
    }

    /// A sign-out sends what is unsent first, or refuses and keeps everything. Once it is
    /// done, the app needs a new sign-in before it next syncs.
    fn sign_out(&mut self) {
        self.act(Action::SignOut {
            forget_unsent: false,
        });
        let ViewState::SyncStatus { problem, .. } = self.core().snapshot(ScreenId::SyncStatus)
        else {
            unreachable!()
        };
        if problem.is_none() {
            self.token = token(&self.url);
            self.signed_in = false;
        }
    }

    fn screens(&self) -> Vec<ViewState> {
        let mut screens = vec![self.core().snapshot(ScreenId::SyncStatus)];
        for item in ITEMS {
            screens.push(self.core().snapshot(ScreenId::PlayState {
                item: item.to_owned(),
            }));
        }
        screens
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

/// What both devices showed after one step of the script.
struct Seen {
    at: String,
    /// A device has restarted by now. From here on, memory is not compared: it keeps going
    /// where the others start again, so it can't drop what a restart drops.
    after_a_restart: bool,
    screens: [Vec<ViewState>; 2],
}

/// One run of the script for `seed` on `kind`: every step's screens, on both devices.
fn run(kind: Kind, seed: u64, steps: u32) -> Vec<Seen> {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    let url = sim.url().to_owned();
    let clock = ScriptClock(Arc::new(AtomicU64::new(SystemClock.now_ms())));
    let mut devices = [
        Device::new(kind, "phone", &clock, &url),
        Device::new(kind, "tv", &clock, &url),
    ];
    let mut rng = Rng(seed);
    let mut seen = Vec::new();
    let mut after_a_restart = false;
    for step in 0..steps {
        clock.0.fetch_add(1000, Ordering::Relaxed);
        let d = rng.below(2) as usize;
        let item = ITEMS[rng.below(ITEMS.len() as u64) as usize].to_owned();
        let dev = &mut devices[d];
        // Edits are made offline until the device next syncs, so the two devices conflict.
        let what = match rng.below(100) {
            0..=29 => {
                let position_secs = rng.below(7200) as u32;
                dev.act(Action::ReportProgress {
                    item,
                    position_secs,
                });
                "progress"
            }
            30..=37 => {
                let rating = 1 + rng.below(5) as u8;
                dev.act(Action::SetRating { item, rating });
                "rating"
            }
            38..=43 => {
                dev.act(Action::MarkWatched { item });
                "watched"
            }
            44..=47 => {
                dev.act(Action::MarkUnwatched { item });
                "unwatched"
            }
            48..=50 => {
                dev.act(Action::StartOver { item });
                "start over"
            }
            51..=53 => {
                dev.act(Action::RemoveFromContinueWatching { item });
                "remove"
            }
            54..=74 => {
                dev.use_server();
                dev.act(Action::SyncNow);
                "sync"
            }
            75..=89 => {
                dev.restart();
                after_a_restart = true;
                "restart"
            }
            _ => {
                dev.sign_out();
                "sign-out"
            }
        };
        seen.push(Seen {
            at: format!("step {step} ({what} on device {d})"),
            after_a_restart,
            screens: [devices[0].screens(), devices[1].screens()],
        });
    }
    // Both devices sync twice at the end, so each has the other's last changes.
    for _ in 0..2 {
        for dev in &mut devices {
            dev.use_server();
            dev.act(Action::SyncNow);
        }
    }
    seen.push(Seen {
        at: "the end".to_owned(),
        after_a_restart,
        screens: [devices[0].screens(), devices[1].screens()],
    });
    seen
}

/// The first step where `run` shows something else than `reference`, in words.
fn first_difference(
    kind: &str,
    run: &[Seen],
    reference: &[Seen],
    skip_restarts: bool,
) -> Option<String> {
    assert_eq!(run.len(), reference.len());
    run.iter()
        .zip(reference)
        .find(|(a, b)| a.screens != b.screens && !(skip_restarts && b.after_a_restart))
        .map(|(a, b)| {
            format!(
                "{kind} differs at {}:\n  {kind}: {:?}\n  reference: {:?}",
                a.at, a.screens, b.screens
            )
        })
}

#[test]
fn every_store_shows_the_same_screens_through_restarts_and_sign_outs() {
    let runs: u64 = std::env::var("CORE_CROSS_STORE_RUNS")
        .ok()
        .map_or(4, |v| v.parse().expect("CORE_CROSS_STORE_RUNS"));
    let mut failures = Vec::new();
    let (mut restarts, mut sign_outs) = (0, 0);
    for seed in 0..runs {
        let memory = run(Kind::Memory, seed, 40);
        let sqlite = run(Kind::Sqlite, seed, 40);
        let kv = run(Kind::Kv, seed, 40);
        restarts += sqlite.iter().filter(|s| s.at.contains("restart")).count();
        sign_outs += sqlite.iter().filter(|s| s.at.contains("sign-out")).count();
        for (kind, run) in [("memory", &memory), ("SQLite", &sqlite), ("key-value", &kv)] {
            let [phone, tv] = &run.last().unwrap().screens;
            if phone[1..] != tv[1..] {
                failures.push(format!(
                    "seed {seed} on {kind}: the devices disagree at the end:\n  {:?}\n  {:?}",
                    &phone[1..],
                    &tv[1..]
                ));
            }
        }
        // SQLite against memory until the first restart; the key-value store against SQLite
        // all the way, restarts and sign-outs included.
        failures.extend(
            first_difference("SQLite", &sqlite, &memory, true).map(|f| format!("seed {seed}: {f}")),
        );
        failures.extend(
            first_difference("key-value", &kv, &sqlite, false).map(|f| format!("seed {seed}: {f}")),
        );
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert!(
        restarts > 5 && sign_outs > 2,
        "{restarts} restarts, {sign_outs} sign-outs"
    );
}
