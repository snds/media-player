//! The sync endpoints through the real router (SRV-091), using `core_sync`'s device engine, so
//! these are the same rules the apps will run. Includes SRV-091's replay target.

mod common;

use std::time::Instant;

use axum::http::StatusCode;
use common::{App, token};
use core_sync::{
    DeviceId, EngineConfig, ItemId, MemoryStore, ProfileId, Rules, State, SyncEngine, UserAction,
};
use mp_config::Layers;
use serde_json::{Value, json};

const HOUR_MS: u64 = 3_600_000;

fn to_wire(event: &core_sync::Event) -> Value {
    let mut out = json!({
        "device_id": event.id.device.0,
        "seq": event.id.seq,
        "time": {"wall_ms": event.hlc.wall_ms, "counter": event.hlc.counter},
        "profile_sync_id": event.profile.0,
    });
    match &event.payload {
        core_sync::Payload::Item { item, change } => {
            out["item_id"] = json!(item.0);
            match change {
                core_sync::Change::Progress { position_secs } => {
                    out["kind"] = json!("progress");
                    out["position_secs"] = json!(position_secs);
                }
                core_sync::Change::Reset { seen } => {
                    out["kind"] = json!("reset");
                    out["seen"] = seen
                        .iter()
                        .map(|(d, s)| json!({"device_id": d.0, "seq": s}))
                        .collect();
                }
                core_sync::Change::Watched(value) => {
                    out["kind"] = json!("watched");
                    out["is_watched"] = json!(value);
                }
                core_sync::Change::Rating(value) => {
                    out["kind"] = json!("rating");
                    out["rating"] = json!(value);
                }
                core_sync::Change::Track(value) => {
                    out["kind"] = json!("track");
                    out["track"] = json!(value);
                }
                core_sync::Change::ContinueWatchingRemoved => {
                    out["kind"] = json!("continue_watching_removed");
                }
                core_sync::Change::PlayCounted => out["kind"] = json!("play_counted"),
            }
        }
        core_sync::Payload::Playlist { .. } => panic!("not used here"),
    }
    out
}

fn from_wire(value: &Value) -> core_sync::Event {
    let number = |v: &Value| v.as_u64().unwrap();
    let change = match value["kind"].as_str().unwrap() {
        "progress" => core_sync::Change::Progress {
            position_secs: number(&value["position_secs"]) as u32,
        },
        "reset" => core_sync::Change::Reset {
            seen: value["seen"]
                .as_array()
                .unwrap()
                .iter()
                .map(|m| (DeviceId(number(&m["device_id"])), number(&m["seq"])))
                .collect(),
        },
        "watched" => core_sync::Change::Watched(value["is_watched"].as_bool().unwrap()),
        "rating" => core_sync::Change::Rating(number(&value["rating"]) as u8),
        "continue_watching_removed" => core_sync::Change::ContinueWatchingRemoved,
        "play_counted" => core_sync::Change::PlayCounted,
        other => panic!("unexpected {other}"),
    };
    core_sync::Event {
        id: core_sync::EventId {
            device: DeviceId(number(&value["device_id"])),
            seq: number(&value["seq"]),
        },
        hlc: core_sync::Hlc {
            wall_ms: number(&value["time"]["wall_ms"]),
            counter: number(&value["time"]["counter"]) as u32,
        },
        profile: ProfileId(number(&value["profile_sync_id"])),
        payload: core_sync::Payload::Item {
            item: ItemId(value["item_id"].as_str().unwrap().to_string()),
            change,
        },
    }
}

/// A fake device: `core_sync`'s engine, talking over the API, with its own wrong clock.
struct Device<'a> {
    app: &'a App,
    tokens: Value,
    engine: SyncEngine<MemoryStore>,
    skew_ms: i64,
}

impl<'a> Device<'a> {
    fn new(app: &'a App, tokens: Value, skew_ms: i64) -> Self {
        let device = DeviceId(tokens["sync_device_id"].as_u64().unwrap());
        let profile = ProfileId(tokens["profile_sync_id"].as_u64().unwrap());
        let engine =
            SyncEngine::open(MemoryStore::new(), EngineConfig::new(profile), || device).unwrap();
        Self {
            app,
            tokens,
            engine,
            skew_ms,
        }
    }

