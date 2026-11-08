//! SRV-291: rating ceilings. A profile with `rating_ceiling_age` gets the same 404 as "doesn't exist"
//! for a file or item above its ceiling, one whose rating isn't known, and a file with no item, on every
//! route that reaches them. A running session is checked again on every request, and a long read is cut
//! within the watch's time. None of this needs FFmpeg.

mod common;

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

use axum::http::StatusCode;
use common::playback::{
    self as fixtures, FakeProbe, FakeServer, add_file, clip, fake_server, hdr10_tv, library,
    mac_report, sdr_browser, sdr_h264_mkv, start_body,
};
use common::{App, assert_problem, token};
use mp_api::KnownAbilities;
use mp_auth::MediaTarget;
use mp_config::Layers;
use mp_db::{ContentRating, FieldSource, FileMatch, ItemFacts, MatchTarget, Sourced};
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpSocket, TcpStream};

/// Every ceiling here is 10.
const CEILING: i64 = 10;

/// A file's rating, as matching would store it.
#[derive(Clone, Copy, Debug)]
enum Rated {
    /// An item with this youngest age.
    Age(i64),
    /// An item whose rating isn't one the server knows.
    Unknown,
    /// An item with no rating at all.
    None,
    /// No item at all, like a trailer.
    NoItem,
}

fn facts(key: &str, title: &str, rating: Option<ContentRating>) -> ItemFacts {
    ItemFacts {
        keys: vec![key.to_owned()],
        external_ids: Vec::new(),
        title: Sourced::new(title.to_owned(), FieldSource::Nfo),
        sort_title: None,
        original_title: None,
        year: None,
        overview: None,
        content_rating: rating.map(|r| Sourced::new(r, FieldSource::Nfo)),
        season_number: None,
        episode_number: None,
        air_date: None,
        match_source: FieldSource::Nfo,
        confidence_pct: 95,
    }
}

fn rating(text: &str, min_age: Option<i64>) -> Option<ContentRating> {
    Some(ContentRating {
        text: text.to_owned(),
        min_age,
    })
}

/// Gives a stored file a film item with this rating. Returns the item, if it made one.
async fn rate(app: &App, library_id: &str, file_id: &str, rated: Rated) -> Option<String> {
    let content = match rated {
        Rated::Age(age) => rating(&format!("age {age}"), Some(age)),
        Rated::Unknown => rating("Not Rated", None),
        Rated::None => None,
        Rated::NoItem => return None,
    };
    let found = FileMatch {
        file_id: file_id.to_owned(),
        library_id: library_id.to_owned(),
        signature: format!("sig-{file_id}"),
        edition: None,
        target: MatchTarget::Movie(facts(&format!("t:{file_id}"), file_id, content)),
    };
    Some(app.db.apply_file_match(&found).await.unwrap())
}

/// Gives a stored file an episode item in a season in a show, each with its own rating or none.
async fn rate_episode(
    app: &App,
    library_id: &str,
    file_id: &str,
    show: (&str, Option<i64>),
    episode: Option<i64>,
) -> String {
    let age = |a: Option<i64>| a.and_then(|a| rating(&format!("age {a}"), Some(a)));
    let found = FileMatch {
        file_id: file_id.to_owned(),
        library_id: library_id.to_owned(),
        signature: format!("sig-{file_id}"),
        edition: None,
        target: MatchTarget::Episode {
            show: facts(&format!("show:{}", show.0), show.0, age(show.1)),
            season: facts("s1", "Season 1", None),
            episode: facts(&format!("e:{file_id}"), file_id, age(episode)),
            also: Vec::new(),
        },
    };
    app.db.apply_file_match(&found).await.unwrap()
}

async fn set_ceiling(app: &App, profile_id: &str, age: Option<i64>) {
    sqlx::query("UPDATE profiles SET rating_ceiling_age = $1 WHERE id = $2")
        .bind(age)
        .bind(profile_id)
        .execute(app.db.pool())
        .await
        .unwrap();
}

/// The films every playback test uses, by name, with how each is rated and whether a ceiling of 10
/// lets it through.
fn films() -> Vec<(&'static str, Rated, bool)> {
    vec![
        ("above", Rated::Age(13), false),
        ("at", Rated::Age(CEILING), true),
        ("below", Rated::Age(7), true),
        ("unknown", Rated::Unknown, false),
        ("unrated", Rated::None, false),
        ("loose", Rated::NoItem, false),
    ]
}

struct Fixture {
    app: App,
    _folder: tempfile::TempDir,
    library: Value,
    files: BTreeMap<&'static str, String>,
}

impl Fixture {
    fn library_id(&self) -> &str {
        self.library["id"].as_str().unwrap()
    }
}

