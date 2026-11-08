//! Sync events on the wire (CORE-158), and the two calls a sync round makes (CORE-159).
//!
//! On the wire an event is one flat object with a `kind`, as `server/openapi/openapi.json`
//! describes it. In the core it is a [`core_sync::Event`]. This module is the client's half of
//! that mapping. The server's half is `server/crates/api/src/routes/sync.rs`, and both are
//! held to the same examples in `core/crates/sync/wire-examples.json`.
//!
//! A sync round is push, then pull until a page comes back empty (`core/docs/sync-rules.md`
//! section 5). The engine does no I/O, so the caller runs the round: [`push`] sends what
//! [`core_sync::SyncEngine::next_push`] gave and returns the acknowledgements, and [`pull`]
//! fetches one page as a [`core_sync::PullPage`] for [`core_sync::SyncEngine::apply_pull`].
//! The facade runs these without holding its lock across the network.

use crate::client::ApiClient;
use crate::error::ApiError;
use crate::generated as api;
use crate::transport::Transport;
use core_sync::{
    Ack, Change, Cursor, DeviceId, Event, EventId, Hlc, ItemId, Payload, PlaylistId, PlaylistOp,
    ProfileId, PullPage,
};
use std::fmt;

/// Events per pull page: the most the server allows.
pub const PULL_LIMIT: u32 = 200;

/// Why one wire event can't be read. It names the field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WireError(pub String);

impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "a sync event can't be read: {}", self.0)
    }
}

impl std::error::Error for WireError {}

/// What a sync call can fail with.
#[derive(Clone, Debug, PartialEq)]
pub enum SyncCallError {
    Api(ApiError),
    /// The page's cursor isn't a number. The core keeps cursors as numbers.
    BadCursor(String),
}

impl fmt::Display for SyncCallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SyncCallError::Api(e) => e.fmt(f),
            SyncCallError::BadCursor(c) => {
                write!(f, "the server's sync cursor {c:?} isn't a number")
            }
        }
    }
}

impl std::error::Error for SyncCallError {}

impl From<ApiError> for SyncCallError {
    fn from(e: ApiError) -> Self {
        SyncCallError::Api(e)
    }
}

/// One pull page, read.
#[derive(Clone, Debug, PartialEq)]
pub struct PulledPage {
    /// Every event the core could read, with the page's cursor and the server's clock.
    pub page: PullPage,
    /// Events it couldn't read, such as a kind newer than this build. They are skipped, so
    /// one of them can't stop sync for good; the cursor still moves past them.
    pub unreadable: usize,
}

fn time(t: Hlc) -> api::SyncTime {
    api::SyncTime {
        wall_ms: t.wall_ms,
        counter: t.counter,
    }
}

/// The wire form of one event.
pub fn to_wire(e: &Event) -> api::SyncEvent {
    let mut out = api::SyncEvent {
        after_item_id: None,
        device_id: e.id.device.0,
        is_watched: None,
        item_id: None,
        kind: api::SyncEventKind::Progress,
        playlist_id: None,
        position_secs: None,
        profile_sync_id: e.profile.0,
        rating: None,
        seen: None,
        seq: e.id.seq,
        time: time(e.hlc),
        track: None,
    };
    match &e.payload {
        Payload::Item { item, change } => {
            out.item_id = Some(item.0.clone());
            match change {
                Change::Progress { position_secs } => out.position_secs = Some(*position_secs),
                Change::Reset { seen } => {
                    out.kind = api::SyncEventKind::Reset;
                    out.seen = Some(
                        seen.iter()
                            .map(|(device, seq)| api::SeenMark {
                                device_id: device.0,
                                seq: *seq,
                            })
                            .collect(),
                    );
                }
                Change::Watched(v) => {
                    out.kind = api::SyncEventKind::Watched;
                    out.is_watched = Some(*v);
                }
                Change::Rating(v) => {
                    out.kind = api::SyncEventKind::Rating;
                    out.rating = Some(u32::from(*v));
                }
                Change::Track(v) => {
                    out.kind = api::SyncEventKind::Track;
                    out.track = Some(*v);
                }
                Change::ContinueWatchingRemoved => {
                    out.kind = api::SyncEventKind::ContinueWatchingRemoved;
                }
                Change::PlayCounted => out.kind = api::SyncEventKind::PlayCounted,
            }
        }
        Payload::Playlist { playlist, op } => {
            out.playlist_id = Some(playlist.0.clone());
            let (kind, item, after) = match op {
                PlaylistOp::Add { item, after } => (api::SyncEventKind::PlaylistAdd, item, after),
                PlaylistOp::Remove { item } => (api::SyncEventKind::PlaylistRemove, item, &None),
                PlaylistOp::Move { item, after } => (api::SyncEventKind::PlaylistMove, item, after),
            };
            out.kind = kind;
            out.item_id = Some(item.0.clone());
            out.after_item_id = after.as_ref().map(|a| a.0.clone());
        }
    }
    out
}

