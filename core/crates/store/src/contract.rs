//! What every backend of [`SyncStore`] must do. Memory, SQLite and the key-value store the
//! browser keeps in IndexedDB (CORE-118) all pass it. Use it through [`contract_suite!`](crate::contract_suite).

use core_sync::{
    Change, ClockState, Cursor, DeviceId, EngineConfig, Event, EventId, Hlc, ItemId, Payload,
    PlaylistId, PlaylistOp, ProfileId, ServerConfig, ServerLog, SyncEngine, SyncStore, Target,
    UserAction,
};

/// How the suite makes, restarts and purges a store.
pub trait Backend {
    type Store: SyncStore;
    fn fresh(&mut self) -> Self::Store;
    /// Close and open again. In-memory backends hand back the same object.
    fn reopen(&mut self, store: Self::Store) -> Self::Store;
    fn purge(&mut self, store: &mut Self::Store);
}

const HIGH_DEVICE: u64 = u64::MAX - 1;
const T0: u64 = 1_800_000_000_000;
const PROFILE: ProfileId = ProfileId(1);

fn eid(device: u64, seq: u64) -> EventId {
    EventId {
        device: DeviceId(device),
        seq,
    }
}

fn hlc(wall_ms: u64, counter: u32) -> Hlc {
    Hlc { wall_ms, counter }
}

fn progress(device: u64, seq: u64, item: &str, position_secs: u32) -> Event {
    Event {
        id: eid(device, seq),
        hlc: hlc(T0 + seq, 0),
        profile: PROFILE,
        payload: Payload::Item {
            item: item.into(),
            change: Change::Progress { position_secs },
        },
    }
}

fn clock(device: u64, next_seq: u64) -> ClockState {
    ClockState {
        device: DeviceId(device),
        hlc: hlc(T0, 3),
        next_seq,
    }
}

pub fn new_store_is_empty<B: Backend>(b: &mut B) {
    let s = b.fresh();
    assert_eq!(s.load_clock().unwrap(), None);
    assert_eq!(s.queue_len().unwrap(), 0);
    assert!(s.queue().unwrap().is_empty());
    assert!(s.all_events().unwrap().is_empty());
    assert_eq!(s.load_cursor().unwrap(), Cursor::default());
    assert_eq!(s.event_hlc(eid(1, 0)).unwrap(), None);
}

pub fn clock_keeps_every_bit<B: Backend>(b: &mut B) {
    let mut s = b.fresh();
    for c in [
        ClockState {
            device: DeviceId(u64::MAX),
            hlc: hlc(u64::MAX, u32::MAX),
            next_seq: u64::MAX,
        },
        ClockState {
            device: DeviceId(0),
            hlc: hlc(0, 0),
            next_seq: 0,
        },
        clock(1 << 63, 1 << 63),
    ] {
        s.save_clock(&c).unwrap();
        assert_eq!(s.load_clock().unwrap(), Some(c));
        let again = b.reopen(s);
        assert_eq!(again.load_clock().unwrap(), Some(c));
        s = again;
    }
}

pub fn commit_writes_log_queue_and_clock<B: Backend>(b: &mut B) {
    let mut s = b.fresh();
    let events = [progress(1, 0, "a", 10), progress(1, 1, "a", 20)];
    s.commit_local(&events, &clock(1, 2)).unwrap();
    assert_eq!(s.queue().unwrap(), events);
    assert_eq!(s.all_events().unwrap(), events);
    assert_eq!(s.load_clock().unwrap(), Some(clock(1, 2)));
    assert_eq!(s.queue_len().unwrap(), 2);
}

pub fn empty_commit_still_saves_the_clock<B: Backend>(b: &mut B) {
    let mut s = b.fresh();
    s.commit_local(&[], &clock(1, 9)).unwrap();
    assert_eq!(s.load_clock().unwrap(), Some(clock(1, 9)));
    assert_eq!(s.queue_len().unwrap(), 0);
}

pub fn queue_keeps_arrival_order_not_id_order<B: Backend>(b: &mut B) {
    let mut s = b.fresh();
    let events = [
        progress(9, 5, "a", 1),
        progress(1, 7, "a", 2),
        progress(5, 0, "a", 3),
    ];
    for e in &events {
        s.commit_local(std::slice::from_ref(e), &clock(1, 0))
            .unwrap();
    }
    assert_eq!(s.queue().unwrap(), events);
}

