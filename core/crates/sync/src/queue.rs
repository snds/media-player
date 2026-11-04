//! Which queued events can be dropped before a push (CORE-120).
//!
//! Only redundant progress goes. A progress event is redundant when a later event from
//! the same device has an equal or larger position, because any reset that spares the
//! older event also spares the newer one, so the older one can never decide the answer.
//!
//! "Ten progress events push as one" holds only when they keep rising. After a rewind
//! both the high point and the current point stay, because a reset may clear one and
//! not the other. Every other kind of event is left alone.

#[cfg(feature = "rule-variants")]
use crate::event::ChangeKind;
use crate::event::{Change, DeviceId, Event, EventId, ItemId, Payload};
use crate::rules::QueueCompaction;
use std::collections::BTreeMap;

/// The ids to drop from `queue` under `mode`.
pub fn droppable(queue: &[Event], mode: QueueCompaction) -> Vec<EventId> {
    match mode {
        QueueCompaction::NonRedundant => redundant_progress(queue),
        #[cfg(feature = "rule-variants")]
        QueueCompaction::Off => Vec::new(),
        #[cfg(feature = "rule-variants")]
        QueueCompaction::LatestPerItem => latest_per_item(queue),
        #[cfg(feature = "rule-variants")]
        QueueCompaction::LargestOnly => largest_only(queue),
    }
}

fn redundant_progress(queue: &[Event]) -> Vec<EventId> {
    let mut groups: BTreeMap<(&ItemId, DeviceId), Vec<&Event>> = BTreeMap::new();
    for e in queue {
        if let Payload::Item {
            item,
            change: Change::Progress { .. },
        } = &e.payload
        {
            groups.entry((item, e.id.device)).or_default().push(e);
        }
    }
    let mut drop = Vec::new();
    for mut group in groups.into_values() {
        group.sort_by_key(|e| e.id.seq);
        // Kept events, newest first. Their number stays small: it is the count of times
        // the position fell since the last high point.
        let mut kept: Vec<&Event> = Vec::new();
        for e in group.iter().rev() {
            // The time check covers a device whose clock was lowered by recovery: an
            // earlier event can then sort later, and it must still reach the server.
            let covered = kept
                .iter()
                .any(|k| position_of(k) >= position_of(e) && k.order() > e.order());
            if covered {
                drop.push(e.id);
            } else {
                kept.push(e);
            }
        }
    }
    drop
}

fn position_of(e: &Event) -> u32 {
    match e.change() {
        Some(Change::Progress { position_secs }) => *position_secs,
        _ => 0,
    }
}

#[cfg(feature = "rule-variants")]
fn groups_by_item_and_kind(queue: &[Event]) -> BTreeMap<(&ItemId, ChangeKind), Vec<&Event>> {
    let mut groups: BTreeMap<(&ItemId, ChangeKind), Vec<&Event>> = BTreeMap::new();
    for e in queue {
        if let Payload::Item { item, change } = &e.payload
            && change.kind() != ChangeKind::PlayCounted
        {
            groups.entry((item, change.kind())).or_default().push(e);
        }
    }
    for g in groups.values_mut() {
        g.sort_by_key(|e| e.order());
    }
    groups
}

#[cfg(feature = "rule-variants")]
fn latest_per_item(queue: &[Event]) -> Vec<EventId> {
    let mut drop = Vec::new();
    for g in groups_by_item_and_kind(queue).into_values() {
        drop.extend(g[..g.len() - 1].iter().map(|e| e.id));
    }
    drop
}

#[cfg(feature = "rule-variants")]
fn largest_only(queue: &[Event]) -> Vec<EventId> {
    let mut drop = Vec::new();
    for ((_, kind), g) in groups_by_item_and_kind(queue) {
        if kind != ChangeKind::Progress {
            continue;
        }
        let best = g.iter().rev().max_by_key(|e| position_of(e)).map(|e| e.id);
        drop.extend(g.iter().map(|e| e.id).filter(|id| Some(*id) != best));
    }
    drop
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::ProfileId;
    use crate::hlc::Hlc;

    fn ev(seq: u64, change: Change) -> Event {
        ev_at(seq, seq, change)
    }

    fn ev_at(seq: u64, wall_ms: u64, change: Change) -> Event {
        Event {
            id: EventId {
                device: DeviceId(1),
                seq,
            },
            hlc: Hlc {
                wall_ms,
                counter: 0,
            },
            profile: ProfileId(1),
            payload: Payload::Item {
                item: "film".into(),
                change,
            },
        }
    }

    fn progress(seq: u64, position_secs: u32) -> Event {
        ev(seq, Change::Progress { position_secs })
    }

    fn kept(queue: &[Event]) -> Vec<u64> {
        let drop = droppable(queue, QueueCompaction::NonRedundant);
        queue
            .iter()
            .map(|e| e.id)
            .filter(|id| !drop.contains(id))
            .map(|id| id.seq)
            .collect()
    }

    #[test]
    fn ten_rising_updates_push_as_one() {
        let q: Vec<Event> = (1..=10).map(|i| progress(i, i as u32 * 10)).collect();
        assert_eq!(kept(&q), vec![10]);
    }

    #[test]
    fn a_rewind_keeps_the_high_point_and_the_current_point() {
        let q = vec![progress(1, 3000), progress(2, 1200)];
        assert_eq!(kept(&q), vec![1, 2]);
    }

    #[test]
    fn an_equal_later_position_makes_the_earlier_one_redundant() {
        let q = vec![progress(1, 3000), progress(2, 3000)];
        assert_eq!(kept(&q), vec![2]);
    }

    #[test]
    fn other_events_are_never_dropped() {
        let q = vec![
            ev(1, Change::Reset { seen: vec![] }),
            ev(2, Change::Reset { seen: vec![] }),
            ev(3, Change::Watched(true)),
            ev(4, Change::Watched(true)),
            ev(5, Change::PlayCounted),
            ev(6, Change::PlayCounted),
        ];
        assert_eq!(kept(&q).len(), 6);
    }

    #[test]
    fn an_earlier_event_with_a_later_time_stays_after_clock_recovery() {
        let q = vec![
            ev_at(1, 9_000, Change::Progress { position_secs: 100 }),
            ev_at(2, 1_000, Change::Progress { position_secs: 200 }),
        ];
        assert_eq!(kept(&q), vec![1, 2]);
    }
}