fn need<T: Clone>(value: &Option<T>, name: &str) -> Result<T, WireError> {
    value
        .clone()
        .ok_or_else(|| WireError(format!("it has no `{name}`")))
}

/// Reads one wire event. A kind this build doesn't know, or a missing field, is an error.
pub fn from_wire(e: &api::SyncEvent) -> Result<Event, WireError> {
    use api::SyncEventKind as K;
    let item = || need(&e.item_id, "item_id").map(ItemId);
    let item_change = |change: Change| -> Result<Payload, WireError> {
        Ok(Payload::Item {
            item: item()?,
            change,
        })
    };
    let playlist_op = |op: PlaylistOp| -> Result<Payload, WireError> {
        Ok(Payload::Playlist {
            playlist: PlaylistId(need(&e.playlist_id, "playlist_id")?),
            op,
        })
    };
    let after = || e.after_item_id.clone().map(ItemId);
    let payload = match e.kind {
        K::Progress => item_change(Change::Progress {
            position_secs: need(&e.position_secs, "position_secs")?,
        })?,
        K::Reset => item_change(Change::Reset {
            seen: need(&e.seen, "seen")?
                .iter()
                .map(|m| (DeviceId(m.device_id), m.seq))
                .collect(),
        })?,
        K::Watched => item_change(Change::Watched(need(&e.is_watched, "is_watched")?))?,
        K::Rating => {
            let rating = need(&e.rating, "rating")?;
            let rating = u8::try_from(rating)
                .map_err(|_| WireError(format!("`rating` {rating} is over 255")))?;
            item_change(Change::Rating(rating))?
        }
        K::Track => item_change(Change::Track(need(&e.track, "track")?))?,
        K::ContinueWatchingRemoved => item_change(Change::ContinueWatchingRemoved)?,
        K::PlayCounted => item_change(Change::PlayCounted)?,
        K::PlaylistAdd => playlist_op(PlaylistOp::Add {
            item: item()?,
            after: after(),
        })?,
        K::PlaylistRemove => playlist_op(PlaylistOp::Remove { item: item()? })?,
        K::PlaylistMove => playlist_op(PlaylistOp::Move {
            item: item()?,
            after: after(),
        })?,
        K::Other => return Err(WireError("its `kind` is newer than this build".to_owned())),
    };
    Ok(Event {
        id: EventId {
            device: DeviceId(e.device_id),
            seq: e.seq,
        },
        hlc: Hlc {
            wall_ms: e.time.wall_ms,
            counter: e.time.counter,
        },
        profile: ProfileId(e.profile_sync_id),
        payload,
    })
}

/// One acknowledgement, read.
pub fn ack_from_wire(a: &api::SyncAck) -> Ack {
    Ack {
        id: EventId {
            device: DeviceId(a.device_id),
            seq: a.seq,
        },
        hlc: Hlc {
            wall_ms: a.time.wall_ms,
            counter: a.time.counter,
        },
    }
}

/// Reads a pull reply. Events it can't read are counted and skipped.
pub fn page_from_wire(reply: &api::PullReply) -> Result<PulledPage, SyncCallError> {
    let next_cursor = reply
        .next_cursor
        .parse()
        .map(Cursor)
        .map_err(|_| SyncCallError::BadCursor(reply.next_cursor.clone()))?;
    let mut events = Vec::with_capacity(reply.events.len());
    let mut unreadable = 0;
    for e in &reply.events {
        match from_wire(e) {
            Ok(e) => events.push(e),
            Err(_) => unreadable += 1,
        }
    }
    Ok(PulledPage {
        page: PullPage {
            events,
            next_cursor,
            server_now_ms: reply.server_now_ms,
        },
        unreadable,
    })
}

