//! How events turn into what a screen shows.
//!
//! [`State`] holds a small summary per item, not the log. Applying events in any order,
//! with any repeats handled by [`crate::replica`], gives the same result. That is what
//! makes devices agree.

use crate::event::{
    Change, DeviceId, Event, EventId, ItemId, Order, Payload, PlaylistId, PlaylistOp, Target,
};
use crate::rules::{ProgressRule, ResetRule, Rules, TieBreak};
use std::collections::{BTreeMap, BTreeSet};

/// What a screen uses. Two replicas agree when these are equal.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct ItemView {
    pub position_secs: u32,
    pub watched: Option<bool>,
    pub rating: Option<u8>,
    pub track: Option<u32>,
    pub removed_from_continue_watching: Option<Order>,
    pub last_progress: Option<Order>,
    pub plays: u32,
}

impl ItemView {
    /// An item shows in Continue Watching when it has progress newer than its removal.
    pub fn in_continue_watching(&self) -> bool {
        match (self.last_progress, self.removed_from_continue_watching) {
            (Some(p), Some(t)) => p > t,
            (Some(_), None) => true,
            _ => false,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct View {
    pub items: BTreeMap<ItemId, ItemView>,
    pub playlists: BTreeMap<PlaylistId, Vec<ItemId>>,
}

/// One device's progress event that still matters: its position is larger than that of
/// every later event from the same device.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Mark {
    seq: u64,
    position_secs: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Written<T> {
    order: Order,
    value: T,
}

/// The per-item summary a replica keeps.
#[derive(Clone, Debug, Default)]
pub struct ItemState {
    /// Per device: rising sequence number, falling position.
    marks: BTreeMap<DeviceId, Vec<Mark>>,
    /// Per device: progress at or below this sequence number has been cleared.
    cleared: BTreeMap<DeviceId, u64>,
    /// Which reset set each `cleared` entry. Server compaction must keep these.
    cleared_by: BTreeMap<DeviceId, EventId>,
    /// Per device: the newest progress event known here. A reset written here carries this.
    seen: BTreeMap<DeviceId, u64>,
    newest_reset: Option<Order>,
    watched: Option<Written<bool>>,
    rating: Option<Written<u8>>,
    track: Option<Written<u32>>,
    removed: Option<Order>,
    last_progress: Option<Order>,
    plays: u32,
    /// Rejected rule A only (`ResetRule::EarlierTimestamp`, for the simulator's spike rows).
    /// Progress newer than the newest reset that can still decide the position: oldest
    /// first, positions strictly falling.
    #[cfg(feature = "rule-variants")]
    since_reset: Vec<Written<u32>>,
    #[cfg(feature = "rule-variants")]
    last_written_position: Option<Written<u32>>,
}

fn wins(tie: TieBreak, new: Order, old: Order) -> bool {
    match tie {
        TieBreak::DeviceThenEvent => new > old,
        #[cfg(feature = "rule-variants")]
        TieBreak::FirstArrival => new.hlc > old.hlc,
    }
}

fn write_if_newer<T: Copy>(tie: TieBreak, reg: &mut Option<Written<T>>, order: Order, value: T) {
    if reg.is_none_or(|old| wins(tie, order, old.order)) {
        *reg = Some(Written { order, value });
    }
}

impl ItemState {
    fn add_mark(&mut self, id: EventId, position_secs: u32) {
        if self.cleared.get(&id.device).is_some_and(|c| id.seq <= *c) {
            return;
        }
        let marks = self.marks.entry(id.device).or_default();
        if marks
            .iter()
            .any(|m| m.seq > id.seq && m.position_secs >= position_secs)
        {
            return;
        }
        marks.retain(|m| !(m.seq < id.seq && m.position_secs <= position_secs));
        let at = marks.partition_point(|m| m.seq < id.seq);
        marks.insert(
            at,
            Mark {
                seq: id.seq,
                position_secs,
            },
        );
    }

    /// Rejected rule A: keep `position_secs` if no reset is newer and no newer progress is
    /// as large.
    #[cfg(feature = "rule-variants")]
    fn add_since_reset(&mut self, order: Order, position_secs: u32) {
        if self.newest_reset.is_some_and(|r| order < r) {
            return;
        }
        let list = &mut self.since_reset;
        if list
            .iter()
            .any(|w| w.order > order && w.value >= position_secs)
        {
            return;
        }
        list.retain(|w| !(w.order < order && w.value <= position_secs));
        let at = list.partition_point(|w| w.order < order);
        list.insert(
            at,
            Written {
                order,
                value: position_secs,
            },
        );
    }

    fn apply_reset(&mut self, id: EventId, seen: &[(DeviceId, u64)]) {
        for &(device, seq) in seen {
            let known = self.seen.entry(device).or_insert(seq);
            *known = (*known).max(seq);
            let cleared = self.cleared.entry(device).or_insert(0);
            let is_new_high = !self.cleared_by.contains_key(&device) || seq > *cleared;
            if is_new_high {
                *cleared = seq;
                self.cleared_by.insert(device, id);
            }
            if let Some(marks) = self.marks.get_mut(&device) {
                marks.retain(|m| m.seq > seq);
            }
        }
    }

    fn apply(&mut self, rules: Rules, e: &Event, change: &Change) {
        let order = e.order();
        let tie = rules.tie;
        match change {
            Change::Progress { position_secs } => {
                if self.last_progress.is_none_or(|l| wins(tie, order, l)) {
                    self.last_progress = Some(order);
                }
                let known = self.seen.entry(e.id.device).or_insert(e.id.seq);
                *known = (*known).max(e.id.seq);
                self.add_mark(e.id, *position_secs);
                #[cfg(feature = "rule-variants")]
                if rules.reset == ResetRule::EarlierTimestamp {
                    self.add_since_reset(order, *position_secs);
                }
                #[cfg(feature = "rule-variants")]
                write_if_newer(tie, &mut self.last_written_position, order, *position_secs);
            }
            Change::Reset { seen } => {
                self.apply_reset(e.id, seen);
                if self.newest_reset.is_none_or(|r| order > r) {
                    self.newest_reset = Some(order);
                    // Rejected rule A: everything older than the newest reset is gone.
                    #[cfg(feature = "rule-variants")]
                    self.since_reset.retain(|w| w.order > order);
                }
                #[cfg(feature = "rule-variants")]
                write_if_newer(tie, &mut self.last_written_position, order, 0);
            }
            Change::Watched(v) => write_if_newer(tie, &mut self.watched, order, *v),
            Change::Rating(v) => write_if_newer(tie, &mut self.rating, order, *v),
            Change::Track(v) => write_if_newer(tie, &mut self.track, order, *v),
            Change::ContinueWatchingRemoved => {
                if self.removed.is_none_or(|r| wins(tie, order, r)) {
                    self.removed = Some(order);
                }
            }
            Change::PlayCounted => self.plays += 1,
        }
    }

    fn position(&self, rules: Rules) -> u32 {
        match (rules.progress, rules.reset) {
            #[cfg(feature = "rule-variants")]
            (ProgressRule::LastWriterWins, _) => self.last_written_position.map_or(0, |w| w.value),
            // Positions fall from oldest to newest, so the first is the largest.
            #[cfg(feature = "rule-variants")]
            (ProgressRule::MaxPosition, ResetRule::EarlierTimestamp) => {
                self.since_reset.first().map_or(0, |w| w.value)
            }
            (ProgressRule::MaxPosition, ResetRule::SeenPerDevice) => self
                .marks
                .values()
                .filter_map(|m| m.first())
                .map(|m| m.position_secs)
                .max()
                .unwrap_or(0),
        }
    }

    fn view(&self, rules: Rules) -> ItemView {
        ItemView {
            position_secs: self.position(rules),
            watched: self.watched.map(|w| w.value),
            rating: self.rating.map(|w| w.value),
            track: self.track.map(|w| w.value),
            removed_from_continue_watching: self.removed,
            last_progress: self.last_progress,
            plays: self.plays,
        }
    }

    /// Every event the summary still depends on. Server compaction may drop the rest.
    fn needed_events(&self, rules: Rules, keep: &mut BTreeSet<EventId>) {
        match rules.reset {
            ResetRule::SeenPerDevice => {
                for (device, marks) in &self.marks {
                    keep.extend(marks.iter().map(|m| EventId {
                        device: *device,
                        seq: m.seq,
                    }));
                }
            }
            #[cfg(feature = "rule-variants")]
            ResetRule::EarlierTimestamp => {
                keep.extend(self.since_reset.iter().map(|w| w.order.id));
            }
        }
        keep.extend(self.newest_reset.map(|o| o.id));
        keep.extend(self.watched.map(|w| w.order.id));
        keep.extend(self.rating.map(|w| w.order.id));
        keep.extend(self.track.map(|w| w.order.id));
        keep.extend(self.removed.map(|o| o.id));
        keep.extend(self.last_progress.map(|o| o.id));
    }

    /// Resets still holding a `cleared` high-water mark. Forgetting one of these would
    /// bring cleared progress back on any replica that starts from the compacted log.
    fn resets_holding_marks(&self, keep: &mut BTreeSet<EventId>) {
        keep.extend(self.cleared_by.values().copied());
    }

    fn mark_count(&self) -> usize {
        self.marks.values().map(Vec::len).sum()
    }
}

pub fn apply_playlist_op(list: &mut Vec<ItemId>, op: &PlaylistOp) {
    fn place(list: &mut Vec<ItemId>, item: &ItemId, after: &Option<ItemId>) {
        let at = after
            .as_ref()
            .and_then(|a| list.iter().position(|x| x == a))
            .map_or(0, |i| i + 1);
        list.insert(at, item.clone());
    }
    match op {
        PlaylistOp::Add { item, after } => {
            if !list.contains(item) {
                place(list, item, after);
            }
        }
        PlaylistOp::Remove { item } => list.retain(|x| x != item),
        PlaylistOp::Move { item, after } => {
            if list.contains(item) && after.as_ref() != Some(item) {
                list.retain(|x| x != item);
                place(list, item, after);
            }
        }
    }
}

/// The whole merge summary for one profile.
#[derive(Clone, Debug)]
pub struct State {
    rules: Rules,
    items: BTreeMap<ItemId, ItemState>,
    playlists: BTreeMap<PlaylistId, Vec<(Order, PlaylistOp)>>,
    max_marks: usize,
    #[cfg(feature = "rule-variants")]
    field_keys: BTreeSet<(Target, u8, crate::hlc::Hlc, DeviceId)>,
}

impl State {
    pub fn new(rules: Rules) -> State {
        State {
            rules,
            items: BTreeMap::new(),
            playlists: BTreeMap::new(),
            max_marks: 0,
            #[cfg(feature = "rule-variants")]
            field_keys: BTreeSet::new(),
        }
    }

    pub fn rules(&self) -> Rules {
        self.rules
    }

    /// Fold one event in. The caller makes sure each event id is applied only once.
    pub fn apply(&mut self, e: &Event) {
        #[cfg(feature = "rule-variants")]
        if self.dropped_by_field_key(e) {
            return;
        }
        match &e.payload {
            Payload::Playlist { playlist, op } => {
                self.playlists
                    .entry(playlist.clone())
                    .or_default()
                    .push((e.order(), op.clone()));
            }
            Payload::Item { item, change } => {
                let rules = self.rules;
                let it = self.items.entry(item.clone()).or_default();
                it.apply(rules, e, change);
                self.max_marks = self.max_marks.max(it.mark_count());
            }
        }
    }

    #[cfg(feature = "rule-variants")]
    fn dropped_by_field_key(&mut self, e: &Event) -> bool {
        use crate::rules::Dedup;
        if self.rules.dedup != Dedup::ByFields {
            return false;
        }
        let kind = e.change().map_or(u8::MAX, |c| c.kind() as u8);
        !self
            .field_keys
            .insert((e.target(), kind, e.hlc, e.id.device))
    }

    /// Forget one item or playlist, so it can be rebuilt after the server re-times an
    /// event. Events are applied again by the caller.
    pub fn clear_target(&mut self, target: &Target) {
        match target {
            Target::Item(item) => {
                self.items.remove(item);
            }
            Target::Playlist(playlist) => {
                self.playlists.remove(playlist);
            }
        }
    }

    pub fn position(&self, item: &ItemId) -> u32 {
        self.items.get(item).map_or(0, |i| i.position(self.rules))
    }

    pub fn item_view(&self, item: &ItemId) -> ItemView {
        self.items
            .get(item)
            .map_or_else(ItemView::default, |i| i.view(self.rules))
    }

    /// What a reset written here on this item must carry: the newest progress seen per
    /// device, including anything an earlier reset named.
    pub fn seen_for(&self, item: &ItemId) -> Vec<(DeviceId, u64)> {
        self.items
            .get(item)
            .map_or_else(Vec::new, |i| i.seen.iter().map(|(d, s)| (*d, *s)).collect())
    }

    pub fn view(&self) -> View {
        let items = self
            .items
            .iter()
            .map(|(k, v)| (k.clone(), v.view(self.rules)))
            .collect();
        let playlists = self
            .playlists
            .iter()
            .map(|(id, ops)| {
                let mut sorted: Vec<&(Order, PlaylistOp)> = ops.iter().collect();
                match self.rules.tie {
                    TieBreak::DeviceThenEvent => sorted.sort_by_key(|(o, _)| *o),
                    #[cfg(feature = "rule-variants")]
                    TieBreak::FirstArrival => sorted.sort_by_key(|(o, _)| o.hlc),
                }
                let mut list = Vec::new();
                for (_, op) in sorted {
                    apply_playlist_op(&mut list, op);
                }
                (id.clone(), list)
            })
            // An empty playlist looks the same as one this replica has no ops for.
            .filter(|(_, list): &(PlaylistId, Vec<ItemId>)| !list.is_empty())
            .collect();
        View { items, playlists }
    }

    /// Events compaction must keep beyond the always-kept kinds (see the server). The
    /// `include_marks_holders` switch exists so the simulator can show what happens when
    /// only the newest reset is kept.
    pub fn needed_events(&self, include_marks_holders: bool) -> BTreeSet<EventId> {
        let mut keep = BTreeSet::new();
        for it in self.items.values() {
            it.needed_events(self.rules, &mut keep);
            if include_marks_holders && self.rules.reset == ResetRule::SeenPerDevice {
                it.resets_holding_marks(&mut keep);
            }
        }
        keep
    }

    /// Largest number of progress events any item needed to keep, across devices.
    pub fn max_marks(&self) -> usize {
        self.max_marks
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::ProfileId;
    use crate::hlc::Hlc;

    fn ev(device: u64, seq: u64, wall_ms: u64, change: Change) -> Event {
        Event {
            id: EventId {
                device: DeviceId(device),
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

    fn progress(device: u64, seq: u64, wall_ms: u64, position_secs: u32) -> Event {
        ev(device, seq, wall_ms, Change::Progress { position_secs })
    }

    fn state_of(events: &[Event]) -> State {
        let mut s = State::new(Rules::SHIPPED);
        for e in events {
            s.apply(e);
        }
        s
    }

    fn pos(s: &State) -> u32 {
        s.position(&"film".into())
    }

    #[test]
    fn position_is_the_largest_and_a_rewind_never_lowers_it() {
        let s = state_of(&[progress(1, 1, 10, 3000), progress(1, 2, 20, 1200)]);
        assert_eq!(pos(&s), 3000);
    }

    #[test]
    fn reset_clears_what_it_saw_and_keeps_what_it_did_not() {
        let unseen = progress(2, 1, 5, 3000);
        let seen = progress(1, 1, 1, 5000);
        let reset = ev(
            1,
            2,
            10,
            Change::Reset {
                seen: vec![(DeviceId(1), 1)],
            },
        );
        // The unseen event has an earlier time and still survives.
        let s = state_of(&[seen.clone(), unseen.clone(), reset.clone()]);
        assert_eq!(pos(&s), 3000);
        let s2 = state_of(&[reset, unseen, seen]);
        assert_eq!(pos(&s2), 3000, "arrival order must not matter");
    }

    #[test]
    fn reset_with_nothing_seen_clears_nothing_on_other_devices() {
        let s = state_of(&[
            progress(2, 1, 1, 400),
            ev(1, 1, 9, Change::Reset { seen: vec![] }),
        ]);
        assert_eq!(pos(&s), 400);
    }

    #[test]
    fn progress_after_a_reset_counts_even_if_smaller() {
        let s = state_of(&[
            progress(1, 1, 1, 5000),
            ev(
                1,
                2,
                2,
                Change::Reset {
                    seen: vec![(DeviceId(1), 1)],
                },
            ),
            progress(1, 3, 3, 40),
        ]);
        assert_eq!(pos(&s), 40);
    }

    #[test]
    fn last_writer_wins_uses_hlc_then_device_then_event() {
        let later = ev(1, 1, 20, Change::Rating(5));
        let earlier = ev(2, 1, 10, Change::Rating(1));
        assert_eq!(
            state_of(&[later.clone(), earlier.clone()])
                .item_view(&"film".into())
                .rating,
            Some(5)
        );
        assert_eq!(
            state_of(&[earlier, later]).item_view(&"film".into()).rating,
            Some(5)
        );
        let a = ev(1, 1, 10, Change::Rating(1));
        let b = ev(2, 1, 10, Change::Rating(4));
        assert_eq!(
            state_of(&[a.clone(), b.clone()])
                .item_view(&"film".into())
                .rating,
            Some(4)
        );
        assert_eq!(state_of(&[b, a]).item_view(&"film".into()).rating, Some(4));
    }

    #[test]
    fn newer_progress_brings_a_removed_item_back() {
        let removed = ev(1, 1, 10, Change::ContinueWatchingRemoved);
        let later = progress(2, 1, 20, 100);
        let s = state_of(&[removed.clone(), later]);
        assert!(s.item_view(&"film".into()).in_continue_watching());
        let s = state_of(&[progress(2, 1, 5, 100), removed]);
        assert!(!s.item_view(&"film".into()).in_continue_watching());
    }

    #[test]
    fn compaction_keeps_every_reset_that_still_holds_a_mark() {
        // The newest reset saw less than the older one, so both must stay.
        let older = ev(
            1,
            1,
            10,
            Change::Reset {
                seen: vec![(DeviceId(3), 9)],
            },
        );
        let newer = ev(
            2,
            1,
            20,
            Change::Reset {
                seen: vec![(DeviceId(3), 4)],
            },
        );
        let s = state_of(&[older.clone(), newer.clone()]);
        let keep = s.needed_events(true);
        assert!(keep.contains(&older.id) && keep.contains(&newer.id));
        let keep = s.needed_events(false);
        assert!(!keep.contains(&older.id) && keep.contains(&newer.id));
    }

    #[test]
    fn playlist_ops_apply_in_event_order() {
        let mk = |seq, wall_ms, op| Event {
            id: EventId {
                device: DeviceId(1),
                seq,
            },
            hlc: Hlc {
                wall_ms,
                counter: 0,
            },
            profile: ProfileId(1),
            payload: Payload::Playlist {
                playlist: "p".into(),
                op,
            },
        };
        let add_a = mk(
            1,
            1,
            PlaylistOp::Add {
                item: "a".into(),
                after: None,
            },
        );
        let add_b = mk(
            2,
            2,
            PlaylistOp::Add {
                item: "b".into(),
                after: Some("a".into()),
            },
        );
        let mv = mk(
            3,
            3,
            PlaylistOp::Move {
                item: "b".into(),
                after: None,
            },
        );
        let s1 = state_of(&[add_a.clone(), add_b.clone(), mv.clone()]);
        let s2 = state_of(&[mv, add_b, add_a]);
        let expected: Vec<ItemId> = vec!["b".into(), "a".into()];
        assert_eq!(s1.view().playlists[&PlaylistId::from("p")], expected);
        assert_eq!(s1.view(), s2.view());
    }
}
