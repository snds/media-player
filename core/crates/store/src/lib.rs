//! Local storage for the core (CORE-030): SQLite with versioned migrations.
//!
//! - [`SqliteStore`]: the native backend of [`core_sync::SyncStore`].
//! - [`migrate`]: migrations, tested up and down, and the rule that caches are rebuilt.
//! - [`contract`]: the suite every backend must pass (feature `contract`).
//!
//! core/03 section 2 also lists items, rails, downloads and settings. Those tables arrive with
//! their own tickets (CORE-031, CORE-072 and so on). Only the sync tables exist today, plus
//! the server the sync numbers belong to (CORE-161).
//!
//! This crate compiles C, so it is for native builds. `core-api` depends on it only when not
//! building for WebAssembly; the browser keeps sync state in memory until CORE-118's backend.

#[cfg(feature = "contract")]
pub mod contract;
pub mod migrate;
mod sqlite;

pub use sqlite::SqliteStore;
