//! Route handlers, one file per area.

pub(crate) mod audit;
pub(crate) mod auth;
pub(crate) mod bulk_edit;
pub(crate) mod config;
pub(crate) mod device_codes;
pub(crate) mod devices;
pub(crate) mod discovery;
pub(crate) mod events;
pub(crate) mod fix_match;
pub(crate) mod health;
pub(crate) mod home;
pub(crate) mod items;
pub(crate) mod jobs;
pub(crate) mod libraries;
pub(crate) mod media;
pub(crate) mod pairing_requests;
pub(crate) mod passkeys;
pub(crate) mod playback;
pub(crate) mod profile_settings;
pub(crate) mod remote;
pub(crate) mod scoped_tokens;
pub(crate) mod search;
pub(crate) mod setup;
pub(crate) mod sync;
pub(crate) mod users;

/// Turns stored milliseconds into the RFC 3339 UTC form the API uses.
pub(crate) fn rfc3339(ms: i64) -> String {
    time::OffsetDateTime::from_unix_timestamp_nanos(i128::from(ms) * 1_000_000)
        .ok()
        .and_then(|t| {
            t.format(&time::format_description::well_known::Rfc3339)
                .ok()
        })
        .unwrap_or_default()
}
