//! The server's sync log (SRV-090, SRV-091, SRV-252): `core-sync`'s rules, kept in the database.
//!
//! The merge rules aren't written here. Compaction runs `core_sync::ServerLog` itself over a
//! profile's stored events, and asks it what stays. Ingest can't do that, because `ServerLog` keeps
//! its idempotency table and clock in memory, so `SyncLog::ingest` repeats those few lines against
//! the database. `src/conformance.rs` runs both over the same random workloads and fails if they
//! ever differ. A proposed `core-sync` change would let this reuse them directly.
//!
//! The rules are in `core/docs/sync-rules.md`. Runs on SQLite. Postgres uses the same SQL and is
//! **unverified**: the same test runs when `MP_TEST_POSTGRES_URL` is set, and no one has set it yet.

use std::collections::{BTreeMap, BTreeSet};

use async_trait::async_trait;
use core_sync::server::{Compaction, ServerConfig, ServerLog};
use core_sync::{
    Ack, Clock, Cursor, Event, Hlc, ItemId, Payload, ProfileId, PullPage, PushReply, Rules, State,
};
use mp_auth::ProfileScope;
use mp_db::{Db, DbError, JobRow, SyncLogRow, SyncWrite, WatchState, now_ms};
use mp_jobs::{JobContext, JobError, JobHandler};

#[cfg(test)]
mod conformance;

/// The job kind for compaction.
pub const COMPACT_JOB_KIND: &str = "sync.compact";
/// Events that arrived more recently than this are never compacted away, so a device part way
/// through a pull still finds them (working number).
pub const COMPACT_KEEP_RECENT_MS: i64 = 30 * 24 * 60 * 60 * 1000;
const PROFILES_PER_PAGE: i64 = 100;

/// Why a sync request was refused.
#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    /// An event names a profile other than the caller's.
    #[error("an event names another profile")]
    WrongProfile,
    /// An event names a device number this device wasn't given.
    #[error("an event names another device")]
    WrongDevice,
    /// A stored event can't be read.
    #[error("a stored event can't be read: {0}")]
    Corrupt(String),
    /// A database failure.
    #[error(transparent)]
    Db(#[from] DbError),
}

/// The sync log. Cheap to clone.
#[derive(Clone)]
pub struct SyncLog {
    db: Db,
    config: ServerConfig,
}

fn hlc_from(wall_ms: i64, counter: i64) -> Hlc {
    Hlc {
        wall_ms: wall_ms as u64,
        counter: counter as u32,
    }
}

fn parse(row: &SyncLogRow) -> Result<Event, SyncError> {
    serde_json::from_str(&row.event_json).map_err(|e| SyncError::Corrupt(e.to_string()))
}

/// The item an event is about, or `""` for a playlist event, as `sync_log.item_id` stores it.
fn item_of(event: &Event) -> &str {
    match &event.payload {
        Payload::Item { item, .. } => item.0.as_str(),
        Payload::Playlist { .. } => "",
    }
}

/// Each item's watch state, from stored events, by `core-sync`'s merge rules (SRV-047). The events
/// may come in any order: the rules give the same answer.
pub fn watch_states(rules: Rules, events: &[Event]) -> BTreeMap<String, WatchState> {
    let mut state = State::new(rules);
    let mut activity: BTreeMap<String, i64> = BTreeMap::new();
    for event in events {
        state.apply(event);
        if let Payload::Item { item, .. } = &event.payload {
            let newest = activity.entry(item.0.clone()).or_insert(0);
            *newest = (*newest).max(event.hlc.wall_ms as i64);
        }
    }
    activity
        .into_iter()
        .map(|(item, last_activity_ms)| {
            let view = state.item_view(&ItemId(item.clone()));
            let watch = WatchState {
                position_secs: i64::from(view.position_secs),
                is_watched: i64::from(view.watched == Some(true)),
                in_continue: i64::from(view.in_continue_watching()),
                plays: i64::from(view.plays),
                last_progress_ms: view.last_progress.map(|o| o.hlc.wall_ms as i64),
                last_activity_ms,
            };
            (item, watch)
        })
        .collect()
}