pub fn removing_from_the_queue_leaves_the_log<B: Backend>(b: &mut B) {
    let mut s = b.fresh();
    let events = [progress(1, 0, "a", 10), progress(1, 1, "a", 20)];
    s.commit_local(&events, &clock(1, 2)).unwrap();
    s.remove_from_queue(&[eid(1, 0), eid(7, 7)]).unwrap();
    assert_eq!(s.queue().unwrap(), events[1..]);
    assert_eq!(s.all_events().unwrap(), events);
    s.remove_from_queue(&[]).unwrap();
    assert_eq!(s.queue_len().unwrap(), 1);
}

pub fn forgetting_removes_from_queue_and_log<B: Backend>(b: &mut B) {
    let mut s = b.fresh();
    let events = [progress(1, 0, "a", 10), progress(1, 1, "a", 20)];
    s.commit_local(&events, &clock(1, 2)).unwrap();
    s.forget_queued(&[eid(1, 0)]).unwrap();
    assert_eq!(s.queue().unwrap(), events[1..]);
    assert_eq!(s.all_events().unwrap(), events[1..]);
    assert_eq!(s.event_hlc(eid(1, 0)).unwrap(), None);
}

pub fn cursor_round_trips<B: Backend>(b: &mut B) {
    let mut s = b.fresh();
    for c in [Cursor(7), Cursor(u64::MAX), Cursor(0)] {
        s.save_cursor(c).unwrap();
        assert_eq!(s.load_cursor().unwrap(), c);
    }
}

pub fn put_replaces_a_retimed_event_but_not_its_queued_copy<B: Backend>(b: &mut B) {
    let mut s = b.fresh();
    let original = progress(1, 0, "a", 10);
    s.commit_local(std::slice::from_ref(&original), &clock(1, 1))
        .unwrap();
    let mut retimed = original.clone();
    retimed.hlc = hlc(T0 + 99, 4);
    s.put_event(&retimed).unwrap();
    assert_eq!(s.event_hlc(original.id).unwrap(), Some(retimed.hlc));
    assert_eq!(s.all_events().unwrap(), [retimed]);
    assert_eq!(s.queue().unwrap(), [original]);
}

pub fn events_sort_by_id_across_the_top_bit<B: Backend>(b: &mut B) {
    let mut s = b.fresh();
    let high = progress(HIGH_DEVICE, 0, "a", 1);
    let low = progress(1, 0, "a", 2);
    let middle = progress(1 << 63, 0, "a", 3);
    for e in [&high, &low, &middle] {
        s.put_event(e).unwrap();
    }
    assert_eq!(
        s.all_events().unwrap(),
        [low.clone(), middle.clone(), high.clone()]
    );
    assert_eq!(
        s.events_for(&Target::Item("a".into())).unwrap(),
        [low, middle, high]
    );
}

pub fn events_for_tells_targets_apart<B: Backend>(b: &mut B) {
    let mut s = b.fresh();
    let item = progress(1, 0, "same name", 1);
    let other = progress(1, 1, "other", 2);
    let list = Event {
        id: eid(1, 2),
        hlc: hlc(T0, 0),
        profile: PROFILE,
        payload: Payload::Playlist {
            playlist: "same name".into(),
            op: PlaylistOp::Remove { item: "x".into() },
        },
    };
    for e in [&item, &other, &list] {
        s.put_event(e).unwrap();
    }
    assert_eq!(
        s.events_for(&Target::Item("same name".into())).unwrap(),
        [item]
    );
    assert_eq!(
        s.events_for(&Target::Playlist(PlaylistId::from("same name")))
            .unwrap(),
        [list]
    );
    assert!(
        s.events_for(&Target::Item("missing".into()))
            .unwrap()
            .is_empty()
    );
}

