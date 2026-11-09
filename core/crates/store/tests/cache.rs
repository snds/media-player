//! The metadata cache (CORE-031) on every backend: memory, a SQLite file, and the browser's
//! key-value store with a plain map standing in for IndexedDB. Each test runs on all three,
//! with a reopen where the backend has one, and the three must agree.

use core_store::{
    CacheBackend, CacheLimits, CacheOwner, CacheQuery, Change, ChangedItem, KvStore, MemoryCache,
    MetadataCache, SqliteStore,
};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

const ADULT: &str = "prf_adult";
const CHILD: &str = "prf_child";
const LIB: &str = "lib_1";
const OTHER_LIB: &str = "lib_2";

/// A backend and how it restarts.
trait Host {
    type B: CacheBackend;
    fn name(&self) -> &'static str;
    fn fresh(&mut self) -> Self::B;
    /// Close and open again, from only what was written.
    fn reopen(&mut self, b: Self::B) -> Self::B;
}

struct Memory;

impl Host for Memory {
    type B = MemoryCache;
    fn name(&self) -> &'static str {
        "memory"
    }
    fn fresh(&mut self) -> MemoryCache {
        MemoryCache::default()
    }
    fn reopen(&mut self, b: MemoryCache) -> MemoryCache {
        b
    }
}

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Sqlite;

impl Host for Sqlite {
    type B = SqliteStore;
    fn name(&self) -> &'static str {
        "sqlite"
    }
    fn fresh(&mut self) -> SqliteStore {
        let dir: PathBuf = std::env::temp_dir().join(format!(
            "core-store-cache-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        SqliteStore::open(dir.join("store.db")).unwrap()
    }
    fn reopen(&mut self, b: SqliteStore) -> SqliteStore {
        b.reopened().unwrap()
    }
}

#[derive(Default)]
struct Kv {
    saved: BTreeMap<String, String>,
}

impl Host for Kv {
    type B = KvStore;
    fn name(&self) -> &'static str {
        "kv"
    }
    fn fresh(&mut self) -> KvStore {
        self.saved.clear();
        KvStore::new()
    }
    fn reopen(&mut self, mut b: KvStore) -> KvStore {
        b.take_writes().apply_to(&mut self.saved);
        drop(b);
        KvStore::load(self.saved.clone()).unwrap()
    }
}

fn items(library: &str, parent: Option<&str>) -> CacheQuery {
    CacheQuery::LibraryItems {
        library_id: library.to_owned(),
        parent_id: parent.map(str::to_owned),
    }
}

fn item(id: &str) -> CacheQuery {
    CacheQuery::Item {
        item_id: id.to_owned(),
    }
}

fn search(text: &str) -> CacheQuery {
    CacheQuery::Search {
        text: text.to_owned(),
    }
}

