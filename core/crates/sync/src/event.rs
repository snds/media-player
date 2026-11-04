//! What an event is, and how two events are put in order.

use crate::hlc::Hlc;
use serde::{Deserialize, Serialize};

/// Who wrote an event. If a device ever loses its saved clock state it takes a new
/// id, so a restarted sequence number can never repeat an old event id.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
pub struct DeviceId(pub u64);

/// Stable content id from the server, so state survives file moves and re-scans.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
pub struct ItemId(pub String);

impl From<&str> for ItemId {
    fn from(s: &str) -> Self {
        ItemId(s.to_owned())
    }
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
pub struct PlaylistId(pub String);

impl From<&str> for PlaylistId {
    fn from(s: &str) -> Self {
        PlaylistId(s.to_owned())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
pub struct ProfileId(pub u64);

/// The idempotency key: a retried push of the same id never applies twice.
///
/// A device and its own rising sequence number. This is unique without looking at
/// anything inside the event, which matters because a key built from the event's
/// fields drops real events as retries once a clock state is lost (spike attack A10).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
pub struct EventId {
    pub device: DeviceId,
    pub seq: u64,
}

/// The total order on events: HLC, then device id, then event id. Every replica sorts
/// the same way, so no result ever depends on arrival order.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
pub struct Order {
    pub hlc: Hlc,
    pub id: EventId,
}

/// A position in the server's arrival order. Never a timestamp: an offline event can
/// arrive late with an old time, and a time-based cursor would skip it for good.
#[derive(
    Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default, Serialize, Deserialize,
)]
pub struct Cursor(pub u64);

/// The server has this event, and this is the time it stored for it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Ack {
    pub id: EventId,
    pub hlc: Hlc,
}

/// A change to one item.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Change {
    Progress {
        position_secs: u32,
    },
    /// Clears, per device, every progress event up to and including that sequence
    /// number. Progress the writer had not seen stays (DR-52, working call).
    Reset {
        seen: Vec<(DeviceId, u64)>,
    },
    Watched(bool),
    Rating(u8),
    Track(u32),
    ContinueWatchingRemoved,
    PlayCounted,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum ChangeKind {
    Progress,
    Reset,
    Watched,
    Rating,
    Track,
    ContinueWatchingRemoved,
    PlayCounted,
}

impl Change {
    pub fn kind(&self) -> ChangeKind {
        match self {
            Change::Progress { .. } => ChangeKind::Progress,
            Change::Reset { .. } => ChangeKind::Reset,
            Change::Watched(_) => ChangeKind::Watched,
            Change::Rating(_) => ChangeKind::Rating,
            Change::Track(_) => ChangeKind::Track,
            Change::ContinueWatchingRemoved => ChangeKind::ContinueWatchingRemoved,
            Change::PlayCounted => ChangeKind::PlayCounted,
        }
    }
}

/// One step in a playlist's operation log. `after: None` means "at the top".
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum PlaylistOp {
    Add { item: ItemId, after: Option<ItemId> },
    Remove { item: ItemId },
    Move { item: ItemId, after: Option<ItemId> },
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Payload {
    Item {
        item: ItemId,
        change: Change,
    },
    Playlist {
        playlist: PlaylistId,
        op: PlaylistOp,
    },
}

/// What an event is about.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Target {
    Item(ItemId),
    Playlist(PlaylistId),
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Event {
    pub id: EventId,
    pub hlc: Hlc,
    pub profile: ProfileId,
    pub payload: Payload,
}

impl Event {
    pub fn order(&self) -> Order {
        Order {
            hlc: self.hlc,
            id: self.id,
        }
    }

    pub fn target(&self) -> Target {
        match &self.payload {
            Payload::Item { item, .. } => Target::Item(item.clone()),
            Payload::Playlist { playlist, .. } => Target::Playlist(playlist.clone()),
        }
    }

    pub fn change(&self) -> Option<&Change> {
        match &self.payload {
            Payload::Item { change, .. } => Some(change),
            Payload::Playlist { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(wall_ms: u64, counter: u32, device: u64, seq: u64) -> Order {
        Order {
            hlc: Hlc { wall_ms, counter },
            id: EventId {
                device: DeviceId(device),
                seq,
            },
        }
    }

    #[test]
    fn order_is_hlc_then_device_then_event() {
        assert!(order(2, 0, 0, 0) > order(1, 9, 9, 9));
        assert!(order(1, 1, 0, 0) > order(1, 0, 9, 9));
        assert!(order(1, 0, 2, 0) > order(1, 0, 1, 9));
        assert!(order(1, 0, 1, 2) > order(1, 0, 1, 1));
    }

    #[test]
    fn events_survive_a_json_round_trip() {
        let e = Event {
            id: EventId {
                device: DeviceId(u64::MAX),
                seq: 3,
            },
            hlc: Hlc {
                wall_ms: 1_800_000_000_000,
                counter: 4,
            },
            profile: ProfileId(1),
            payload: Payload::Item {
                item: "film".into(),
                change: Change::Reset {
                    seen: vec![(DeviceId(u64::MAX), 2)],
                },
            },
        };
        let json = serde_json::to_string(&e).unwrap();
        assert_eq!(serde_json::from_str::<Event>(&json).unwrap(), e);
    }
}