/// A server with no FFmpeg whose films play directly on an HDR10 TV, plus one that plays as a Matroska
/// stream and one as an HLS remux, all rated at the ceiling.
async fn fixture(recheck: Option<Duration>) -> Fixture {
    let mut probe_films: Vec<(String, core_mediainfo::MediaInfo)> = films()
        .into_iter()
        .map(|(name, _, _)| (format!("{name}.mkv"), sdr_h264_mkv()))
        .collect();
    probe_films.push(("stream.mkv".into(), fixtures::dv_profile7_truehd_mkv()));
    probe_films.push(("hls.mkv".into(), sdr_h264_mkv()));
    let FakeServer { playback, folder } = fake_server(
        KnownAbilities::from_report(mac_report()),
        FakeProbe::new(probe_films),
    );
    let playback = match recheck {
        Some(every) => playback.with_stream_recheck(every),
        None => playback,
    };
    let app = common::claimed_with(Layers::default(), playback).await;
    let library = library(&app, "films").await;
    let library_id = library["id"].as_str().unwrap().to_owned();
    let bytes = clip();
    let mut files = BTreeMap::new();
    for (name, rated, _) in films() {
        let id = add_file(&app, &library, &format!("{name}.mkv"), &bytes).await;
        rate(&app, &library_id, &id, rated).await;
        files.insert(name, id);
    }
    for name in ["stream", "hls"] {
        let id = add_file(&app, &library, &format!("{name}.mkv"), &bytes).await;
        rate(&app, &library_id, &id, Rated::Age(CEILING)).await;
        files.insert(name, id);
    }
    Fixture {
        app,
        _folder: folder,
        library,
        files,
    }
}

/// A member whose profile has a ceiling of 10, so it may download as well as play.
async fn member_with_ceiling(app: &App, name: &str) -> (Value, String) {
    let (tokens, profile) = app.user(name, "member").await;
    let profile_id = profile["id"].as_str().unwrap().to_owned();
    set_ceiling(app, &profile_id, Some(CEILING)).await;
    (tokens, profile_id)
}

/// A child, ceiling 10, on a TV the owner paired, granted the library.
async fn child_tv(fx: &Fixture) -> Value {
    let (_, profile) = fx.app.create_user("kid", "child").await;
    let profile_id = profile["id"].as_str().unwrap();
    assert_eq!(profile["rating_ceiling_age"], CEILING);
    fx.app.grant(profile_id, &[fx.library_id()]).await;
    let owner = token(fx.app.owner.as_ref().unwrap()).to_owned();
    fx.app.pair(&owner, profile_id, false).await
}

/// What starting a file nobody has gets, with the correlation ID left out.
async fn made_up_start(app: &App, bearer: &str) -> Value {
    let (status, headers, mut body) = app
        .start_session(bearer, start_body("file_made_up", &hdr10_tv()))
        .await;
    assert_problem(&headers, &body, status, "PLAYBACK.FILE_NOT_FOUND");
    body["correlation_id"] = Value::Null;
    body
}

/// A plain 404 with no body, for `GET` and `HEAD`, as for something that doesn't exist.
async fn plain_404(app: &App, uri: &str, bearer: &str, who: &str) {
    for method in ["GET", "HEAD"] {
        let (status, headers, body) = app.send(method, uri, None, Some(bearer)).await;
        assert_eq!(
            status,
            StatusCode::NOT_FOUND,
            "{who} {method} {uri}: {body}"
        );
        assert_eq!(body, Value::Null, "{who} {method} {uri}: a plain status");
        assert_eq!(headers.get("etag"), None, "{who} {method} {uri}");
    }
}

#[tokio::test]
async fn a_ceiling_holds_back_starts_direct_reads_and_downloads_above_it_or_unknown() {
    let fx = fixture(None).await;
    let app = &fx.app;
    let (capped, _) = member_with_ceiling(app, "capped").await;
    let (free, _) = app.user("free", "member").await;
    let owner = token(app.owner.as_ref().unwrap()).to_owned();
    let kid = child_tv(&fx).await;

    for (name, rated, fits) in films() {
        let file = &fx.files[name];
        let download = format!("/media/files/{file}");
        let start = start_body(file, &hdr10_tv());

        // Above, unknown, unrated or loose: the same answer as a file that doesn't exist, everywhere.
        for (who, bearer) in [
            ("a capped member", token(&capped)),
            ("a child", token(&kid)),
        ] {
            let (status, _, mut body) = app.start_session(bearer, start.clone()).await;
            if fits {
                assert_eq!(
                    status,
                    StatusCode::CREATED,
                    "{who} {name} {rated:?}: {body}"
                );
                assert_eq!(body["mode"], "direct_play", "{body}");
                let play = body["urls"]["play"].as_str().unwrap();
                let (status, _, _) = app.send("HEAD", play, None, Some(bearer)).await;
                assert_eq!(status, StatusCode::OK, "{who} {name}: its direct read");
            } else {
                assert_eq!(
                    status,
                    StatusCode::NOT_FOUND,
                    "{who} {name} {rated:?}: {body}"
                );
                body["correlation_id"] = Value::Null;
                assert_eq!(body, made_up_start(app, bearer).await, "{who} {name}");
                plain_404(app, &download, bearer, &format!("{who} {name}")).await;
            }
        }
        // At or below the ceiling, a capped member downloads, and a child, who has no download right,
        // gets the 403 that says the file is there.
        if fits {
            let (status, _, _) = app
                .send("HEAD", &download, None, Some(token(&capped)))
                .await;
            assert_eq!(status, StatusCode::OK, "a capped member downloads {name}");
            let (status, _, _) = app.send("GET", &download, None, Some(token(&kid))).await;
            assert_eq!(
                status,
                StatusCode::FORBIDDEN,
                "a child can't download {name}"
            );
        }

        // No ceiling, and the owner: everything, whatever its rating.
        for (who, bearer) in [
            ("a member with no ceiling", token(&free)),
            ("the owner", &owner),
        ] {
            let (status, _, body) = app.start_session(bearer, start.clone()).await;
            assert_eq!(status, StatusCode::CREATED, "{who} {name}: {body}");
            let play = body["urls"]["play"].as_str().unwrap();
            let (status, _, _) = app.send("HEAD", play, None, Some(bearer)).await;
            assert_eq!(status, StatusCode::OK, "{who} {name}: its direct read");
            let (status, _, _) = app.send("HEAD", &download, None, Some(bearer)).await;
            assert_eq!(status, StatusCode::OK, "{who} downloads {name}");
        }
    }
    app.playback.stop_all().await;
}

