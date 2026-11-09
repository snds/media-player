//! The metadata cache (CORE-031): the catalogue answers screens read, kept per profile, in the
//! same store as the sync state on every host.
//!
//! Each answer is the server's JSON as it came (keys sorted, no spaces; see
//! `core_api_client::ApiClient::home_json`), under the profile it was fetched for and the
//! [`CacheQuery`] that fetched it. The rules live here once, in [`MetadataCache`]; a backend
//! only keeps records ([`CacheBackend`]): memory ([`MemoryCache`]), SQLite and the browser's
//! key-value store. So the three can't differ in what they keep, mark stale or remove.
//!
//! - **Per profile.** Every record carries its profile's ID, and a read names the profile. A
//!   read for one profile never returns another's record, whatever is in the store.
//! - **Who it belongs to.** [`CacheOwner`] is the server, and the profile the server last
//!   confirmed this device is on. `None` for the profile means nobody knows: in the middle of
//!   a switch, or after one that may or may not have reached the server. The facade then shows
//!   no cached answer at all (core/docs/sync-rules.md section 18).
//! - **Stale.** A server event marks what it touches as stale ([`Change`]); the answer still
//!   shows, marked, until a refresh replaces it.
//! - **Size.** At most [`CacheLimits::max_entries`] records and [`CacheLimits::max_bytes`] of
//!   bodies. Past either, the oldest-written records go first. The record just written always
//!   stays, even when it alone is over the cap.

use core_sync::StoreError;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// One catalogue question a screen asks.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CacheQuery {
    /// `GET /api/v1/libraries`, first page.
    Libraries,
    /// `GET /api/v1/libraries/{library_id}/items`, first page, top level or under a parent.
    LibraryItems {
        library_id: String,
        parent_id: Option<String>,
    },
    /// `GET /api/v1/items/{item_id}`.
    Item { item_id: String },
    /// `GET /api/v1/home`.
    Home,
    /// `GET /api/v1/search?q=…`, first page of every group.
    Search { text: String },
}

impl CacheQuery {
    /// The record's key: the query as JSON, so two queries never share one.
    pub fn key(&self) -> String {
        serde_json::to_string(self).expect("plain data always serialises")
    }

    fn library_id(&self) -> Option<&str> {
        match self {
            CacheQuery::LibraryItems { library_id, .. } => Some(library_id),
            _ => None,
        }
    }
}

/// How much the cache may hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CacheLimits {
    pub max_entries: usize,
    /// Bytes of JSON bodies, all profiles together.
    pub max_bytes: u64,
}

impl Default for CacheLimits {
    /// 1,000 answers and 16 MB: a few hundred screens for each of a household's profiles, and
    /// well within what a browser gives a site.
    fn default() -> CacheLimits {
        CacheLimits {
            max_entries: 1_000,
            max_bytes: 16 * 1024 * 1024,
        }
    }
}

/// Everything about one record but its body. Backends keep it as they like, and hand it back
/// unchanged.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheMeta {
    /// The server's profile ID, such as `prf_01J9…`.
    pub profile: String,
    pub query: CacheQuery,
    /// When it was written, in the cache's own order: oldest first goes first.
    pub seq: u64,
    /// When the server gave it, on the host's clock.
    pub fetched_ms: u64,
    /// A server event said it may be out of date.
    pub stale: bool,
    /// The body's length in bytes.
    pub bytes: u64,
    /// FNV-1a of the body, to tell a changed answer without reading the old one.
    pub hash: u64,
    /// The library it belongs to: an item list's, or an item's own.
    pub library_id: Option<String>,
    /// Every `id` in the body: the items, libraries and files it shows.
    pub refs: BTreeSet<String>,
}

/// The server the cache's records came from, and the profile this device is on there.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheOwner {
    pub server_url: String,
    /// The profile the server last confirmed, or `None` while nobody knows.
    pub profile: Option<String>,
}

/// One answer read back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cached {
    pub body: String,
    pub fetched_ms: u64,
    pub stale: bool,
}

/// A record, as `(profile, query)`.
pub type CacheRef = (String, CacheQuery);

/// What a store did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stored {
    /// What a screen reads changed: a new body, or a stale one made fresh.
    pub changed: bool,
    /// Records removed to stay under the limits, oldest first.
    pub evicted: Vec<CacheRef>,
}

/// One item from `library.items_changed`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangedItem {
    pub id: String,
    pub parent_id: Option<String>,
    /// New, rather than brought up to date.
    pub added: bool,
}