pub fn every_kind_of_event_round_trips<B: Backend>(b: &mut B) {
    let mut s = b.fresh();
    let item = ItemId::from("it's \"quoted\"; DROP TABLE event_log; -- 字幕 \u{1F3AC}");
    let changes = [
        Change::Progress {
            position_secs: u32::MAX,
        },
        Change::Reset {
            seen: vec![(DeviceId(u64::MAX), u64::MAX), (DeviceId(0), 0)],
        },
        Change::Watched(false),
        Change::Rating(255),
        Change::Track(u32::MAX),
        Change::ContinueWatchingRemoved,
        Change::PlayCounted,
    ];
    let mut events: Vec<Event> = changes
        .into_iter()
        .enumerate()
        .map(|(i, change)| Event {
            id: eid(u64::MAX, i as u64),
            hlc: hlc(u64::MAX, u32::MAX),
            profile: ProfileId(u64::MAX),
            payload: Payload::Item {
                item: item.clone(),
                change,
            },
        })
        .collect();
    let list = PlaylistId::from("list");
    for (i, op) in [
        PlaylistOp::Add {
            item: item.clone(),
            after: None,
        },
        PlaylistOp::Move {
            item: item.clone(),
            after: Some("x".into()),
        },
        PlaylistOp::Remove { item: item.clone() },
    ]
    .into_iter()
    .enumerate()
    {
        events.push(Event {
            id: eid(u64::MAX, 100 + i as u64),
            hlc: hlc(1, 0),
            profile: PROFILE,
            payload: Payload::Playlist {
                playlist: list.clone(),
                op,
            },
        });
    }
    s.commit_local(&events, &clock(1, 1)).unwrap();
    let s = b.reopen(s);
    assert_eq!(s.queue().unwrap(), events);
    assert_eq!(s.all_events().unwrap(), events);
    assert_eq!(s.events_for(&Target::Item(item)).unwrap().len(), 7);
}

pub fn a_purge_takes_only_the_log_and_the_cursor<B: Backend>(b: &mut B) {
    let mut s = b.fresh();
    let events = [progress(1, 0, "a", 10)];
    s.commit_local(&events, &clock(1, 1)).unwrap();
    s.put_event(&progress(2, 0, "a", 99)).unwrap();
    s.save_cursor(Cursor(5)).unwrap();
    b.purge(&mut s);
    assert!(s.all_events().unwrap().is_empty());
    assert_eq!(s.load_cursor().unwrap(), Cursor::default());
    assert_eq!(s.queue().unwrap(), events);
    assert_eq!(s.load_clock().unwrap(), Some(clock(1, 1)));
}

pub fn a_reopen_keeps_everything<B: Backend>(b: &mut B) {
    let mut s = b.fresh();
    let events = [progress(1, 0, "a", 10)];
    s.commit_local(&events, &clock(1, 1)).unwrap();
    s.put_event(&progress(2, 0, "a", 99)).unwrap();
    s.save_cursor(Cursor(5)).unwrap();
    let s = b.reopen(s);
    assert_eq!(s.queue().unwrap(), events);
    assert_eq!(s.all_events().unwrap().len(), 2);
    assert_eq!(s.load_cursor().unwrap(), Cursor(5));
    assert_eq!(s.load_clock().unwrap(), Some(clock(1, 1)));
}

fn open<B: Backend>(store: B::Store, id: u64) -> SyncEngine<B::Store> {
    SyncEngine::open(store, EngineConfig::new(PROFILE), || DeviceId(id)).unwrap()
}

fn sync<S: SyncStore>(d: &mut SyncEngine<S>, server: &mut ServerLog, now: u64) {
    let reply = server.push(d.next_push().unwrap(), now);
    d.acknowledge(&reply.acknowledged).unwrap();
    loop {
        let page = server.pull(d.cursor().unwrap(), 100, now);
        let done = page.events.is_empty();
        d.apply_pull(&page, now).unwrap();
        if done {
            break;
        }
    }
}

/// CORE-033, on this backend: offline edits survive a restart and push on reconnect.
pub fn offline_edits_survive_a_reopen_and_push<B: Backend>(b: &mut B) {
    let film = ItemId::from("film");
    let mut phone = open::<B>(b.fresh(), 1);
    phone
        .act(&film, UserAction::ReportProgress { position_secs: 100 }, T0)
        .unwrap();
    phone
        .act(
            &film,
            UserAction::ReportProgress { position_secs: 200 },
            T0 + 1,
        )
        .unwrap();
    phone.act(&film, UserAction::SetRating(4), T0 + 2).unwrap();
    let before = phone.hlc();

    let store = b.reopen(phone.into_store());
    let mut phone = SyncEngine::open(store, EngineConfig::new(PROFILE), || {
        panic!("the device id must survive")
    })
    .unwrap();
    assert_eq!(phone.device(), DeviceId(1));
    assert_eq!(phone.hlc(), before);
    assert_eq!(phone.position(&film), 200);
    assert_eq!(phone.item_view(&film).rating, Some(4));
    assert_eq!(phone.queue_status().unwrap().len, 3);

    let mut server = ServerLog::new(ServerConfig::default());
    sync(&mut phone, &mut server, T0 + 3);
    assert_eq!(server.state().position(&film), 200);
    assert_eq!(phone.queue_status().unwrap().len, 0);

    // Nothing comes back as unsent after another restart.
    let store = b.reopen(phone.into_store());
    let phone = open::<B>(store, 1);
    assert_eq!(phone.queue_status().unwrap().len, 0);
    assert_eq!(phone.position(&film), 200);
}

