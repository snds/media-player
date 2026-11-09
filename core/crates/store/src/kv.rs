//! The key-value backend of [`SyncStore`] (CORE-118), for the browser's IndexedDB.
//!
//! IndexedDB only answers later, and the engine calls the store and wants its answer now. So
//! [`KvStore`] keeps everything in memory, answers from there, and collects what changed as
//! [`KvWrites`]. The host takes those after each call ([`KvStore::take_writes`]) and writes
//! them in one transaction, so a step the engine made atomic stays atomic on disk. At start the
//! host reads every entry and hands them to [`KvStore::load`].
//!
//! It keeps no bytes of its own format beyond JSON strings, one entry per key:
//!
//! | Key | Value |
//! |---|---|
//! | `format` | `1`, the layout below. A newer number is refused, never guessed at. |
//! | `clock` | the clock state with the device number |
//! | `cursor` | the pull cursor |
//! | `binding` | the server these numbers belong to, and the profile there |
//! | `queue/<arrival>` | one unsent event, in the order it was queued |
//! | `log/<device>/<seq>` | one event of the log |
//! | `aside/<arrival>` | one unsent event of another profile, set aside until that profile is on again (sync rules, section 19) |
//! | `cache-owner` | the server and profile the metadata cache's answers belong to (CORE-031) |
//! | `cache/<profile>/<query>` | one cached catalogue answer, with its meta (CORE-031) |
//!
//! The two cache keys and `aside/` came after format 1 and changed nothing else, so they stay
//! in it: an older build refuses them as unknown, as it would any newer entry, and starts
//! fresh.
//! Numbers in keys are 20 digits, so keys sort as numbers do. A key starting `unreadable-` is
//! a copy the host set aside after a damaged start: [`KvStore::load`] skips it, and a sign-out
//! ([`KvStore::erase_everything`]) clears it with everything else.

use crate::cache::{CacheBackend, CacheMeta, CacheOwner};
use core_sync::{
    ClockState, Cursor, Event, EventId, Hlc, ProfileId, StoreError, SyncStore, Target,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The layout this build writes and reads.
pub const KV_FORMAT: u32 = 1;
/// The start of every key the host set aside as unreadable. [`KvStore::load`] skips them.
pub const SET_ASIDE_PREFIX: &str = "unreadable-";

/// Where the host moves `key` when the saved entries can't be loaded at `now_ms`: nothing is
/// deleted, as on disk, until a sign-out clears it all.
pub fn set_aside_key(now_ms: u64, key: &str) -> String {
    format!("{SET_ASIDE_PREFIX}{now_ms}/{key}")
}

const FORMAT: &str = "format";
const CLOCK: &str = "clock";
const CURSOR: &str = "cursor";
const BINDING: &str = "binding";
const QUEUE: &str = "queue/";
const LOG: &str = "log/";
const ASIDE: &str = "aside/";
const CACHE: &str = "cache/";
const CACHE_OWNER: &str = "cache-owner";

/// Escapes `%` and `/`, so a profile or query can sit between slashes in a key.
fn key_part(text: &str) -> String {
    text.replace('%', "%25").replace('/', "%2F")
}

fn cache_key(profile: &str, query_key: &str) -> String {
    format!("{CACHE}{}/{}", key_part(profile), key_part(query_key))
}

#[derive(Serialize, Deserialize)]
struct SavedAnswer {
    meta: CacheMeta,
    body: String,
}

/// What changed since the host last wrote. Apply `clear_first`, then `entries` in key order,
/// all in one transaction.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KvWrites {
    /// Delete every entry first, set-aside copies too. Only a sign-out asks for this.
    pub clear_first: bool,
    /// `Some` puts the value, `None` deletes the key.
    pub entries: BTreeMap<String, Option<String>>,
}

impl KvWrites {
    pub fn is_empty(&self) -> bool {
        !self.clear_first && self.entries.is_empty()
    }

    /// These writes, then `later` on top: what to write when these failed and `later` came
    /// after them.
    pub fn then(mut self, later: KvWrites) -> KvWrites {
        if later.clear_first {
            return later;
        }
        self.entries.extend(later.entries);
        self
    }

    /// Applies these writes to a plain map, as a host's transaction would.
    pub fn apply_to(&self, map: &mut BTreeMap<String, String>) {
        if self.clear_first {
            map.clear();
        }
        for (key, value) in &self.entries {
            match value {
                Some(v) => map.insert(key.clone(), v.clone()),
                None => map.remove(key),
            };
        }
    }
}

#[derive(Serialize, Deserialize)]
struct SavedBinding {
    server_url: String,
    profile: ProfileId,
}