/// What the server said changed. [`MetadataCache::invalidate`] marks exactly what each touches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// `library.changed`. `contents` is false for `created` and `updated` (its name or type),
    /// which only the library list shows; true for `folders_changed` and `deleted`, after
    /// which its items may have come or gone.
    LibraryChanged { library_id: String, contents: bool },
    /// `library.items_changed`.
    ItemsChanged {
        library_id: String,
        items: Vec<ChangedItem>,
    },
    /// `library.scan_progressed` with the scan `finished` or `ended`.
    ScanEnded { library_id: String },
    /// `watch_state.changed`: the home rails (continue watching, next up).
    WatchStateChanged,
    /// Events may have been missed, as after a reconnect: everything.
    Everything,
}

fn is_list_of_everything(query: &CacheQuery) -> bool {
    matches!(query, CacheQuery::Home | CacheQuery::Search { .. })
}

impl Change {
    /// Whether this change touches `meta`. The table is in core/docs/sync-rules.md section 18.
    pub fn touches(&self, meta: &CacheMeta) -> bool {
        let in_library = |l: &str| meta.library_id.as_deref() == Some(l);
        match self {
            Change::LibraryChanged {
                library_id,
                contents,
            } => {
                meta.query == CacheQuery::Libraries
                    || (*contents && (in_library(library_id) || is_list_of_everything(&meta.query)))
            }
            Change::ItemsChanged { library_id, items } => items.iter().any(|item| {
                meta.refs.contains(&item.id)
                    || (item.added
                        && (is_list_of_everything(&meta.query)
                            || meta.query
                                == CacheQuery::LibraryItems {
                                    library_id: library_id.clone(),
                                    parent_id: item.parent_id.clone(),
                                }))
            }),
            Change::ScanEnded { library_id } => {
                meta.query == CacheQuery::Libraries
                    || in_library(library_id)
                    || is_list_of_everything(&meta.query)
            }
            Change::WatchStateChanged => meta.query == CacheQuery::Home,
            Change::Everything => true,
        }
    }
}

/// Where records are kept. Each call is one change; the rules are [`MetadataCache`]'s.
pub trait CacheBackend {
    /// Every record's [`CacheMeta`], in any order.
    fn cache_index(&self) -> Result<Vec<CacheMeta>, StoreError>;
    fn cache_body(&self, profile: &str, key: &str) -> Result<Option<String>, StoreError>;
    /// Writes a record. `None` keeps the body it has and changes only `meta`.
    fn cache_put(&mut self, meta: &CacheMeta, body: Option<&str>) -> Result<(), StoreError>;
    fn cache_delete(&mut self, profile: &str, key: &str) -> Result<(), StoreError>;
    /// Every record and the owner.
    fn cache_clear(&mut self) -> Result<(), StoreError>;
    fn cache_owner(&self) -> Result<Option<CacheOwner>, StoreError>;
    fn set_cache_owner(&mut self, owner: Option<&CacheOwner>) -> Result<(), StoreError>;
}

/// FNV-1a.
fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// Every value of an `id` field, at any depth, and an item's own `library_id`.
fn read_body(body: &str) -> (BTreeSet<String>, Option<String>) {
    fn walk(value: &serde_json::Value, refs: &mut BTreeSet<String>) {
        match value {
            serde_json::Value::Object(fields) => {
                for (name, field) in fields {
                    match field {
                        serde_json::Value::String(id) if name == "id" => {
                            refs.insert(id.clone());
                        }
                        other => walk(other, refs),
                    }
                }
            }
            serde_json::Value::Array(items) => items.iter().for_each(|v| walk(v, refs)),
            _ => {}
        }
    }
    let value: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
    let mut refs = BTreeSet::new();
    walk(&value, &mut refs);
    let library = value["library_id"].as_str().map(str::to_owned);
    (refs, library)
}

/// The cache's rules, over any [`CacheBackend`]. It keeps every record's [`CacheMeta`] in
/// memory, so deciding what to mark or remove reads no bodies.
#[derive(Clone, Debug, Default)]
pub struct MetadataCache {
    index: BTreeMap<(String, String), CacheMeta>,
    owner: Option<CacheOwner>,
    next_seq: u64,
    limits: CacheLimits,
    bytes: u64,
}

impl MetadataCache {
    /// The cache the backend holds. A backend that can't be read is cleared: everything in it
    /// can be fetched again.
    pub fn open(backend: &mut impl CacheBackend, limits: CacheLimits) -> MetadataCache {
        let mut cache = MetadataCache {
            limits,
            ..MetadataCache::default()
        };
        match (backend.cache_index(), backend.cache_owner()) {
            (Ok(index), Ok(owner)) => {
                cache.owner = owner;
                for meta in index {
                    cache.next_seq = cache.next_seq.max(meta.seq + 1);
                    cache.bytes += meta.bytes;
                    cache
                        .index
                        .insert((meta.profile.clone(), meta.query.key()), meta);
                }
            }
            _ => {
                let _ = backend.cache_clear();
            }
        }
        cache
    }

