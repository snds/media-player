//! A device and a server, end to end, through the public API.

use core_sync::{
    Ack, ChangeKind, ClockState, Cursor, DeviceId, EngineConfig, Event, EventId, Hlc, ItemId,
    MemoryStore, PlaylistId, PlaylistOp, ProfileId, ServerConfig, ServerLog, StoreError,
    SyncEngine, SyncStore, Target, UserAction,
};

const T0: u64 = 1_800_000_000_000;
const HOUR: u64 = 3_600_000;
const DAY: u64 = 24 * HOUR;
const YEAR: u64 = 365 * DAY;
const PROFILE: ProfileId = ProfileId(1);

fn film() -> ItemId {
    ItemId::from("film")
}

fn device(id: u64) -> SyncEngine<MemoryStore> {
    SyncEngine::open(MemoryStore::new(), EngineConfig::new(PROFILE), || {
        DeviceId(id)
    })
    .unwrap()
}

fn progress(position_secs: u32) -> UserAction {
    UserAction::ReportProgress { position_secs }
}

/// Push, then pull everything: the order on reconnect.
fn sync<S: SyncStore>(d: &mut SyncEngine<S>, server: &mut ServerLog, now: u64, physical: u64) {
    let batch = d.next_push().unwrap();
    let reply = server.push(batch, now);
    d.acknowledge(&reply.acknowledged).unwrap();
    loop {
        let page = server.pull(d.cursor().unwrap(), 100, now);
        let done = page.events.is_empty();
        d.apply_pull(&page, physical).unwrap();
        if done {
            break;
        }
    }
}

// CORE-033: offline progress edits persist and push on reconnect.
#[test]
fn offline_edits_survive_a_restart_and_push_on_reconnect() {
    let mut phone = device(1);
    phone.act(&film(), progress(100), T0).unwrap();
    phone.act(&film(), progress(200), T0 + 10_000).unwrap();
    let store = phone.into_store();

    let mut phone = SyncEngine::open(store, EngineConfig::new(PROFILE), || {
        panic!("id must survive")
    })
    .unwrap();
    assert_eq!(phone.position(&film()), 200);
    assert_eq!(phone.device(), DeviceId(1));

    let mut server = ServerLog::new(ServerConfig::default());
    sync(&mut phone, &mut server, T0 + DAY, T0 + DAY);
    assert_eq!(server.state().position(&film()), 200);
    assert_eq!(phone.queue_status().unwrap().len, 0);

    let mut tv = device(2);
    sync(&mut tv, &mut server, T0 + DAY, T0 + DAY);
    assert_eq!(tv.position(&film()), 200);
}

// CORE-120: retried pushes never double-apply.
#[test]
fn a_retried_push_counts_a_play_once() {
    let mut phone = device(1);
    phone.act(&film(), UserAction::CountPlay, T0).unwrap();
    let mut server = ServerLog::new(ServerConfig::default());
    let batch = phone.next_push().unwrap();
    server.push(batch.clone(), T0);
    // The reply was lost, so the device sends the same events again.
    server.push(phone.next_push().unwrap(), T0 + 1);
    server.push(batch, T0 + 2);
    assert_eq!(server.state().item_view(&film()).plays, 1);
    assert_eq!(server.entries().len(), 1);

    let mut tv = device(2);
    let page = server.pull(Cursor::default(), 10, T0);
    tv.apply_pull(&page, T0).unwrap();
    tv.apply_events(&page.events, T0, T0).unwrap();
    assert_eq!(
        tv.item_view(&film()).plays,
        1,
        "repeated pull page must not recount"
    );
}

// CORE-120, with its acceptance corrected: redundant updates push as one.
#[test]
fn ten_rising_reports_push_as_one_and_a_rewind_keeps_both_points() {
    let mut phone = device(1);
    for i in 1..=10u32 {
        phone
            .act(&film(), progress(i * 10), T0 + u64::from(i))
            .unwrap();
    }
    assert_eq!(phone.next_push().unwrap().len(), 1);
    phone.act(&film(), progress(30), T0 + 20).unwrap();
    assert_eq!(phone.next_push().unwrap().len(), 2);
    // Nothing the device shows changes because of compaction.
    assert_eq!(phone.position(&film()), 100);
}

