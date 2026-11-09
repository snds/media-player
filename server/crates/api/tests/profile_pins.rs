//! SRV-037: profile PINs, switching a device's profile, and child time windows read in the server's
//! time zone. What a closed window does to content and running sessions is in `ceilings.rs` and
//! `policy_walk.rs`.

mod common;

use axum::http::StatusCode;
use common::{App, assert_problem, token};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use mp_config::Layers;
use serde_json::{Value, json};

/// A member, Sam, with a child's profile, Mia, and Mia's TV, which Sam paired.
struct Home {
    app: App,
    /// Sam's phone, signed in with the password.
    sam: Value,
    sam_profile: String,
    mia_profile: String,
    /// The TV, on Mia's profile.
    tv: Value,
}

async fn home() -> Home {
    let app = common::claimed(Layers::default()).await;
    let (sam, profile) = app.user("sam", "member").await;
    let sam_profile = profile["id"].as_str().unwrap().to_owned();
    let (status, _, mia) = app
        .send(
            "POST",
            &format!(
                "/api/v1/users/{}/profiles",
                profile["user_id"].as_str().unwrap()
            ),
            Some(json!({"name": "Mia", "is_child": true, "rating_ceiling_age": 7})),
            Some(token(&sam)),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{mia}");
    assert_eq!(mia["has_pin"], false);
    assert!(mia.get("time_windows").is_none(), "no limit: {mia}");
    let mia_profile = mia["id"].as_str().unwrap().to_owned();
    let tv = app.pair(token(&sam), &mia_profile, false).await;
    Home {
        app,
        sam,
        sam_profile,
        mia_profile,
        tv,
    }
}

impl Home {
    async fn set_pin(&self, profile: &str, pin: Value) -> (StatusCode, Value) {
        let (status, _, body) = self
            .app
            .send(
                "PUT",
                &format!("/api/v1/profiles/{profile}/pin"),
                Some(json!({"pin": pin})),
                Some(token(&self.sam)),
            )
            .await;
        (status, body)
    }

    async fn switch(
        &self,
        device: &Value,
        profile: &str,
        pin: Option<&str>,
    ) -> (StatusCode, Value) {
        let (status, headers, body) = self
            .app
            .send(
                "PUT",
                "/api/v1/auth/session/profile",
                Some(json!({"profile_id": profile, "pin": pin})),
                Some(token(device)),
            )
            .await;
        if status != StatusCode::OK {
            assert_eq!(headers["content-type"], "application/problem+json");
        }
        (status, body)
    }

    /// Which profile the device is on, as the server sees it now.
    async fn on(&self, device: &Value) -> String {
        let (status, _, session) = self
            .app
            .send("GET", "/api/v1/auth/session", None, Some(token(device)))
            .await;
        assert_eq!(status, StatusCode::OK, "{session}");
        session["profile"]["id"].as_str().unwrap().to_owned()
    }
}

#[tokio::test]
async fn a_pin_is_needed_to_leave_a_childs_profile_and_is_kept_only_as_a_hash() {
    let h = home().await;

    // No PIN on Mia's profile yet: it can't be left from the TV at all.
    let (status, body) = h.switch(&h.tv, &h.sam_profile, None).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["code"], "AUTH.FORBIDDEN");
    assert_eq!(h.on(&h.tv).await, h.mia_profile);

    let (status, mia) = h.set_pin(&h.mia_profile, json!("4071")).await;
    assert_eq!(status, StatusCode::OK, "{mia}");
    assert_eq!(mia["has_pin"], true);
    assert!(!mia.to_string().contains("4071"), "{mia}");
    let stored: String = sqlx::query_scalar("SELECT pin_hash FROM profiles WHERE id = $1")
        .bind(&h.mia_profile)
        .fetch_one(h.app.db.pool())
        .await
        .unwrap();
    assert!(stored.starts_with("$argon2id$"), "{stored}");
    assert!(!stored.contains("4071"));

    // Without it, or with a wrong one, the TV stays on Mia.
    for pin in [None, Some("0000"), Some("40710")] {
        let (status, body) = h.switch(&h.tv, &h.sam_profile, pin).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{pin:?}: {body}");
        assert_eq!(body["code"], "AUTH.BAD_CREDENTIALS", "{pin:?}");
        assert_eq!(h.on(&h.tv).await, h.mia_profile, "{pin:?}");
    }
    // A profile of another account, or none, isn't there.
    let (_, other) = h.app.create_user("alex", "member").await;
    let (status, _) = h
        .switch(&h.tv, other["id"].as_str().unwrap(), Some("4071"))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // With it, the TV is on Sam's profile from the very next request, with the same token.
    let (status, session) = h.switch(&h.tv, &h.sam_profile, Some("4071")).await;
    assert_eq!(status, StatusCode::OK, "{session}");
    assert_eq!(session["profile"]["id"], h.sam_profile.as_str());
    assert_eq!(session["effective_role"], "member");
    assert_eq!(h.on(&h.tv).await, h.sam_profile);
    // Going back into a child's profile needs nothing.
    let (status, session) = h.switch(&h.tv, &h.mia_profile, None).await;
    assert_eq!(status, StatusCode::OK, "{session}");
    assert_eq!(session["effective_role"], "child");

    // Taking the PIN away means the profile can't be left again.
    let (status, mia) = h.set_pin(&h.mia_profile, Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(mia["has_pin"], false);
    let (status, _) = h.switch(&h.tv, &h.sam_profile, Some("4071")).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_pin_on_a_grown_ups_profile_guards_switching_into_it_and_a_switch_forgets_the_password_check()
 {
    let h = home().await;
    // A second grown-up profile on Sam's account, and Sam's phone moves to it.
    let sam_user = h.app.principal(&h.sam).await.user_id;
    let (status, _, spare) = h
        .app
        .send(
            "POST",
            &format!("/api/v1/users/{sam_user}/profiles"),
            Some(json!({"name": "Spare"})),
            Some(token(&h.sam)),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{spare}");
    let spare = spare["id"].as_str().unwrap().to_owned();
    let (status, _) = h.set_pin(&h.sam_profile, json!("123456")).await;
    assert_eq!(status, StatusCode::OK);

    // Signing in with the password gave the phone a fresh check, which a switch forgets.
    assert!(h.app.principal(&h.sam).await.fresh_auth_at_ms.is_some());
    let (status, body) = h.switch(&h.sam, &spare, None).await;
    assert_eq!(status, StatusCode::OK, "Spare has no PIN: {body}");
    assert!(h.app.principal(&h.sam).await.fresh_auth_at_ms.is_none());
    // Back into Sam's own profile, which now has a PIN.
    let (status, body) = h.switch(&h.sam, &h.sam_profile, None).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["code"], "AUTH.BAD_CREDENTIALS");
    let (status, _) = h.switch(&h.sam, &h.sam_profile, Some("123456")).await;
    assert_eq!(status, StatusCode::OK);

    // From a child's profile, the child's PIN is what's asked, even for a profile with its own.
    let (status, _) = h.set_pin(&h.mia_profile, json!("4071")).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = h.switch(&h.tv, &h.sam_profile, Some("123456")).await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "Sam's PIN doesn't open Mia's"
    );
    let (status, _) = h.switch(&h.tv, &h.sam_profile, Some("4071")).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn wrong_pins_lock_like_wrong_passwords_and_the_lock_is_in_the_audit_log() {
    let h = home().await;
    let (status, _) = h.set_pin(&h.mia_profile, json!("4071")).await;
    assert_eq!(status, StatusCode::OK);
    for n in 0..5 {
        let (status, body) = h.switch(&h.tv, &h.sam_profile, Some("1111")).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "try {n}: {body}");
    }
    // Five wrong from this address lock it for 15 minutes, even for the right PIN.
    let (status, headers, body) = h
        .app
        .send(
            "PUT",
            "/api/v1/auth/session/profile",
            Some(json!({"profile_id": h.sam_profile, "pin": "4071"})),
            Some(token(&h.tv)),
        )
        .await;
    assert_problem(&headers, &body, status, "AUTH.LOCKED");
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    let wait: u64 = headers["retry-after"].to_str().unwrap().parse().unwrap();
    assert!((800..=900).contains(&wait), "{wait}");
    assert_eq!(h.on(&h.tv).await, h.mia_profile);

    // The lock is written once to the audit log, for the profile, and never with the PIN.
    let (status, _, log) = h
        .app
        .call("GET", "/api/v1/admin/audit-events?limit=100", None, true)
        .await;
    assert_eq!(status, StatusCode::OK, "{log}");
    let locks: Vec<&Value> = log["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["action"] == "profile.pin_locked_out")
        .collect();
    assert_eq!(locks.len(), 1, "{log}");
    assert_eq!(locks[0]["target_id"], h.mia_profile.as_str());
    assert!(!log.to_string().contains("4071"));
    assert!(!log.to_string().contains("1111"));

    // A new PIN clears the count.
    let (status, _) = h.set_pin(&h.mia_profile, json!("2580")).await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = h.switch(&h.tv, &h.sam_profile, Some("2580")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn only_someone_who_manages_a_profile_sets_its_pin_and_windows() {
    let h = home().await;
    let pin_uri = format!("/api/v1/profiles/{}/pin", h.mia_profile);
    let windows_uri = format!("/api/v1/profiles/{}/time-windows", h.mia_profile);
    let (alex, _) = h.app.user("alex", "member").await;
    // The child itself, and another member: as if the profile weren't there.
    for (who, bearer) in [
        ("the child", token(&h.tv)),
        ("another member", token(&alex)),
    ] {
        let (status, _, body) = h
            .app
            .send("PUT", &pin_uri, Some(json!({"pin": "1234"})), Some(bearer))
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{who}: {body}");
        let (status, _, body) = h
            .app
            .send(
                "PUT",
                &windows_uri,
                Some(json!({"time_windows": []})),
                Some(bearer),
            )
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{who}: {body}");
    }
    // The owner may, as an admin over Sam's account.
    let (status, _, body) = h
        .app
        .call("PUT", &pin_uri, Some(json!({"pin": "1234"})), true)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    // A PIN is 4 to 8 digits.
    for pin in ["123", "123456789", "12a4", ""] {
        let (status, body) = h.set_pin(&h.mia_profile, json!(pin)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{pin}: {body}");
    }
    // Windows are only for a child's profile, and must make sense.
    let sam_windows = format!("/api/v1/profiles/{}/time-windows", h.sam_profile);
    let (status, _, body) = h
        .app
        .send(
            "PUT",
            &sam_windows,
            Some(json!({"time_windows": []})),
            Some(token(&h.sam)),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["errors"][0]["code"], "REQUEST.NOT_ALLOWED", "{body}");
    for window in [
        json!({"days": ["monday"], "from": "19:00", "until": "07:00"}),
        json!({"days": [], "from": "07:00", "until": "19:00"}),
        json!({"days": ["monday"], "from": "7:00", "until": "19:00"}),
        json!({"days": ["monday"], "from": "07:00", "until": "24:30"}),
    ] {
        let (status, _, body) = h
            .app
            .send(
                "PUT",
                &windows_uri,
                Some(json!({"time_windows": [window]})),
                Some(token(&h.sam)),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{window}: {body}");
    }
    let (status, _, body) = h
        .app
        .send(
            "PUT",
            &windows_uri,
            Some(
                json!({"time_windows": [{"days": ["funday"], "from": "07:00", "until": "19:00"}]}),
            ),
            Some(token(&h.sam)),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "an unknown day: {body}");

    // A good one comes back as it was sent, and the profile list shows it to Sam.
    let window = json!({"days": ["saturday", "sunday"], "from": "08:00", "until": "24:00"});
    let (status, _, mia) = h
        .app
        .send(
            "PUT",
            &windows_uri,
            Some(json!({"time_windows": [window]})),
            Some(token(&h.sam)),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{mia}");
    assert_eq!(mia["time_windows"], json!([window]));
    let sam_user = h.app.principal(&h.sam).await.user_id;
    let (_, _, listed) = h
        .app
        .send(
            "GET",
            &format!("/api/v1/users/{sam_user}/profiles"),
            None,
            Some(token(&h.sam)),
        )
        .await;
    let listed_mia = listed["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == h.mia_profile.as_str())
        .unwrap();
    assert_eq!(listed_mia["time_windows"], json!([window]));
}

/// The days of the week, as the API names them, Monday first.
const DAYS: [&str; 7] = [
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
];

fn today_in(zone: &str) -> &'static str {
    let local = Timestamp::now().to_zoned(TimeZone::get(zone).unwrap());
    DAYS[local.weekday().to_monday_zero_offset() as usize]
}

/// The windows are read in `server.time_zone`, and a change to it through the admin API counts from
/// the next request. Kiritimati is 14 hours ahead of UTC and Pago Pago 11 behind, so it's never the
/// same day in both.
#[tokio::test]
async fn windows_are_read_in_the_servers_time_zone() {
    let h = home().await;
    let app = &h.app;
    let set_zone = |zone: &'static str| async move {
        let (status, _, body) = app
            .call(
                "PATCH",
                "/api/v1/admin/config",
                Some(json!({"settings": {"server.time_zone": zone}})),
                true,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    };
    let outside = || async {
        let (status, _, session) = app
            .send("GET", "/api/v1/auth/session", None, Some(token(&h.tv)))
            .await;
        assert_eq!(status, StatusCode::OK);
        session["outside_time_window"].as_bool().unwrap()
    };
    set_zone("Pacific/Kiritimati").await;
    let today = today_in("Pacific/Kiritimati");
    assert_ne!(today, today_in("Pacific/Pago_Pago"));
    app.set_time_windows(
        &h.mia_profile,
        json!([{"days": [today], "from": "00:00", "until": "24:00"}]),
    )
    .await;
    assert!(!outside().await, "it's {today} in Kiritimati");
    let (status, _, _) = app
        .send("GET", "/api/v1/home", None, Some(token(&h.tv)))
        .await;
    assert_eq!(status, StatusCode::OK);

    set_zone("Pacific/Pago_Pago").await;
    assert!(outside().await, "it isn't {today} in Pago Pago");
    let (status, headers, body) = app
        .send("GET", "/api/v1/home", None, Some(token(&h.tv)))
        .await;
    assert_problem(&headers, &body, status, "POLICY.OUTSIDE_TIME_WINDOW");

    // An unknown zone is refused, and the last good one stays.
    let (status, _, body) = app
        .call(
            "PATCH",
            "/api/v1/admin/config",
            Some(json!({"settings": {"server.time_zone": "Mars/Olympus"}})),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(outside().await);

    // Outside its window, the TV can still be taken back with the PIN.
    let (status, _) = h.set_pin(&h.mia_profile, json!("4071")).await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = h.switch(&h.tv, &h.sam_profile, Some("4071")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, _, _) = app
        .send("GET", "/api/v1/home", None, Some(token(&h.tv)))
        .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "on Sam's profile, no window applies"
    );
}
