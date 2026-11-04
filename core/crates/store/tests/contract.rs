//! The shared contract, on every backend that exists today.

use core_store::SqliteStore;
use core_store::contract::Backend;
use core_sync::{MemoryStore, StoreError};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

struct Memory;

impl Backend for Memory {
    type Store = MemoryStore;
    fn fresh(&mut self) -> MemoryStore {
        MemoryStore::new()
    }
    fn reopen(&mut self, store: MemoryStore) -> MemoryStore {
        store
    }
    fn purge(&mut self, store: &mut MemoryStore) {
        store.purge_cache();
    }
}

/// A real file, closed and opened again by `reopen`.
struct SqliteFile;

static NEXT: AtomicU64 = AtomicU64::new(0);

fn temp_db() -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "core-store-contract-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("store.db")
}

impl Backend for SqliteFile {
    type Store = SqliteStore;
    fn fresh(&mut self) -> SqliteStore {
        SqliteStore::open(temp_db()).unwrap()
    }
    fn reopen(&mut self, store: SqliteStore) -> SqliteStore {
        let reopened: Result<SqliteStore, StoreError> = store.reopened();
        reopened.unwrap()
    }
    fn purge(&mut self, store: &mut SqliteStore) {
        store.purge_cache().unwrap();
    }
}

core_store::contract_suite!(memory, Memory);
core_store::contract_suite!(sqlite_file, SqliteFile);