fn failed(detail: impl Into<String>) -> StoreError {
    StoreError {
        detail: detail.into(),
    }
}

fn json<T: Serialize>(value: &T) -> String {
    serde_json::to_string(value).expect("plain data always serialises")
}

fn parse<T: for<'de> Deserialize<'de>>(key: &str, value: &str) -> Result<T, StoreError> {
    serde_json::from_str(value).map_err(|e| failed(format!("the saved {key} is unreadable: {e}")))
}

fn queue_key(arrival: u64) -> String {
    format!("{QUEUE}{arrival:020}")
}

fn aside_key(arrival: u64) -> String {
    format!("{ASIDE}{arrival:020}")
}

fn log_key(id: EventId) -> String {
    format!("{LOG}{:020}/{:020}", id.device.0, id.seq)
}

/// The sync state as key-value entries. See the module docs.
#[derive(Clone, Debug, Default)]
pub struct KvStore {
    clock: Option<ClockState>,
    cursor: Cursor,
    binding: Option<(String, ProfileId)>,
    /// Arrival number and event, oldest first.
    queue: Vec<(u64, Event)>,
    next_arrival: u64,
    log: BTreeMap<EventId, Event>,
    /// Unsent events of other profiles, by arrival number, oldest first (sync rules,
    /// section 19). Their arrival numbers are their own, apart from the queue's.
    aside: Vec<(u64, Event)>,
    next_aside: u64,
    /// The metadata cache's entries as saved, by key. Read only when the cache opens, so a
    /// damaged one costs the cache, never the sync state.
    cache: BTreeMap<String, String>,
    cache_owner: Option<String>,
    writes: KvWrites,
}

impl KvStore {
    /// An empty store. Its first writes record the format.
    pub fn new() -> KvStore {
        let mut store = KvStore::default();
        store.put(FORMAT, KV_FORMAT.to_string());
        store
    }

    /// The store the saved `entries` describe. Fails, changing nothing, if any entry can't be
    /// read, if the format is newer than this build's, or if a server binding has no clock
    /// state (its device number is gone, and making one up could repeat one). The host then
    /// sets the entries aside and starts [`KvStore::new`].
    pub fn load(
        entries: impl IntoIterator<Item = (String, String)>,
    ) -> Result<KvStore, StoreError> {
        let mut store = KvStore::default();
        let mut format = None;
        for (key, value) in entries {
            if key.starts_with(SET_ASIDE_PREFIX) {
                continue;
            }
            if key == FORMAT {
                format = Some(parse::<u32>(FORMAT, &value)?);
            } else if key == CLOCK {
                store.clock = Some(parse(CLOCK, &value)?);
            } else if key == CURSOR {
                store.cursor = parse(CURSOR, &value)?;
            } else if key == BINDING {
                let b: SavedBinding = parse(BINDING, &value)?;
                store.binding = Some((b.server_url, b.profile));
            } else if let Some(arrival) = key.strip_prefix(QUEUE) {
                let arrival: u64 = arrival
                    .parse()
                    .map_err(|_| failed(format!("a queue key is unreadable: {key}")))?;
                let event: Event = parse("queued event", &value)?;
                store.next_arrival = store.next_arrival.max(arrival + 1);
                store.queue.push((arrival, event));
            } else if let Some(arrival) = key.strip_prefix(ASIDE) {
                let arrival: u64 = arrival
                    .parse()
                    .map_err(|_| failed(format!("a set-aside key is unreadable: {key}")))?;
                let event: Event = parse("set-aside event", &value)?;
                store.next_aside = store.next_aside.max(arrival + 1);
                store.aside.push((arrival, event));
            } else if key.starts_with(CACHE) {
                store.cache.insert(key, value);
            } else if key == CACHE_OWNER {
                store.cache_owner = Some(value);
            } else if key.starts_with(LOG) {
                let event: Event = parse("event", &value)?;
                if log_key(event.id) != key {
                    return Err(failed(format!(
                        "an event is saved under the wrong key: {key}"
                    )));
                }
                store.log.insert(event.id, event);
            } else {
                return Err(failed(format!("an unknown entry: {key}")));
            }
        }
        match format {
            Some(KV_FORMAT) => {}
            // Nothing saved yet: a store this build makes from new.
            None if store.is_blank() => return Ok(KvStore::new()),
            None => return Err(failed("the saved entries have no format")),
            Some(newer) => {
                return Err(failed(format!(
                    "the saved entries are in format {newer}, newer than this app's {KV_FORMAT}"
                )));
            }
        }
        if store.binding.is_some() && store.clock.is_none() {
            return Err(failed("the device number for the server is missing"));
        }
        store.queue.sort_by_key(|(arrival, _)| *arrival);
        store.aside.sort_by_key(|(arrival, _)| *arrival);
        Ok(store)
    }