/// Works out every watch state of the write's profile again from all its rows, and fills in the
/// item of rows stored before rows named one.
async fn rebuild_watch_states(
    write: &mut SyncWrite<'_>,
    rules: Rules,
    rows: &[SyncLogRow],
) -> Result<(), SyncError> {
    let events = rows.iter().map(parse).collect::<Result<Vec<_>, _>>()?;
    for (row, event) in rows.iter().zip(&events) {
        write.set_row_item(row.seq, item_of(event)).await?;
    }
    write.clear_watch_states().await?;
    for (item, watch) in watch_states(rules, &events) {
        write.put_watch_state(&item, &watch).await?;
    }
    Ok(())
}

impl SyncLog {
    /// Wraps a database, with the rules `core-sync` ships.
    pub fn new(db: Db) -> Self {
        Self {
            db,
            config: ServerConfig::default(),
        }
    }

    /// Stores a batch from one device. Retries are harmless, and the reply carries the time stored
    /// for every event, retries included. The whole batch commits or none of it does.
    ///
    /// The profile and device come from the caller's scope. An event naming any other is refused,
    /// and nothing is stored.
    pub async fn push(
        &self,
        scope: &ProfileScope,
        events: Vec<Event>,
        now: u64,
    ) -> Result<PushReply, SyncError> {
        let profile = ProfileId(scope.profile_sync_id() as u64);
        let allowed: BTreeSet<u64> = self
            .db
            .device_sync_ids(scope.device_id())
            .await?
            .into_iter()
            .map(|id| id as u64)
            .collect();
        for event in &events {
            if event.profile != profile {
                return Err(SyncError::WrongProfile);
            }
            if !allowed.contains(&event.id.device.0) {
                return Err(SyncError::WrongDevice);
            }
        }
        self.ingest(scope.profile_sync_id(), events, now).await
    }

    /// The rules from `core_sync::ServerLog::ingest`, against the database. Nothing here checks
    /// who is asking, so it stays private to [`SyncLog::push`] and this crate's tests.
    async fn ingest(
        &self,
        profile: i64,
        events: Vec<Event>,
        now: u64,
    ) -> Result<PushReply, SyncError> {
        let limit = self.config.retime_limit_ms;
        let mut write = self.db.sync_write(profile).await?;
        let mut clock =
            Clock::restored(hlc_from(write.head.clock_wall_ms, write.head.clock_counter));
        let mut acknowledged = Vec::with_capacity(events.len());
        let mut touched = BTreeSet::new();
        for mut event in events {
            let id = event.id;
            let (device, seq) = (id.device.0 as i64, id.seq as i64);
            if let Some((wall, counter)) = write.stored_time(device, seq).await? {
                acknowledged.push(Ack {
                    id,
                    hlc: hlc_from(wall, counter),
                });
                continue;
            }
            let too_far = limit.is_some_and(|l| event.hlc.wall_ms > now.saturating_add(l));
            if too_far {
                event.hlc = clock.now(now);
            }
            let json =
                serde_json::to_string(&event).map_err(|e| SyncError::Corrupt(e.to_string()))?;
            let stored = (event.hlc.wall_ms as i64, i64::from(event.hlc.counter));
            let item = item_of(&event);
            write
                .append(device, seq, stored, now as i64, &json, item)
                .await?;
            if !item.is_empty() {
                touched.insert(item.to_string());
            }
            acknowledged.push(Ack { id, hlc: event.hlc });
        }
        // Each changed item's watch state, from all its events, in the same transaction, so the
        // home rails never see a push half applied (SRV-047).
        let rules = self.config.rules;
        if write.has_rows_without_item().await? {
            let rows = write.all_rows().await?;
            rebuild_watch_states(&mut write, rules, &rows).await?;
        } else {
            for item in touched {
                let rows = write.item_rows(&item).await?;
                let events = rows.iter().map(parse).collect::<Result<Vec<_>, _>>()?;
                if let Some(watch) = watch_states(rules, &events).remove(&item) {
                    write.put_watch_state(&item, &watch).await?;
                }
            }
        }
        let last = clock.last();
        write.head.clock_wall_ms = last.wall_ms as i64;
        write.head.clock_counter = i64::from(last.counter);
        write.commit().await?;
        Ok(PushReply {
            acknowledged,
            server_now_ms: now,
        })
    }

