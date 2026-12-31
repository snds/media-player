//! The ONE interface definition (CORE-096). Swift, Kotlin and TypeScript all come from
//! this crate. Nobody writes or edits a binding file by hand.
//!
//! - [`types`]: everything that crosses the boundary. Each type carries the annotations
//!   for every generator, through the `api_*` macros in this crate.
//! - [`core_facade`]: the list of facade calls. Each transport expands this one list.
//! - [`facade`]: what the calls do, in plain Rust with no binding code.
//! - [`router`]: the JSON form of the calls, used by WebAssembly and Tauri.
//! - [`meta`]: the same list as data, read by the TypeScript generator.

#![cfg_attr(not(feature = "uniffi"), forbid(unsafe_code))]

#[cfg(feature = "uniffi")]
uniffi::setup_scaffolding!("core_api");

#[macro_use]
mod macros;
pub mod adapters;
mod auth;
mod device;
pub mod facade;
mod live;
mod local;
pub mod meta;
mod remote;
mod report;
pub mod router;
pub mod types;

pub use adapters::*;
pub use auth::{REFRESH_TOKEN_KEY, SecureStore};
pub use core_api_client::events::{ChannelSettings, EventChannel};
pub use core_store::{KvStore, KvWrites, SET_ASIDE_PREFIX, set_aside_key};
pub use device::{DeviceSignInSettings, SLOW_DOWN_SECS, start_device_sign_in};
pub use facade::{Core, TimeSource};
pub use local::KvStart;
pub use remote::open_event_channel;
pub use report::{FIRST_BACKOFF_MS, MAX_BACKOFF_MS, REPORT_EVERY_MS};
pub use types::*;