/// An episode with no rating takes its season's, then its show's. One with its own rating keeps it,
/// but never reaches past its show's: an episode of a show above the ceiling is out of reach too.
#[tokio::test]
async fn an_episode_with_no_rating_takes_its_shows() {
    let fx = fixture(None).await;
    let app = &fx.app;
    let (capped, _) = member_with_ceiling(app, "capped").await;
    let bytes = clip();
    let mut cases = Vec::new();
    for (name, show, episode, fits) in [
        ("kids-ep", 7, None, true),
        ("grown-ep", 16, None, false),
        ("mild-ep-of-grown-show", 16, Some(7), false),
        ("strong-ep-of-kids-show", 7, Some(13), false),
    ] {
        // The probe knows `at.mkv`'s facts, so each episode is written under that name in a folder.
        let relative = format!("{name}/at.mkv");
        let file = add_file(app, &fx.library, &relative, &bytes).await;
        rate_episode(app, fx.library_id(), &file, (name, Some(show)), episode).await;
        cases.push((name, file, fits));
    }
    for (name, file, fits) in cases {
        let (status, _, body) = app
            .start_session(token(&capped), start_body(&file, &hdr10_tv()))
            .await;
        let expected = if fits {
            StatusCode::CREATED
        } else {
            StatusCode::NOT_FOUND
        };
        assert_eq!(status, expected, "{name}: {body}");
        let (status, _, _) = app
            .send(
                "HEAD",
                &format!("/media/files/{file}"),
                None,
                Some(token(&capped)),
            )
            .await;
        let expected = if fits {
            StatusCode::OK
        } else {
            StatusCode::NOT_FOUND
        };
        assert_eq!(status, expected, "{name}: download");
    }
    app.playback.stop_all().await;
}

