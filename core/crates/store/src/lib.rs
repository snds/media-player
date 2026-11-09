//! Local storage for the core (CORE-030): SQLite with versioned migrations, and the key-value
//! store the browser keeps in IndexedDB (CORE-118).
//!
//! - [`SqliteStore`]: the native backend of [`core_sync::SyncStore`].
//! - [`KvStore`]: the browser's backend. Pure Rust, so it builds and is tested everywhere.
//! - [`migrate`]: migrations, tested up and down, and the rule that caches are rebuilt.
//! - [`contract`]: the suite every backend must pass (feature `contract`).
//!
//! - [`cache`]: the metadata cache (CORE-031), the catalogue answers screens read, per profile,
//!   with one set of rules over every backend.
//!
//! core/03 section 2 also lists downloads and settings. Those tables arrive with their own
//! tickets (CORE-072 and so on).
//!
//! SQLite is C, so it is left out of the WebAssembly build, which has only [`KvStore`].

pub mod cache;
#[cfg(feature = "contract")]
pub mod contract;
mod kv;
#[cfg(not(target_arch = "wasm32"))]
pub mod migrate;
#[cfg(not(target_arch = "wasm32"))]
mod sqlite;

pub use cache::{
    CacheBackend, CacheLimits, CacheMeta, CacheOwner, CacheQuery, CacheRef, Cached, Change,
    ChangedItem, MemoryCache, MetadataCache, Stored,
};
pub use kv::{KV_FORMAT, KvStore, KvWrites, SET_ASIDE_PREFIX, set_aside_key};
#[cfg(not(target_arch = "wasm32"))]
pub use sqlite::SqliteStore;