// CORE-120: warning at 80% of the cap.
#[test]
fn the_queue_warns_at_80_percent_after_compaction() {
    let config = EngineConfig {
        queue_cap: 10,
        ..EngineConfig::new(PROFILE)
    };
    let mut phone = SyncEngine::open(MemoryStore::new(), config, || DeviceId(1)).unwrap();
    for i in 0..7 {
        phone.act(&film(), UserAction::CountPlay, T0 + i).unwrap();
    }
    assert!(!phone.queue_status().unwrap().warn);
    phone.act(&film(), UserAction::CountPlay, T0 + 8).unwrap();
    let status = phone.queue_status().unwrap();
    assert_eq!(status.len, 8);
    assert!(status.warn);
    // Progress compacts away near the cap, so plain playback never trips the warning.
    let config = EngineConfig {
        queue_cap: 10,
        ..EngineConfig::new(PROFILE)
    };
    let mut tv = SyncEngine::open(MemoryStore::new(), config, || DeviceId(2)).unwrap();
    for i in 0..100u32 {
        tv.act(&film(), progress(i), T0 + u64::from(i)).unwrap();
    }
    assert!(!tv.queue_status().unwrap().warn);
}

// CORE-150: the table of user actions.
#[test]
fn start_over_and_play_again_clear_position_and_leave_watched_alone() {
    for action in [UserAction::StartOver, UserAction::PlayAgain] {
        let mut phone = device(1);
        phone.act(&film(), progress(7000), T0).unwrap();
        phone.act(&film(), UserAction::MarkWatched, T0 + 1).unwrap();
        let written = phone.act(&film(), action, T0 + 2).unwrap();
        assert_eq!(written.len(), 1);
        assert_eq!(written[0].change().unwrap().kind(), ChangeKind::Reset);
        assert_eq!(phone.position(&film()), 0);
        assert_eq!(phone.item_view(&film()).watched, Some(true));
    }
}

#[test]
fn mark_unwatched_clears_position_and_sets_watched_false() {
    let mut phone = device(1);
    phone.act(&film(), progress(7000), T0).unwrap();
    phone.act(&film(), UserAction::MarkWatched, T0 + 1).unwrap();
    let written = phone
        .act(&film(), UserAction::MarkUnwatched, T0 + 2)
        .unwrap();
    let kinds: Vec<ChangeKind> = written.iter().map(|e| e.change().unwrap().kind()).collect();
    assert_eq!(kinds, vec![ChangeKind::Reset, ChangeKind::Watched]);
    assert_eq!(phone.position(&film()), 0);
    assert_eq!(phone.item_view(&film()).watched, Some(false));
}

#[test]
fn an_ordinary_rewind_sends_no_reset_and_never_lowers_the_synced_position() {
    let mut phone = device(1);
    let mut server = ServerLog::new(ServerConfig::default());
    phone.act(&film(), progress(3000), T0).unwrap();
    let written = phone.act(&film(), progress(1200), T0 + 1).unwrap();
    assert_eq!(written[0].change().unwrap().kind(), ChangeKind::Progress);
    sync(&mut phone, &mut server, T0 + 2, T0 + 2);
    assert_eq!(server.state().position(&film()), 3000);
}

// DR-52: unseen progress from another device survives Start over.
#[test]
fn start_over_keeps_progress_it_had_not_seen() {
    let mut phone = device(1);
    let mut tv = device(2);
    let mut server = ServerLog::new(ServerConfig::default());
    phone.act(&film(), progress(5000), T0).unwrap();
    tv.act(&film(), progress(3000), T0 + 60_000).unwrap(); // Offline. Phone cannot see this.
    phone
        .act(&film(), UserAction::StartOver, T0 + 120_000)
        .unwrap();
    sync(&mut phone, &mut server, T0 + 200_000, T0 + 200_000);
    sync(&mut tv, &mut server, T0 + 200_000, T0 + 200_000);
    sync(&mut phone, &mut server, T0 + 200_000, T0 + 200_000);
    assert_eq!(phone.position(&film()), 3000);
    assert_eq!(tv.position(&film()), 3000);
}

