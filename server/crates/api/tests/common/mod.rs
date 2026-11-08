//! What the API test files share: a real router on a temporary SQLite file, with no socket.
#![allow(dead_code)]

pub mod playback;

use std::net::SocketAddr;
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{HeaderMap, Request, StatusCode, header};
use mp_api::{AppState, EventSettings, Events, Playback, RateLimiter, SetupGate, WebApp, router};
use mp_auth::Auth;
use mp_config::{ConfigHandle, Layers};
use mp_db::Db;
use mp_jobs::Queue;
use mp_sync::SyncLog;
use mp_transcode::pipeline::AudioStep;
use mp_transcode::{DvJob, FfmpegTools, SessionConfig, SessionManager};
use serde_json::{Value, json};
use tower::ServiceExt;

pub const SETUP_CODE: &str = "TESTSETUPCODE";
pub const OWNER_PASSWORD: &str = "owner passphrase long";
pub const PASSWORD: &str = "someone's passphrase";

pub struct App {
    pub _dir: tempfile::TempDir,
    pub media: std::path::PathBuf,
    pub router: Router,
    pub db: Db,
    /// The same sign-in service the router uses.
    pub auth: Auth,
    /// The same playback state the router uses.
    pub playback: Arc<Playback>,
    /// The same event channel the router uses.
    pub events: Arc<Events>,
    /// The same rate limiter the router uses, sized by `limits.tracked_keys` as `mp-server` sizes it.
    pub limiter: Arc<RateLimiter>,
    /// The owner's tokens, when the app was set up.
    pub owner: Option<Value>,
    /// The state the router was built from.
    pub state: AppState,
}

/// An app with no owner yet.
pub async fn unclaimed(layers: Layers) -> App {
    unclaimed_with(layers, Playback::without_ffmpeg()).await
}

/// An app with no owner yet, and this playback state.
pub async fn unclaimed_with(layers: Layers, playback: Playback) -> App {
    unclaimed_full(layers, playback, EventSettings::default()).await
}

/// An app with no owner yet, this playback state and these event channel settings.
pub async fn unclaimed_full(layers: Layers, playback: Playback, settings: EventSettings) -> App {
    let events = Arc::new(Events::new(settings));
    let dir = tempfile::tempdir().unwrap();
    let url = mp_db::sqlite_url(&dir.path().join("api.db"));
    let db = Db::connect(&url, 4).await.unwrap();
    db.migrate().await.unwrap();
    let server_id = db.server_id().await.unwrap();
    let auth = Auth::new(db.clone());
    let playback = Arc::new(playback);
    let config = ConfigHandle::new(layers).unwrap();
    let limiter = Arc::new(RateLimiter::new(config.get().limits.tracked_keys));
    let web = Arc::new(WebApp::from_config(&config.get()));
    let state = AppState {
        db: db.clone(),
        config,
        queue: Queue::new(db.clone()),
        server_id,
        auth: auth.clone(),
        sync: SyncLog::new(db.clone()),
        setup: Arc::new(SetupGate::waiting_for(SETUP_CODE, None)),
        log_handle: None,
        config_write: Default::default(),
        openapi_json: Arc::new(mp_api::openapi_json()),
        playback: playback.clone(),
        events: events.clone(),
        limiter: limiter.clone(),
        web,
        resources: mp_api::Resources::default(),
        watch_health: Default::default(),
    };
    let media = dir.path().join("media");
    std::fs::create_dir_all(&media).unwrap();
    App {
        _dir: dir,
        media,
        router: router(state.clone()),
        db,
        auth,
        playback,
        events,
        limiter,
        owner: None,
        state,
    }
}

/// An app whose owner has just signed in.
pub async fn claimed(layers: Layers) -> App {
    claimed_with(layers, Playback::without_ffmpeg()).await
}

/// An app whose owner has just signed in, with this playback state.
pub async fn claimed_with(layers: Layers, playback: Playback) -> App {
    let mut app = unclaimed_with(layers, playback).await;
    app.claim().await;
    app
}

