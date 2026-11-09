//! Where the facade keeps its sync state (CORE-161).
//!
//! - **On disk**, when the host names a data folder (`Core::start_in`). One SQLite file,
//!   [`STORE_FILE`], holds the unsent queue, the clock state with the device number, the pull
//!   cursor, the event log, and the server those numbers belong to. All of it survives a
//!   restart, so a restart keeps its device number (sync rules, section 2) and pulls on from
//!   where it stopped.
//! - **In the browser's IndexedDB** (CORE-118), when the WebAssembly host opens the core with
//!   `CoreHandle.open`: the same state as key-value entries, in [`core_store::KvStore`]. The
//!   host reads them at start and writes what changed after each call (`Core::start_on_kv`).
//! - **In memory**, when the host names no folder or store, for a shared-computer sign-in in
//!   the browser, and when nothing can be kept. A restart there loses everything unsent, and
//!   the first round after it takes a new device number.
//! - **A file that can't be read** never stops the app. It is moved aside, not deleted, as
//!   `sync.sqlite3.unreadable-<ms>`, and a fresh file starts. The fresh file has no clock
//!   state, so the first round takes a new device number: the old number is never reused.
//!   `SyncStatus` shows the problem. If even a fresh file can't be made, the core runs in
//!   memory and says so.
//! - **A file bound to a server but with no clock state** counts as unreadable. Its device
//!   number is gone, and making one up would reuse a number.
//! - **A sign-out erases it all** (CORE-169): the file is wiped in place so no old bytes stay,
//!   and any copy set aside as unreadable is deleted, since it holds the same account.
//! - **The metadata cache lives in the same store** (CORE-031): cache tables in the SQLite file,
//!   `cache/…` entries in the browser's store, and a map beside the sync state in memory. So it
//!   goes where the sync state goes, and a sign-out erases it with everything else.

use core_store::{CacheBackend, CacheMeta, CacheOwner, MemoryCache};
use core_sync::{
    ClockState, Cursor, DeviceId, EngineConfig, Event, EventId, Hlc, MemoryStore, ProfileId,
    StoreError, SyncEngine, SyncStore, Target,
};

/// The file in the host's data folder.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) const STORE_FILE: &str = "sync.sqlite3";

/// The server whose numbers the store's events carry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Binding {
    pub server_url: String,
    pub profile: ProfileId,
}

/// The facade's store: SQLite on disk, the browser's key-value store, or memory.
#[derive(Debug)]
pub(crate) enum LocalStore {
    /// The sync state, and the metadata cache beside it.
    Memory(MemoryStore, MemoryCache),
    #[cfg(not(target_arch = "wasm32"))]
    Disk(core_store::SqliteStore),
    Kv(core_store::KvStore),
}

macro_rules! each {
    ($self:ident, $s:ident => $e:expr) => {
        match $self {
            LocalStore::Memory($s, _) => $e,
            LocalStore::Kv($s) => $e,
            #[cfg(not(target_arch = "wasm32"))]
            LocalStore::Disk($s) => $e,
        }
    };
}

impl LocalStore {
    pub fn memory() -> LocalStore {
        LocalStore::Memory(MemoryStore::new(), MemoryCache::default())
    }

    /// Replaces everything with `events`, all unsent, saves `clock`, and records `binding`, as
    /// one step. On disk it is one transaction, so a failure changes nothing. Memory keeps no
    /// binding: the facade holds it, and a restart forgets both.
    pub fn bind_to_server(
        &mut self,
        events: &[Event],
        clock: &ClockState,
        binding: &Binding,
    ) -> Result<(), StoreError> {
        match self {
            LocalStore::Memory(store, _) => {
                let mut fresh = MemoryStore::new();
                fresh.commit_local(events, clock)?;
                *store = fresh;
                let _ = binding;
                Ok(())
            }
            #[cfg(not(target_arch = "wasm32"))]
            LocalStore::Disk(store) => {
                store.bind_to_server(events, clock, &binding.server_url, binding.profile)
            }
            LocalStore::Kv(store) => {
                store.bind_to_server(events, clock, &binding.server_url, binding.profile);
                Ok(())
            }
        }
    }

    /// Forgets everything, for a sign-out (CORE-169): on disk the file is wiped so no old
    /// bytes stay in it, and any earlier file set aside as unreadable is deleted too, since it
    /// holds the same account's history. The browser's store asks its host to clear every
    /// entry, set-aside copies included.
    pub fn erase(&mut self) -> Result<(), StoreError> {
        match self {
            LocalStore::Memory(store, cache) => {
                *store = MemoryStore::new();
                *cache = MemoryCache::default();
                Ok(())
            }
            LocalStore::Kv(store) => {
                store.erase_everything();
                Ok(())
            }
            #[cfg(not(target_arch = "wasm32"))]
            LocalStore::Disk(store) => {
                store.erase_everything()?;
                match store.path() {
                    Some(path) => disk::delete_set_aside(path),
                    None => Ok(()),
                }
            }
        }
    }
}

