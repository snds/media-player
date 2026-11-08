//! SRV-022, threat model TOK-1: no line of the log holds an event channel ticket, or any part of one, though
//! the ticket rides in the URL. In a file of its own, for the reason `media_logs.rs` gives: a log capture
//! with `set_default` can miss lines if another thread logs first. The server runs on this test's one
//! thread, so its lines are caught too.

mod common;

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::http::StatusCode;
use common::token;
use futures_util::StreamExt;
use mp_api::EventSettings;
use mp_config::Layers;
use tokio_tungstenite::tungstenite::Message;

#[tokio::test]
async fn event_channel_tickets_never_reach_the_log() {
    let sink = Arc::new(Mutex::new(Vec::<u8>::new()));
    let (subscriber, _) = mp_diagnostics::subscriber("trace", sink.clone());
    let _guard = tracing::subscriber::set_default(subscriber);

    let app = common::claimed_with_events(Layers::default(), EventSettings::default()).await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let router = app.router.clone();
    tokio::spawn(async move {
        axum::serve(
            listener,
            router.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        .unwrap();
    });
    let owner = token(app.owner.as_ref().unwrap()).to_owned();

    let mut tickets = Vec::new();
    for _ in 0..2 {
        let (status, _, body) = app
            .send("POST", "/api/v1/events/tickets", None, Some(&owner))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        tickets.push(body["ticket"].as_str().unwrap().to_owned());
    }
    // One opens the channel, then is refused when it comes back. Both write log lines.
    let url = format!("ws://{address}/api/v1/events?ticket={}", tickets[0]);
    let socket = tokio::net::TcpStream::connect(address).await.unwrap();
    let (mut ws, _) = tokio_tungstenite::client_async(url.as_str(), socket)
        .await
        .unwrap();
    match tokio::time::timeout(Duration::from_secs(10), ws.next()).await {
        Ok(Some(Ok(Message::Text(_)))) => {}
        other => panic!("expected the ready event, got {other:?}"),
    }
    let socket = tokio::net::TcpStream::connect(address).await.unwrap();
    assert!(
        tokio_tungstenite::client_async(url.as_str(), socket)
            .await
            .is_err()
    );
    // The other is refused on a route that isn't the channel, so it reaches the log only as a pattern.
    let wrong = format!("/api/v1/libraries?ticket={}", tickets[1]);
    let (status, _, _) = app.send("GET", &wrong, None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    drop(ws);
    tokio::time::sleep(Duration::from_millis(200)).await;

    let log = String::from_utf8(sink.lock().unwrap().clone()).unwrap();
    // The capture worked: the request lines and the channel's own are there.
    assert!(log.contains("/api/v1/events"), "{log}");
    assert!(log.contains("an event channel opened"), "{log}");
    for ticket in &tickets {
        // Any 12 characters in a row of the random part would be a leak.
        let random = ticket.strip_prefix("mpe_").unwrap();
        for start in (0..random.len().saturating_sub(12)).step_by(6) {
            let piece = &random[start..start + 12];
            assert!(!log.contains(piece), "a piece of a ticket is in the log");
        }
    }
    assert!(!log.contains("mpe_"), "{log}");
    assert!(!log.contains("ticket="), "{log}");
}