impl App {
    /// Sets the owner up, and keeps their tokens.
    pub async fn claim(&mut self) {
        let (status, _, tokens) = self
            .send(
                "POST",
                "/api/v1/setup/owner",
                Some(json!({
                    "setup_code": SETUP_CODE,
                    "username": "owner",
                    "password": OWNER_PASSWORD,
                    "device_name": "Laptop",
                    "platform": "macos",
                })),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{tokens}");
        self.owner = Some(tokens);
    }
}

/// An app whose owner has just signed in, with these event channel settings.
pub async fn claimed_with_events(layers: Layers, settings: EventSettings) -> App {
    claimed_full(layers, Playback::without_ffmpeg(), settings).await
}

/// An app whose owner has just signed in, with this playback state and these event channel settings.
pub async fn claimed_full(layers: Layers, playback: Playback, settings: EventSettings) -> App {
    let mut app = unclaimed_full(layers, playback, settings).await;
    app.claim().await;
    app
}

/// A playback state with a real manager and a FFmpeg that doesn't exist. A Matroska session starts
/// nothing until it's asked to stream, so tests of who may reach one need no FFmpeg at all.
pub struct NoFfmpeg {
    pub playback: Playback,
    pub folder: tempfile::TempDir,
}

pub fn playback_with_no_ffmpeg() -> NoFfmpeg {
    let folder = tempfile::tempdir().unwrap();
    let manager = SessionManager::new(
        FfmpegTools::beside(folder.path().join("no-such-ffmpeg")),
        folder.path().join("sessions"),
        SessionConfig::default(),
    );
    NoFfmpeg {
        playback: Playback::new(Arc::new(manager)),
        folder,
    }
}

/// Writes a small synthetic Dolby Vision film and makes a real Matroska session of it, with no owner.
pub async fn matroska_session(app: &App, folder: &std::path::Path) -> String {
    let source = folder.join(format!("{}.mkv", ulid::Ulid::generate()));
    let clip = mp_dovi::synth::p7_clip(mp_dovi::synth::Layer::Mel, &[]).unwrap();
    std::fs::write(&source, clip).unwrap();
    let job = DvJob {
        source,
        video_stream: 0,
        audio: AudioStep::None,
        options: Default::default(),
    };
    let manager = app.playback.manager().unwrap();
    let session = manager.start_dv_matroska(job, 0).await.unwrap();
    session.id().to_owned()
}

pub fn token(tokens: &Value) -> &str {
    tokens["access_token"].as_str().unwrap()
}

impl App {
    pub async fn request(&self, request: Request<Body>) -> (StatusCode, HeaderMap, Value) {
        let response = self.router.clone().oneshot(request).await.unwrap();
        let (status, headers) = (response.status(), response.headers().clone());
        let bytes = axum::body::to_bytes(response.into_body(), 8 * 1024 * 1024)
            .await
            .unwrap();
        (
            status,
            headers,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    pub fn build(
        method: &str,
        uri: &str,
        body: Option<Value>,
        bearer: Option<&str>,
        address: Option<&str>,
    ) -> Request<Body> {
        let mut request = Request::builder()
            .method(method)
            .uri(uri)
            .header(header::HOST, "127.0.0.1:8096");
        if let Some(bearer) = bearer {
            request = request.header(header::AUTHORIZATION, format!("Bearer {bearer}"));
        }
        let body = match body {
            Some(json) => {
                request = request.header(header::CONTENT_TYPE, "application/json");
                Body::from(json.to_string())
            }
            None => Body::empty(),
        };
        let mut request = request.body(body).unwrap();
        if let Some(address) = address {
            // A bare IP, IPv4 or IPv6, from port 50000.
            let ip: std::net::IpAddr = address.parse().unwrap();
            let peer = SocketAddr::new(ip, 50000);
            request.extensions_mut().insert(ConnectInfo(peer));
        }
        request
    }

    pub async fn send(
        &self,
        method: &str,
        uri: &str,
        body: Option<Value>,
        bearer: Option<&str>,
    ) -> (StatusCode, HeaderMap, Value) {
        self.request(Self::build(method, uri, body, bearer, None))
            .await
    }

    /// Calls as the owner when `admin` is true.
    pub async fn call(
        &self,
        method: &str,
        uri: &str,
        body: Option<Value>,
        admin: bool,
    ) -> (StatusCode, HeaderMap, Value) {
        let bearer = if admin {
            self.owner.as_ref().map(token)
        } else {
            None
        };
        self.send(method, uri, body, bearer).await
    }

    pub async fn get(&self, uri: &str) -> (StatusCode, HeaderMap, Value) {
        self.call("GET", uri, None, true).await
    }

    pub async fn create_library(&self, name: &str, folder: &std::path::Path) -> Value {
        let body = json!({"name": name, "folders": [folder.to_str().unwrap()]});
        let (status, _, body) = self
            .call("POST", "/api/v1/libraries", Some(body), true)
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        body
    }

    /// Creates an account as the owner. Returns the user and their primary profile.
    pub async fn create_user(&self, username: &str, role: &str) -> (Value, Value) {
        let mut body = json!({"username": username, "role": role});
        if ["admin", "curator", "member", "guest"].contains(&role) {
            body["password"] = json!(PASSWORD);
        }
        if role == "child" {
            body["rating_ceiling_age"] = json!(10);
        }
        let (status, _, user) = self.call("POST", "/api/v1/users", Some(body), true).await;
        assert_eq!(status, StatusCode::CREATED, "{user}");
        let id = user["id"].as_str().unwrap();
        let (status, _, profiles) = self.get(&format!("/api/v1/users/{id}/profiles")).await;
        assert_eq!(status, StatusCode::OK, "{profiles}");
        (user, profiles["items"][0].clone())
    }

    /// Signs someone in with the common test password.
    pub async fn sign_in(&self, username: &str) -> Value {
        let (status, _, tokens) = self
            .send(
                "POST",
                "/api/v1/auth/password",
                Some(json!({
                    "username": username,
                    "password": PASSWORD,
                    "device_name": "Phone",
                    "platform": "ios",
                })),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{tokens}");
        tokens
    }

    /// Creates an account and signs it in. Returns the tokens and the profile.
    pub async fn user(&self, username: &str, role: &str) -> (Value, Value) {
        let (_, profile) = self.create_user(username, role).await;
        (self.sign_in(username).await, profile)
    }

    /// Who this token belongs to, as a handler would see them.
    pub async fn principal(&self, tokens: &Value) -> mp_auth::policy::Principal {
        self.auth.authenticate(token(tokens)).await.unwrap()
    }

    /// Pairs a fake TV by device code onto a profile, approved by `approver`. Returns its tokens.
    pub async fn pair(&self, approver: &str, profile_id: &str, unattended: bool) -> Value {
        let (status, _, started) = self
            .send(
                "POST",
                "/api/v1/device-codes",
                Some(json!({"device_name": "Living Room TV", "platform": "tvos"})),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{started}");
        let (status, _, body) = self
            .send(
                "POST",
                "/api/v1/device-codes/approve",
                Some(json!({
                    "user_code": started["user_code"],
                    "profile_id": profile_id,
                    "is_unattended": unattended,
                })),
                Some(approver),
            )
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
        let (status, _, tokens) = self
            .send(
                "POST",
                "/api/v1/device-codes/token",
                Some(json!({"device_code": started["device_code"]})),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{tokens}");
        tokens
    }
}

pub fn assert_problem(headers: &HeaderMap, body: &Value, status: StatusCode, code: &str) {
    assert_eq!(headers[header::CONTENT_TYPE], "application/problem+json");
    assert_eq!(body["status"], status.as_u16());
    assert_eq!(body["code"], code, "{body}");
    assert!(body["correlation_id"].as_str().unwrap().starts_with("req_"));
    assert_eq!(
        headers["x-correlation-id"].to_str().unwrap(),
        body["correlation_id"]
    );
    assert!(body["type"].as_str().unwrap().starts_with("urn:"));
}