/// Sequence numbers carry on after a restart, so no event id ever repeats.
pub fn event_ids_never_repeat_across_a_reopen<B: Backend>(b: &mut B) {
    let film = ItemId::from("film");
    let mut d = open::<B>(b.fresh(), 1);
    let first = d.act(&film, UserAction::CountPlay, T0).unwrap();
    let store = b.reopen(d.into_store());
    let mut d = open::<B>(store, 1);
    let second = d.act(&film, UserAction::CountPlay, T0).unwrap();
    assert_eq!(second[0].id.seq, first[0].id.seq + 1);
    assert!(second[0].order() > first[0].order());
}

/// CORE-152: the queue and the clock outlive a purge, and the queue still pushes.
pub fn a_purge_keeps_unsent_edits<B: Backend>(b: &mut B) {
    let film = ItemId::from("film");
    let mut server = ServerLog::new(ServerConfig::default());
    let mut d = open::<B>(b.fresh(), 1);
    d.act(&film, UserAction::ReportProgress { position_secs: 100 }, T0)
        .unwrap();
    sync(&mut d, &mut server, T0);
    d.act(
        &film,
        UserAction::ReportProgress { position_secs: 200 },
        T0 + 1,
    )
    .unwrap();

    let mut store = d.into_store();
    b.purge(&mut store);
    let store = b.reopen(store);
    let mut d = open::<B>(store, 1);
    assert_eq!(d.position(&film), 200, "queued events show at once");
    assert_eq!(d.cursor().unwrap(), Cursor::default());
    sync(&mut d, &mut server, T0 + 2);
    assert_eq!(server.state().position(&film), 200);
    assert_eq!(d.position(&film), 200);
    assert_eq!(d.queue_status().unwrap().len, 0);
}

/// The server's new time for an event survives a restart on the device.
pub fn a_server_retime_survives_a_reopen<B: Backend>(b: &mut B) {
    const YEAR: u64 = 365 * 86_400_000;
    let film = ItemId::from("film");
    let mut server = ServerLog::new(ServerConfig::default());
    let mut d = open::<B>(b.fresh(), 1);
    d.act(
        &film,
        UserAction::ReportProgress { position_secs: 100 },
        T0 + YEAR,
    )
    .unwrap();
    let reply = server.push(d.next_push().unwrap(), T0);
    d.acknowledge(&reply.acknowledged).unwrap();
    let store = b.reopen(d.into_store());
    assert_eq!(
        store.event_hlc(eid(1, 0)).unwrap(),
        Some(reply.acknowledged[0].hlc)
    );
}

/// Compaction removes rows for real, and a restart doesn't bring them back.
pub fn compacted_events_stay_gone<B: Backend>(b: &mut B) {
    let film = ItemId::from("film");
    let mut d = open::<B>(b.fresh(), 1);
    for i in 1..=10u32 {
        d.act(
            &film,
            UserAction::ReportProgress {
                position_secs: i * 10,
            },
            T0 + u64::from(i),
        )
        .unwrap();
    }
    assert_eq!(d.next_push().unwrap().len(), 1);
    let store = b.reopen(d.into_store());
    assert_eq!(store.queue_len().unwrap(), 1);
    assert_eq!(store.all_events().unwrap().len(), 1);
    assert_eq!(open::<B>(store, 1).position(&film), 100);
}

