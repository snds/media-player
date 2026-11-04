//! A second, naive implementation: sort the whole log, then walk it once. The world
//! compares it with the real incremental state, so the two check each other.

use core_sync::merge::apply_playlist_op;
use core_sync::rules::{ProgressRule, ResetRule, Rules};
use core_sync::{Change, DeviceId, Event, ItemId, Payload, View};
use std::collections::BTreeMap;

pub fn replay(events: &[Event], rules: Rules) -> View {
    let mut sorted: Vec<&Event> = events.iter().collect();
    sorted.sort_by_key(|e| e.order());

    let mut cleared: BTreeMap<(&ItemId, DeviceId), u64> = BTreeMap::new();
    if rules.reset == ResetRule::SeenPerDevice {
        for e in &sorted {
            if let Payload::Item {
                item,
                change: Change::Reset { seen },
            } = &e.payload
            {
                for &(device, seq) in seen {
                    let c = cleared.entry((item, device)).or_insert(seq);
                    *c = (*c).max(seq);
                }
            }
        }
    }

    let mut view = View::default();
    for e in sorted {
        let (item, change) = match &e.payload {
            Payload::Playlist { playlist, op } => {
                let list = view.playlists.entry(playlist.clone()).or_default();
                apply_playlist_op(list, op);
                continue;
            }
            Payload::Item { item, change } => (item, change),
        };
        let it = view.items.entry(item.clone()).or_default();
        match change {
            Change::Progress { position_secs } => {
                it.last_progress = Some(e.order());
                match rules.progress {
                    ProgressRule::LastWriterWins => it.position_secs = *position_secs,
                    ProgressRule::MaxPosition => {
                        let still_counts = cleared
                            .get(&(item, e.id.device))
                            .is_none_or(|c| e.id.seq > *c);
                        if still_counts {
                            it.position_secs = it.position_secs.max(*position_secs);
                        }
                    }
                }
            }
            Change::Reset { .. } => {
                let zero = rules.reset == ResetRule::EarlierTimestamp
                    || rules.progress == ProgressRule::LastWriterWins;
                if zero {
                    it.position_secs = 0;
                }
            }
            Change::Watched(v) => it.watched = Some(*v),
            Change::Rating(v) => it.rating = Some(*v),
            Change::Track(v) => it.track = Some(*v),
            Change::ContinueWatchingRemoved => {
                it.removed_from_continue_watching = Some(e.order());
            }
            Change::PlayCounted => it.plays += 1,
        }
    }
    view.playlists.retain(|_, list| !list.is_empty());
    view
}