/// Pushes these events. Returns what the server acknowledged, with the time it stored for
/// each. The caller hands them to [`core_sync::SyncEngine::acknowledge`].
pub fn push<T: Transport>(
    client: &ApiClient<T>,
    events: &[Event],
) -> Result<Vec<Ack>, SyncCallError> {
    let reply = client.push_sync_events(events.iter().map(to_wire).collect())?;
    Ok(reply.acknowledged.iter().map(ack_from_wire).collect())
}

/// Pulls the page after `cursor`, [`PULL_LIMIT`] events at most.
pub fn pull<T: Transport>(
    client: &ApiClient<T>,
    cursor: Cursor,
) -> Result<PulledPage, SyncCallError> {
    let reply = client.pull_sync_events(Some(&cursor.0.to_string()), Some(PULL_LIMIT))?;
    page_from_wire(&reply)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shared examples (CORE-158): each pairs a wire event with the core event it means.
    /// The server's tests read the same file.
    const EXAMPLES: &str = include_str!("../../sync/wire-examples.json");

    fn examples() -> Vec<(api::SyncEvent, Event)> {
        let all: serde_json::Value = serde_json::from_str(EXAMPLES).unwrap();
        all["examples"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| {
                (
                    serde_json::from_value(x["wire"].clone()).unwrap(),
                    serde_json::from_value(x["core"].clone()).unwrap(),
                )
            })
            .collect()
    }

    #[test]
    fn every_shared_example_reads_and_writes_both_ways() {
        let examples = examples();
        assert_eq!(examples.len(), 10, "one example per kind");
        let mut kinds = std::collections::BTreeSet::new();
        for (wire, core) in examples {
            kinds.insert(format!("{:?}", wire.kind));
            assert_eq!(from_wire(&wire).unwrap(), core, "{wire:?}");
            assert_eq!(to_wire(&core), wire, "{core:?}");
        }
        assert_eq!(kinds.len(), 10);
    }

    #[test]
    fn a_missing_field_or_unknown_kind_is_named() {
        let (wire, _) = examples().remove(0);
        let no_item = api::SyncEvent {
            item_id: None,
            ..wire.clone()
        };
        assert!(from_wire(&no_item).unwrap_err().0.contains("item_id"));
        let no_position = api::SyncEvent {
            position_secs: None,
            ..wire.clone()
        };
        assert!(
            from_wire(&no_position)
                .unwrap_err()
                .0
                .contains("position_secs")
        );
        let future = api::SyncEvent {
            kind: api::SyncEventKind::Other,
            ..wire.clone()
        };
        assert!(from_wire(&future).unwrap_err().0.contains("newer"));
        let big = api::SyncEvent {
            kind: api::SyncEventKind::Rating,
            rating: Some(256),
            ..wire
        };
        assert!(from_wire(&big).unwrap_err().0.contains("255"));
    }

    #[test]
    fn a_page_skips_what_it_cannot_read_and_keeps_its_cursor() {
        let (good, core) = examples().remove(0);
        let future = api::SyncEvent {
            kind: api::SyncEventKind::Other,
            ..good.clone()
        };
        let reply = api::PullReply {
            events: vec![future, good],
            next_cursor: "17".to_owned(),
            server_now_ms: 5,
        };
        let read = page_from_wire(&reply).unwrap();
        assert_eq!(read.unreadable, 1);
        assert_eq!(read.page.events, [core]);
        assert_eq!(read.page.next_cursor, Cursor(17));
        assert_eq!(read.page.server_now_ms, 5);
        let opaque = api::PullReply {
            next_cursor: "abc".to_owned(),
            ..reply
        };
        assert_eq!(
            page_from_wire(&opaque).unwrap_err(),
            SyncCallError::BadCursor("abc".to_owned())
        );
    }
}
