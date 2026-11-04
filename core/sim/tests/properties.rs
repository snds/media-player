//! Property tests on small random inputs, field by field (CORE-034).

use core_sim::oracle::replay;
use core_sim::rng::Rng;
use core_sim::scenario::SPIKE_PLAN;
use core_sync::rules::Rules;
use core_sync::{
    Change, ChangeKind, Clock, DeviceId, Event, EventId, Hlc, ItemId, MemoryStore, Payload,
    PlaylistId, PlaylistOp, ProfileId, Replica,
};

const PROFILE: ProfileId = ProfileId(1);
const TRIES: usize = 2000;

#[test]
fn hlc_stays_ordered_under_random_clocks() {
    let mut rng = Rng::new(42);
    for _ in 0..TRIES {
        let mut c = Clock::default();
        let mut prev = Hlc::default();
        for _ in 0..200 {
            let pt = rng.below(1_000);
            let got = if rng.chance(50) {
                c.now(pt)
            } else {
                let m = Hlc {
                    wall_ms: rng.below(1_000),
                    counter: rng.below(20) as u32,
                };
                let got = c.observe(m, pt);
                assert!(got > m, "must sort after what it received");
                got
            };
            assert!(got > prev, "must always increase");
            assert!(got.wall_ms >= pt, "must not fall behind the physical clock");
            prev = got;
        }
    }
}

fn random_hlc(rng: &mut Rng) -> Hlc {
    Hlc {
        wall_ms: rng.below(6),
        counter: rng.below(3) as u32,
    }
}

fn random_seen(rng: &mut Rng, n: u64) -> Vec<(DeviceId, u64)> {
    let mut seen = Vec::new();
    for d in 0..3u64 {
        if rng.chance(50) {
            seen.push((DeviceId(d), rng.below(n)));
        }
    }
    seen
}

/// `n` events on two items. Device and sequence pairs are unique, as real ids are.
fn random_events(rng: &mut Rng, gen_change: &mut dyn FnMut(&mut Rng, u64) -> Change) -> Vec<Event> {
    let n = rng.range(1, 40);
    (0..n)
        .map(|seq| {
            let item = ItemId(format!("i{}", rng.below(2)));
            let change = gen_change(rng, n);
            Event {
                id: EventId {
                    device: DeviceId(rng.below(3)),
                    seq,
                },
                hlc: random_hlc(rng),
                profile: PROFILE,
                payload: Payload::Item { item, change },
            }
        })
        .collect()
}

/// Same events, any order, any repeats: same answer, and the naive replay agrees.
fn assert_order_and_repeats_do_not_matter(rules: Rules, rng: &mut Rng, events: &[Event]) {
    let mut a = Replica::new(MemoryStore::new(), rules);
    for e in events {
        a.insert(e).unwrap();
    }
    let mut shuffled = events.to_vec();
    shuffled.extend(events.iter().filter(|_| rng.chance(30)).cloned());
    rng.shuffle(&mut shuffled);
    let mut b = Replica::new(MemoryStore::new(), rules);
    for e in &shuffled {
        b.insert(e).unwrap();
    }
    assert_eq!(a.state().view(), b.state().view());
    assert_eq!(replay(events, rules), a.state().view());
}

fn check_field(seed: u64, gen_change: &mut dyn FnMut(&mut Rng, u64) -> Change) {
    let mut rng = Rng::new(seed);
    for rules in [Rules::SHIPPED, SPIKE_PLAN] {
        for _ in 0..TRIES {
            let events = random_events(&mut rng, gen_change);
            assert_order_and_repeats_do_not_matter(rules, &mut rng, &events);
        }
    }
}

#[test]
fn progress_converges() {
    check_field(1, &mut |rng, _| Change::Progress {
        position_secs: rng.below(100) as u32,
    });
}

#[test]
fn progress_and_resets_converge() {
    check_field(2, &mut |rng, n| {
        if rng.chance(25) {
            Change::Reset {
                seen: random_seen(rng, n),
            }
        } else {
            Change::Progress {
                position_secs: rng.below(100) as u32,
            }
        }
    });
}