#[test]
fn start_over_after_syncing_clears_every_device() {
    let mut phone = device(1);
    let mut tv = device(2);
    let mut server = ServerLog::new(ServerConfig::default());
    tv.act(&film(), progress(3000), T0).unwrap();
    sync(&mut tv, &mut server, T0, T0);
    sync(&mut phone, &mut server, T0, T0);
    phone.act(&film(), UserAction::StartOver, T0 + 1).unwrap();
    sync(&mut phone, &mut server, T0 + 2, T0 + 2);
    sync(&mut tv, &mut server, T0 + 2, T0 + 2);
    assert_eq!(tv.position(&film()), 0);
    assert_eq!(server.state().position(&film()), 0);
}

// CORE-151: a device a year ahead cannot move healthy clocks.
#[test]
fn a_year_ahead_device_cannot_move_a_healthy_clock() {
    let mut bad = device(1);
    let mut good = device(2);
    let mut server = ServerLog::new(ServerConfig::default());
    bad.act(&film(), UserAction::SetRating(1), T0 + YEAR)
        .unwrap();
    sync(&mut bad, &mut server, T0, T0 + YEAR);
    sync(&mut good, &mut server, T0, T0);
    assert!(good.hlc().wall_ms <= T0 + HOUR, "server re-timing stops it");

    // And with no server re-timing at all, the client's own check still stops it.
    let mut server = ServerLog::new(ServerConfig {
        retime_limit_ms: None,
        ..ServerConfig::default()
    });
    let mut bad = device(1);
    let mut good = device(2);
    bad.act(&film(), UserAction::SetRating(1), T0 + YEAR)
        .unwrap();
    sync(&mut bad, &mut server, T0, T0 + YEAR);
    sync(&mut good, &mut server, T0, T0);
    assert!(good.hlc().wall_ms <= T0 + HOUR, "client check stops it");
    assert_eq!(
        good.item_view(&film()).rating,
        Some(1),
        "the event still counts"
    );
}

// CORE-151: the recovery path.
#[test]
fn a_device_whose_clock_is_fixed_recovers_on_its_next_sync() {
    let mut d = device(1);
    let mut server = ServerLog::new(ServerConfig::default());
    d.act(&film(), UserAction::SetRating(1), T0 + YEAR).unwrap();
    assert!(d.hlc().wall_ms >= T0 + YEAR);

    let reply = server.push(d.next_push().unwrap(), T0);
    assert!(
        reply.acknowledged[0].hlc.wall_ms <= T0 + HOUR,
        "server replaced the bad time"
    );
    d.acknowledge(&reply.acknowledged).unwrap();
    let page = server.pull(Cursor::default(), 10, T0);
    let outcome = d.apply_pull(&page, T0).unwrap();
    assert!(outcome.clock_recovered);
    assert!(d.hlc().wall_ms <= T0 + HOUR);

    // Its next write is an ordinary one. It beats the old write, in the right order.
    d.act(&film(), UserAction::SetRating(5), T0 + 1).unwrap();
    sync(&mut d, &mut server, T0 + 2, T0 + 2);
    assert_eq!(server.state().item_view(&film()).rating, Some(5));
    assert_eq!(d.item_view(&film()).rating, Some(5));
}

// The device must take the server's time from the reply, because server compaction can
// drop the event before the device could ever pull it. Found by simulator row p7.
#[test]
fn a_device_adopts_the_servers_time_from_the_reply_alone() {
    let mut d = device(1);
    let mut server = ServerLog::new(ServerConfig::default());
    d.act(&film(), progress(100), T0 + YEAR).unwrap();
    let reply = server.push(d.next_push().unwrap(), T0);
    d.acknowledge(&reply.acknowledged).unwrap();
    let Ack { hlc, .. } = reply.acknowledged[0];
    assert_eq!(d.item_view(&film()).last_progress.unwrap().hlc, hlc);
}

