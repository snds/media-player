//! CORE-060: progress saves at least every 10 s while playing, and on pause and stop.

use core_sync::{
    DeviceId, EngineConfig, ItemId, MemoryStore, PlaybackSession, PlayerReport, ProfileId,
    SAVE_EVERY_MS, ServerConfig, ServerLog, SessionState, SyncEngine, UserAction,
};

const T0: u64 = 1_800_000_000_000;
const PROFILE: ProfileId = ProfileId(1);

/// SplitMix64, so a seed gives the same run on any machine.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

fn saved(a: Option<UserAction>) -> Option<u32> {
    match a {
        Some(UserAction::ReportProgress { position_secs }) => Some(position_secs),
        None => None,
        Some(other) => panic!("a session only reports progress, got {other:?}"),
    }
}

/// Random players: ticks at uneven gaps (up to 25 s, so some are late), seeks, pauses,
/// resumes and a stop. Checked from the outside, against what the player reported.
#[test]
fn random_players_never_hold_unsaved_progress_for_ten_seconds_while_playing() {
    let mut rng = Rng(60);
    let mut saves_seen = 0u64;
    for _ in 0..5000 {
        let start = rng.below(7200) as u32;
        let mut now = T0;
        let mut s = PlaybackSession::start(start, now);
        let mut position = start;
        let mut last_saved = start;
        let mut playing = true;
        let mut stopped = false;
        // When the reported position first differed from the saved one, while playing.
        let mut unsaved_since: Option<u64> = None;
        for _ in 0..rng.below(200) {
            now += rng.below(25_000);
            let roll = rng.below(100);
            let report = if roll < 70 {
                position = position.saturating_add(rng.below(30) as u32);
                PlayerReport::Tick {
                    position_secs: position,
                }
            } else if roll < 78 {
                position = rng.below(7200) as u32;
                PlayerReport::Seeked {
                    position_secs: position,
                }
            } else if roll < 88 {
                PlayerReport::Paused {
                    position_secs: position,
                }
            } else if roll < 97 {
                PlayerReport::Playing {
                    position_secs: position,
                }
            } else {
                PlayerReport::Stopped {
                    position_secs: position,
                }
            };
            let got = saved(s.report(report, now));

            if stopped {
                assert_eq!(got, None, "saved after a stop");
                continue;
            }
            if let Some(p) = got {
                saves_seen += 1;
                assert_eq!(p, position, "a save sends what the player last reported");
                assert_ne!(p, last_saved, "the same position was sent twice");
                last_saved = p;
            }
            match report {
                PlayerReport::Paused { .. } => playing = false,
                PlayerReport::Stopped { .. } => stopped = true,
                PlayerReport::Playing { .. } => {
                    if !playing {
                        // Resuming starts a fresh window; paused time doesn't count.
                        unsaved_since = None;
                    }
                    playing = true;
                }
                _ => {}
            }
            if matches!(
                report,
                PlayerReport::Paused { .. } | PlayerReport::Stopped { .. }
            ) {
                assert_eq!(last_saved, position, "pause and stop must save");
            }
            if position == last_saved {
                unsaved_since = None;
            } else if playing {
                let since = *unsaved_since.get_or_insert(now);
                assert!(
                    now - since < SAVE_EVERY_MS,
                    "progress unsaved for {} ms while playing",
                    now - since
                );
            }
            assert_eq!(s.saved_secs(), last_saved);
            if stopped {
                assert_eq!(s.state(), SessionState::Stopped);
            }
        }
    }
    assert!(saves_seen > 40_000, "{saves_seen}");
}

/// The session and the real sync engine together: saves persist across a restart and
/// reach the server on the next sync.
#[test]
fn a_session_saves_through_the_engine_and_survives_a_restart() {
    let film = ItemId::from("film");
    let mut phone = SyncEngine::open(MemoryStore::new(), EngineConfig::new(PROFILE), || {
        DeviceId(1)
    })
    .unwrap();
    let mut session = PlaybackSession::start(0, T0);
    let mut saved_at = Vec::new();
    for sec in 1..=35u32 {
        let now = T0 + u64::from(sec) * 1000;
        if let Some(action) = session.report(PlayerReport::Tick { position_secs: sec }, now) {
            phone.act(&film, action, now).unwrap();
            saved_at.push(sec);
        }
        // What a crash right now would keep: never more than 10 s behind.
        assert!(sec - phone.position(&film) <= 10, "at {sec} s");
    }
    assert_eq!(saved_at, vec![10, 20, 30]);
    let pause = session
        .report(PlayerReport::Paused { position_secs: 35 }, T0 + 35_500)
        .unwrap();
    phone.act(&film, pause, T0 + 35_500).unwrap();

    let store = phone.into_store();
    let mut phone = SyncEngine::open(store, EngineConfig::new(PROFILE), || {
        panic!("the id must survive")
    })
    .unwrap();
    assert_eq!(phone.position(&film), 35);

    let mut server = ServerLog::new(ServerConfig::default());
    let reply = server.push(phone.next_push().unwrap(), T0 + 60_000);
    phone.acknowledge(&reply.acknowledged).unwrap();
    assert_eq!(server.state().position(&film), 35);
}