/// Sync rules section 19: a profile switch sets the unsent queue aside under the profile
/// each event names, starts the log and the cursor again, keeps the device's clock, and
/// brings a profile's set-aside events back as its queue when it is on again. What is set
/// aside is durable: it outlives a reopen and a purge.
pub fn a_profile_switch_sets_unsent_events_aside_until_that_profile_is_back<B: Backend>(b: &mut B) {
    const OTHER: ProfileId = ProfileId(2);
    let mut s = b.fresh();
    let mine: Vec<Event> = (0..3)
        .map(|seq| progress(1, seq, "film", 100 + seq as u32))
        .collect();
    s.commit_local(&mine, &clock(1, 3)).unwrap();
    s.put_event(&progress(9, 0, "film", 50)).unwrap();
    s.save_cursor(Cursor(42)).unwrap();
    s.switch_profile(OTHER).unwrap();
    let mut s = b.reopen(s);
    assert!(s.queue().unwrap().is_empty());
    assert!(s.all_events().unwrap().is_empty(), "the log starts again");
    assert_eq!(s.load_cursor().unwrap(), Cursor::default());
    assert_eq!(s.set_aside().unwrap(), mine);
    assert_eq!(
        s.load_clock().unwrap(),
        Some(clock(1, 3)),
        "the device's clock"
    );

    let mut theirs = progress(1, 3, "show", 7);
    theirs.profile = OTHER;
    s.commit_local(std::slice::from_ref(&theirs), &clock(1, 4))
        .unwrap();
    b.purge(&mut s);
    let mut s = b.reopen(s);
    assert_eq!(
        s.set_aside().unwrap(),
        mine,
        "a purge keeps what is set aside"
    );

    s.switch_profile(PROFILE).unwrap();
    let s = b.reopen(s);
    assert_eq!(s.queue().unwrap(), mine, "in the order they were made");
    assert_eq!(s.all_events().unwrap(), mine);
    assert_eq!(s.set_aside().unwrap(), vec![theirs]);
    assert_eq!(s.load_clock().unwrap(), Some(clock(1, 4)));
}

/// The engine on this backend never pushes one profile's events as another's, and finds
/// the first profile's unsent change again after a switch back and a reopen.
pub fn an_engine_never_pushes_one_profiles_events_as_anothers<B: Backend>(b: &mut B) {
    const OTHER: ProfileId = ProfileId(2);
    let film = ItemId::from("film");
    let mut d = open::<B>(b.fresh(), 1);
    d.act(&film, UserAction::ReportProgress { position_secs: 600 }, T0)
        .unwrap();
    d.switch_profile(OTHER).unwrap();
    assert_eq!(d.profile(), OTHER);
    assert_eq!(
        d.position(&film),
        0,
        "the first profile's progress doesn't show"
    );
    assert!(d.next_push().unwrap().is_empty());
    d.act(
        &film,
        UserAction::ReportProgress { position_secs: 30 },
        T0 + 1,
    )
    .unwrap();
    let pushed = d.next_push().unwrap();
    assert_eq!(pushed.len(), 1);
    assert_eq!(pushed[0].profile, OTHER);

    let store = b.reopen(d.into_store());
    let mut d = SyncEngine::open(store, EngineConfig::new(OTHER), || {
        panic!("the clock is kept")
    })
    .unwrap();
    d.switch_profile(PROFILE).unwrap();
    assert_eq!(d.position(&film), 600, "back where it was");
    let pushed = d.next_push().unwrap();
    assert_eq!(pushed.len(), 1);
    assert_eq!(pushed[0].profile, PROFILE);
    let aside = d.set_aside().unwrap();
    assert_eq!(aside.len(), 1);
    assert_eq!(aside[0].profile, OTHER);
    assert_ne!(
        pushed[0].id, aside[0].id,
        "event ids never repeat across profiles"
    );
}

/// Each contract check as its own `#[test]`.
#[macro_export]
macro_rules! contract_suite {
    ($module:ident, $backend:expr) => {
        mod $module {
            use super::*;
            use $crate::contract as c;
            $crate::contract_suite!(@tests $backend;
                new_store_is_empty clock_keeps_every_bit commit_writes_log_queue_and_clock
                empty_commit_still_saves_the_clock queue_keeps_arrival_order_not_id_order
                removing_from_the_queue_leaves_the_log forgetting_removes_from_queue_and_log
                cursor_round_trips put_replaces_a_retimed_event_but_not_its_queued_copy
                events_sort_by_id_across_the_top_bit events_for_tells_targets_apart
                every_kind_of_event_round_trips a_purge_takes_only_the_log_and_the_cursor
                a_reopen_keeps_everything offline_edits_survive_a_reopen_and_push
                event_ids_never_repeat_across_a_reopen a_purge_keeps_unsent_edits
                a_server_retime_survives_a_reopen compacted_events_stay_gone
                a_profile_switch_sets_unsent_events_aside_until_that_profile_is_back
                an_engine_never_pushes_one_profiles_events_as_anothers
            );
        }
    };
    (@tests $backend:expr; $($name:ident)*) => {
        $(#[test] fn $name() { c::$name(&mut $backend); })*
    };
}