fn list(ids: &[&str]) -> String {
    let items: Vec<String> = ids.iter().map(|i| format!(r#"{{"id":"{i}"}}"#)).collect();
    format!(r#"{{"items":[{}]}}"#, items.join(","))
}

fn detail(id: &str, library: &str) -> String {
    format!(r#"{{"id":"{id}","library_id":"{library}","title":"T"}}"#)
}

/// What a test sees: each record as `profile query stale`, oldest-written first.
fn seen(cache: &MetadataCache) -> Vec<String> {
    cache
        .entries()
        .iter()
        .map(|m| format!("{} {} {}", m.profile, m.query.key(), m.stale))
        .collect()
}

/// Runs `test` on every backend and checks they all saw the same.
fn on_every_backend(test: fn(&mut dyn FnMut(Step) -> Vec<String>) -> Vec<String>) {
    fn run<H: Host>(
        mut host: H,
        test: fn(&mut dyn FnMut(Step) -> Vec<String>) -> Vec<String>,
    ) -> Vec<String> {
        let mut b = Some(host.fresh());
        let mut cache = MetadataCache::open(b.as_mut().unwrap(), LIMITS);
        let name = host.name();
        let mut step = |s: Step| -> Vec<String> {
            let backend = b.as_mut().unwrap();
            match s {
                Step::Store(p, q, body, at) => {
                    let out = cache.store(backend, p, &q, &body, at).unwrap();
                    let mut v = vec![format!("changed {}", out.changed)];
                    v.extend(
                        out.evicted
                            .iter()
                            .map(|(p, q)| format!("evicted {p} {}", q.key())),
                    );
                    v
                }
                Step::Read(p, q) => vec![format!(
                    "{:?}",
                    cache
                        .read(backend, p, &q)
                        .unwrap()
                        .map(|c| (c.body, c.fetched_ms, c.stale))
                )],
                Step::Invalidate(change) => cache
                    .invalidate(backend, &change)
                    .unwrap()
                    .iter()
                    .map(|(p, q)| format!("{p} {}", q.key()))
                    .collect(),
                Step::Profile(p) => cache
                    .invalidate_profile(backend, p)
                    .unwrap()
                    .iter()
                    .map(|(p, q)| format!("{p} {}", q.key()))
                    .collect(),
                Step::Forget(p) => cache
                    .forget_profile(backend, p)
                    .unwrap()
                    .iter()
                    .map(|(p, q)| format!("{p} {}", q.key()))
                    .collect(),
                Step::Remove(p, q) => vec![cache.remove(backend, p, &q).unwrap().to_string()],
                Step::Owner(owner) => {
                    cache.set_owner(backend, owner).unwrap();
                    vec![]
                }
                Step::Clear => {
                    cache.clear(backend).unwrap();
                    vec![]
                }
                Step::Reopen => {
                    let reopened = host.reopen(b.take().unwrap());
                    b = Some(reopened);
                    cache = MetadataCache::open(b.as_mut().unwrap(), LIMITS);
                    vec![format!("{:?}", cache.owner())]
                }
                Step::Seen => seen(&cache),
                Step::Bytes => vec![cache.bytes().to_string()],
            }
        };
        let trace = test(&mut step);
        assert!(!trace.is_empty(), "{name}: the test saw nothing");
        trace
    }
    let memory = run(Memory, test);
    let sqlite = run(Sqlite, test);
    let kv = run(Kv::default(), test);
    assert_eq!(memory, sqlite, "memory and SQLite differ");
    assert_eq!(memory, kv, "memory and the key-value store differ");
}

const LIMITS: CacheLimits = CacheLimits {
    max_entries: 6,
    max_bytes: 400,
};

enum Step {
    Store(&'static str, CacheQuery, String, u64),
    Read(&'static str, CacheQuery),
    Invalidate(Change),
    Profile(&'static str),
    Forget(&'static str),
    Remove(&'static str, CacheQuery),
    Owner(Option<CacheOwner>),
    Clear,
    Reopen,
    Seen,
    Bytes,
}

#[test]
fn a_profile_never_reads_another_profiles_answer() {
    on_every_backend(|step| {
        let mut t = vec![];
        t.extend(step(Step::Store(
            ADULT,
            CacheQuery::Home,
            list(&["itm_adult"]),
            10,
        )));
        t.extend(step(Step::Store(
            ADULT,
            item("itm_adult"),
            detail("itm_adult", LIB),
            10,
        )));
        let child_home = step(Step::Read(CHILD, CacheQuery::Home));
        assert_eq!(
            child_home,
            ["None"],
            "the child must not see the grown-up's home"
        );
        assert_eq!(step(Step::Read(CHILD, item("itm_adult"))), ["None"]);
        t.extend(child_home);
        t.extend(step(Step::Store(CHILD, CacheQuery::Home, list(&[]), 11)));
        t.extend(step(Step::Reopen));
        let child = step(Step::Read(CHILD, CacheQuery::Home));
        assert_eq!(child, [format!("{:?}", Some((list(&[]), 11u64, false)))]);
        let adult = step(Step::Read(ADULT, CacheQuery::Home));
        assert_eq!(
            adult,
            [format!("{:?}", Some((list(&["itm_adult"]), 10u64, false)))]
        );
        t.extend(child);
        t.extend(adult);
        t
    });
}

#[test]
fn only_a_real_change_counts_as_changed() {
    on_every_backend(|step| {
        let mut t = vec![];
        let first = step(Step::Store(ADULT, CacheQuery::Home, list(&["a"]), 10));
        assert_eq!(first, ["changed true"]);
        let same = step(Step::Store(ADULT, CacheQuery::Home, list(&["a"]), 20));
        assert_eq!(
            same,
            ["changed false"],
            "the same answer again changes nothing"
        );
        // The age moves on all the same.
        let read = step(Step::Read(ADULT, CacheQuery::Home));
        assert_eq!(read, [format!("{:?}", Some((list(&["a"]), 20u64, false)))]);
        let other = step(Step::Store(ADULT, CacheQuery::Home, list(&["a", "b"]), 30));
        assert_eq!(other, ["changed true"]);
        step(Step::Invalidate(Change::WatchStateChanged));
        let fresh_again = step(Step::Store(ADULT, CacheQuery::Home, list(&["a", "b"]), 40));
        assert_eq!(
            fresh_again,
            ["changed true"],
            "a stale answer made fresh shows the change"
        );
        t.extend(first);
        t.extend(same);
        t.extend(read);
        t.extend(other);
        t.extend(fresh_again);
        t
    });
}

/// Fills one profile with one of each kind of answer.
fn fill(step: &mut dyn FnMut(Step) -> Vec<String>, profile: &'static str) {
    step(Step::Store(
        profile,
        CacheQuery::Libraries,
        list(&[LIB, OTHER_LIB]),
        1,
    ));
    step(Step::Store(
        profile,
        items(LIB, None),
        list(&["itm_show", "itm_film"]),
        1,
    ));
    step(Step::Store(
        profile,
        items(LIB, Some("itm_season")),
        list(&["itm_ep1"]),
        1,
    ));
    step(Step::Store(
        profile,
        item("itm_film"),
        detail("itm_film", LIB),
        1,
    ));
    step(Step::Store(
        profile,
        item("itm_other"),
        detail("itm_other", OTHER_LIB),
        1,
    ));
    step(Step::Store(
        profile,
        CacheQuery::Home,
        list(&["itm_film"]),
        1,
    ));
    step(Step::Store(profile, search("hill"), list(&["itm_film"]), 1));
}

const BIG: CacheLimits = CacheLimits {
    max_entries: 100,
    max_bytes: 100_000,
};

/// As [`on_every_backend`], with room for [`fill`].
fn invalidation(change: Change, expected: &[&str]) {
    fn run<H: Host>(mut host: H, change: &Change) -> Vec<String> {
        let mut b = host.fresh();
        let mut cache = MetadataCache::open(&mut b, BIG);
        for (q, body) in [
            (CacheQuery::Libraries, list(&[LIB, OTHER_LIB])),
            (items(LIB, None), list(&["itm_show", "itm_film"])),
            (items(LIB, Some("itm_season")), list(&["itm_ep1"])),
            (item("itm_film"), detail("itm_film", LIB)),
            (item("itm_other"), detail("itm_other", OTHER_LIB)),
            (CacheQuery::Home, list(&["itm_film"])),
            (search("hill"), list(&["itm_film"])),
        ] {
            cache.store(&mut b, ADULT, &q, &body, 1).unwrap();
        }
        let marked: Vec<String> = cache
            .invalidate(&mut b, change)
            .unwrap()
            .iter()
            .map(|(_, q)| q.key())
            .collect();
        // The marks are kept: a reopen sees the same.
        let mut b = host.reopen(b);
        let cache = MetadataCache::open(&mut b, BIG);
        let stale: Vec<String> = cache
            .entries()
            .iter()
            .filter(|m| m.stale)
            .map(|m| m.query.key())
            .collect();
        assert_eq!(marked, stale, "{}", host.name());
        marked
    }
    let expected: Vec<String> = expected
        .iter()
        .map(|k| match *k {
            "libraries" => CacheQuery::Libraries.key(),
            "items" => items(LIB, None).key(),
            "season" => items(LIB, Some("itm_season")).key(),
            "film" => item("itm_film").key(),
            "other" => item("itm_other").key(),
            "home" => CacheQuery::Home.key(),
            "search" => search("hill").key(),
            k => panic!("{k}"),
        })
        .collect();
    for got in [
        run(Memory, &change),
        run(Sqlite, &change),
        run(Kv::default(), &change),
    ] {
        assert_eq!(got, expected, "{change:?}");
    }
}

#[test]
fn a_renamed_library_marks_only_the_library_list() {
    invalidation(
        Change::LibraryChanged {
            library_id: LIB.to_owned(),
            contents: false,
        },
        &["libraries"],
    );
}

#[test]
fn a_library_whose_folders_changed_marks_everything_in_it_and_the_lists_of_everything() {
    invalidation(
        Change::LibraryChanged {
            library_id: LIB.to_owned(),
            contents: true,
        },
        &["libraries", "items", "season", "film", "home", "search"],
    );
}

#[test]
fn an_updated_item_marks_only_the_answers_that_show_it() {
    invalidation(
        Change::ItemsChanged {
            library_id: LIB.to_owned(),
            items: vec![ChangedItem {
                id: "itm_film".to_owned(),
                parent_id: None,
                added: false,
            }],
        },
        &["items", "film", "home", "search"],
    );
}

#[test]
fn an_added_episode_marks_its_seasons_list_home_and_search() {
    invalidation(
        Change::ItemsChanged {
            library_id: LIB.to_owned(),
            items: vec![ChangedItem {
                id: "itm_ep2".to_owned(),
                parent_id: Some("itm_season".to_owned()),
                added: true,
            }],
        },
        &["season", "home", "search"],
    );
}

#[test]
fn a_scan_ending_marks_its_library_and_the_lists_of_everything() {
    invalidation(
        Change::ScanEnded {
            library_id: OTHER_LIB.to_owned(),
        },
        &["libraries", "other", "home", "search"],
    );
}

#[test]
fn a_watch_state_change_marks_only_home() {
    invalidation(Change::WatchStateChanged, &["home"]);
}

#[test]
fn missed_events_mark_everything() {
    invalidation(
        Change::Everything,
        &[
            "libraries",
            "items",
            "season",
            "film",
            "other",
            "home",
            "search",
        ],
    );
}

#[test]
fn the_oldest_written_go_first_and_the_newest_always_stays() {
    on_every_backend(|step| {
        let mut t = vec![];
        for (n, q) in [
            CacheQuery::Libraries,
            CacheQuery::Home,
            item("a"),
            item("b"),
            item("c"),
            item("d"),
        ]
        .into_iter()
        .enumerate()
        {
            t.extend(step(Step::Store(ADULT, q, list(&["x"]), n as u64)));
        }
        // Refreshing the oldest makes it the newest.
        t.extend(step(Step::Store(
            ADULT,
            CacheQuery::Libraries,
            list(&["x"]),
            10,
        )));
        t.extend(step(Step::Reopen));
        // The seventh answer is over the entry limit: the oldest-written, Home, goes.
        let seventh = step(Step::Store(CHILD, CacheQuery::Home, list(&["y"]), 11));
        assert_eq!(
            seventh,
            [
                "changed true".to_owned(),
                format!("evicted {ADULT} {}", CacheQuery::Home.key())
            ]
        );
        t.extend(seventh);
        // One answer over the byte limit pushes out everything older, but stays itself.
        let huge = format!(r#"{{"items":[],"pad":"{}"}}"#, "z".repeat(500));
        let out = step(Step::Store(ADULT, search("big"), huge.clone(), 12));
        assert_eq!(out.len(), 7, "all six others go: {out:?}");
        assert_eq!(out[1], format!("evicted {ADULT} {}", item("a").key()));
        t.extend(out);
        let left = step(Step::Seen);
        assert_eq!(left, [format!("{ADULT} {} false", search("big").key())]);
        t.extend(left);
        t.extend(step(Step::Bytes));
        t
    });
}

#[test]
fn removing_forgetting_and_clearing_last_through_a_reopen() {
    on_every_backend(|step| {
        let mut t = vec![];
        fill(step, ADULT);
        t.extend(step(Step::Store(CHILD, CacheQuery::Home, list(&[]), 2)));
        t.extend(step(Step::Remove(ADULT, item("itm_film"))));
        t.extend(step(Step::Remove(ADULT, item("itm_film"))));
        t.extend(step(Step::Owner(Some(CacheOwner {
            server_url: "http://a".to_owned(),
            profile: Some(ADULT.to_owned()),
        }))));
        t.extend(step(Step::Reopen));
        t.extend(step(Step::Seen));
        let forgotten = step(Step::Forget(CHILD));
        assert_eq!(forgotten, [format!("{CHILD} {}", CacheQuery::Home.key())]);
        t.extend(forgotten);
        t.extend(step(Step::Profile(ADULT)));
        t.extend(step(Step::Clear));
        let after = step(Step::Reopen);
        assert_eq!(after, ["None"], "the owner is cleared too");
        t.extend(after);
        let empty = step(Step::Seen);
        assert!(empty.is_empty(), "a clear leaves nothing: {empty:?}");
        t.extend(step(Step::Bytes));
        t
    });
}

#[test]
fn a_sign_out_erases_the_cache_on_disk_and_in_the_browser() {
    let mut sqlite = Sqlite.fresh();
    let mut cache = MetadataCache::open(&mut sqlite, BIG);
    cache
        .store(&mut sqlite, ADULT, &CacheQuery::Home, "{}", 1)
        .unwrap();
    cache
        .set_owner(
            &mut sqlite,
            Some(CacheOwner {
                server_url: "http://a".to_owned(),
                profile: Some(ADULT.to_owned()),
            }),
        )
        .unwrap();
    sqlite.erase_everything().unwrap();
    let sqlite = sqlite.reopened().unwrap();
    assert!(sqlite.cache_index().unwrap().is_empty());
    assert_eq!(sqlite.cache_owner().unwrap(), None);

    let mut kv = Kv::default();
    let mut store = kv.fresh();
    let mut cache = MetadataCache::open(&mut store, BIG);
    cache
        .store(&mut store, ADULT, &CacheQuery::Home, "{}", 1)
        .unwrap();
    let mut store = kv.reopen(store);
    assert_eq!(store.cache_index().unwrap().len(), 1);
    store.erase_everything();
    let store = kv.reopen(store);
    assert!(store.cache_index().unwrap().is_empty());
    assert!(
        !kv.saved.keys().any(|k| k.starts_with("cache")),
        "{:?}",
        kv.saved.keys()
    );
}

#[test]
fn a_damaged_cache_entry_costs_the_cache_not_the_sync_state() {
    let mut kv = Kv::default();
    let mut store = kv.fresh();
    core_sync::SyncStore::save_cursor(&mut store, core_sync::Cursor(9)).unwrap();
    let mut cache = MetadataCache::open(&mut store, BIG);
    cache
        .store(&mut store, ADULT, &CacheQuery::Home, "{}", 1)
        .unwrap();
    store.take_writes().apply_to(&mut kv.saved);
    let key = kv
        .saved
        .keys()
        .find(|k| k.starts_with("cache/"))
        .unwrap()
        .clone();
    kv.saved.insert(key, "not json".to_owned());
    let mut store = KvStore::load(kv.saved.clone()).expect("the sync state still loads");
    let cache = MetadataCache::open(&mut store, BIG);
    assert!(cache.entries().is_empty());
    assert_eq!(
        core_sync::SyncStore::load_cursor(&store).unwrap(),
        core_sync::Cursor(9)
    );
    store.take_writes().apply_to(&mut kv.saved);
    assert!(!kv.saved.keys().any(|k| k.starts_with("cache/")));
}