    fn is_blank(&self) -> bool {
        self.clock.is_none()
            && self.cursor == Cursor::default()
            && self.binding.is_none()
            && self.queue.is_empty()
            && self.log.is_empty()
            && self.aside.is_empty()
    }

    fn put(&mut self, key: &str, value: String) {
        self.writes.entries.insert(key.to_owned(), Some(value));
    }

    fn delete(&mut self, key: String) {
        self.writes.entries.insert(key, None);
    }

    /// What changed since the last call, for the host to write. Empty when nothing did.
    pub fn take_writes(&mut self) -> KvWrites {
        std::mem::take(&mut self.writes)
    }

    /// Gives back writes the host couldn't make, to be tried again before anything newer.
    pub fn give_back(&mut self, failed: KvWrites) {
        let newer = self.take_writes();
        self.writes = failed.then(newer);
    }

    /// The server whose numbers the events carry, and the profile's number there.
    pub fn server_binding(&self) -> Option<(String, ProfileId)> {
        self.binding.clone()
    }

    /// Replaces everything with `events`, all unsent, saves `clock`, and records the server
    /// and profile, in one set of writes. Set-aside copies stay, as on disk.
    pub fn bind_to_server(
        &mut self,
        events: &[Event],
        clock: &ClockState,
        server_url: &str,
        profile: ProfileId,
    ) {
        for (arrival, _) in std::mem::take(&mut self.queue) {
            self.delete(queue_key(arrival));
        }
        for id in std::mem::take(&mut self.log).into_keys() {
            self.delete(log_key(id));
        }
        if self.cursor != Cursor::default() {
            self.cursor = Cursor::default();
            self.delete(CURSOR.to_owned());
        }
        self.commit_local(events, clock)
            .expect("the memory side of the store never fails");
        self.binding = Some((server_url.to_owned(), profile));
        self.put(
            BINDING,
            json(&SavedBinding {
                server_url: server_url.to_owned(),
                profile,
            }),
        );
    }

    /// Forgets everything, set-aside copies too, for a sign-out (CORE-169).
    pub fn erase_everything(&mut self) {
        *self = KvStore::new();
        self.writes.clear_first = true;
    }

    /// What a cache purge does: the log, the cursor and the metadata cache go, the durable
    /// parts stay.
    pub fn purge_cache(&mut self) {
        for id in std::mem::take(&mut self.log).into_keys() {
            self.delete(log_key(id));
        }
        let _ = self.cache_clear();
        self.cursor = Cursor::default();
        self.delete(CURSOR.to_owned());
    }
}

impl CacheBackend for KvStore {
    fn cache_index(&self) -> Result<Vec<CacheMeta>, StoreError> {
        self.cache
            .iter()
            .map(|(key, value)| parse::<SavedAnswer>(key, value).map(|a| a.meta))
            .collect()
    }

    fn cache_body(&self, profile: &str, key: &str) -> Result<Option<String>, StoreError> {
        let key = cache_key(profile, key);
        self.cache
            .get(&key)
            .map(|value| parse::<SavedAnswer>(&key, value).map(|a| a.body))
            .transpose()
    }

    fn cache_put(&mut self, meta: &CacheMeta, body: Option<&str>) -> Result<(), StoreError> {
        let key = cache_key(&meta.profile, &meta.query.key());
        let body = match body {
            Some(body) => body.to_owned(),
            None => self
                .cache_body(&meta.profile, &meta.query.key())?
                .unwrap_or_default(),
        };
        let value = json(&SavedAnswer {
            meta: meta.clone(),
            body,
        });
        self.put(&key, value.clone());
        self.cache.insert(key, value);
        Ok(())
    }

    fn cache_delete(&mut self, profile: &str, key: &str) -> Result<(), StoreError> {
        let key = cache_key(profile, key);
        if self.cache.remove(&key).is_some() {
            self.delete(key);
        }
        Ok(())
    }

    fn cache_clear(&mut self) -> Result<(), StoreError> {
        for key in std::mem::take(&mut self.cache).into_keys() {
            self.delete(key);
        }
        if self.cache_owner.take().is_some() {
            self.delete(CACHE_OWNER.to_owned());
        }
        Ok(())
    }

    fn cache_owner(&self) -> Result<Option<CacheOwner>, StoreError> {
        self.cache_owner
            .as_deref()
            .map(|value| parse(CACHE_OWNER, value))
            .transpose()
    }

