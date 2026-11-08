//! What the server announces on the local network (SRV-024): the same facts as
//! `GET /.well-known/server`, nothing secret, and nothing at all unless an admin turns it on.

mod common;

use std::collections::BTreeMap;
use std::net::{Ipv4Addr, SocketAddr};

use axum::http::StatusCode;
use common::{App, OWNER_PASSWORD, SETUP_CODE, token};
use mp_api::lan_advert;
use mp_config::Layers;
use serde_json::json;

const LAN: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 20);
const DB_PASSWORD: &str = "hunter2dbpassword";
const DATA_DIR: &str = "secret-data-folder-name";

fn everywhere() -> SocketAddr {
    "0.0.0.0:8096".parse().unwrap()
}

async fn app(advertise: bool) -> App {
    let file = format!(
        "[server]\ndata_dir = \"{DATA_DIR}\"\n[database]\nurl = \"postgres://media:{DB_PASSWORD}@db.internal/media\"\n[discovery]\nadvertise = {advertise}\n"
    );
    common::claimed(Layers::default().with_file_text(&file).unwrap()).await
}

#[tokio::test]
async fn the_txt_facts_match_what_discovery_tells_anyone_without_signing_in() {
    let app = app(true).await;
    let (status, _, discovery) = app.send("GET", "/.well-known/server", None, None).await;
    assert_eq!(status, StatusCode::OK, "no token needed");

    let advert = lan_advert(&app.state, everywhere(), Some(LAN)).unwrap();
    let txt: BTreeMap<&str, String> = advert.txt().into_iter().collect();
    assert_eq!(txt["id"], discovery["server_id"].as_str().unwrap());
    assert_eq!(txt["name"], discovery["name"].as_str().unwrap());
    assert_eq!(txt["api"], discovery["api_versions"][0].as_str().unwrap());
    assert_eq!(txt["tls"], "0", "this version only speaks plain HTTP");
    assert_eq!(txt["txtvers"], "1");
    assert_eq!(advert.facts.port, 8096);
    assert_eq!(advert.addresses, [LAN]);
}

#[tokio::test]
async fn the_advert_carries_only_the_listed_keys_and_no_secret() {
    let app = app(true).await;
    let advert = lan_advert(&app.state, everywhere(), Some(LAN)).unwrap();
    let keys: Vec<&str> = advert.txt().iter().map(|(key, _)| *key).collect();
    assert_eq!(keys, mp_net::TXT_KEYS);

    let owner = app.owner.as_ref().unwrap();
    let packet = String::from_utf8_lossy(&advert.announcement()).to_lowercase();
    for secret in [
        token(owner),
        owner["refresh_token"].as_str().unwrap(),
        OWNER_PASSWORD,
        SETUP_CODE,
        DB_PASSWORD,
        DATA_DIR,
        "postgres",
        "owner",
        "laptop",
    ] {
        assert!(
            !packet.contains(&secret.to_lowercase()),
            "the advert holds `{secret}`"
        );
    }
}

#[tokio::test]
async fn nothing_is_advertised_while_off_or_listening_only_on_this_computer() {
    let off = app(false).await;
    assert!(lan_advert(&off.state, everywhere(), Some(LAN)).is_none());

    let on = app(true).await;
    let loopback: SocketAddr = "127.0.0.1:8096".parse().unwrap();
    assert!(lan_advert(&on.state, loopback, Some(LAN)).is_none());
    assert!(lan_advert(&on.state, "[::1]:8096".parse().unwrap(), Some(LAN)).is_none());
    assert!(
        lan_advert(&on.state, everywhere(), None).is_none(),
        "no address to give"
    );
    let one_address = lan_advert(&on.state, "10.0.0.7:9000".parse().unwrap(), Some(LAN)).unwrap();
    assert_eq!(one_address.addresses, [Ipv4Addr::new(10, 0, 0, 7)]);
    assert_eq!(one_address.facts.port, 9000);
}

#[tokio::test]
async fn an_admin_can_rename_the_server_or_turn_advertising_off_while_it_runs() {
    let app = app(true).await;
    let owner = token(app.owner.as_ref().unwrap()).to_string();
    let change = |settings: serde_json::Value| {
        let owner = owner.clone();
        let app = &app;
        async move {
            let (status, _, body) = app
                .send(
                    "PATCH",
                    "/api/v1/admin/config",
                    Some(json!({ "settings": settings })),
                    Some(&owner),
                )
                .await;
            assert_eq!(status, StatusCode::OK, "{body}");
        }
    };

    change(json!({ "server.name": "Living room" })).await;
    let advert = lan_advert(&app.state, everywhere(), Some(LAN)).unwrap();
    assert!(advert.instance_label().starts_with("Living room ("));
    assert!(advert.txt().contains(&("name", "Living room".to_string())));

    change(json!({ "discovery.advertise": false })).await;
    assert!(lan_advert(&app.state, everywhere(), Some(LAN)).is_none());

    let (status, _, _) = app
        .send(
            "PATCH",
            "/api/v1/admin/config",
            Some(json!({ "settings": { "discovery.advertise": "maybe" } })),
            Some(&owner),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}
