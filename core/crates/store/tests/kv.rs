//! The browser's key-value store (CORE-118) beyond the shared contract: what it refuses to
//! load, what a sign-out writes, and how writes that failed are tried again.

use core_store::{KvStore, KvWrites};
use core_sync::{Change, ClockState, DeviceId, Event, EventId, Hlc, Payload, ProfileId, SyncStore};
use std::collections::BTreeMap;

fn clock(device: u64, next_seq: u64) -> ClockState {
    ClockState {
        device: DeviceId(device),
        hlc: Hlc {
            wall_ms: 1_800_000_000_000,
            counter: 1,
        },
        next_seq,
    }
}

fn progress(device: u64, seq: u64, position_secs: u32) -> Event {
    Event {
        id: EventId {
            device: DeviceId(device),
            seq,
        },
        hlc: Hlc {
            wall_ms: 1_800_000_000_000 + seq,
            counter: 0,
        },
        profile: ProfileId(1),
        payload: Payload::Item {
            item: "film".into(),
            change: Change::Progress { position_secs },
        },
    }
}

/// A store with one queued event and a clock, written out to a map.
fn saved() -> BTreeMap<String, String> {
    let mut store = KvStore::new();
    store
        .commit_local(&[progress(7, 0, 60)], &clock(7, 1))
        .unwrap();
    let mut map = BTreeMap::new();
    store.take_writes().apply_to(&mut map);
    map
}

fn refused(map: BTreeMap<String, String>) -> String {
    KvStore::load(map).unwrap_err().detail
}

#[test]
fn nothing_saved_loads_as_a_new_store_that_records_its_format() {
    let mut store = KvStore::load(Vec::new()).unwrap();
    assert_eq!(store.load_clock().unwrap(), None);
    let writes = store.take_writes();
    assert_eq!(writes.entries.get("format"), Some(&Some("1".to_owned())));
}

#[test]
fn damaged_entries_are_refused_never_half_loaded() {
    let mut bad_json = saved();
    bad_json.insert("clock".to_owned(), "not json".to_owned());
    assert!(refused(bad_json).contains("clock"));

    let mut newer = saved();
    newer.insert("format".to_owned(), "2".to_owned());
    assert!(refused(newer).contains("newer"));

    let mut no_format = saved();
    no_format.remove("format");
    assert!(refused(no_format).contains("format"));

    let mut unknown = saved();
    unknown.insert("settings".to_owned(), "{}".to_owned());
    assert!(refused(unknown).contains("unknown"));

    let mut moved = saved();
    let (key, value) = moved
        .iter()
        .find(|(k, _)| k.starts_with("log/"))
        .map(|(k, v)| (k.clone(), v.clone()))
        .unwrap();
    moved.remove(&key);
    moved.insert(
        key.replace("/00000000000000000007/", "/00000000000000000008/"),
        value,
    );
    assert!(refused(moved).contains("wrong key"));
}

#[test]
fn a_server_binding_without_its_clock_is_refused() {
    let mut store = KvStore::new();
    store.bind_to_server(&[], &clock(9, 0), "http://media.local", ProfileId(3));
    let mut map = BTreeMap::new();
    store.take_writes().apply_to(&mut map);
    assert!(KvStore::load(map.clone()).is_ok());
    map.remove("clock");
    assert!(refused(map).contains("device number"));
}

#[test]
fn the_binding_and_the_clock_survive_a_reload() {
    let mut store = KvStore::new();
    store
        .commit_local(&[progress(1, 0, 10)], &clock(1, 1))
        .unwrap();
    store.save_cursor(core_sync::Cursor(40)).unwrap();
    store.bind_to_server(
        &[progress(9, 0, 10)],
        &clock(9, 1),
        "http://media.local",
        ProfileId(3),
    );
    let mut map = BTreeMap::new();
    store.take_writes().apply_to(&mut map);
    let reloaded = KvStore::load(map.clone()).unwrap();
    assert_eq!(
        reloaded.server_binding(),
        Some(("http://media.local".to_owned(), ProfileId(3)))
    );
    assert_eq!(reloaded.load_clock().unwrap(), Some(clock(9, 1)));
    assert_eq!(reloaded.load_cursor().unwrap(), core_sync::Cursor(0));
    let ids: Vec<_> = reloaded.queue().unwrap().iter().map(|e| e.id).collect();
    assert_eq!(
        ids,
        [progress(9, 0, 10).id],
        "the old number's events are gone"
    );
    assert!(!map.keys().any(|k| k.contains("/00000000000000000001/")));
}

#[test]
fn set_aside_copies_are_skipped_and_a_sign_out_clears_them() {
    let mut map = saved();
    map.insert("unreadable-5/clock".to_owned(), "not json".to_owned());
    let mut store = KvStore::load(map.clone()).unwrap();
    assert_eq!(store.queue_len().unwrap(), 1);

    store.erase_everything();
    let writes = store.take_writes();
    assert!(writes.clear_first, "everything goes, set-aside copies too");
    writes.apply_to(&mut map);
    assert_eq!(map.keys().collect::<Vec<_>>(), ["format"]);
    let after = KvStore::load(map).unwrap();
    assert_eq!(after.load_clock().unwrap(), None);
    assert_eq!(after.queue_len().unwrap(), 0);
}

#[test]
fn writes_that_failed_go_first_and_newer_ones_win() {
    let mut store = KvStore::new();
    store.save_cursor(core_sync::Cursor(1)).unwrap();
    let failed = store.take_writes();
    store.save_cursor(core_sync::Cursor(2)).unwrap();
    store.give_back(failed);
    let mut map = BTreeMap::new();
    store.take_writes().apply_to(&mut map);
    assert_eq!(map.get("format").map(String::as_str), Some("1"));
    assert_eq!(map.get("cursor").map(String::as_str), Some("2"));

    // A sign-out after a failed write still clears everything.
    store.save_cursor(core_sync::Cursor(3)).unwrap();
    let failed = store.take_writes();
    store.erase_everything();
    store.give_back(failed);
    let writes = store.take_writes();
    assert!(writes.clear_first);
    assert!(!writes.entries.contains_key("cursor"));
    assert!(KvWrites::default().is_empty());
}