    fn set_cache_owner(&mut self, owner: Option<&CacheOwner>) -> Result<(), StoreError> {
        match owner {
            Some(owner) => {
                let value = json(owner);
                self.put(CACHE_OWNER, value.clone());
                self.cache_owner = Some(value);
            }
            None => {
                if self.cache_owner.take().is_some() {
                    self.delete(CACHE_OWNER.to_owned());
                }
            }
        }
        Ok(())
    }
}

impl SyncStore for KvStore {
    fn load_clock(&self) -> Result<Option<ClockState>, StoreError> {
        Ok(self.clock)
    }

    fn save_clock(&mut self, clock: &ClockState) -> Result<(), StoreError> {
        self.clock = Some(*clock);
        self.put(CLOCK, json(clock));
        Ok(())
    }

    fn commit_local(&mut self, events: &[Event], clock: &ClockState) -> Result<(), StoreError> {
        for e in events {
            self.put_event(e)?;
            let arrival = self.next_arrival;
            self.next_arrival += 1;
            self.put(&queue_key(arrival), json(e));
            self.queue.push((arrival, e.clone()));
        }
        self.save_clock(clock)
    }

    fn queue(&self) -> Result<Vec<Event>, StoreError> {
        Ok(self.queue.iter().map(|(_, e)| e.clone()).collect())
    }

    fn queue_len(&self) -> Result<usize, StoreError> {
        Ok(self.queue.len())
    }

    fn remove_from_queue(&mut self, ids: &[EventId]) -> Result<(), StoreError> {
        let (gone, kept) = std::mem::take(&mut self.queue)
            .into_iter()
            .partition(|(_, e)| ids.contains(&e.id));
        self.queue = kept;
        for (arrival, _) in gone {
            self.delete(queue_key(arrival));
        }
        Ok(())
    }

    fn forget_queued(&mut self, ids: &[EventId]) -> Result<(), StoreError> {
        self.remove_from_queue(ids)?;
        for id in ids {
            if self.log.remove(id).is_some() {
                self.delete(log_key(*id));
            }
        }
        Ok(())
    }

    fn load_cursor(&self) -> Result<Cursor, StoreError> {
        Ok(self.cursor)
    }

    fn save_cursor(&mut self, cursor: Cursor) -> Result<(), StoreError> {
        self.cursor = cursor;
        self.put(CURSOR, json(&cursor));
        Ok(())
    }

    fn event_hlc(&self, id: EventId) -> Result<Option<Hlc>, StoreError> {
        Ok(self.log.get(&id).map(|e| e.hlc))
    }

    fn put_event(&mut self, event: &Event) -> Result<(), StoreError> {
        self.log.insert(event.id, event.clone());
        self.put(&log_key(event.id), json(event));
        Ok(())
    }

    fn all_events(&self) -> Result<Vec<Event>, StoreError> {
        Ok(self.log.values().cloned().collect())
    }

    fn events_for(&self, target: &Target) -> Result<Vec<Event>, StoreError> {
        Ok(self
            .log
            .values()
            .filter(|e| &e.target() == target)
            .cloned()
            .collect())
    }

    /// One set of writes, so the host writes it in one transaction.
    fn switch_profile(&mut self, to: ProfileId) -> Result<(), StoreError> {
        for (arrival, e) in std::mem::take(&mut self.queue) {
            self.delete(queue_key(arrival));
            let at = self.next_aside;
            self.next_aside += 1;
            self.put(&aside_key(at), json(&e));
            self.aside.push((at, e));
        }
        for id in std::mem::take(&mut self.log).into_keys() {
            self.delete(log_key(id));
        }
        if self.cursor != Cursor::default() {
            self.cursor = Cursor::default();
            self.delete(CURSOR.to_owned());
        }
        let (back, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.aside)
            .into_iter()
            .partition(|(_, e)| e.profile == to);
        self.aside = kept;
        for (at, e) in back {
            self.delete(aside_key(at));
            self.put_event(&e)?;
            let arrival = self.next_arrival;
            self.next_arrival += 1;
            self.put(&queue_key(arrival), json(&e));
            self.queue.push((arrival, e));
        }
        if let Some((server_url, _)) = self.binding.take() {
            self.binding = Some((server_url.clone(), to));
            self.put(
                BINDING,
                json(&SavedBinding {
                    server_url,
                    profile: to,
                }),
            );
        }
        Ok(())
    }

    fn set_aside(&self) -> Result<Vec<Event>, StoreError> {
        Ok(self.aside.iter().map(|(_, e)| e.clone()).collect())
    }
}