#[test]
fn watched_converges() {
    check_field(3, &mut |rng, _| Change::Watched(rng.chance(50)));
}

#[test]
fn rating_converges() {
    check_field(4, &mut |rng, _| Change::Rating(rng.below(5) as u8));
}

#[test]
fn track_choice_converges() {
    check_field(5, &mut |rng, _| Change::Track(rng.below(8) as u32));
}

#[test]
fn continue_watching_removal_converges() {
    check_field(6, &mut |rng, _| {
        if rng.chance(40) {
            Change::ContinueWatchingRemoved
        } else {
            Change::Progress {
                position_secs: rng.below(100) as u32,
            }
        }
    });
}

#[test]
fn play_count_converges_and_counts_each_event_once() {
    check_field(7, &mut |_, _| Change::PlayCounted);
}

#[test]
fn every_field_at_once_converges() {
    check_field(8, &mut |rng, n| match rng.below(7) {
        0 => Change::Reset {
            seen: random_seen(rng, n),
        },
        1 => Change::Watched(rng.chance(50)),
        2 => Change::ContinueWatchingRemoved,
        3 => Change::Rating(rng.below(5) as u8),
        4 => Change::Track(rng.below(4) as u32),
        5 => Change::PlayCounted,
        _ => Change::Progress {
            position_secs: rng.below(100) as u32,
        },
    });
}

#[test]
fn playlists_converge() {
    let mut rng = Rng::new(9);
    let p = PlaylistId::from("p");
    let name = |n: u64| ItemId(format!("song{n}"));
    for rules in [Rules::SHIPPED, SPIKE_PLAN] {
        for _ in 0..TRIES {
            let n = rng.range(1, 40);
            let events: Vec<Event> = (0..n)
                .map(|seq| {
                    let a = name(rng.below(4));
                    let after = rng.chance(50).then(|| name(rng.below(4)));
                    let op = match rng.below(3) {
                        0 => PlaylistOp::Add { item: a, after },
                        1 => PlaylistOp::Remove { item: a },
                        _ => PlaylistOp::Move { item: a, after },
                    };
                    Event {
                        id: EventId {
                            device: DeviceId(rng.below(3)),
                            seq,
                        },
                        hlc: random_hlc(&mut rng),
                        profile: PROFILE,
                        payload: Payload::Playlist {
                            playlist: p.clone(),
                            op,
                        },
                    }
                })
                .collect();
            assert_order_and_repeats_do_not_matter(rules, &mut rng, &events);
        }
    }
}

// The whole point of DR-52: a reset can only clear what it names, whatever the clocks say.
#[test]
fn a_reset_never_clears_progress_above_what_it_names() {
    let mut rng = Rng::new(10);
    for _ in 0..TRIES {
        let events = random_events(&mut rng, &mut |rng, n| {
            if rng.chance(25) {
                Change::Reset {
                    seen: random_seen(rng, n),
                }
            } else {
                Change::Progress {
                    position_secs: rng.below(100) as u32,
                }
            }
        });
        let mut r = Replica::new(MemoryStore::new(), Rules::SHIPPED);
        for e in &events {
            r.insert(e).unwrap();
        }
        for i in ["i0", "i1"] {
            let item = ItemId::from(i);
            let of_item =
                |e: &&Event| matches!(&e.payload, Payload::Item { item: x, .. } if *x == item);
            let named = |e: &Event| {
                events.iter().filter(of_item).any(|r| {
                    matches!(r.change(), Some(Change::Reset { seen }) if seen.iter().any(|(d, s)| *d == e.id.device && e.id.seq <= *s))
                })
            };
            let floor = events
                .iter()
                .filter(of_item)
                .filter(|e| {
                    e.change().is_some_and(|c| c.kind() == ChangeKind::Progress) && !named(e)
                })
                .filter_map(|e| match e.change() {
                    Some(Change::Progress { position_secs }) => Some(*position_secs),
                    _ => None,
                })
                .max()
                .unwrap_or(0);
            assert_eq!(r.state().position(&item), floor);
        }
    }
}
