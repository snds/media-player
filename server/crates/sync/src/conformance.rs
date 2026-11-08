//! Proves the database-backed log behaves exactly like `core_sync::ServerLog`, the shared model of
//! the server's rules. Random workloads go through both, with skewed clocks, retries, shuffled
//! batches and compaction. Replies, pulls and merged views must match.
//!
//! Runs on SQLite always, and on Postgres when `MP_TEST_POSTGRES_URL` is set. **Nobody has set it
//! yet, so the Postgres path is unverified.**
//!
//! It lives inside the crate because it calls the private `ingest`, which has no caller checks and
//! so isn't public.

use core_sync::server::{Compaction, ServerConfig, ServerLog};
use core_sync::{
    Change, Cursor, DeviceId, Event, EventId, Hlc, ItemId, MAX_REMOTE_LEAD_MS, Payload, PlaylistOp,
    ProfileId, Rules, State,
};
use mp_db::Db;

use crate::SyncLog;

const T0: u64 = 1_800_000_000_000;
const DAY: u64 = 86_400_000;
const PROFILE: i64 = 7;

/// A small fixed-seed generator, so a failure reproduces.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

fn replay(events: &[Event]) -> core_sync::View {
    let mut sorted: Vec<_> = events.to_vec();
    sorted.sort_by_key(|e| e.id);
    let mut state = State::new(Rules::SHIPPED);
    for event in &sorted {
        state.apply(event);
    }
    state.view()
}

/// A plausible random event. Clocks are skewed per device, and one device is a year ahead.
fn event(rng: &mut Rng, device: u64, seq: u64, now: u64) -> Event {
    let skew: i64 = match device {
        1 => -600_000,
        2 => 600_000,
        3 => 365 * DAY as i64,
        _ => 0,
    };
    let item = ItemId(format!("item{}", rng.below(4)));
    let change = match rng.below(10) {
        0 => Change::Reset {
            seen: (1..=3).map(|d| (DeviceId(d), rng.below(seq + 1))).collect(),
        },
        1 => Change::Watched(rng.below(2) == 0),
        2 => Change::Rating(rng.below(6) as u8),
        3 => Change::Track(rng.below(3) as u32),
        4 => Change::ContinueWatchingRemoved,
        5 => Change::PlayCounted,
        _ => Change::Progress {
            position_secs: rng.below(4_000) as u32,
        },
    };
    let payload = if rng.below(12) == 0 {
        Payload::Playlist {
            playlist: "mix".into(),
            op: PlaylistOp::Add { item, after: None },
        }
    } else {
        Payload::Item { item, change }
    };
    Event {
        id: EventId {
            device: DeviceId(device),
            seq,
        },
        hlc: Hlc {
            wall_ms: now.saturating_add_signed(skew),
            counter: rng.below(3) as u32,
        },
        profile: ProfileId(PROFILE as u64),
        payload,
    }
}

async fn pull_all(log: &SyncLog, page: i64, now: u64) -> Vec<Event> {
    let mut out = Vec::new();
    let mut cursor = Cursor(0);
    loop {
        let reply = log.pull_profile(PROFILE, cursor, page, now).await.unwrap();
        assert_eq!(reply.server_now_ms, now);
        if reply.events.is_empty() {
            assert_eq!(reply.next_cursor, cursor, "an empty page keeps the cursor");
            return out;
        }
        cursor = reply.next_cursor;
        out.extend(reply.events);
    }
}

/// The watch states each push keeps for the home rails (SRV-047) say what the model's view says.
async fn assert_watch_states_match(db: &Db, view: &core_sync::View, context: &str) {
    let stored: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM watch_states WHERE profile_sync_id = $1")
            .bind(PROFILE)
            .fetch_one(db.pool())
            .await
            .unwrap();
    assert_eq!(stored as usize, view.items.len(), "watch states, {context}");
    for (item, expected) in &view.items {
        let state = db.watch_state(PROFILE, &item.0).await.unwrap().unwrap();
        let got = (
            state.position_secs,
            state.is_watched == 1,
            state.in_continue == 1,
            state.plays,
            state.last_progress_ms,
        );
        let want = (
            i64::from(expected.position_secs),
            expected.watched == Some(true),
            expected.in_continue_watching(),
            i64::from(expected.plays),
            expected.last_progress.map(|o| o.hlc.wall_ms as i64),
        );
        assert_eq!(got, want, "watch state of {}, {context}", item.0);
    }
}