    pub fn limits(&self) -> CacheLimits {
        self.limits
    }

    pub fn owner(&self) -> Option<&CacheOwner> {
        self.owner.as_ref()
    }

    /// Records who the records belong to. It doesn't clear anything: [`Self::clear`] does.
    pub fn set_owner(
        &mut self,
        backend: &mut impl CacheBackend,
        owner: Option<CacheOwner>,
    ) -> Result<(), StoreError> {
        backend.set_cache_owner(owner.as_ref())?;
        self.owner = owner;
        Ok(())
    }

    /// Every record's meta, oldest-written first.
    pub fn entries(&self) -> Vec<CacheMeta> {
        let mut all: Vec<CacheMeta> = self.index.values().cloned().collect();
        all.sort_by_key(|m| m.seq);
        all
    }

    /// The bytes of every body together.
    pub fn bytes(&self) -> u64 {
        self.bytes
    }

    /// `profile`'s answer to `query`, if kept. Never another profile's.
    pub fn read(
        &self,
        backend: &impl CacheBackend,
        profile: &str,
        query: &CacheQuery,
    ) -> Result<Option<Cached>, StoreError> {
        let key = query.key();
        let Some(meta) = self.index.get(&(profile.to_owned(), key.clone())) else {
            return Ok(None);
        };
        Ok(backend.cache_body(profile, &key)?.map(|body| Cached {
            body,
            fetched_ms: meta.fetched_ms,
            stale: meta.stale,
        }))
    }

    /// Keeps `body` as `profile`'s answer to `query`, fetched at `now_ms`, then removes the
    /// oldest records until the cache is within its limits.
    pub fn store(
        &mut self,
        backend: &mut impl CacheBackend,
        profile: &str,
        query: &CacheQuery,
        body: &str,
        now_ms: u64,
    ) -> Result<Stored, StoreError> {
        let key = query.key();
        let id = (profile.to_owned(), key.clone());
        let hash = hash(body);
        let bytes = body.len() as u64;
        let old = self.index.get(&id).cloned();
        let same = match &old {
            Some(old) if old.hash == hash && old.bytes == bytes => {
                backend.cache_body(profile, &key)?.as_deref() == Some(body)
            }
            _ => false,
        };
        let changed = !same || old.as_ref().is_some_and(|o| o.stale);
        let (refs, from_body) = if same {
            let old = old.as_ref().expect("same means there was one");
            (old.refs.clone(), old.library_id.clone())
        } else {
            read_body(body)
        };
        let meta = CacheMeta {
            profile: profile.to_owned(),
            query: query.clone(),
            seq: self.next_seq,
            fetched_ms: now_ms,
            stale: false,
            bytes,
            hash,
            library_id: query.library_id().map(str::to_owned).or(from_body),
            refs,
        };
        backend.cache_put(&meta, (!same).then_some(body))?;
        self.next_seq += 1;
        if let Some(old) = &old {
            self.bytes -= old.bytes;
        }
        self.bytes += bytes;
        self.index.insert(id.clone(), meta);
        let evicted = self.evict(backend, &id)?;
        Ok(Stored { changed, evicted })
    }

    /// Removes the oldest-written records, never `keep`, until within the limits.
    fn evict(
        &mut self,
        backend: &mut impl CacheBackend,
        keep: &(String, String),
    ) -> Result<Vec<CacheRef>, StoreError> {
        let mut evicted = Vec::new();
        while self.index.len() > self.limits.max_entries || self.bytes > self.limits.max_bytes {
            let oldest = self
                .index
                .iter()
                .filter(|(id, _)| *id != keep)
                .min_by_key(|(_, m)| m.seq)
                .map(|(id, _)| id.clone());
            let Some(oldest) = oldest else { break };
            let meta = self.drop_record(backend, &oldest)?;
            evicted.push((meta.profile, meta.query));
        }
        Ok(evicted)
    }

    fn drop_record(
        &mut self,
        backend: &mut impl CacheBackend,
        id: &(String, String),
    ) -> Result<CacheMeta, StoreError> {
        backend.cache_delete(&id.0, &id.1)?;
        let meta = self
            .index
            .remove(id)
            .expect("only known records are dropped");
        self.bytes -= meta.bytes;
        Ok(meta)
    }