    fn clock(&self) -> u64 {
        (mp_db::now_ms() + self.skew_ms) as u64
    }

    fn act(&mut self, item: &str, action: UserAction) {
        let now = self.clock();
        self.engine.act(&ItemId::from(item), action, now).unwrap();
    }

    /// Push, then pull everything: the order on reconnect.
    async fn sync(&mut self) -> Vec<(u64, u64, u64)> {
        let batch = self.engine.next_push().unwrap();
        let events: Vec<Value> = batch.iter().map(to_wire).collect();
        let (status, _, reply) = self
            .app
            .send(
                "POST",
                "/api/v1/sync/events",
                Some(json!({"events": events})),
                Some(token(&self.tokens)),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{reply}");
        let acks: Vec<core_sync::Ack> = reply["acknowledged"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| core_sync::Ack {
                id: core_sync::EventId {
                    device: DeviceId(a["device_id"].as_u64().unwrap()),
                    seq: a["seq"].as_u64().unwrap(),
                },
                hlc: core_sync::Hlc {
                    wall_ms: a["time"]["wall_ms"].as_u64().unwrap(),
                    counter: a["time"]["counter"].as_u64().unwrap() as u32,
                },
            })
            .collect();
        self.engine.acknowledge(&acks).unwrap();
        let stored = acks
            .iter()
            .map(|a| (a.id.device.0, a.id.seq, a.hlc.wall_ms))
            .collect();

        loop {
            let cursor = self.engine.cursor().unwrap().0;
            let uri = format!("/api/v1/sync/events?limit=100&cursor={cursor}");
            let (status, _, body) = self
                .app
                .send("GET", &uri, None, Some(token(&self.tokens)))
                .await;
            assert_eq!(status, StatusCode::OK, "{body}");
            let page = core_sync::PullPage {
                events: body["events"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(from_wire)
                    .collect(),
                next_cursor: core_sync::Cursor(
                    body["next_cursor"].as_str().unwrap().parse().unwrap(),
                ),
                server_now_ms: body["server_now_ms"].as_u64().unwrap(),
            };
            let done = page.events.is_empty();
            let now = self.clock();
            self.engine.apply_pull(&page, now).unwrap();
            if done {
                return stored;
            }
        }
    }
}

async fn paired_devices(app: &App) -> (Value, Value) {
    let (phone, profile) = app.user("sam", "member").await;
    let tv = app
        .pair(token(&phone), profile["id"].as_str().unwrap(), false)
        .await;
    (phone, tv)
}

#[tokio::test]
async fn two_devices_with_skewed_clocks_converge_through_the_api() {
    let app = common::claimed(Layers::default()).await;
    let (phone_tokens, tv_tokens) = paired_devices(&app).await;
    assert_eq!(
        phone_tokens["profile_sync_id"],
        tv_tokens["profile_sync_id"]
    );
    assert_ne!(phone_tokens["sync_device_id"], tv_tokens["sync_device_id"]);
    let mut phone = Device::new(&app, phone_tokens, -30 * 60 * 1000);
    let mut tv = Device::new(&app, tv_tokens, 20 * 60 * 1000);

    phone.act("film", UserAction::ReportProgress { position_secs: 600 });
    tv.act("film", UserAction::ReportProgress { position_secs: 400 });
    tv.act("film", UserAction::SetRating(4));
    phone.act("show", UserAction::MarkWatched);
    phone.sync().await;
    tv.sync().await;
    phone.sync().await;
    let film = ItemId::from("film");
    assert_eq!(
        phone.engine.position(&film),
        600,
        "the highest position wins"
    );
    assert_eq!(tv.engine.position(&film), 600);
    assert_eq!(phone.engine.item_view(&film).rating, Some(4));
    assert_eq!(phone.engine.view(), tv.engine.view());

    // Start over clears what its device saw. Progress it hadn't seen survives.
    tv.act("film", UserAction::ReportProgress { position_secs: 700 });
    phone.act("film", UserAction::StartOver);
    phone.sync().await;
    tv.sync().await;
    phone.sync().await;
    assert_eq!(phone.engine.position(&film), 700);
    assert_eq!(phone.engine.view(), tv.engine.view());

    tv.act("film", UserAction::StartOver);
    tv.sync().await;
    phone.sync().await;
    assert_eq!(tv.engine.position(&film), 0);
    assert_eq!(phone.engine.view(), tv.engine.view());
}

#[tokio::test]
async fn an_event_over_an_hour_ahead_is_re_timed_and_the_reply_carries_the_stored_time() {
    let app = common::claimed(Layers::default()).await;
    let (phone_tokens, tv_tokens) = paired_devices(&app).await;
    let year = 365 * 24 * HOUR_MS as i64;
    let mut phone = Device::new(&app, phone_tokens, 0);
    let mut broken_tv = Device::new(&app, tv_tokens, year);

    broken_tv.act("film", UserAction::ReportProgress { position_secs: 100 });
    broken_tv.act("film", UserAction::SetRating(1));
    let before = mp_db::now_ms() as u64;
    let stored = broken_tv.sync().await;
    assert_eq!(stored.len(), 2);
    for (_, _, wall_ms) in &stored {
        assert!(
            *wall_ms >= before && *wall_ms <= before + 60_000,
            "stored at the server's time, not a year on: {wall_ms}"
        );
    }

    // The device takes the stored time, so a later honest write still wins.
    phone.sync().await;
    assert!(phone.engine.hlc().wall_ms < before + HOUR_MS);
    phone.act("film", UserAction::SetRating(5));
    phone.sync().await;
    broken_tv.sync().await;
    let film = ItemId::from("film");
    assert_eq!(phone.engine.item_view(&film).rating, Some(5));
    assert_eq!(broken_tv.engine.item_view(&film).rating, Some(5));
    assert_eq!(phone.engine.view(), broken_tv.engine.view());

    // An event exactly within the limit keeps its time, and a retry reports what's stored.
    let close = before + HOUR_MS - 60_000;
    let bearer = phone.tokens["access_token"].as_str().unwrap().to_string();
    let event = json!({
        "device_id": phone.tokens["sync_device_id"],
        "seq": 1000,
        "time": {"wall_ms": close, "counter": 0},
        "profile_sync_id": phone.tokens["profile_sync_id"],
        "kind": "play_counted",
        "item_id": "film",
    });
    for _ in 0..2 {
        let (status, _, reply) = app
            .send(
                "POST",
                "/api/v1/sync/events",
                Some(json!({"events": [event.clone()]})),
                Some(&bearer),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(reply["acknowledged"][0]["time"]["wall_ms"], close);
    }
}

#[tokio::test]
async fn retries_never_count_twice_and_the_cursor_finds_late_arrivals() {
    let app = common::claimed(Layers::default()).await;
    let (tokens, _) = app.user("sam", "member").await;
    let bearer = token(&tokens);
    let event = |seq: u64, wall_ms: u64| {
        json!({
            "device_id": tokens["sync_device_id"],
            "seq": seq,
            "time": {"wall_ms": wall_ms, "counter": 0},
            "profile_sync_id": tokens["profile_sync_id"],
            "kind": "play_counted",
            "item_id": "film",
        })
    };
    let now = mp_db::now_ms() as u64;
    let push = |events: Vec<Value>| {
        app.send(
            "POST",
            "/api/v1/sync/events",
            Some(json!({"events": events})),
            Some(bearer),
        )
    };
    push(vec![event(0, now), event(1, now)]).await;
    push(vec![event(0, now), event(1, now), event(0, now)]).await;
    let (_, _, first) = app
        .send("GET", "/api/v1/sync/events", None, Some(bearer))
        .await;
    assert_eq!(first["events"].as_array().unwrap().len(), 2);
    let cursor = first["next_cursor"].as_str().unwrap();

    // Offline for a long time: it arrives late, with an old time. A time-based cursor loses this.
    push(vec![event(2, now - 30 * 24 * HOUR_MS)]).await;
    let (_, _, second) = app
        .send(
            "GET",
            &format!("/api/v1/sync/events?cursor={cursor}"),
            None,
            Some(bearer),
        )
        .await;
    assert_eq!(second["events"].as_array().unwrap().len(), 1);
    assert_eq!(second["events"][0]["seq"], 2);
    assert!(second["server_now_ms"].as_u64().unwrap() >= now);

    let (_, _, empty) = app
        .send(
            "GET",
            &format!(
                "/api/v1/sync/events?cursor={}",
                second["next_cursor"].as_str().unwrap()
            ),
            None,
            Some(bearer),
        )
        .await;
    assert_eq!(empty["events"], json!([]));
    assert_eq!(empty["next_cursor"], second["next_cursor"]);
}

#[tokio::test]
async fn compaction_through_the_api_keeps_the_answer() {
    let app = common::claimed(Layers::default()).await;
    let (tokens, _) = app.user("sam", "member").await;
    let profile = tokens["profile_sync_id"].as_i64().unwrap();
    let mut phone = Device::new(&app, tokens, 0);
    for position in [100, 200, 300, 400] {
        phone.act(
            "film",
            UserAction::ReportProgress {
                position_secs: position,
            },
        );
        phone.sync().await;
    }
    phone.act("film", UserAction::StartOver);
    phone.act("film", UserAction::ReportProgress { position_secs: 50 });
    phone.act("film", UserAction::RemoveFromContinueWatching);
    phone.act("film", UserAction::CountPlay);
    phone.sync().await;

    let sync = mp_sync::SyncLog::new(app.db.clone());
    let replay = |rows: Vec<core_sync::Event>| {
        let mut state = State::new(Rules::SHIPPED);
        let mut rows = rows;
        rows.sort_by_key(|e| e.id);
        for event in &rows {
            state.apply(event);
        }
        state.view()
    };
    let read = |db: mp_db::Db| async move {
        db.sync_log_page(profile, 0, 1000)
            .await
            .unwrap()
            .iter()
            .map(|r| serde_json::from_str::<core_sync::Event>(&r.event_json).unwrap())
            .collect::<Vec<_>>()
    };
    let before = read(app.db.clone()).await;
    // Everything arrived just now, so a cutoff in the future puts it all in reach.
    let removed = sync
        .compact_profile(profile, mp_db::now_ms() + 60_000)
        .await
        .unwrap();
    assert!(removed > 0, "old progress went");
    let after = read(app.db.clone()).await;
    assert_eq!(after.len(), before.len() - removed as usize);
    assert_eq!(replay(after), replay(before));

    // A device starting from nothing after compaction reaches the same answer.
    let fresh_tokens = app.sign_in("sam").await;
    let mut fresh = Device::new(&app, fresh_tokens, 0);
    fresh.sync().await;
    assert_eq!(fresh.engine.view(), phone.engine.view());

    // The admin route queues a job, and joins one already queued.
    let uri = "/api/v1/admin/sync/compaction";
    let (status, _, job) = app.call("POST", uri, None, true).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(job["kind"], mp_sync::COMPACT_JOB_KIND);
    let (_, _, again) = app.call("POST", uri, None, true).await;
    assert_eq!(again["id"], job["id"]);
}

/// SRV-091's target, in this test's terms: no real network or real device, and a debug build.
#[tokio::test]
async fn an_offline_client_replays_500_events_in_under_2_seconds() {
    let app = common::claimed(Layers::default()).await;
    let (tokens, _) = app.user("sam", "member").await;
    let mut phone = Device::new(&app, tokens.clone(), 0);
    for i in 0..500u32 {
        // Falling positions leave nothing for the device's queue to compact, so 500 really go.
        phone.act(
            &format!("item{}", i % 25),
            UserAction::ReportProgress {
                position_secs: 100_000 - i,
            },
        );
    }
    let started = Instant::now();
    phone.sync().await;
    let elapsed = started.elapsed();
    let stored: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sync_log")
        .fetch_one(app.db.pool())
        .await
        .unwrap();
    assert_eq!(stored, 500);
    assert!(elapsed.as_secs_f64() < 2.0, "took {elapsed:?}");
    eprintln!("replayed 500 events through the router in {elapsed:?}");
}