    /// One page of the caller's own profile, in arrival order, from a cursor. The cursor is a
    /// place in that order, so an event that arrives late with an old time is still found.
    pub async fn pull(
        &self,
        scope: &ProfileScope,
        cursor: Cursor,
        limit: i64,
        now: u64,
    ) -> Result<PullPage, SyncError> {
        self.pull_profile(scope.profile_sync_id(), cursor, limit, now)
            .await
    }

    async fn pull_profile(
        &self,
        profile: i64,
        cursor: Cursor,
        limit: i64,
        now: u64,
    ) -> Result<PullPage, SyncError> {
        let from = i64::try_from(cursor.0).unwrap_or(i64::MAX);
        let rows = self.db.sync_log_page(profile, from, limit).await?;
        let next_cursor = rows.last().map_or(cursor, |r| Cursor(r.seq as u64 + 1));
        let events = rows.iter().map(parse).collect::<Result<_, _>>()?;
        Ok(PullPage {
            events,
            next_cursor,
            server_now_ms: now,
        })
    }

    /// Compacts one profile's log, deleting what can no longer decide anything (SRV-252).
    ///
    /// `core_sync::ServerLog` decides: it replays the stored events and applies its own compaction.
    /// Whatever it dropped goes here too. What it keeps includes the newest reset and tombstone per
    /// item and every reset still holding a cleared mark, as `core/docs/sync-rules.md` requires.
    /// Returns how many events went. The write holds that profile's log for the whole step, so a
    /// huge log would make pushes wait. Nobody has measured that yet.
    pub async fn compact_profile(&self, profile: i64, cutoff_ms: i64) -> Result<u64, SyncError> {
        let mut write = self.db.sync_write(profile).await?;
        let rows = write.all_rows().await?;
        if write.has_rows_without_item().await? {
            rebuild_watch_states(&mut write, self.config.rules, &rows).await?;
        }
        // Stored times are final, so the replay must not re-time anything.
        let mut replay = ServerLog::new(ServerConfig {
            retime_limit_ms: None,
            ..self.config
        });
        let mut stored = Vec::with_capacity(rows.len());
        for row in &rows {
            let event = parse(row)?;
            stored.push((row.seq, event.id));
            replay.ingest(event, row.arrived_at_ms as u64);
        }
        replay.compact(cutoff_ms.max(0) as u64, Compaction::KeepNeeded);
        let kept: BTreeSet<_> = replay.entries().iter().map(|e| e.event.id).collect();
        let mut removed = 0;
        for (seq, id) in stored {
            if !kept.contains(&id) {
                write.remove(seq).await?;
                removed += 1;
            }
        }
        write.commit().await?;
        Ok(removed)
    }

    /// Compacts every profile, one at a time. Returns `(profiles, events removed)`.
    pub async fn compact_all(
        &self,
        cutoff_ms: i64,
        stop: impl Fn() -> bool,
    ) -> Result<Option<(u64, u64)>, SyncError> {
        let (mut profiles, mut removed, mut after) = (0, 0, 0);
        loop {
            let page = self.db.sync_profile_ids(after, PROFILES_PER_PAGE).await?;
            let Some(last) = page.last().copied() else {
                return Ok(Some((profiles, removed)));
            };
            for profile in page {
                if stop() {
                    return Ok(None);
                }
                removed += self.compact_profile(profile, cutoff_ms).await?;
                profiles += 1;
            }
            after = last;
        }
    }
}

/// Runs compaction from the queue.
pub struct CompactJobHandler {
    log: SyncLog,
}

impl CompactJobHandler {
    /// Wraps a log.
    pub fn new(log: SyncLog) -> Self {
        Self { log }
    }
}

#[async_trait]
impl JobHandler for CompactJobHandler {
    async fn run(&self, _job: &JobRow, ctx: &JobContext) -> Result<Option<String>, JobError> {
        let cutoff = now_ms() - COMPACT_KEEP_RECENT_MS;
        match self.log.compact_all(cutoff, || ctx.stop_requested()).await {
            Ok(Some((profiles, removed))) => Ok(Some(
                serde_json::json!({"profiles": profiles, "events_removed": removed}).to_string(),
            )),
            Ok(None) => Err(JobError::Yielded),
            Err(error) => {
                tracing::error!(%error, "sync compaction failed");
                Err(JobError::Retryable("SYNC.COMPACT_FAILED".to_string()))
            }
        }
    }
}
