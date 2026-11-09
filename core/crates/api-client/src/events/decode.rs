//! Reading one text message from the event channel as a `ServerEvent`.
//!
//! **Forward compatible.** A `type` this build doesn't know comes back as
//! [`LiveEvent::Unknown`], and so does a known type at a newer `version` than it reads, since the
//! server bumps a version only for a change that would break a reader. Unknown fields, in the
//! envelope or in `data`, are ignored. Only the `data` member a known type names is read, so an
//! unknown type's `data` can hold anything.
//!
//! **Safe on bad input.** A message that is too big, isn't JSON, lacks the envelope's fields,
//! or names a known type whose member is missing or the wrong shape is a [`DecodeError`],
//! never a panic. The channel drops it and carries on.

use crate::generated as api;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::fmt;

/// The `version` of each type's `data` this build reads.
pub const READS_VERSION: u32 = 1;

/// The largest event message the core reads. The server's events are a few hundred bytes;
/// an items event lists one scan batch. Anything bigger is refused before parsing.
pub const MAX_EVENT_BYTES: usize = 1024 * 1024;

/// What one event says.
#[derive(Clone, Debug, PartialEq)]
pub enum LiveEvent {
    /// `connection.ready`: the first message, with how the connection is kept alive.
    Ready(api::ConnectionReady),
    /// `connection.closing`: the last message before the server closes, and why.
    Closing(api::ConnectionClosing),
    /// `library.scan_progressed`.
    ScanProgressed(api::LibraryScanProgress),
    /// `library.items_changed`.
    ItemsChanged(api::LibraryItemsChanged),
    /// `watch_state.changed`: pull sync events and refresh home.
    WatchStateChanged(api::WatchStateChanged),
    /// `library.changed`: a library was made, changed, given or relieved of a folder, or
    /// deleted (CORE-031 reads it to clear the metadata cache).
    LibraryChanged(api::LibraryChanged),
    /// A type this build doesn't know, or a newer version of one it does. Ignore it.
    Unknown { event_type: String, version: u32 },
}

/// One event with its envelope.
#[derive(Clone, Debug, PartialEq)]
pub struct ReceivedEvent {
    pub id: String,
    pub occurred_at_ms: i64,
    pub version: u32,
    pub event: LiveEvent,
}

/// Why a message wasn't an event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DecodeError {
    /// Over [`MAX_EVENT_BYTES`].
    TooBig,
    NotJson(String),
    /// The envelope lacks a field or has the wrong kind of value in one.
    BadEnvelope(&'static str),
    /// A known type whose `data` member is missing or the wrong shape.
    BadData {
        event_type: String,
        detail: String,
    },
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DecodeError::TooBig => write!(f, "an event over {MAX_EVENT_BYTES} bytes"),
            DecodeError::NotJson(e) => write!(f, "an event that isn't JSON: {e}"),
            DecodeError::BadEnvelope(why) => write!(f, "an event without {why}"),
            DecodeError::BadData { event_type, detail } => {
                write!(f, "a {event_type} event with bad data: {detail}")
            }
        }
    }
}

impl std::error::Error for DecodeError {}

fn member<T: DeserializeOwned>(
    data: &Value,
    event_type: &str,
    name: &str,
) -> Result<T, DecodeError> {
    let bad = |detail: String| DecodeError::BadData {
        event_type: event_type.to_owned(),
        detail,
    };
    match data.get(name) {
        None | Some(Value::Null) => Err(bad(format!("no data.{name}"))),
        Some(v) => T::deserialize(v).map_err(|e| bad(e.to_string())),
    }
}