impl SyncStore for LocalStore {
    fn load_clock(&self) -> Result<Option<ClockState>, StoreError> {
        each!(self, s => s.load_clock())
    }
    fn save_clock(&mut self, clock: &ClockState) -> Result<(), StoreError> {
        each!(self, s => s.save_clock(clock))
    }
    fn commit_local(&mut self, events: &[Event], clock: &ClockState) -> Result<(), StoreError> {
        each!(self, s => s.commit_local(events, clock))
    }
    fn queue(&self) -> Result<Vec<Event>, StoreError> {
        each!(self, s => s.queue())
    }
    fn queue_len(&self) -> Result<usize, StoreError> {
        each!(self, s => s.queue_len())
    }
    fn remove_from_queue(&mut self, ids: &[EventId]) -> Result<(), StoreError> {
        each!(self, s => s.remove_from_queue(ids))
    }
    fn forget_queued(&mut self, ids: &[EventId]) -> Result<(), StoreError> {
        each!(self, s => s.forget_queued(ids))
    }
    fn load_cursor(&self) -> Result<Cursor, StoreError> {
        each!(self, s => s.load_cursor())
    }
    fn save_cursor(&mut self, cursor: Cursor) -> Result<(), StoreError> {
        each!(self, s => s.save_cursor(cursor))
    }
    fn event_hlc(&self, id: EventId) -> Result<Option<Hlc>, StoreError> {
        each!(self, s => s.event_hlc(id))
    }
    fn put_event(&mut self, event: &Event) -> Result<(), StoreError> {
        each!(self, s => s.put_event(event))
    }
    fn all_events(&self) -> Result<Vec<Event>, StoreError> {
        each!(self, s => s.all_events())
    }
    fn events_for(&self, target: &Target) -> Result<Vec<Event>, StoreError> {
        each!(self, s => s.events_for(target))
    }
    fn switch_profile(&mut self, to: ProfileId) -> Result<(), StoreError> {
        each!(self, s => s.switch_profile(to))
    }
    fn set_aside(&self) -> Result<Vec<Event>, StoreError> {
        each!(self, s => s.set_aside())
    }
}

/// The metadata cache (CORE-031), in whichever store this is.
macro_rules! cache_of {
    ($self:ident, $c:ident => $e:expr) => {
        match $self {
            LocalStore::Memory(_, $c) => $e,
            LocalStore::Kv($c) => $e,
            #[cfg(not(target_arch = "wasm32"))]
            LocalStore::Disk($c) => $e,
        }
    };
}

impl CacheBackend for LocalStore {
    fn cache_index(&self) -> Result<Vec<CacheMeta>, StoreError> {
        cache_of!(self, c => c.cache_index())
    }
    fn cache_body(&self, profile: &str, key: &str) -> Result<Option<String>, StoreError> {
        cache_of!(self, c => c.cache_body(profile, key))
    }
    fn cache_put(&mut self, meta: &CacheMeta, body: Option<&str>) -> Result<(), StoreError> {
        cache_of!(self, c => c.cache_put(meta, body))
    }
    fn cache_delete(&mut self, profile: &str, key: &str) -> Result<(), StoreError> {
        cache_of!(self, c => c.cache_delete(profile, key))
    }
    fn cache_clear(&mut self) -> Result<(), StoreError> {
        cache_of!(self, c => c.cache_clear())
    }
    fn cache_owner(&self) -> Result<Option<CacheOwner>, StoreError> {
        cache_of!(self, c => c.cache_owner())
    }
    fn set_cache_owner(&mut self, owner: Option<&CacheOwner>) -> Result<(), StoreError> {
        cache_of!(self, c => c.set_cache_owner(owner))
    }
}

/// What opening the store gave.
pub(crate) struct Opened {
    pub engine: SyncEngine<LocalStore>,
    pub binding: Option<Binding>,
    /// Why the saved state couldn't be used, if it couldn't.
    pub problem: Option<OpenProblem>,
}

pub(crate) enum OpenProblem {
    /// The file, or the browser's entries, were unreadable. They were moved aside and a fresh
    /// store started.
    StartedFresh(StoreError),
    /// Nothing could be kept on disk. The core runs in memory.
    MemoryOnly(StoreError),
}

/// The engine on memory, with this device's own numbers.
pub(crate) fn in_memory(profile: ProfileId, device: DeviceId) -> Result<Opened, StoreError> {
    Ok(Opened {
        engine: SyncEngine::open(LocalStore::memory(), EngineConfig::new(profile), || device)?,
        binding: None,
        problem: None,
    })
}

/// What the browser's host found in IndexedDB at start (CORE-118), for `Core::start_on_kv`.
#[derive(Debug)]
// Made once, at start, and moved straight into the core: boxing the store would only change
// what every host writes.
#[allow(clippy::large_enum_variant)]
pub enum KvStart {
    /// The saved entries loaded, or there were none yet.
    Saved(core_store::KvStore),
    /// The saved entries couldn't be used ([`core_store::KvStore::load`] refused them), and the
    /// host has set them aside under `unreadable-<ms>/`. The core starts fresh, which takes a
    /// new device number at the next round, and shows `CORE.STORE_RESET`.
    StartedFresh { why: String },
    /// Nothing can be kept: storage refused, or another tab holds the store. The core runs in
    /// memory and shows `CORE.STORE_FAILED`.
    MemoryOnly { why: String },
}