/// A session started inside the ceiling stops answering on its next request once the ceiling drops below
/// its film, or the library is taken away, and answers again once it's put back. Links count the same.
#[tokio::test]
async fn lowering_a_ceiling_ends_what_a_running_session_can_fetch() {
    let fx = fixture(None).await;
    let app = &fx.app;
    let (phone, profile_id) = member_with_ceiling(app, "capped").await;
    app.set_max_streams(&profile_id, 5).await;
    let tv = app.sign_in("capped").await;
    let laptop = app.sign_in("capped").await;

    let (status, _, direct) = app
        .start_session(token(&phone), start_body(&fx.files["at"], &hdr10_tv()))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{direct}");
    assert_eq!(direct["urls"]["kind"], "file");
    let (status, _, stream) = app
        .start_session(
            token(&tv),
            start_body(&fx.files["stream"], &fixtures::passthrough_receiver()),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{stream}");
    assert_eq!(stream["urls"]["kind"], "matroska");
    let (status, _, hls) = app
        .start_session(token(&laptop), start_body(&fx.files["hls"], &sdr_browser()))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{hls}");
    assert_eq!(hls["urls"]["kind"], "hls");

    let hls_id = hls["session_id"].as_str().unwrap();
    let stream_id = stream["session_id"].as_str().unwrap();
    // Every route that reads a session, with the device that started it, and its signed link.
    let routes: Vec<(String, &Value)> = vec![
        (direct["urls"]["play"].as_str().unwrap().to_owned(), &phone),
        (format!("/media/sessions/{stream_id}/stream.mkv"), &tv),
        (format!("/media/sessions/{stream_id}/stream/status"), &tv),
        (format!("/media/sessions/{hls_id}/media.m3u8"), &laptop),
    ];
    // These would wait for FFmpeg, which isn't there, so they're only checked for the refusal.
    let refused_only: Vec<(String, &Value)> = vec![
        (format!("/media/sessions/{hls_id}/master.m3u8"), &laptop),
        (format!("/media/sessions/{hls_id}/init.mp4"), &laptop),
        (format!("/media/sessions/{hls_id}/seg/00000.m4s"), &laptop),
    ];
    let download = format!("/media/files/{}", fx.files["at"]);
    let links = app.auth.media_links();
    let now = mp_db::now_ms();
    let link_for = |uri: &str, tokens: &Value| {
        let session = uri.split('/').nth(3).unwrap();
        let device = tokens["device_id"].as_str().unwrap();
        let link = links
            .sign(MediaTarget::Session, session, device, now + 60_000, now)
            .unwrap();
        format!("{uri}?sig={link}")
    };

    let all_answer = |expected: StatusCode| {
        let routes = &routes;
        let download = &download;
        let link_for = &link_for;
        let phone = &phone;
        async move {
            for (uri, tokens) in routes {
                let (status, _, body) = app.send("HEAD", uri, None, Some(token(tokens))).await;
                assert_eq!(status, expected, "HEAD {uri}: {body}");
                let (status, _, body) = app.send("HEAD", &link_for(uri, tokens), None, None).await;
                assert_eq!(status, expected, "HEAD {uri} with its link: {body}");
            }
            let wanted = if expected == StatusCode::OK {
                StatusCode::OK
            } else {
                StatusCode::NOT_FOUND
            };
            let (status, _, _) = app.send("HEAD", download, None, Some(token(phone))).await;
            assert_eq!(status, wanted, "the download");
        }
    };
    all_answer(StatusCode::OK).await;

    // The ceiling drops below the films. Every request is refused at once, as for a session that
    // doesn't exist, with a token or a link.
    set_ceiling(app, &profile_id, Some(7)).await;
    all_answer(StatusCode::NOT_FOUND).await;
    for (uri, tokens) in routes.iter().chain(&refused_only) {
        plain_404(app, uri, token(tokens), "under a lower ceiling").await;
    }
    // Put back, and the same sessions answer again: nothing was stopped, only held back.
    set_ceiling(app, &profile_id, Some(CEILING)).await;
    all_answer(StatusCode::OK).await;

    // Taking the library away does the same.
    app.grant(&profile_id, &[]).await;
    all_answer(StatusCode::NOT_FOUND).await;
    app.playback.stop_all().await;
}

/// Every window of the week, all day: a child may watch at any time.
fn always() -> Value {
    serde_json::json!([{
        "days": ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"],
        "from": "00:00",
        "until": "24:00",
    }])
}

/// SRV-037: a child's time window closing ends what its running sessions can fetch, on their next request,
/// just as a lowered ceiling does, with a token or a link. Starting, listing and searching say why.
#[tokio::test]
async fn closing_a_time_window_ends_what_a_running_session_can_fetch() {
    let fx = fixture(None).await;
    let app = &fx.app;
    let first = child_tv(&fx).await;
    let profile_id = first["profile_id"].as_str().unwrap().to_owned();
    app.set_max_streams(&profile_id, 5).await;
    let owner = token(app.owner.as_ref().unwrap()).to_owned();
    let second = app.pair(&owner, &profile_id, false).await;
    let third = app.pair(&owner, &profile_id, false).await;
    app.set_time_windows(&profile_id, always()).await;

    let (status, _, direct) = app
        .start_session(token(&first), start_body(&fx.files["at"], &hdr10_tv()))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{direct}");
    let (status, _, stream) = app
        .start_session(
            token(&second),
            start_body(&fx.files["stream"], &fixtures::passthrough_receiver()),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{stream}");
    let (status, _, hls) = app
        .start_session(token(&third), start_body(&fx.files["hls"], &sdr_browser()))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{hls}");
    let stream_id = stream["session_id"].as_str().unwrap();
    let hls_id = hls["session_id"].as_str().unwrap();
    let routes: Vec<(String, &Value)> = vec![
        (direct["urls"]["play"].as_str().unwrap().to_owned(), &first),
        (format!("/media/sessions/{stream_id}/stream.mkv"), &second),
        (
            format!("/media/sessions/{stream_id}/stream/status"),
            &second,
        ),
        (format!("/media/sessions/{hls_id}/media.m3u8"), &third),
    ];
    let links = app.auth.media_links();
    let now = mp_db::now_ms();
    let link_for = |uri: &str, tokens: &Value| {
        let session = uri.split('/').nth(3).unwrap();
        let device = tokens["device_id"].as_str().unwrap();
        let link = links
            .sign(MediaTarget::Session, session, device, now + 60_000, now)
            .unwrap();
        format!("{uri}?sig={link}")
    };
    let all_answer = |expected: StatusCode| {
        let routes = &routes;
        let link_for = &link_for;
        async move {
            for (uri, tokens) in routes {
                let (status, _, body) = app.send("HEAD", uri, None, Some(token(tokens))).await;
                assert_eq!(status, expected, "HEAD {uri}: {body}");
                let (status, _, body) = app.send("HEAD", &link_for(uri, tokens), None, None).await;
                assert_eq!(status, expected, "HEAD {uri} with its link: {body}");
            }
        }
    };
    all_answer(StatusCode::OK).await;

    // The window closes: an empty list means never. Every request of every session is refused at
    // once, as for a session that doesn't exist.
    app.set_time_windows(&profile_id, serde_json::json!([]))
        .await;
    all_answer(StatusCode::NOT_FOUND).await;
    for (uri, tokens) in &routes {
        plain_404(app, uri, token(tokens), "outside its time window").await;
    }
    // Starting, listing and searching answer with the code that says why.
    let (status, headers, body) = app
        .start_session(token(&first), start_body(&fx.files["below"], &hdr10_tv()))
        .await;
    assert_problem(&headers, &body, status, "POLICY.OUTSIDE_TIME_WINDOW");
    assert_eq!(status, StatusCode::FORBIDDEN);
    for uri in [
        "/api/v1/libraries".to_owned(),
        format!("/api/v1/libraries/{}/items", fx.library_id()),
        "/api/v1/search?q=at".to_owned(),
        "/api/v1/home".to_owned(),
    ] {
        let (status, headers, body) = app.send("GET", &uri, None, Some(token(&first))).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{uri}: {body}");
        assert_problem(&headers, &body, status, "POLICY.OUTSIDE_TIME_WINDOW");
    }
    let (status, _, session) = app
        .send("GET", "/api/v1/auth/session", None, Some(token(&first)))
        .await;
    assert_eq!(status, StatusCode::OK, "its own session still answers");
    assert_eq!(session["outside_time_window"], true, "{session}");
    assert_eq!(session["profile"]["time_windows"], serde_json::json!([]));

    // Opened again, the same sessions answer: nothing was stopped, only held back.
    app.set_time_windows(&profile_id, always()).await;
    all_answer(StatusCode::OK).await;
    // And with no limit at all.
    app.set_time_windows(&profile_id, Value::Null).await;
    all_answer(StatusCode::OK).await;
    app.playback.stop_all().await;
}

/// A session registered by hand names no file, so a profile with a ceiling can't reach it, and one
/// without can.
#[tokio::test]
async fn a_session_that_names_no_file_is_out_of_a_ceilings_reach() {
    let fixture = common::playback_with_no_ffmpeg();
    let app = common::claimed_with(Layers::default(), fixture.playback).await;
    let session = common::matroska_session(&app, fixture.folder.path()).await;
    let (viewer, profile) = app.user("viewer", "member").await;
    app.playback
        .register_session(&session, &app.principal(&viewer).await)
        .unwrap();
    let status_uri = format!("/media/sessions/{session}/stream/status");
    let (status, _, _) = app
        .send("GET", &status_uri, None, Some(token(&viewer)))
        .await;
    assert_eq!(status, StatusCode::OK);
    set_ceiling(&app, profile["id"].as_str().unwrap(), Some(21)).await;
    plain_404(
        &app,
        &status_uri,
        token(&viewer),
        "a profile with a ceiling",
    )
    .await;
    app.playback.stop_all().await;
}

// --- A read already running ---

async fn serve(fx: &Fixture) -> SocketAddr {
    let socket = TcpSocket::new_v4().unwrap();
    socket.set_send_buffer_size(32 * 1024).unwrap();
    socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let listener = socket.listen(16).unwrap();
    let addr = listener.local_addr().unwrap();
    let router = fx.app.router.clone();
    tokio::spawn(async move {
        let _ = axum::serve(
            listener,
            router.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await;
    });
    addr
}

async fn open(addr: SocketAddr, uri: &str, bearer: &str) -> (u16, BufReader<TcpStream>) {
    let socket = TcpSocket::new_v4().unwrap();
    socket.set_recv_buffer_size(32 * 1024).unwrap();
    let mut stream = socket.connect(addr).await.unwrap();
    let request = format!(
        "GET {uri} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nAuthorization: Bearer {bearer}\r\n\r\n"
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut socket = BufReader::with_capacity(4096, stream);
    let mut head = String::new();
    loop {
        let mut line = String::new();
        assert!(socket.read_line(&mut line).await.unwrap() > 0, "{head}");
        if line == "\r\n" {
            break;
        }
        head.push_str(&line);
    }
    (
        head.split_whitespace().nth(1).unwrap().parse().unwrap(),
        socket,
    )
}

/// Every byte until the socket closes, at no more than this many a second.
async fn read_paced(mut socket: BufReader<TcpStream>, per_second: f64) -> (usize, Instant) {
    let started = tokio::time::Instant::now();
    let mut read_so_far = 0;
    let mut chunk = vec![0; 16 * 1024];
    loop {
        match socket.read(&mut chunk).await {
            Ok(0) | Err(_) => return (read_so_far, Instant::now()),
            Ok(read) => read_so_far += read,
        }
        let due = Duration::from_secs_f64(read_so_far as f64 / per_second);
        tokio::time::sleep_until(started + due).await;
    }
}

/// A direct read and a download already running are cut by the watch once the ceiling drops, well
/// before the film could have been sent. A read whose film still fits isn't.
#[tokio::test]
async fn a_read_already_running_is_cut_when_the_ceiling_drops() {
    let recheck = Duration::from_millis(250);
    let fx = fixture(Some(recheck)).await;
    let app = &fx.app;
    let addr = serve(&fx).await;
    let length = 32 * 1024 * 1024;
    let bytes: Vec<u8> = (0..length).map(|n| (n % 251) as u8).collect();
    // A long film at the ceiling, and a short one below it, which still fits after the drop.
    let long = add_file(app, &fx.library, "long/at.mkv", &bytes).await;
    rate(app, fx.library_id(), &long, Rated::Age(CEILING)).await;
    let (viewer, profile_id) = member_with_ceiling(app, "capped").await;

    for how in ["a direct read", "a download"] {
        set_ceiling(app, &profile_id, Some(CEILING)).await;
        let uri = if how == "a download" {
            format!("/media/files/{long}")
        } else {
            let (status, _, answer) = app
                .start_session(token(&viewer), start_body(&long, &hdr10_tv()))
                .await;
            assert_eq!(status, StatusCode::CREATED, "{answer}");
            answer["urls"]["play"].as_str().unwrap().to_owned()
        };
        let (status, socket) = open(addr, &uri, token(&viewer)).await;
        assert_eq!(status, 200, "{how}");
        // Eight seconds for the whole film, at this pace.
        let reading = tokio::spawn(read_paced(socket, length as f64 / 8.0));
        tokio::time::sleep(Duration::from_millis(300)).await;
        let dropped_at = Instant::now();
        set_ceiling(app, &profile_id, Some(7)).await;
        let (read, ended) = tokio::time::timeout(Duration::from_secs(20), reading)
            .await
            .expect("it was never cut")
            .unwrap();
        assert!(read < length, "{how}: it ended whole, {read} bytes");
        let took = ended.duration_since(dropped_at);
        assert!(took < Duration::from_secs(3), "{how}: {took:?}");
        eprintln!(
            "  {how}: cut {} ms later, after {read} bytes",
            took.as_millis()
        );
    }

    // A film below the new ceiling reads to the end with the same watch running.
    let short_bytes: Vec<u8> = (0..2 * 1024 * 1024).map(|n| (n % 241) as u8).collect();
    let short = add_file(app, &fx.library, "short/at.mkv", &short_bytes).await;
    rate(app, fx.library_id(), &short, Rated::Age(7)).await;
    let (status, socket) = open(addr, &format!("/media/files/{short}"), token(&viewer)).await;
    assert_eq!(status, 200);
    let (read, _) = read_paced(socket, short_bytes.len() as f64 / 1.0).await;
    assert_eq!(read, short_bytes.len(), "a film that still fits isn't cut");
    app.playback.stop_all().await;
}

/// SRV-037: a child's direct read already running is cut by the same watch once its time window closes.
#[tokio::test]
async fn a_read_already_running_is_cut_when_the_time_window_closes() {
    let recheck = Duration::from_millis(250);
    let fx = fixture(Some(recheck)).await;
    let app = &fx.app;
    let addr = serve(&fx).await;
    let length = 32 * 1024 * 1024;
    let bytes: Vec<u8> = (0..length).map(|n| (n % 251) as u8).collect();
    let long = add_file(app, &fx.library, "long/at.mkv", &bytes).await;
    rate(app, fx.library_id(), &long, Rated::Age(CEILING)).await;
    let kid = child_tv(&fx).await;
    let profile_id = kid["profile_id"].as_str().unwrap().to_owned();
    app.set_time_windows(&profile_id, always()).await;

    let (status, _, answer) = app
        .start_session(token(&kid), start_body(&long, &hdr10_tv()))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{answer}");
    let uri = answer["urls"]["play"].as_str().unwrap().to_owned();
    let (status, socket) = open(addr, &uri, token(&kid)).await;
    assert_eq!(status, 200);
    let reading = tokio::spawn(read_paced(socket, length as f64 / 8.0));
    tokio::time::sleep(Duration::from_millis(300)).await;
    let closed_at = Instant::now();
    app.set_time_windows(&profile_id, serde_json::json!([]))
        .await;
    let (read, ended) = tokio::time::timeout(Duration::from_secs(20), reading)
        .await
        .expect("it was never cut")
        .unwrap();
    assert!(read < length, "it ended whole, {read} bytes");
    let took = ended.duration_since(closed_at);
    assert!(took < Duration::from_secs(3), "{took:?}");
    app.playback.stop_all().await;
}

// --- Items and files ---

/// An item list, read to its end `limit` at a time. Every page but the last is full.
async fn all_pages(app: &App, uri: &str, bearer: &str, limit: usize) -> Vec<Value> {
    let mut seen = Vec::new();
    let mut cursor: Option<String> = None;
    loop {
        let joiner = if uri.contains('?') { '&' } else { '?' };
        let page_uri = match &cursor {
            Some(c) => format!("{uri}{joiner}limit={limit}&cursor={c}"),
            None => format!("{uri}{joiner}limit={limit}"),
        };
        let (status, _, page) = app.send("GET", &page_uri, None, Some(bearer)).await;
        assert_eq!(status, StatusCode::OK, "{page_uri}: {page}");
        let items = page["items"].as_array().unwrap().clone();
        cursor = page["next_cursor"].as_str().map(str::to_owned);
        if cursor.is_some() {
            assert_eq!(items.len(), limit, "a page before the last is full: {page}");
        }
        seen.extend(items);
        if cursor.is_none() {
            return seen;
        }
    }
}

fn ids(items: &[Value]) -> Vec<String> {
    items
        .iter()
        .map(|i| i["id"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn items_follow_the_ceiling_in_lists_details_and_pages() {
    let app = common::claimed(Layers::default()).await;
    let lib = library(&app, "films").await;
    let library_id = lib["id"].as_str().unwrap().to_owned();
    let other = library(&app, "other").await;
    let other_id = other["id"].as_str().unwrap().to_owned();

    // One film at every age from 0 to 21, and some with no known rating.
    let mut fits = Vec::new();
    let mut hidden = Vec::new();
    for age in 0..=21 {
        let file = fixtures::store_row(&app, &lib, &format!("age{age:02}.mkv"), "matroska").await;
        let item = rate(&app, &library_id, &file, Rated::Age(age))
            .await
            .unwrap();
        if age <= CEILING {
            fits.push(item);
        } else {
            hidden.push(item);
        }
    }
    for (name, rated) in [("unknown", Rated::Unknown), ("unrated", Rated::None)] {
        let file = fixtures::store_row(&app, &lib, &format!("{name}.mkv"), "matroska").await;
        hidden.push(rate(&app, &library_id, &file, rated).await.unwrap());
    }
    // A show the ceiling allows, with one episode that takes its rating and one rated above it, and a
    // show above the ceiling whose episode has no rating of its own.
    let kids_ep = fixtures::store_row(&app, &lib, "kids/e1.mkv", "matroska").await;
    let kids_ep_item = rate_episode(&app, &library_id, &kids_ep, ("Kids", Some(7)), None).await;
    let strong_ep = fixtures::store_row(&app, &lib, "kids/e2.mkv", "matroska").await;
    let strong_ep_item =
        rate_episode(&app, &library_id, &strong_ep, ("Kids", Some(7)), Some(13)).await;
    let grown_ep = fixtures::store_row(&app, &lib, "grown/e1.mkv", "matroska").await;
    let grown_ep_item = rate_episode(&app, &library_id, &grown_ep, ("Grown", Some(16)), None).await;
    // An episode rated for all ages in that show is out of reach too: its show is above the ceiling,
    // and an episode never shows what its show hides (SRV-036).
    let mild_ep = fixtures::store_row(&app, &lib, "grown/e2.mkv", "matroska").await;
    let mild_ep_item =
        rate_episode(&app, &library_id, &mild_ep, ("Grown", Some(16)), Some(0)).await;
    let parent_of = |item: &str| {
        let item = item.to_owned();
        let app = &app;
        async move {
            app.db
                .item(&item)
                .await
                .unwrap()
                .unwrap()
                .parent_id
                .unwrap()
        }
    };
    let kids_season = parent_of(&kids_ep_item).await;
    let kids_show = parent_of(&kids_season).await;
    let grown_season = parent_of(&grown_ep_item).await;
    let grown_show = parent_of(&grown_season).await;
    fits.push(kids_show.clone());
    hidden.push(grown_show.clone());
    fits.sort();

    // In another library nobody below admin was granted.
    let elsewhere_file = fixtures::store_row(&app, &other, "x.mkv", "matroska").await;
    let elsewhere = rate(&app, &other_id, &elsewhere_file, Rated::Age(0))
        .await
        .unwrap();

    let (member, _) = app.user("member", "member").await;
    let (capped, capped_profile) = app.user("capped", "member").await;
    let capped_profile = capped_profile["id"].as_str().unwrap().to_owned();
    set_ceiling(&app, &capped_profile, Some(CEILING)).await;
    app.grant(&capped_profile, &[&library_id]).await;
    let (_, kid_profile) = app.create_user("kid", "child").await;
    let kid_profile = kid_profile["id"].as_str().unwrap().to_owned();
    app.grant(&kid_profile, &[&library_id]).await;
    let owner = token(app.owner.as_ref().unwrap()).to_owned();
    let kid = app.pair(&owner, &kid_profile, false).await;
    let list = format!("/api/v1/libraries/{library_id}/items");

    // Paging two at a time, then seven, gives exactly what the ceiling allows, in order.
    for (who, bearer) in [
        ("a capped member", token(&capped)),
        ("a child", token(&kid)),
    ] {
        for limit in [2, 7] {
            let seen = ids(&all_pages(&app, &list, bearer, limit).await);
            assert_eq!(seen, fits, "{who}, {limit} at a time");
        }
        // By ID: what fits reads, and the rest answers just as a made-up ID does.
        let (_, _, mut made_up) = app
            .send("GET", "/api/v1/items/itm_made_up", None, Some(bearer))
            .await;
        made_up["correlation_id"] = Value::Null;
        for item in fits.iter().chain([&kids_season, &kids_ep_item]) {
            let (status, _, body) = app
                .send("GET", &format!("/api/v1/items/{item}"), None, Some(bearer))
                .await;
            assert_eq!(status, StatusCode::OK, "{who} {item}: {body}");
        }
        for item in hidden.iter().chain([
            &grown_season,
            &grown_ep_item,
            &strong_ep_item,
            &mild_ep_item,
            &elsewhere,
        ]) {
            let (status, headers, mut body) = app
                .send("GET", &format!("/api/v1/items/{item}"), None, Some(bearer))
                .await;
            assert_problem(&headers, &body, status, "ITEM.NOT_FOUND");
            body["correlation_id"] = Value::Null;
            assert_eq!(body, made_up, "{who} {item}");
        }
        // A show it can see lists the one season, and that season only the episode that fits. A show
        // it can't see lists nothing, as a made-up parent does.
        let seasons = all_pages(&app, &format!("{list}?parent_id={kids_show}"), bearer, 5).await;
        assert_eq!(ids(&seasons), vec![kids_season.clone()], "{who}");
        let episodes = all_pages(&app, &format!("{list}?parent_id={kids_season}"), bearer, 5).await;
        assert_eq!(ids(&episodes), vec![kids_ep_item.clone()], "{who}");
        for parent in [&grown_show, &grown_season, &"itm_made_up".to_owned()] {
            let under = all_pages(&app, &format!("{list}?parent_id={parent}"), bearer, 5).await;
            assert_eq!(under, Vec::<Value>::new(), "{who} under {parent}");
        }
        // The other library isn't there at all.
        let (status, headers, body) = app
            .send(
                "GET",
                &format!("/api/v1/libraries/{other_id}/items"),
                None,
                Some(bearer),
            )
            .await;
        assert_problem(&headers, &body, status, "LIBRARY.NOT_FOUND");
    }

    // With no ceiling, a member sees every item in libraries it reaches, and no file paths.
    let mut everything: Vec<String> = fits.iter().chain(&hidden).cloned().collect();
    everything.sort();
    assert_eq!(
        ids(&all_pages(&app, &list, token(&member), 4).await),
        everything
    );
    let (status, _, detail) = app
        .send(
            "GET",
            &format!("/api/v1/items/{}", hidden[0]),
            None,
            Some(token(&member)),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(detail["files"].as_array().unwrap().len(), 1);
    assert_eq!(
        detail["files"][0].get("relative_path"),
        None,
        "paths are for admins"
    );
    let (status, _, _) = app
        .send(
            "GET",
            &format!("/api/v1/items/{elsewhere}"),
            None,
            Some(token(&member)),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "a member reaches every library by default"
    );

    // The owner sees everything, paths included.
    assert_eq!(ids(&all_pages(&app, &list, &owner, 5).await), everything);
    let (_, _, detail) = app.get(&format!("/api/v1/items/{}", hidden[0])).await;
    assert_eq!(detail["files"][0]["relative_path"], "age11.mkv");
}

/// The files list is for admins, and an admin whose own profile has a ceiling is held to it there too,
/// with pages that stay full.
#[tokio::test]
async fn an_admins_own_ceiling_holds_on_the_files_list() {
    let app = common::claimed(Layers::default()).await;
    let lib = library(&app, "films").await;
    let library_id = lib["id"].as_str().unwrap().to_owned();
    let mut fits = Vec::new();
    let mut all = Vec::new();
    for (i, rated) in [
        Rated::Age(0),
        Rated::Age(16),
        Rated::NoItem,
        Rated::Age(CEILING),
        Rated::Unknown,
        Rated::Age(3),
        Rated::None,
    ]
    .into_iter()
    .enumerate()
    {
        let file = fixtures::store_row(&app, &lib, &format!("f{i}.mkv"), "matroska").await;
        rate(&app, &library_id, &file, rated).await;
        if matches!(rated, Rated::Age(a) if a <= CEILING) {
            fits.push(file.clone());
        }
        all.push(file);
    }
    fits.sort();
    all.sort();
    let files = format!("/api/v1/libraries/{library_id}/files");
    let (admin, admin_profile) = app.user("admin", "admin").await;
    assert_eq!(ids(&all_pages(&app, &files, token(&admin), 2).await), all);
    set_ceiling(&app, admin_profile["id"].as_str().unwrap(), Some(CEILING)).await;
    let seen = all_pages(&app, &files, token(&admin), 2).await;
    assert_eq!(ids(&seen), fits);
    assert!(
        seen.iter().all(|f| f["relative_path"].is_string()),
        "paths stay for admins"
    );
    let (member, _) = app.user("member", "member").await;
    let (status, _, _) = app.send("GET", &files, None, Some(token(&member))).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "still admin-only");
}