/// Reads one text message from the channel.
pub fn decode_event(text: &str) -> Result<ReceivedEvent, DecodeError> {
    if text.len() > MAX_EVENT_BYTES {
        return Err(DecodeError::TooBig);
    }
    let value: Value =
        serde_json::from_str(text).map_err(|e| DecodeError::NotJson(e.to_string()))?;
    let event_type = value
        .get("type")
        .and_then(Value::as_str)
        .filter(|t| !t.is_empty())
        .ok_or(DecodeError::BadEnvelope("a type"))?;
    let version = value
        .get("version")
        .and_then(Value::as_u64)
        .and_then(|v| u32::try_from(v).ok())
        .ok_or(DecodeError::BadEnvelope("a version"))?;
    let id = value
        .get("id")
        .and_then(Value::as_str)
        .ok_or(DecodeError::BadEnvelope("an id"))?
        .to_owned();
    let occurred_at_ms = value
        .get("occurred_at_ms")
        .and_then(Value::as_i64)
        .ok_or(DecodeError::BadEnvelope("occurred_at_ms"))?;
    let data = value
        .get("data")
        .filter(|d| d.is_object())
        .ok_or(DecodeError::BadEnvelope("a data object"))?;
    let unknown = || LiveEvent::Unknown {
        event_type: event_type.to_owned(),
        version,
    };
    let event = if version > READS_VERSION {
        unknown()
    } else {
        match event_type {
            "connection.ready" => LiveEvent::Ready(member(data, event_type, "ready")?),
            "connection.closing" => LiveEvent::Closing(member(data, event_type, "closing")?),
            "library.scan_progressed" => {
                LiveEvent::ScanProgressed(member(data, event_type, "scan")?)
            }
            "library.items_changed" => LiveEvent::ItemsChanged(member(data, event_type, "items")?),
            "watch_state.changed" => {
                LiveEvent::WatchStateChanged(member(data, event_type, "watch_state")?)
            }
            "library.changed" => LiveEvent::LibraryChanged(member(data, event_type, "library")?),
            _ => unknown(),
        }
    };
    Ok(ReceivedEvent {
        id,
        occurred_at_ms,
        version,
        event,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn envelope(event_type: &str, version: u32, data: Value) -> String {
        json!({
            "type": event_type,
            "version": version,
            "id": "evt_1",
            "occurred_at_ms": 1_800_000_000_000_i64,
            "data": data,
        })
        .to_string()
    }

    #[test]
    fn every_known_type_reads() {
        let ready = decode_event(&envelope(
            "connection.ready",
            1,
            json!({"ready": {"device_id": "dev_1", "heartbeat_secs": 30, "idle_timeout_secs": 75}}),
        ))
        .unwrap();
        assert!(matches!(ready.event, LiveEvent::Ready(r) if r.idle_timeout_secs == 75));
        let closing = decode_event(&envelope(
            "connection.closing",
            1,
            json!({"closing": {"reason": "signed_out"}}),
        ))
        .unwrap();
        assert_eq!(
            closing.event,
            LiveEvent::Closing(api::ConnectionClosing {
                reason: api::CloseReasonView::SignedOut
            })
        );
        let scan = decode_event(&envelope(
            "library.scan_progressed",
            1,
            json!({"scan": {"library_id": "lib_1", "state": "running", "files_seen": 9, "files_done": 3}}),
        ))
        .unwrap();
        assert!(matches!(scan.event, LiveEvent::ScanProgressed(s) if s.files_done == 3));
        let items = decode_event(&envelope(
            "library.items_changed",
            1,
            json!({"items": {"library_id": "lib_1", "items": [
                {"id": "itm_1", "kind": "episode", "change": "added", "parent_id": "itm_0"}
            ]}}),
        ))
        .unwrap();
        assert!(matches!(items.event, LiveEvent::ItemsChanged(i) if i.items.len() == 1));
        let watch = decode_event(&envelope(
            "watch_state.changed",
            1,
            json!({"watch_state": {"profile_id": "prf_1", "by_device_id": "dev_2"}}),
        ))
        .unwrap();
        assert!(
            matches!(watch.event, LiveEvent::WatchStateChanged(w) if w.by_device_id == "dev_2")
        );
        assert_eq!(watch.id, "evt_1");
        let library = decode_event(&envelope(
            "library.changed",
            1,
            json!({"library": {"library_id": "lib_1", "change": "deleted"}}),
        ))
        .unwrap();
        assert!(matches!(
            library.event,
            LiveEvent::LibraryChanged(l) if l.change == api::LibraryChangeView::Deleted
        ));
    }

    #[test]
    fn unknown_types_versions_fields_and_values_are_tolerated() {
        let future = decode_event(&envelope(
            "playlist.shared",
            1,
            json!({"playlist": {"anything": [1, 2]}}),
        ))
        .unwrap();
        assert_eq!(
            future.event,
            LiveEvent::Unknown {
                event_type: "playlist.shared".to_owned(),
                version: 1
            }
        );
        // A known type at a version this build doesn't read is skipped, not misread.
        let newer = decode_event(&envelope(
            "watch_state.changed",
            2,
            json!({"watch_state": {"totally": "different"}}),
        ))
        .unwrap();
        assert!(matches!(newer.event, LiveEvent::Unknown { version: 2, .. }));
        // Extra fields anywhere, and enum values from the future.
        let mut v: Value = serde_json::from_str(&envelope(
            "library.scan_progressed",
            1,
            json!({"scan": {"library_id": "lib_1", "state": "paused_for_tea", "files_seen": 1,
                            "files_done": 0, "new_field": true}, "another_member": {}}),
        ))
        .unwrap();
        v["trace"] = json!("x");
        let scan = decode_event(&v.to_string()).unwrap();
        assert!(
            matches!(scan.event, LiveEvent::ScanProgressed(s) if s.state == api::ScanStateView::Other)
        );
    }

    #[test]
    fn malformed_messages_are_errors_not_panics() {
        assert!(matches!(
            decode_event("not json"),
            Err(DecodeError::NotJson(_))
        ));
        assert_eq!(decode_event("[]"), Err(DecodeError::BadEnvelope("a type")));
        assert_eq!(
            decode_event(r#"{"type": "", "version": 1}"#),
            Err(DecodeError::BadEnvelope("a type"))
        );
        assert_eq!(
            decode_event(r#"{"type": "x", "version": -1}"#),
            Err(DecodeError::BadEnvelope("a version"))
        );
        assert_eq!(
            decode_event(
                r#"{"type": "x", "version": 1, "id": "e", "occurred_at_ms": 1, "data": 3}"#
            ),
            Err(DecodeError::BadEnvelope("a data object"))
        );
        let missing = decode_event(&envelope("watch_state.changed", 1, json!({"items": null})));
        assert!(matches!(missing, Err(DecodeError::BadData { .. })));
        let wrong = decode_event(&envelope(
            "library.scan_progressed",
            1,
            json!({"scan": {"library_id": 7}}),
        ));
        assert!(matches!(wrong, Err(DecodeError::BadData { .. })));
        let huge = format!("\"{}\"", "a".repeat(MAX_EVENT_BYTES));
        assert_eq!(decode_event(&huge), Err(DecodeError::TooBig));
    }
}