/// The engine on the browser's store, or on memory if it can't be used.
pub(crate) fn on_kv(
    start: KvStart,
    profile: ProfileId,
    device: DeviceId,
) -> Result<Opened, StoreError> {
    let (store, problem) = match start {
        KvStart::Saved(store) => (store, None),
        KvStart::StartedFresh { why } => (
            core_store::KvStore::new(),
            Some(OpenProblem::StartedFresh(StoreError { detail: why })),
        ),
        KvStart::MemoryOnly { why } => {
            let mut opened = in_memory(profile, device)?;
            opened.problem = Some(OpenProblem::MemoryOnly(StoreError { detail: why }));
            return Ok(opened);
        }
    };
    let binding = store.server_binding().map(|(server_url, profile)| Binding {
        server_url,
        profile,
    });
    let profile = binding.as_ref().map_or(profile, |b| b.profile);
    let engine = SyncEngine::open(LocalStore::Kv(store), EngineConfig::new(profile), || device)?;
    Ok(Opened {
        engine,
        binding,
        problem,
    })
}

#[cfg(not(target_arch = "wasm32"))]
mod disk {
    use super::*;
    use core_store::SqliteStore;
    use std::path::Path;

    fn io(e: std::io::Error) -> StoreError {
        StoreError {
            detail: e.to_string(),
        }
    }

    /// Opens the file and reads everything once, so damage shows now, not at the first push.
    fn read(
        path: &Path,
        profile: ProfileId,
        device: DeviceId,
    ) -> Result<(SyncEngine<LocalStore>, Option<Binding>), StoreError> {
        let store = SqliteStore::open(path)?;
        let binding = store
            .server_binding()?
            .map(|(server_url, profile)| Binding {
                server_url,
                profile,
            });
        if binding.is_some() && store.load_clock()?.is_none() {
            return Err(StoreError {
                detail: "the device number for the server is missing".to_owned(),
            });
        }
        store.queue()?;
        let profile = binding.as_ref().map_or(profile, |b| b.profile);
        let engine = SyncEngine::open(LocalStore::Disk(store), EngineConfig::new(profile), || {
            device
        })?;
        Ok((engine, binding))
    }

    /// Moves the file, and SQLite's two side files, out of the way. Nothing is deleted.
    fn move_aside(path: &Path, now_ms: u64) -> Result<(), StoreError> {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("store");
        for side in ["", "-wal", "-shm"] {
            let from = path.with_file_name(format!("{name}{side}"));
            let to = path.with_file_name(format!("{name}.unreadable-{now_ms}{side}"));
            match std::fs::rename(&from, &to) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(io(e)),
            }
        }
        Ok(())
    }

    /// Deletes every file [`move_aside`] made next to `path`, with its side files.
    pub(crate) fn delete_set_aside(path: &Path) -> Result<(), StoreError> {
        let (Some(dir), Some(name)) = (path.parent(), path.file_name().and_then(|n| n.to_str()))
        else {
            return Ok(());
        };
        let prefix = format!("{name}.unreadable-");
        for entry in std::fs::read_dir(dir).map_err(io)? {
            let entry = entry.map_err(io)?;
            if entry.file_name().to_string_lossy().starts_with(&prefix) {
                match std::fs::remove_file(entry.path()) {
                    Ok(()) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => return Err(io(e)),
                }
            }
        }
        Ok(())
    }

    /// The store in `dir`, or a fresh one if the saved one can't be read, or memory if
    /// nothing can be kept on disk. Never fails for a reason on disk.
    pub(crate) fn on_disk(
        dir: &Path,
        profile: ProfileId,
        device: DeviceId,
        now_ms: u64,
    ) -> Result<Opened, StoreError> {
        let memory = |why: StoreError| -> Result<Opened, StoreError> {
            let mut opened = in_memory(profile, device)?;
            opened.problem = Some(OpenProblem::MemoryOnly(why));
            Ok(opened)
        };
        if let Err(e) = std::fs::create_dir_all(dir) {
            return memory(io(e));
        }
        let path = dir.join(STORE_FILE);
        let damaged = match read(&path, profile, device) {
            Ok((engine, binding)) => {
                return Ok(Opened {
                    engine,
                    binding,
                    problem: None,
                });
            }
            Err(e) => e,
        };
        if let Err(e) = move_aside(&path, now_ms) {
            return memory(e);
        }
        match read(&path, profile, device) {
            Ok((engine, binding)) => Ok(Opened {
                engine,
                binding,
                problem: Some(OpenProblem::StartedFresh(damaged)),
            }),
            Err(e) => memory(e),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) use disk::on_disk;
