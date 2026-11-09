//! What only SQLite can get wrong: migrations, atomic writes, damaged files, open time, and
//! agreement with the memory backend across long random histories.

use core_store::SqliteStore;
use core_store::migrate::{self, CacheSchema, Migration, SCHEMA, Schema};
use core_sync::{
    Change, ClockState, Cursor, DeviceId, EngineConfig, Event, EventId, Hlc, ItemId, MemoryStore,
    Payload, ProfileId, SyncEngine, SyncStore, Target, UserAction,
};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

static NEXT: AtomicU64 = AtomicU64::new(0);

fn temp_db() -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "core-store-sqlite-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("store.db")
}

fn event(device: u64, seq: u64, position_secs: u32) -> Event {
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

fn clock(next_seq: u64) -> ClockState {
    ClockState {
        device: DeviceId(1),
        hlc: Hlc {
            wall_ms: 5,
            counter: 0,
        },
        next_seq,
    }
}

fn tables(store: &mut SqliteStore) -> Vec<String> {
    let conn = store.connection();
    let mut stmt = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name")
        .unwrap();
    stmt.query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

/// The shipped migrations plus two test-only later steps. One reshapes durable data.
const FUTURE: Schema = Schema {
    migrations: &[
        SCHEMA.migrations[0],
        SCHEMA.migrations[1],
        SCHEMA.migrations[2],
        Migration {
            version: 4,
            up: "ALTER TABLE event_queue ADD COLUMN note TEXT NOT NULL DEFAULT 'none';",
            down: "ALTER TABLE event_queue DROP COLUMN note;",
        },
        Migration {
            version: 5,
            up: "CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 INSERT INTO settings VALUES ('moved', (SELECT COUNT(*) FROM event_queue));",
            down: "DROP TABLE settings;",
        },
    ],
    cache: SCHEMA.cache,
};

#[test]
fn every_shipped_migration_goes_up_and_down_cleanly() {
    let path = temp_db();
    let mut store = SqliteStore::open(&path).unwrap();
    let top = SCHEMA.migrations.last().unwrap().version;
    assert_eq!(migrate::schema_version(store.connection()).unwrap(), top);
    let at_top = tables(&mut store);
    assert!(at_top.contains(&"event_log".to_owned()));

    migrate::migrate_to(store.connection(), &SCHEMA, 0).unwrap();
    assert_eq!(migrate::schema_version(store.connection()).unwrap(), 0);
    assert_eq!(
        tables(&mut store),
        // The cache tables (CORE-031) are not migrations: they stay, and a new cache version
        // rebuilds them.
        ["catalogue_cache", "catalogue_owner", "store_meta"],
        "down removes everything it made"
    );

    migrate::migrate_to(store.connection(), &SCHEMA, top).unwrap();
    assert_eq!(tables(&mut store), at_top);
}

#[test]
fn upgrading_keeps_durable_data_and_downgrading_keeps_it_too() {
    let path = temp_db();
    let mut store = SqliteStore::open(&path).unwrap();
    let events = [event(1, 0, 10), event(1, 1, 20)];
    store.commit_local(&events, &clock(2)).unwrap();
    store.save_cursor(Cursor(9)).unwrap();
    drop(store);

    let mut newer = SqliteStore::open_with_schema(&path, &FUTURE).unwrap();
    assert_eq!(migrate::schema_version(newer.connection()).unwrap(), 5);
    assert_eq!(
        newer.queue().unwrap(),
        events,
        "the upgrade keeps the queue"
    );
    let moved: String = newer
        .connection()
        .query_row("SELECT value FROM settings WHERE key = 'moved'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(moved, "2", "the step saw the old rows");

    migrate::migrate_to(newer.connection(), &FUTURE, 3).unwrap();
    assert!(!tables(&mut newer).contains(&"settings".to_owned()));
    assert_eq!(
        newer.queue().unwrap(),
        events,
        "the downgrade keeps the queue"
    );
    assert_eq!(newer.all_events().unwrap(), events);
    assert_eq!(newer.load_clock().unwrap(), Some(clock(2)));
    assert_eq!(newer.load_cursor().unwrap(), Cursor(9));
    drop(newer);

    // Back at version 3, today's code reads it normally.
    let store = SqliteStore::open(&path).unwrap();
    assert_eq!(store.queue().unwrap(), events);
}

#[test]
fn a_failed_migration_leaves_the_file_as_it_was() {
    const BROKEN: Schema = Schema {
        migrations: &[
            SCHEMA.migrations[0],
            SCHEMA.migrations[1],
            SCHEMA.migrations[2],
            Migration {
                version: 4,
                up: "CREATE TABLE half_done (x); DELETE FROM event_queue; THIS IS NOT SQL;",
                down: "",
            },
        ],
        cache: SCHEMA.cache,
    };
    let path = temp_db();
    let mut store = SqliteStore::open(&path).unwrap();
    store.commit_local(&[event(1, 0, 10)], &clock(1)).unwrap();
    drop(store);

    assert!(SqliteStore::open_with_schema(&path, &BROKEN).is_err());
    let mut store = SqliteStore::open(&path).unwrap();
    assert_eq!(migrate::schema_version(store.connection()).unwrap(), 3);
    assert_eq!(store.queue_len().unwrap(), 1, "the delete rolled back");
    assert!(!tables(&mut store).contains(&"half_done".to_owned()));
}

#[test]
fn an_older_build_refuses_a_newer_file_and_changes_nothing() {
    let path = temp_db();
    drop(SqliteStore::open_with_schema(&path, &FUTURE).unwrap());
    let error = SqliteStore::open(&path).unwrap_err();
    assert!(error.detail.contains("version 5"), "{}", error.detail);
    let mut newer = SqliteStore::open_with_schema(&path, &FUTURE).unwrap();
    assert_eq!(migrate::schema_version(newer.connection()).unwrap(), 5);
}

#[test]
fn a_cache_version_bump_rebuilds_the_cache_and_keeps_durable_data() {
    const V1: Schema = Schema {
        migrations: SCHEMA.migrations,
        cache: CacheSchema {
            version: 1,
            create: "CREATE TABLE items_cache (id TEXT, old_column TEXT);",
            drop: "DROP TABLE items_cache;",
        },
    };
    const V2: Schema = Schema {
        migrations: SCHEMA.migrations,
        cache: CacheSchema {
            version: 2,
            create: "CREATE TABLE items_cache (id TEXT, new_column TEXT);",
            drop: "DROP TABLE items_cache;",
        },
    };
    let path = temp_db();
    let mut store = SqliteStore::open_with_schema(&path, &V1).unwrap();
    store.commit_local(&[event(1, 0, 10)], &clock(1)).unwrap();
    store
        .connection()
        .execute_batch("INSERT INTO items_cache VALUES ('a', 'b')")
        .unwrap();
    drop(store);

    // The same version keeps cached rows.
    let mut same = SqliteStore::open_with_schema(&path, &V1).unwrap();
    let rows: i64 = same
        .connection()
        .query_row("SELECT COUNT(*) FROM items_cache", [], |r| r.get(0))
        .unwrap();
    assert_eq!(rows, 1);
    drop(same);

    let mut bumped = SqliteStore::open_with_schema(&path, &V2).unwrap();
    let rows: i64 = bumped
        .connection()
        .query_row(
            "SELECT COUNT(new_column) + COUNT(*) FROM items_cache",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(rows, 0, "rebuilt empty, with the new shape");
    assert_eq!(bumped.queue_len().unwrap(), 1);
}

#[test]
fn commit_local_is_all_or_nothing() {
    let mut store = SqliteStore::open(temp_db()).unwrap();
    store.commit_local(&[event(1, 0, 10)], &clock(1)).unwrap();
    // Make the second of three writes fail, part way through the batch.
    store
        .connection()
        .execute_batch(
            "CREATE TRIGGER fail_second BEFORE INSERT ON event_queue
             WHEN (SELECT COUNT(*) FROM event_queue) >= 2
             BEGIN SELECT RAISE(ABORT, 'disk full'); END;",
        )
        .unwrap();
    let batch = [event(1, 1, 20), event(1, 2, 30), event(1, 3, 40)];
    let error = store.commit_local(&batch, &clock(4)).unwrap_err();
    assert!(error.detail.contains("disk full"), "{}", error.detail);
    assert_eq!(store.queue_len().unwrap(), 1);
    assert_eq!(
        store.all_events().unwrap().len(),
        1,
        "the log rolled back too"
    );
    assert_eq!(store.load_clock().unwrap(), Some(clock(1)), "the clock too");

    // The engine sees it the same way: nothing shown, no id used up.
    store
        .connection()
        .execute_batch("DROP TRIGGER fail_second")
        .unwrap();
    store.commit_local(&batch, &clock(4)).unwrap();
    assert_eq!(store.queue_len().unwrap(), 4);
}

#[test]
fn forget_queued_is_all_or_nothing() {
    let mut store = SqliteStore::open(temp_db()).unwrap();
    store.commit_local(&[event(1, 0, 10)], &clock(1)).unwrap();
    store
        .connection()
        .execute_batch(
            "CREATE TRIGGER keep_log BEFORE DELETE ON event_log
             BEGIN SELECT RAISE(ABORT, 'read only'); END;",
        )
        .unwrap();
    assert!(store.forget_queued(&[event(1, 0, 10).id]).is_err());
    assert_eq!(store.queue_len().unwrap(), 1, "the queue row came back");
}

#[test]
fn a_file_that_is_not_a_database_is_an_error_and_is_left_alone() {
    let path = temp_db();
    let garbage = vec![0x5a_u8; 8192];
    std::fs::write(&path, &garbage).unwrap();
    assert!(SqliteStore::open(&path).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), garbage);
}

#[test]
fn an_unreadable_event_body_is_an_error_not_a_panic() {
    let mut store = SqliteStore::open(temp_db()).unwrap();
    store.commit_local(&[event(1, 0, 10)], &clock(1)).unwrap();
    store
        .connection()
        .execute_batch("UPDATE event_queue SET body = '{not json'")
        .unwrap();
    assert!(store.queue().unwrap_err().detail.contains("unreadable"));
}

/// Changing how an event is written needs a migration. This fails first, to say so.
#[test]
fn stored_event_format_is_pinned() {
    const STORED: &str = r#"{"id":{"device":18446744073709551615,"seq":3},"hlc":{"wall_ms":1800000000000,"counter":4},"profile":1,"payload":{"Item":{"item":"film","change":{"Reset":{"seen":[[18446744073709551615,2]]}}}}}"#;
    let mut store = SqliteStore::open(temp_db()).unwrap();
    store
        .connection()
        .execute(
            "INSERT INTO event_queue (device, seq, body) VALUES (0, 0, ?1)",
            [STORED],
        )
        .unwrap();
    let read = store.queue().unwrap();
    assert_eq!(
        read[0].change(),
        Some(&Change::Reset {
            seen: vec![(DeviceId(u64::MAX), 2)]
        })
    );
    assert_eq!(read[0].hlc.counter, 4);
}

/// CORE-030's budget: open in at most 50 ms, on a store as full as a real one gets.
/// It measures this machine. The reference laptop is not defined anywhere yet.
#[test]
fn opens_within_50_ms_when_full() {
    let path = temp_db();
    let mut store = SqliteStore::open(&path).unwrap();
    let events: Vec<Event> = (0..20_000).map(|i| event(1, i, i as u32)).collect();
    store.commit_local(&events, &clock(20_000)).unwrap();
    drop(store);
    let mut times: Vec<Duration> = (0..7)
        .map(|_| {
            let start = Instant::now();
            drop(SqliteStore::open(&path).unwrap());
            start.elapsed()
        })
        .collect();
    times.sort();
    eprintln!(
        "open with 20,000 rows: median {:?}, worst {:?}",
        times[3], times[6]
    );
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    assert!(
        times[3] <= Duration::from_millis(50),
        "median {:?}",
        times[3]
    );
}

/// Not the ticket's number, because it rebuilds the merge state. Shows what a person waits for.
#[test]
fn the_engine_opens_a_full_store_in_reasonable_time() {
    let path = temp_db();
    let mut store = SqliteStore::open(&path).unwrap();
    let events: Vec<Event> = (0..20_000).map(|i| event(1, i, i as u32)).collect();
    store.commit_local(&events, &clock(20_000)).unwrap();
    drop(store);
    let start = Instant::now();
    let d = SyncEngine::open(
        SqliteStore::open(&path).unwrap(),
        EngineConfig::new(ProfileId(1)),
        || panic!("the device id must survive"),
    )
    .unwrap();
    eprintln!("engine open with 20,000 events: {:?}", start.elapsed());
    assert_eq!(d.position(&"film".into()), 19_999);
    assert!(
        start.elapsed() <= Duration::from_secs(2),
        "{:?}",
        start.elapsed()
    );
}

/// A real write, with the flush it has to do. Reported only, as it depends on the disk.
#[test]
fn reports_what_one_saved_event_costs() {
    let mut store = SqliteStore::open(temp_db()).unwrap();
    let start = Instant::now();
    for i in 0..100 {
        store
            .commit_local(&[event(1, i, i as u32)], &clock(i + 1))
            .unwrap();
    }
    eprintln!("100 commits, each flushed to disk: {:?}", start.elapsed());
}

/// Differential check. Long random histories give the same answers on both backends.
#[test]
fn sqlite_answers_exactly_like_memory_over_random_histories() {
    let mut rng = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next = move |n: u64| {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        rng % n
    };
    for _ in 0..20 {
        let mut memory = MemoryStore::new();
        let mut sqlite = SqliteStore::open_in_memory().unwrap();
        let mut seq = 0;
        for _ in 0..400 {
            let device = [1, 2, u64::MAX, 1 << 63][next(4) as usize];
            let id = EventId {
                device: DeviceId(device),
                seq: next(30),
            };
            match next(9) {
                0..=2 => {
                    seq += 1;
                    let e = event(device, seq, next(7000) as u32);
                    memory
                        .commit_local(std::slice::from_ref(&e), &clock(seq))
                        .unwrap();
                    sqlite
                        .commit_local(std::slice::from_ref(&e), &clock(seq))
                        .unwrap();
                }
                3 => {
                    let mut e = event(device, id.seq, next(7000) as u32);
                    e.hlc.counter = next(5) as u32;
                    memory.put_event(&e).unwrap();
                    sqlite.put_event(&e).unwrap();
                }
                4 => {
                    memory.remove_from_queue(&[id]).unwrap();
                    sqlite.remove_from_queue(&[id]).unwrap();
                }
                5 => {
                    memory.forget_queued(&[id]).unwrap();
                    sqlite.forget_queued(&[id]).unwrap();
                }
                6 => {
                    let c = Cursor(next(1000));
                    memory.save_cursor(c).unwrap();
                    sqlite.save_cursor(c).unwrap();
                }
                7 if next(20) == 0 => {
                    memory.purge_cache();
                    sqlite.purge_cache().unwrap();
                }
                _ => {
                    assert_eq!(memory.event_hlc(id).unwrap(), sqlite.event_hlc(id).unwrap());
                }
            }
            assert_eq!(memory.queue_len().unwrap(), sqlite.queue_len().unwrap());
        }
        assert_eq!(memory.queue().unwrap(), sqlite.queue().unwrap());
        assert_eq!(memory.all_events().unwrap(), sqlite.all_events().unwrap());
        assert_eq!(memory.load_cursor().unwrap(), sqlite.load_cursor().unwrap());
        assert_eq!(memory.load_clock().unwrap(), sqlite.load_clock().unwrap());
        let target = Target::Item(ItemId::from("film"));
        assert_eq!(
            memory.events_for(&target).unwrap(),
            sqlite.events_for(&target).unwrap()
        );
    }
}

const KILL_ENV: &str = "CORE_STORE_KILL_TEST_PATH";

/// Runs as a child process of the test below, and dies without closing anything.
#[test]
fn child_writes_then_dies() {
    let Ok(path) = std::env::var(KILL_ENV) else {
        return; // Normal runs: nothing to do.
    };
    let store = SqliteStore::open(path).unwrap();
    let mut d = SyncEngine::open(store, EngineConfig::new(ProfileId(1)), || DeviceId(1)).unwrap();
    d.act(
        &"film".into(),
        UserAction::ReportProgress {
            position_secs: 4321,
        },
        1_800_000_000_000,
    )
    .unwrap();
    std::process::abort();
}

/// A killed process doesn't lose an acknowledged write. Power loss is a different test, and we
/// cannot run that one here.
#[test]
fn an_edit_survives_the_process_being_killed() {
    let path = temp_db();
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "child_writes_then_dies", "--nocapture"])
        .env(KILL_ENV, &path)
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(!status.success(), "the child must die, not exit");
    let store = SqliteStore::open(&path).unwrap();
    let d = SyncEngine::open(store, EngineConfig::new(ProfileId(1)), || {
        panic!("the device id must survive")
    })
    .unwrap();
    assert_eq!(d.position(&"film".into()), 4321);
    assert_eq!(d.queue_status().unwrap().len, 1);
}

/// CORE-161: binding to a server replaces what the store holds, records the server, and
/// survives a reopen. A failure part way leaves the file exactly as it was.
#[test]
fn binding_to_a_server_is_all_or_nothing_and_survives_a_reopen() {
    let path = temp_db();
    let mut store = SqliteStore::open(&path).unwrap();
    store.commit_local(&[event(1, 0, 10)], &clock(1)).unwrap();
    store.save_cursor(Cursor(3)).unwrap();
    assert_eq!(store.server_binding().unwrap(), None);

    store
        .connection()
        .execute_batch(
            "CREATE TRIGGER no_binding BEFORE INSERT ON server_binding
             BEGIN SELECT RAISE(ABORT, 'disk full'); END;",
        )
        .unwrap();
    let renamed = [event(7, 0, 10)];
    let bound_clock = ClockState {
        device: DeviceId(7),
        ..clock(1)
    };
    let url = "http://server.test";
    assert!(
        store
            .bind_to_server(&renamed, &bound_clock, url, ProfileId(4))
            .is_err()
    );
    assert_eq!(store.queue().unwrap(), [event(1, 0, 10)], "nothing changed");
    assert_eq!(store.load_clock().unwrap(), Some(clock(1)));
    assert_eq!(store.load_cursor().unwrap(), Cursor(3));
    assert_eq!(store.server_binding().unwrap(), None);

    store
        .connection()
        .execute_batch("DROP TRIGGER no_binding")
        .unwrap();
    store
        .bind_to_server(&renamed, &bound_clock, url, ProfileId(4))
        .unwrap();
    let store = store.reopened().unwrap();
    assert_eq!(store.queue().unwrap(), renamed);
    assert_eq!(store.all_events().unwrap(), renamed);
    assert_eq!(store.load_clock().unwrap(), Some(bound_clock));
    assert_eq!(
        store.load_cursor().unwrap(),
        Cursor(0),
        "a new number pulls from the start"
    );
    assert_eq!(
        store.server_binding().unwrap(),
        Some((url.to_owned(), ProfileId(4)))
    );
}

/// Apple builds use the system's SQLite, not one compiled in (CORE-161). The store needs 3.14
/// or newer: rusqlite's floor, above WAL (3.7.0) and `WITHOUT ROWID` (3.8.2).
#[test]
fn the_sqlite_in_use_is_new_enough() {
    let version = rusqlite::version_number();
    eprintln!("SQLite {}", rusqlite::version());
    assert!(
        version >= 3_014_000,
        "SQLite {} is too old",
        rusqlite::version()
    );
}