/// `core-abi` from core/01 section 8.2. MAJOR for a removal or rename, MINOR for an
/// addition. A JavaScript host refuses to start if this differs from what it expects.
///
/// 1.5 added `Action::Player`, `Action::PlayerFailed`, `PlayerEvent`, `logs_json_lines` and
/// `restore_logs` (CORE-060, CORE-061, CORE-082).
///
/// 2.0 gave every enum of plain names fixed numbers, from 1 in the order written, and made
/// all enum cases append-only (see `macros`). It's MAJOR because 1.5 had shifted the
/// numbers of existing `ErrorCode` cases by adding codes in the middle. This was done
/// before any app shipped, so no installed app reads the old numbers.
///
/// 2.1 added the event channel (CORE-022): `Action::ServerEvent`, `Action::EventChannel`,
/// `EventChannelState`, `ScreenId::LiveEvents`, `ViewState::LiveEvents`, `ScanStateView`,
/// `ScanProgressView` and `ChangedItemView`. Every new enum case is at the end of its enum.
///
/// 2.2 added `ErrorCode::RequestRateLimited`, at the end (SRV-026).
///
/// 2.3 added `Action::UseServer` and `Action::SyncNow`, at the end, and on the Swift and
/// Kotlin handle `startEventChannel` and `stopEventChannel` (CORE-159).
///
/// 2.4 added `ErrorCode::DeviceLanPairingUnavailable`, at the end (SRV-039).
///
/// 2.5 added the Swift and Kotlin constructor `startWithDataDir`, which keeps the sync state
/// in a folder the app gives, and `ErrorCode::StoreReset`, at the end (CORE-161). `Action`'s
/// Rust `Debug` now blanks the access token, which no binding sees.
///
/// 2.6 added `Action::ServerSession`, at the end: the core tells the server where the player is
/// in that playback session, for the admin view (SRV-292).
///
/// 2.7 added `Action::SignOut` and `Action::ForgetServer`, and `ErrorCode::UnsentChanges`, each at
/// the end: a sign-out that sends what's unsent first, tells the server, and forgets the server
/// and everything the core kept for it (CORE-169).
///
/// 2.8 added `Action::SignedIn` and `Action::ResumeSignIn`, and `ErrorCode::SignInEnded`, each
/// at the end, and on the Swift and Kotlin handle the `SecureStore` callback interface with
/// `useSecureStore` (CORE-024): the refresh token lives in the platform's secure storage, and
/// the core refreshes by itself.
///
/// 2.9 added `ErrorCode::PolicyOutsideTimeWindow`, at the end: a child's profile outside its time
/// windows (SRV-037).
///
/// 2.10 added signing in with a code (CORE-023): `ScreenId::DeviceSignIn`, `ViewState::DeviceSignIn`,
/// the new enum `DeviceSignInState`, and `ErrorCode::DeviceSignInUnavailable`, each at the end,
/// and on the Swift and Kotlin handle `startDeviceSignIn` and `cancelDeviceSignIn`.
///
/// 2.11 added `ErrorCode::ProfileQualityAboveLimit` and `ErrorCode::ProfileSettingLocked`, at the
/// end: a profile's personal settings, kept on the server (SRV-294).
///
/// 2.12 added the metadata cache (CORE-031): `Action::RefreshCatalogue` and
/// `Action::SwitchProfile`, `ScreenId::Catalogue`, `ViewState::Catalogue`, each at the end, and the
/// new enum `CatalogueQuery`.
///
/// 2.13 added the remote-control error codes, at the end (SRV-023): `ErrorCode::RemoteTargetGone`,
/// `RemoteTargetNotListening`, `RemoteNotAllowed`, `RemoteTargetOutsideTimeWindow`,
/// `RemoteTargetCantPlay`, `RemoteNoAnswer`, `RemoteCommandFailed` and `RemoteCommandNotFound`.
///
/// 2.14 added the subtitle error codes, at the end (SRV-100): `ErrorCode::SubtitleImageOnly` and
/// `ErrorCode::SubtitleUnreadable`.
///
/// 2.15 added the surface adapter contract v0 (CORE-127): the 15 adapter interfaces from
/// `core_adapters!` as Swift protocols and Kotlin interfaces the app implements, the
/// `AdapterEvents` the core hands to them, and their new types. Only additions; `SecureStore`
/// is unchanged.
///
/// 2.16 added fix match's own refusals, at the end (SRV-055, SRV-056):
/// `ErrorCode::ItemMoveWouldHideWatchHistory`, `ItemFileHoldsSeveralEpisodes` and
/// `ItemSplitLeavesNoFiles`. The server sent all three as `REQUEST.NOT_ALLOWED` before.
///
/// 2.17 added `ErrorCode::AuthPasskeysUnavailable`, `AuthPasskeyCeremonyUnknown`,
/// `AuthPasskeyRejected` and `AuthLastSignInMethod`, at the end (SRV-031).
pub const CORE_ABI: &str = "2.17";

/// The facade: the whole public surface, listed once. See `meta` and the binding crates
/// for what each transport makes of it.
///
/// `start` and `subscribe` are here in spirit but differ per host, so each transport
/// spells them out: a host passes its own clock to `start`, and change events are a
/// callback in Swift and Kotlin, a JavaScript function in WebAssembly, and an event in
/// Tauri. `format` waits for the i18n crate and Sean's call on core/07 section 3.2.
///
/// Rule from the CORE-002 spike: no error field may be called `message`.
#[macro_export]
macro_rules! core_facade {
    ($callback:ident) => {
        $callback! {
            plain {
                /// Everything a surface can ask for. Never fails: problems show in view-state.
                fn dispatch(action: Action) -> ();
                /// Read one screen as immutable data.
                fn snapshot(screen: ScreenId) -> ViewState;
                /// The `core-abi` version of this build.
                fn abi_version() -> String;
                /// The local log as JSON lines, oldest first, for the host to keep across restarts.
                fn logs_json_lines() -> String;
                /// Put back what `logs_json_lines` gave before a restart. A damaged line is skipped.
                fn restore_logs(json_lines: String) -> ();
            }
            async_fallible {
                /// The rare request that needs its own answer.
                fn call(request: DirectCall) -> DirectReply;
            }
        }
    };
}
