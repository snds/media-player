//! A typed client for the server's HTTP API (CORE-020), with its retry policy (CORE-021).
//!
//! - [`generated`] holds the types and operations, written by `core-client-gen` from the
//!   server's committed `server/openapi/openapi.json`. The `spec_drift` test regenerates it
//!   and fails if anything differs, so the client can't fall out of step with the server.
//! - [`ApiClient`] makes the calls: sign-in and the token, libraries and their files, and
//!   starting and stopping playback with the device's `core_capabilities::DeviceCaps`.
//! - [`retry`] says when a request is tried again and how long to wait.
//! - [`transport`] is how bytes move. The core brings its own on native targets; a
//!   WebAssembly host supplies `fetch` through the same [`Transport`] trait.
//!
//! - [`sync`] turns sync events to and from their wire form, and pushes and pulls them for
//!   a [`core_sync::SyncEngine`] (CORE-158, CORE-159).
//! - [`events`] keeps the server's event channel open and reads what it sends (CORE-022).
//! - [`refresh`] refreshes an expired access token by itself, once for many callers, and keeps
//!   the refresh token only through a [`TokenKeeper`] (CORE-024).
//!
//! The full write-up is `core/docs/api-client.md`.

pub mod client;
pub mod error;
pub mod events;
pub mod generated;
pub mod refresh;
pub mod retry;
pub mod sync;
pub mod transport;

pub use client::{ApiClient, PlaybackStart, Refresher, StartedPlayback, wipe_secret};
pub use error::ApiError;
pub use refresh::{TokenKeeper, TokenRefresher};
pub use retry::RetryPolicy;
pub use transport::{HttpRequest, HttpResponse, PlainHttp, Transport, TransportError};