    /// Forgets `profile`'s answer to `query`, as when the server says it's gone. True if there
    /// was one.
    pub fn remove(
        &mut self,
        backend: &mut impl CacheBackend,
        profile: &str,
        query: &CacheQuery,
    ) -> Result<bool, StoreError> {
        let id = (profile.to_owned(), query.key());
        if !self.index.contains_key(&id) {
            return Ok(false);
        }
        self.drop_record(backend, &id)?;
        Ok(true)
    }

    /// Marks stale every record `change` touches, of every profile. Returns those it marked,
    /// oldest first; already stale ones aren't marked again.
    pub fn invalidate(
        &mut self,
        backend: &mut impl CacheBackend,
        change: &Change,
    ) -> Result<Vec<CacheRef>, StoreError> {
        self.mark(backend, |meta| change.touches(meta))
    }

    /// Marks stale every record of `profile`, as when this device moves onto it: events for it
    /// may have been missed while another profile was on.
    pub fn invalidate_profile(
        &mut self,
        backend: &mut impl CacheBackend,
        profile: &str,
    ) -> Result<Vec<CacheRef>, StoreError> {
        self.mark(backend, |meta| meta.profile == profile)
    }

    fn mark(
        &mut self,
        backend: &mut impl CacheBackend,
        touched: impl Fn(&CacheMeta) -> bool,
    ) -> Result<Vec<CacheRef>, StoreError> {
        let mut marked: Vec<&mut CacheMeta> = self
            .index
            .values_mut()
            .filter(|m| !m.stale && touched(m))
            .collect();
        marked.sort_by_key(|m| m.seq);
        let mut out = Vec::with_capacity(marked.len());
        for meta in marked {
            meta.stale = true;
            backend.cache_put(meta, None)?;
            out.push((meta.profile.clone(), meta.query.clone()));
        }
        Ok(out)
    }

    /// Removes every record of `profile`, as when the server says it can't be used now.
    pub fn forget_profile(
        &mut self,
        backend: &mut impl CacheBackend,
        profile: &str,
    ) -> Result<Vec<CacheRef>, StoreError> {
        let ids: Vec<(String, String)> = self
            .index
            .keys()
            .filter(|(p, _)| p == profile)
            .cloned()
            .collect();
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            let meta = self.drop_record(backend, &id)?;
            out.push((meta.profile, meta.query));
        }
        Ok(out)
    }

    /// Forgets every record and the owner. Returns what was kept.
    pub fn clear(&mut self, backend: &mut impl CacheBackend) -> Result<Vec<CacheRef>, StoreError> {
        let gone = self
            .entries()
            .into_iter()
            .map(|m| (m.profile, m.query))
            .collect();
        self.index.clear();
        self.owner = None;
        self.bytes = 0;
        backend.cache_clear()?;
        Ok(gone)
    }

    /// Forgets what this holds in memory, without touching a backend: for a store that was
    /// erased underneath it, as at sign-out.
    pub fn reset(&mut self) {
        let limits = self.limits;
        *self = MetadataCache {
            limits,
            ..MetadataCache::default()
        };
    }
}

/// The cache in memory, for a core that keeps nothing on disk.
#[derive(Clone, Debug, Default)]
pub struct MemoryCache {
    records: BTreeMap<(String, String), (CacheMeta, String)>,
    owner: Option<CacheOwner>,
}

impl CacheBackend for MemoryCache {
    fn cache_index(&self) -> Result<Vec<CacheMeta>, StoreError> {
        Ok(self.records.values().map(|(m, _)| m.clone()).collect())
    }

    fn cache_body(&self, profile: &str, key: &str) -> Result<Option<String>, StoreError> {
        Ok(self
            .records
            .get(&(profile.to_owned(), key.to_owned()))
            .map(|(_, b)| b.clone()))
    }

    fn cache_put(&mut self, meta: &CacheMeta, body: Option<&str>) -> Result<(), StoreError> {
        let id = (meta.profile.clone(), meta.query.key());
        let body = match body {
            Some(b) => b.to_owned(),
            None => self
                .records
                .get(&id)
                .map(|(_, b)| b.clone())
                .unwrap_or_default(),
        };
        self.records.insert(id, (meta.clone(), body));
        Ok(())
    }

    fn cache_delete(&mut self, profile: &str, key: &str) -> Result<(), StoreError> {
        self.records.remove(&(profile.to_owned(), key.to_owned()));
        Ok(())
    }

    fn cache_clear(&mut self) -> Result<(), StoreError> {
        self.records.clear();
        self.owner = None;
        Ok(())
    }

    fn cache_owner(&self) -> Result<Option<CacheOwner>, StoreError> {
        Ok(self.owner.clone())
    }

    fn set_cache_owner(&mut self, owner: Option<&CacheOwner>) -> Result<(), StoreError> {
        self.owner = owner.cloned();
        Ok(())
    }
}