// CORE-152: the clock and the queue survive a purge.
#[test]
fn a_purge_keeps_the_clock_and_the_queue() {
    let mut d = device(1);
    let mut server = ServerLog::new(ServerConfig::default());
    let first = d.act(&film(), progress(100), T0).unwrap();
    sync(&mut d, &mut server, T0, T0);
    let queued = d.act(&film(), progress(200), T0 + 1).unwrap();
    let before = d.hlc();

    let mut store = d.into_store();
    store.purge_cache();
    let mut d = SyncEngine::open(store, EngineConfig::new(PROFILE), || {
        panic!("id must survive")
    })
    .unwrap();
    assert_eq!(d.device(), DeviceId(1));
    assert_eq!(d.hlc(), before);
    assert_eq!(d.position(&film()), 200, "queued events show at once");
    assert_eq!(d.queue_status().unwrap().len, 1);
    assert_eq!(d.cursor().unwrap(), Cursor::default());

    // Clock order holds: the next write sorts after everything from before the purge,
    // even though the physical clock has gone back. Ids do not repeat either.
    let next = d.act(&film(), progress(300), T0 - DAY).unwrap();
    assert!(next[0].order() > queued[0].order());
    assert!(next[0].order() > first[0].order());
    assert_eq!(next[0].id.seq, queued[0].id.seq + 1);

    sync(&mut d, &mut server, T0 + 2, T0 + 2);
    assert_eq!(server.state().position(&film()), 300);
}

// The worst case. If clock state is lost anyway, the device takes a new id.
#[test]
fn losing_clock_state_means_a_new_device_id_and_a_later_clock() {
    let mut d = device(1);
    let queued = d.act(&film(), progress(100), T0).unwrap();
    let mut store = d.into_store();
    store.forget_clock();
    let mut d = SyncEngine::open(store, EngineConfig::new(PROFILE), || DeviceId(77)).unwrap();
    assert_eq!(d.device(), DeviceId(77));
    assert_eq!(
        d.queue_status().unwrap().len,
        1,
        "old events keep their old ids"
    );
    let next = d.act(&film(), progress(200), T0 - DAY).unwrap();
    assert_eq!(
        next[0].id,
        EventId {
            device: DeviceId(77),
            seq: 0
        }
    );
    assert!(
        next[0].order() > queued[0].order(),
        "sorts after what it still holds"
    );
}

#[test]
fn events_for_another_profile_are_dropped() {
    let mut other = SyncEngine::open(MemoryStore::new(), EngineConfig::new(ProfileId(2)), || {
        DeviceId(9)
    })
    .unwrap();
    let foreign = other.act(&film(), progress(100), T0).unwrap();
    let mut d = device(1);
    let outcome = d.apply_events(&foreign, T0, T0).unwrap();
    assert_eq!(outcome.wrong_profile, 1);
    assert_eq!(d.position(&film()), 0);
}

#[test]
fn playlist_edits_sync() {
    let p = PlaylistId::from("road trip");
    let mut phone = device(1);
    let mut tv = device(2);
    let mut server = ServerLog::new(ServerConfig::default());
    phone
        .edit_playlist(
            &p,
            PlaylistOp::Add {
                item: "a".into(),
                after: None,
            },
            T0,
        )
        .unwrap();
    phone
        .edit_playlist(
            &p,
            PlaylistOp::Add {
                item: "b".into(),
                after: Some("a".into()),
            },
            T0 + 1,
        )
        .unwrap();
    sync(&mut phone, &mut server, T0 + 2, T0 + 2);
    sync(&mut tv, &mut server, T0 + 2, T0 + 2);
    let expected: Vec<ItemId> = vec!["a".into(), "b".into()];
    assert_eq!(tv.view().playlists[&p], expected);
}

/// Sync rules section 19: a device that loses its clock state starts after every event it
/// still holds, the ones set aside for other profiles too.
#[test]
fn a_lost_clock_starts_after_events_set_aside_for_other_profiles() {
    let mut d = device(1);
    d.act(&film(), progress(100), T0 + YEAR).unwrap();
    d.switch_profile(ProfileId(2)).unwrap();
    assert_eq!(d.set_aside().unwrap().len(), 1);
    let mut store = d.into_store();
    store.forget_clock();
    let d = SyncEngine::open(store, EngineConfig::new(ProfileId(2)), || DeviceId(2)).unwrap();
    assert!(d.hlc().wall_ms >= T0 + YEAR, "{:?}", d.hlc());
}