async fn compare_with_core(db: &Db, seed: u64) {
    let log = SyncLog::new(db.clone());
    let mut model = ServerLog::new(ServerConfig::default());
    let mut rng = Rng(seed);
    let mut next_seq = [0u64; 4];
    let mut sent: Vec<Event> = Vec::new();
    let mut now = T0;
    for _round in 0..40 {
        now += rng.below(10 * 60_000);
        let mut batch = Vec::new();
        for _ in 0..rng.below(8) {
            let device = 1 + rng.below(3);
            let seq = next_seq[device as usize];
            next_seq[device as usize] += 1;
            batch.push(event(&mut rng, device, seq, now));
        }
        // Retries of earlier events, with the same ID, go in among the new ones.
        for _ in 0..rng.below(3) {
            if !sent.is_empty() {
                let again = sent[rng.below(sent.len() as u64) as usize].clone();
                batch.insert(rng.below(batch.len() as u64 + 1) as usize, again);
            }
        }
        sent.extend(batch.iter().cloned());

        let ours = log.ingest(PROFILE, batch.clone(), now).await.unwrap();
        let theirs = model.push(batch, now);
        assert_eq!(ours, theirs, "push reply, seed {seed}");
    }

    let ours = pull_all(&log, 7, now).await;
    let theirs: Vec<Event> = model.entries().iter().map(|e| e.event.clone()).collect();
    assert_eq!(ours, theirs, "arrival order, seed {seed}");
    assert_eq!(replay(&ours), model.view(), "merged view, seed {seed}");
    assert_watch_states_match(db, &model.view(), &format!("seed {seed}")).await;
    // SRV-090: any arrival order gives the same answer.
    let mut shuffled = ours.clone();
    for _ in 0..5 {
        for i in (1..shuffled.len()).rev() {
            shuffled.swap(i, rng.below(i as u64 + 1) as usize);
        }
        let mut state = State::new(Rules::SHIPPED);
        for event in &shuffled {
            state.apply(event);
        }
        assert_eq!(state.view(), model.view(), "shuffled replay, seed {seed}");
    }
    let far_ahead = ours
        .iter()
        .filter(|e| e.hlc.wall_ms > now + MAX_REMOTE_LEAD_MS)
        .count();
    assert_eq!(far_ahead, 0, "every event over 1 hour ahead was re-timed");

    // Compaction: the same events go, and the answer stays the same (SRV-252).
    let full_view = replay(&ours);
    let cutoff = T0 + 2 * 60 * 60_000;
    log.compact_profile(PROFILE, cutoff as i64).await.unwrap();
    model.compact(cutoff, Compaction::KeepNeeded);
    let compacted = pull_all(&log, 500, now).await;
    let model_compacted: Vec<Event> = model.entries().iter().map(|e| e.event.clone()).collect();
    assert_eq!(compacted, model_compacted, "kept events, seed {seed}");
    assert_eq!(
        replay(&compacted),
        full_view,
        "compacted replay, seed {seed}"
    );

    // Doing it again changes nothing.
    assert_eq!(
        log.compact_profile(PROFILE, cutoff as i64).await.unwrap(),
        0,
        "compaction is stable, seed {seed}"
    );

    // With every event in reach of the cutoff, the same holds.
    let everything = now + 1;
    log.compact_profile(PROFILE, everything as i64)
        .await
        .unwrap();
    model.compact(everything, Compaction::KeepNeeded);
    let compacted = pull_all(&log, 500, now).await;
    let model_compacted: Vec<Event> = model.entries().iter().map(|e| e.event.clone()).collect();
    assert_eq!(compacted, model_compacted, "kept events, seed {seed}");
    assert_eq!(
        replay(&compacted),
        full_view,
        "full compaction, seed {seed}"
    );

    // Retries after compaction stay duplicates, and report the stored time.
    let again = sent[0].clone();
    let reply = log.ingest(PROFILE, vec![again.clone()], now).await.unwrap();
    assert_eq!(pull_all(&log, 500, now).await.len(), compacted.len());
    assert_eq!(reply.acknowledged[0].id, again.id);
    assert_watch_states_match(db, &full_view, &format!("compacted, seed {seed}")).await;

    // Rows stored before rows named their item: the next push works every state out again.
    for sql in [
        "UPDATE sync_log SET item_id = NULL",
        "UPDATE watch_states SET position_secs = 99999, plays = 99999",
    ] {
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .execute(db.pool())
            .await
            .unwrap();
    }
    log.ingest(PROFILE, vec![again], now).await.unwrap();
    assert_watch_states_match(db, &full_view, &format!("rebuilt, seed {seed}")).await;
    let unnamed: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sync_log WHERE item_id IS NULL")
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert_eq!(unnamed, 0, "every row names its item again, seed {seed}");
}

async fn stored_events(log: &SyncLog) -> Result<Vec<Event>, crate::SyncError> {
    Ok(pull_all(log, 500, T0).await)
}

