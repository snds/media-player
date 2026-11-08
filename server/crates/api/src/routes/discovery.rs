//! The routes open to anyone before signing in. The written public list (threat model RA-1) is
//! `PUBLIC_ROUTES` in `tests/spec.rs`: these two, setup, password sign-in, token refresh, and
//! starting and polling a device code. Invite redemption joins it with its ticket.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use axum::Json;
use axum::extract::State;
use axum::http::header;
use axum::response::IntoResponse;
use serde::Serialize;
use utoipa::ToSchema;

use crate::AppState;

/// What anyone may learn about this server before signing in. Module lists and owner policy
/// (core/04 section 6) are left out on purpose and belong behind sign-in (threat model TOK-14).
#[derive(Debug, Serialize, ToSchema)]
#[schema(example = json!({
    "server_id": "srv_7d3k9q2m8x4v1n6b0c5z7t2r9w",
    "name": "Media server",
    "version": "0.1",
    "api_versions": ["v1"],
    "spec_version": "1.0.0-alpha.3",
    "auth_methods": ["password", "device_code"]
}))]
pub(crate) struct ServerDiscovery {
    /// Stable ID. Survives restarts and restores.
    pub server_id: String,
    /// The name the owner gave it. Treat as untrusted text.
    pub name: String,
    /// Server version as major.minor. The patch level is left out so a scan of the internet can't
    /// list unpatched servers (threat model TOK-14). Admins will see the exact build.
    pub version: String,
    /// API major versions this server supports.
    pub api_versions: Vec<String>,
    /// Exact version of the API spec.
    pub spec_version: String,
    /// Sign-in methods on offer: `password`, `device_code`, and `passkey` when `server.public_url`
    /// lets a browser use one. Empty until the server has an owner. Clients must ignore unknown
    /// values.
    pub auth_methods: Vec<String>,
}

/// Identify this server.
///
/// Open to anyone, so a client can check what it reached and which API it speaks before signing in.
#[utoipa::path(
    get,
    path = "/.well-known/server",
    operation_id = "get_server_discovery",
    tag = "discovery",
    security(()),
    responses((status = 200, description = "Server identity, version and sign-in methods", body = ServerDiscovery))
)]
pub(crate) async fn get_server_discovery(State(state): State<AppState>) -> Json<ServerDiscovery> {
    Json(server_discovery(&state))
}

/// The API major version discovery and the local network advert both give.
const API_VERSION: &str = "v1";

fn server_discovery(state: &AppState) -> ServerDiscovery {
    ServerDiscovery {
        server_id: state.server_id.clone(),
        name: state.config.get().server_name.clone(),
        version: concat!(
            env!("CARGO_PKG_VERSION_MAJOR"),
            ".",
            env!("CARGO_PKG_VERSION_MINOR")
        )
        .to_string(),
        api_versions: vec![API_VERSION.to_string()],
        spec_version: crate::SPEC_VERSION.to_string(),
        auth_methods: if state.setup.has_owner() {
            let mut methods = vec!["password".to_string(), "device_code".to_string()];
            // Only where a browser could use one (SRV-031).
            let public_url = state.config.get().public_url.clone();
            if mp_auth::RelyingParty::for_public_url(public_url.as_deref()).is_ok() {
                methods.push("passkey".to_string());
            }
            methods
        } else {
            Vec::new()
        },
    }
}

/// What the server should announce on the local network right now (SRV-024), or `None`.
///
/// Built from the same facts as `GET /.well-known/server`, so the two can't disagree. `None` while
/// `discovery.advertise` is off, while `bind` is loopback (an app on another device couldn't connect
/// anyway), or with no address to give.
pub fn lan_advert(
    state: &AppState,
    bind: SocketAddr,
    lan_address: Option<Ipv4Addr>,
) -> Option<mp_net::Advert> {
    if !state.config.get().discovery_advertise || bind.ip().is_loopback() {
        return None;
    }
    let address = match bind.ip() {
        IpAddr::V4(ip) if !ip.is_unspecified() => ip,
        _ => lan_address?,
    };
    let discovery = server_discovery(state);
    Some(mp_net::Advert {
        facts: mp_net::Facts {
            server_id: discovery.server_id,
            name: discovery.name,
            api_version: API_VERSION.to_string(),
            // No TLS yet (SRV-180 brings it), so the API is plain HTTP.
            tls: false,
            port: bind.port(),
        },
        addresses: vec![address],
    })
}

/// Fetch this API's OpenAPI 3.1 document.
///
/// Open to anyone. The document holds no data about this server or its library.
#[utoipa::path(
    get,
    path = "/api/v1/openapi.json",
    operation_id = "get_openapi_document",
    tag = "discovery",
    security(()),
    responses((status = 200, description = "The OpenAPI document", content_type = "application/json"))
)]
pub(crate) async fn get_openapi_document(State(state): State<AppState>) -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "application/json")],
        state.openapi_json.as_str().to_string(),
    )
}