/// A switch that the store can't make changes nothing: the engine stays on its profile.
#[test]
fn a_failed_profile_switch_changes_nothing() {
    let store = Flaky {
        inner: MemoryStore::new(),
        fail_commit: false,
    };
    let mut d = SyncEngine::open(store, EngineConfig::new(PROFILE), || DeviceId(1)).unwrap();
    d.act(&film(), progress(100), T0).unwrap();
    let mut store = d.into_store();
    store.fail_commit = true;
    let mut d = SyncEngine::open(store, EngineConfig::new(PROFILE), || DeviceId(1)).unwrap();
    assert!(d.switch_profile(ProfileId(2)).is_err());
    assert_eq!(d.profile(), PROFILE);
    assert_eq!(d.position(&film()), 100);
    assert_eq!(d.next_push().unwrap().len(), 1);
}

/// A store that can be told to fail, to prove nothing is half-done.
struct Flaky {
    inner: MemoryStore,
    fail_commit: bool,
}

impl SyncStore for Flaky {
    fn load_clock(&self) -> Result<Option<ClockState>, StoreError> {
        self.inner.load_clock()
    }
    fn save_clock(&mut self, clock: &ClockState) -> Result<(), StoreError> {
        self.inner.save_clock(clock)
    }
    fn commit_local(&mut self, events: &[Event], clock: &ClockState) -> Result<(), StoreError> {
        if self.fail_commit {
            return Err(StoreError {
                detail: "disk full".to_owned(),
            });
        }
        self.inner.commit_local(events, clock)
    }
    fn queue(&self) -> Result<Vec<Event>, StoreError> {
        self.inner.queue()
    }
    fn queue_len(&self) -> Result<usize, StoreError> {
        self.inner.queue_len()
    }
    fn remove_from_queue(&mut self, ids: &[EventId]) -> Result<(), StoreError> {
        self.inner.remove_from_queue(ids)
    }
    fn forget_queued(&mut self, ids: &[EventId]) -> Result<(), StoreError> {
        self.inner.forget_queued(ids)
    }
    fn load_cursor(&self) -> Result<Cursor, StoreError> {
        self.inner.load_cursor()
    }
    fn save_cursor(&mut self, cursor: Cursor) -> Result<(), StoreError> {
        self.inner.save_cursor(cursor)
    }
    fn event_hlc(&self, id: EventId) -> Result<Option<Hlc>, StoreError> {
        self.inner.event_hlc(id)
    }
    fn put_event(&mut self, event: &Event) -> Result<(), StoreError> {
        self.inner.put_event(event)
    }
    fn all_events(&self) -> Result<Vec<Event>, StoreError> {
        self.inner.all_events()
    }
    fn events_for(&self, target: &Target) -> Result<Vec<Event>, StoreError> {
        self.inner.events_for(target)
    }
    fn switch_profile(&mut self, to: ProfileId) -> Result<(), StoreError> {
        if self.fail_commit {
            return Err(StoreError {
                detail: "disk full".to_owned(),
            });
        }
        self.inner.switch_profile(to)
    }
    fn set_aside(&self) -> Result<Vec<Event>, StoreError> {
        self.inner.set_aside()
    }
}

#[test]
fn a_failed_save_changes_nothing_and_uses_up_no_id() {
    let store = Flaky {
        inner: MemoryStore::new(),
        fail_commit: true,
    };
    let mut d = SyncEngine::open(store, EngineConfig::new(PROFILE), || DeviceId(1)).unwrap();
    let before = d.hlc();
    assert!(d.act(&film(), progress(100), T0).is_err());
    assert_eq!(d.position(&film()), 0);
    assert_eq!(d.hlc(), before);
    assert_eq!(d.queue_status().unwrap().len, 0);
    let mut store = d.into_store();
    store.fail_commit = false;
    let mut d = SyncEngine::open(store, EngineConfig::new(PROFILE), || {
        panic!("id must survive")
    })
    .unwrap();
    let written = d.act(&film(), progress(100), T0).unwrap();
    assert_eq!(written[0].id.seq, 0);
}