async fn sqlite(dir: &tempfile::TempDir, name: &str) -> Db {
    let url = mp_db::sqlite_url(&dir.path().join(format!("{name}.db")));
    let db = Db::connect(&url, 4).await.unwrap();
    db.migrate().await.unwrap();
    db
}

#[tokio::test]
async fn the_database_log_matches_core_sync_on_random_workloads() {
    let dir = tempfile::tempdir().unwrap();
    for seed in 1..=25u64 {
        let db = sqlite(&dir, &format!("s{seed}")).await;
        compare_with_core(&db, seed.wrapping_mul(0x9E37_79B9_7F4A_7C15)).await;
        db.close().await;
    }
}

#[tokio::test]
async fn the_reset_that_cleared_most_survives_compaction() {
    // The case from core/docs/sync-rules.md section 5: the older reset by time cleared more.
    let dir = tempfile::tempdir().unwrap();
    let db = sqlite(&dir, "marks").await;
    let log = SyncLog::new(db.clone());
    let mk = |device: u64, seq: u64, wall: u64, change: Change| Event {
        id: EventId {
            device: DeviceId(device),
            seq,
        },
        hlc: Hlc {
            wall_ms: wall,
            counter: 0,
        },
        profile: ProfileId(PROFILE as u64),
        payload: Payload::Item {
            item: "film".into(),
            change,
        },
    };
    let events = vec![
        mk(1, 0, T0, Change::Progress { position_secs: 900 }),
        mk(1, 1, T0 + 1, Change::Progress { position_secs: 950 }),
        mk(
            2,
            0,
            T0 + 2,
            Change::Reset {
                seen: vec![(DeviceId(1), 1)],
            },
        ),
        mk(
            3,
            0,
            T0 + 3,
            Change::Reset {
                seen: vec![(DeviceId(1), 0)],
            },
        ),
        mk(1, 2, T0 + 4, Change::Progress { position_secs: 30 }),
    ];
    log.ingest(PROFILE, events.clone(), T0 + 5).await.unwrap();
    let before = replay(&stored_events(&log).await.unwrap());
    assert_eq!(before.items[&ItemId::from("film")].position_secs, 30);
    log.compact_profile(PROFILE, (T0 + 1_000) as i64)
        .await
        .unwrap();
    let kept = stored_events(&log).await.unwrap();
    assert_eq!(replay(&kept), before);
    assert!(
        kept.iter().any(|e| e.id.device == DeviceId(2)),
        "the reset holding the cleared mark stays"
    );
    assert!(
        kept.iter().any(|e| e.id.device == DeviceId(3)),
        "the newest reset stays"
    );
    db.close().await;
}

#[tokio::test]
async fn two_pushes_racing_keep_arrival_numbers_whole() {
    let dir = tempfile::tempdir().unwrap();
    let db = sqlite(&dir, "race").await;
    let log = SyncLog::new(db.clone());
    let mut tasks = Vec::new();
    for device in 1..=8u64 {
        let log = log.clone();
        tasks.push(tokio::spawn(async move {
            for seq in 0..20u64 {
                let event = Event {
                    id: EventId {
                        device: DeviceId(device),
                        seq,
                    },
                    hlc: Hlc {
                        wall_ms: T0,
                        counter: 0,
                    },
                    profile: ProfileId(PROFILE as u64),
                    payload: Payload::Item {
                        item: "film".into(),
                        change: Change::PlayCounted,
                    },
                };
                log.ingest(PROFILE, vec![event], T0).await.unwrap();
            }
        }));
    }
    for task in tasks {
        task.await.unwrap();
    }
    assert_eq!(stored_events(&log).await.unwrap().len(), 160);
    let view = replay(&stored_events(&log).await.unwrap());
    assert_eq!(view.items[&ItemId::from("film")].plays, 160);
    db.close().await;
}

#[tokio::test]
async fn postgres_matches_too_when_available() {
    let Ok(url) = std::env::var("MP_TEST_POSTGRES_URL") else {
        eprintln!("SKIPPED: MP_TEST_POSTGRES_URL is not set, so Postgres was not tested");
        return;
    };
    let db_name = url.rsplit('/').next().unwrap_or_default();
    assert!(
        db_name.contains("test"),
        "refusing to wipe a database not named for tests"
    );
    let db = Db::connect(&url, 4).await.unwrap();
    sqlx_reset(&db).await;
    db.migrate().await.unwrap();
    compare_with_core(&db, 0x1234_5678).await;
    db.close().await;
}

async fn sqlx_reset(db: &Db) {
    for sql in ["DROP SCHEMA public CASCADE", "CREATE SCHEMA public"] {
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .execute(db.pool())
            .await
            .unwrap();
    }
}
