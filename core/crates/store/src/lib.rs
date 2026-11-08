//! Local storage for the core (CORE-030): SQLite with versioned migrations, and the key-value
//! store the browser keeps in IndexedDB (CORE-118).
//!
//! - [`SqliteStore`]: the native backend of [`core_sync::SyncStore`].
//! - [`KvStore`]: the browser's backend. Pure Rust, so it builds and is tested everywhere.
//! - [`migrate`]: migrations, tested up and down, and the rule that caches are rebuilt.
//! - [`contract`]: the suite every backend must pass (feature `contract`).
//!
//! core/03 section 2 also lists items, rails, downloads and settings. Those tables arrive with
//! their own tickets (CORE-031, CORE-072 and so on). Only the sync tables exist today, plus
//! the server the sync numbers belong to (CORE-161).
//!
//! SQLite is C, so it is left out of the WebAssembly build, which has only [`KvStore`].

#[cfg(feature = "contract")]
pub mod contract;
mod kv;
#[cfg(not(target_arch = "wasm32"))]
pub mod migrate;
#[cfg(not(target_arch = "wasm32"))]
mod sqlite;

pub use kv::{KV_FORMAT, KvStore, KvWrites, SET_ASIDE_PREFIX, set_aside_key};
#[cfg(not(target_arch = "wasm32"))]
pub use sqlite::SqliteStore;
