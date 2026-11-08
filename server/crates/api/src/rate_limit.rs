//! Request rate limits (SRV-026, threat model RA-1, INV-1 and RA-7).
//!
//! Each limit is a count of requests per caller in a fixed window (`limits.window_secs`, a minute by
//! default). A request past a limit gets `429 Too Many Requests` with `Retry-After`, the seconds until
//! that caller's window ends (RFC 6585 section 4, RFC 9110 section 10.2.3), and a problem document
//! whose code is `REQUEST.RATE_LIMITED`. The numbers are settings under `limits.*`, which admins can
//! change while the server runs.
//!
//! What counts against what:
//! - **A signed-in device** has one budget for everything it asks (`limits.api_per_device`), counted
//!   once its token is checked ([`crate::authn`]).
//! - **Requests with no token**, requests to the routes open to anyone, and tokens the server doesn't
//!   know share one budget per address (`limits.anonymous_per_address`), counted by [`guard`].
//! - **Sign-in, device codes, password checks, passkeys, event tickets and pairing requests from the
//!   local network** each have their own limits per address and per account, counted in their handlers on
//!   top of the above. Sign-in's lockout after
//!   wrong passwords (`mp-auth`, SRV-032) still applies too: that one counts failures, these count tries.
//! - **Reading media is never counted.** A `GET` or `HEAD` under `/media/` (playlists, segments, a
//!   stream, a file) skips every limit here, so a film never stalls on one. Starting a session is
//!   counted, and the stream limits per profile and per server (SRV-033) cap what plays.
//!
//! The address is the socket's peer. `X-Forwarded-For` is read only when that peer is one of
//! `server.trusted_proxies`, and then only as far back as the proxies listed there go, so a client
//! can't choose its own address by sending the header (RA-7). Limits per address count an IPv6
//! address as its /64, since one line can pick any address in it, and an IPv4 address as itself
//! ([`mp_auth::address_group`], SRV-262).
//!
//! Memory is bounded. The limiter remembers at most `limits.tracked_keys` callers. When it's full, it
//! first forgets every caller whose window has ended, and if that isn't enough, the eighth of them
//! whose windows started longest ago. Forgetting a caller only gives it a fresh window, which an
//! attacker with many addresses has anyway.

use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, SocketAddr};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use axum::extract::{ConnectInfo, Request, State};
use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use mp_auth::address_group;
use mp_config::{Limits, ProxyRange};

use crate::AppState;
use crate::problem::ApiError;

/// The problem code of every rate limit answer.
pub const RATE_LIMITED: &str = "REQUEST.RATE_LIMITED";

/// Counts requests per caller in fixed windows, remembering a bounded number of callers.
pub struct RateLimiter {
    inner: Mutex<Windows>,
    capacity: usize,
}

struct Windows {
    map: HashMap<String, Window>,
}

#[derive(Clone, Copy)]
struct Window {
    started: Instant,
    count: u32,
}

impl RateLimiter {
    /// A limiter that remembers at most `capacity` callers.
    pub fn new(capacity: usize) -> RateLimiter {
        RateLimiter {
            inner: Mutex::new(Windows {
                map: HashMap::new(),
            }),
            capacity: capacity.max(1),
        }
    }

    /// How many callers it remembers now.
    pub fn tracked(&self) -> usize {
        self.lock().map.len()
    }

    /// Counts one request against `key`. `Err` holds the seconds until its window ends, when this
    /// request is over `limit`. A refused request isn't counted, so it can't push the window on.
    pub fn hit(&self, key: &str, limit: u32, window: Duration) -> Result<(), u64> {
        self.hit_at(key, limit, window, Instant::now())
    }

    fn hit_at(&self, key: &str, limit: u32, window: Duration, now: Instant) -> Result<(), u64> {
        let mut windows = self.lock();
        if !windows.map.contains_key(key) && windows.map.len() >= self.capacity {
            windows.make_room(self.capacity, window, now);
        }
        let entry = windows.map.entry(key.to_owned()).or_insert(Window {
            started: now,
            count: 0,
        });
        if now.duration_since(entry.started) >= window {
            *entry = Window {
                started: now,
                count: 0,
            };
        }
        if entry.count >= limit {
            let left = window.saturating_sub(now.duration_since(entry.started));
            return Err(whole_seconds(left));
        }
        entry.count += 1;
        Ok(())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Windows> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Windows {
    /// Leaves fewer than `capacity` callers: finished windows go first, then the oldest eighth.
    fn make_room(&mut self, capacity: usize, window: Duration, now: Instant) {
        self.map
            .retain(|_, w| now.duration_since(w.started) < window);
        if self.map.len() < capacity {
            return;
        }
        let mut starts: Vec<Instant> = self.map.values().map(|w| w.started).collect();
        let cut = (starts.len() / 8).max(1);
        let (_, nth, _) = starts.select_nth_unstable(cut - 1);
        let threshold = *nth;
        self.map.retain(|_, w| w.started > threshold);
    }
}

/// Seconds to wait, rounded up, and never 0: `Retry-After: 0` would invite a tight loop.
fn whole_seconds(left: Duration) -> u64 {
    let secs = left.as_secs() + u64::from(left.subsec_nanos() > 0);
    secs.max(1)
}

/// The answer for a request over a limit.
pub(crate) fn rate_limited(setting: &str, retry_after_secs: u64) -> ApiError {
    ApiError::new(
        StatusCode::TOO_MANY_REQUESTS,
        RATE_LIMITED,
        "Too many requests. Wait a moment and try again.",
    )
    .with_detail(format!(
        "Over the `limits.{setting}` setting. An admin can raise it."
    ))
    .with_retry_after(retry_after_secs)
}

/// One kind of limit: what it counts, and the setting that sets it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Limit {
    ApiPerDevice,
    AnonymousPerAddress,
    SignInPerAddress,
    SignInPerAccount,
    DeviceCodesPerAddress,
    DeviceCodesPerAccount,
    PasswordPerAddress,
    PasswordPerAccount,
    EventTicketsPerAddress,
    EventTicketsPerAccount,
    PairingRequestsPerAddress,
    PasskeysPerAddress,
    PasskeysPerAccount,
}

impl Limit {
    fn setting(self) -> &'static str {
        match self {
            Limit::ApiPerDevice => "api_per_device",
            Limit::AnonymousPerAddress => "anonymous_per_address",
            Limit::SignInPerAddress => "sign_in_per_address",
            Limit::SignInPerAccount => "sign_in_per_account",
            Limit::DeviceCodesPerAddress => "device_codes_per_address",
            Limit::DeviceCodesPerAccount => "device_codes_per_account",
            Limit::PasswordPerAddress => "password_per_address",
            Limit::PasswordPerAccount => "password_per_account",
            Limit::EventTicketsPerAddress => "event_tickets_per_address",
            Limit::EventTicketsPerAccount => "event_tickets_per_account",
            Limit::PairingRequestsPerAddress => "pairing_requests_per_address",
            Limit::PasskeysPerAddress => "passkeys_per_address",
            Limit::PasskeysPerAccount => "passkeys_per_account",
        }
    }

    /// Whether this limit counts addresses, which are grouped by [`address_group`].
    fn counts_addresses(self) -> bool {
        matches!(
            self,
            Limit::AnonymousPerAddress
                | Limit::SignInPerAddress
                | Limit::DeviceCodesPerAddress
                | Limit::PasswordPerAddress
                | Limit::EventTicketsPerAddress
                | Limit::PairingRequestsPerAddress
                | Limit::PasskeysPerAddress
        )
    }

    fn allowed(self, limits: &Limits) -> u32 {
        match self {
            Limit::ApiPerDevice => limits.api_per_device,
            Limit::AnonymousPerAddress => limits.anonymous_per_address,
            Limit::SignInPerAddress => limits.sign_in_per_address,
            Limit::SignInPerAccount => limits.sign_in_per_account,
            Limit::DeviceCodesPerAddress => limits.device_codes_per_address,
            Limit::DeviceCodesPerAccount => limits.device_codes_per_account,
            Limit::PasswordPerAddress => limits.password_per_address,
            Limit::PasswordPerAccount => limits.password_per_account,
            Limit::EventTicketsPerAddress => limits.event_tickets_per_address,
            Limit::EventTicketsPerAccount => limits.event_tickets_per_account,
            Limit::PairingRequestsPerAddress => limits.pairing_requests_per_address,
            Limit::PasskeysPerAddress => limits.passkeys_per_address,
            Limit::PasskeysPerAccount => limits.passkeys_per_account,
        }
    }
}

/// Counts one request against each `(limit, who)` in turn, and refuses at the first one that's full.
/// `who` is an address, an account or a device, whichever the limit counts. An address is counted
/// under its [`address_group`], so every address in one IPv6 /64 shares a count.
pub(crate) fn enforce(state: &AppState, checks: &[(Limit, &str)]) -> Result<(), ApiError> {
    let config = state.config.get();
    let window = Duration::from_secs(config.limits.window_secs);
    for (limit, who) in checks {
        let key = if limit.counts_addresses() {
            format!("{}:{}", limit.setting(), address_group(who))
        } else {
            format!("{}:{who}", limit.setting())
        };
        state
            .limiter
            .hit(&key, limit.allowed(&config.limits), window)
            .map_err(|wait| rate_limited(limit.setting(), wait))?;
    }
    Ok(())
}

/// The address a request is counted against, set by [`guard`] for [`crate::authn::ClientAddress`].
#[derive(Debug, Clone)]
pub(crate) struct ClientAddr(pub String);

/// Who sent a request. The socket's peer, unless that peer is a trusted proxy: then the
/// `X-Forwarded-For` entries are read from the right, past every trusted proxy, and the first one that
/// isn't trusted is the client. An entry that can't be read stops the walk at the proxy that sent it.
pub(crate) fn client_ip(peer: IpAddr, headers: &HeaderMap, trusted: &[ProxyRange]) -> IpAddr {
    let peer = plain(peer);
    let is_trusted = |ip: IpAddr| trusted.iter().any(|r| r.contains(ip));
    if !is_trusted(peer) {
        return peer;
    }
    let forwarded: Vec<&str> = headers
        .get_all("x-forwarded-for")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .map(str::trim)
        .collect();
    let mut client = peer;
    for entry in forwarded.iter().rev() {
        let Some(ip) = read_ip(entry) else {
            break;
        };
        client = ip;
        if !is_trusted(ip) {
            break;
        }
    }
    client
}

fn read_ip(text: &str) -> Option<IpAddr> {
    text.parse::<IpAddr>()
        .ok()
        .or_else(|| text.parse::<SocketAddr>().ok().map(|s| s.ip()))
        .map(plain)
}

/// An IPv4 address mapped into IPv6 is the IPv4 address, so one client has one key.
fn plain(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(ip, IpAddr::V4),
        v4 => v4,
    }
}

/// Media reads, which no limit here ever counts.
fn is_media_read(method: &Method, path: &str) -> bool {
    (method == Method::GET || method == Method::HEAD) && path.starts_with("/media/")
}

/// The routes anyone may call, read from the API's own document, so this list can't drift from it.
fn public_paths() -> &'static HashSet<String> {
    static PUBLIC: OnceLock<HashSet<String>> = OnceLock::new();
    PUBLIC.get_or_init(|| {
        crate::openapi_document()
            .paths
            .paths
            .iter()
            .filter(|(_, item)| {
                [
                    &item.get,
                    &item.put,
                    &item.post,
                    &item.delete,
                    &item.patch,
                    &item.head,
                ]
                .into_iter()
                .flatten()
                .any(|op| {
                    op.security
                        .as_ref()
                        .is_some_and(|s| s.iter().any(is_open_requirement))
                })
            })
            .map(|(path, _)| path.clone())
            .collect()
    })
}

fn is_open_requirement(requirement: &utoipa::openapi::security::SecurityRequirement) -> bool {
    serde_json::to_value(requirement).is_ok_and(|v| v.as_object().is_some_and(|o| o.is_empty()))
}

/// Works out the client's address, and counts requests that carry no device against their address.
///
/// That's a request with no `Authorization` header, or any request to a route open to anyone. A
/// signed-in device's requests are counted once its token is checked. Media reads are never counted.
pub(crate) async fn guard(
    State(state): State<AppState>,
    mut request: Request,
    next: Next,
) -> Response {
    let config = state.config.get();
    let address = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|info| client_ip(info.0.ip(), request.headers(), &config.trusted_proxies))
        .map_or_else(|| "unknown".to_owned(), |ip| ip.to_string());
    request.extensions_mut().insert(ClientAddr(address.clone()));
    let path = request.uri().path();
    // Neither media reads nor the web app's files are counted: a page load fetches several files,
    // and a film hundreds of segments (SRV-228).
    if !is_media_read(request.method(), path)
        && !crate::web_app::is_app_request(request.method(), path)
    {
        let anonymous =
            !request.headers().contains_key(header::AUTHORIZATION) || public_paths().contains(path);
        if anonymous && let Err(error) = enforce(&state, &[(Limit::AnonymousPerAddress, &address)])
        {
            return error.into_response();
        }
    }
    next.run(request).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    const MINUTE: Duration = Duration::from_secs(60);

    #[test]
    fn a_limit_trips_at_its_count_and_recovers_when_the_window_ends() {
        let limiter = RateLimiter::new(100);
        let start = Instant::now();
        for _ in 0..3 {
            assert!(limiter.hit_at("a", 3, MINUTE, start).is_ok());
        }
        let wait = limiter
            .hit_at("a", 3, MINUTE, start + Duration::from_millis(20_500))
            .unwrap_err();
        assert_eq!(wait, 40, "rounded up, to the end of the window");
        assert!(
            limiter.hit_at("b", 3, MINUTE, start).is_ok(),
            "others count alone"
        );
        assert!(limiter.hit_at("a", 3, MINUTE, start + MINUTE).is_ok());
    }

    #[test]
    fn refused_requests_do_not_push_the_window_on() {
        let limiter = RateLimiter::new(100);
        let start = Instant::now();
        assert!(limiter.hit_at("a", 1, MINUTE, start).is_ok());
        for s in 1..60 {
            assert!(
                limiter
                    .hit_at("a", 1, MINUTE, start + Duration::from_secs(s))
                    .is_err()
            );
        }
        assert!(limiter.hit_at("a", 1, MINUTE, start + MINUTE).is_ok());
    }

    #[test]
    fn retry_after_is_never_zero() {
        assert_eq!(whole_seconds(Duration::ZERO), 1);
        assert_eq!(whole_seconds(Duration::from_millis(1)), 1);
        assert_eq!(whole_seconds(Duration::from_secs(2)), 2);
    }

    #[test]
    fn memory_stays_bounded_under_many_callers() {
        let limiter = RateLimiter::new(1000);
        let start = Instant::now();
        for n in 0..100_000u32 {
            let now = start + Duration::from_millis(u64::from(n));
            let _ = limiter.hit_at(&format!("addr:{n}"), 5, MINUTE, now);
            assert!(limiter.tracked() <= 1000, "after {n}");
        }
    }

    #[test]
    fn a_full_limiter_forgets_finished_windows_before_live_ones() {
        let limiter = RateLimiter::new(10);
        let start = Instant::now();
        // A caller over its limit, still inside its window.
        assert!(
            limiter
                .hit_at("busy", 1, MINUTE, start + Duration::from_secs(30))
                .is_ok()
        );
        for n in 0..9 {
            assert!(limiter.hit_at(&format!("old{n}"), 1, MINUTE, start).is_ok());
        }
        // A minute on, the nine old windows have ended, and a newcomer makes room by dropping them.
        let later = start + Duration::from_secs(61);
        assert!(limiter.hit_at("new", 1, MINUTE, later).is_ok());
        assert_eq!(limiter.tracked(), 2);
        assert!(
            limiter.hit_at("busy", 1, MINUTE, later).is_err(),
            "still limited"
        );
    }

    fn forwarded(value: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert("x-forwarded-for", HeaderValue::from_str(value).unwrap());
        headers
    }

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    #[test]
    fn forwarded_headers_count_only_from_a_trusted_proxy() {
        let none: Vec<ProxyRange> = Vec::new();
        let proxy = vec![ProxyRange::parse("10.0.0.0/8").unwrap()];
        let headers = forwarded("198.51.100.7");
        assert_eq!(
            client_ip(ip("203.0.113.9"), &headers, &none),
            ip("203.0.113.9")
        );
        assert_eq!(
            client_ip(ip("203.0.113.9"), &headers, &proxy),
            ip("203.0.113.9")
        );
        assert_eq!(
            client_ip(ip("10.0.0.2"), &headers, &proxy),
            ip("198.51.100.7")
        );
        assert_eq!(
            client_ip(ip("10.0.0.2"), &HeaderMap::new(), &proxy),
            ip("10.0.0.2")
        );
    }

    #[test]
    fn a_client_cannot_prepend_its_own_address_through_a_trusted_proxy() {
        let proxies = vec![
            ProxyRange::parse("10.0.0.0/8").unwrap(),
            ProxyRange::parse("192.0.2.1").unwrap(),
        ];
        // The client wrote "1.2.3.4", the outer proxy 192.0.2.1 added the client's real address, and the
        // inner proxy 10.0.0.5 added 192.0.2.1.
        let headers = forwarded("1.2.3.4, 198.51.100.7, 192.0.2.1");
        assert_eq!(
            client_ip(ip("10.0.0.5"), &headers, &proxies),
            ip("198.51.100.7")
        );
        let headers = forwarded("garbage, 198.51.100.7");
        assert_eq!(
            client_ip(ip("10.0.0.5"), &headers, &proxies),
            ip("198.51.100.7")
        );
        let headers = forwarded("198.51.100.7, not-an-address");
        assert_eq!(
            client_ip(ip("10.0.0.5"), &headers, &proxies),
            ip("10.0.0.5")
        );
        let headers = forwarded("[2001:db8::1]:4711");
        assert_eq!(
            client_ip(ip("10.0.0.5"), &headers, &proxies),
            ip("2001:db8::1")
        );
        assert_eq!(
            client_ip(ip("::ffff:203.0.113.9"), &HeaderMap::new(), &[]),
            ip("203.0.113.9")
        );
    }

    #[test]
    fn every_limit_per_address_groups_addresses() {
        let all = [
            Limit::ApiPerDevice,
            Limit::AnonymousPerAddress,
            Limit::SignInPerAddress,
            Limit::SignInPerAccount,
            Limit::DeviceCodesPerAddress,
            Limit::DeviceCodesPerAccount,
            Limit::PasswordPerAddress,
            Limit::PasswordPerAccount,
            Limit::EventTicketsPerAddress,
            Limit::EventTicketsPerAccount,
        ];
        for limit in all {
            assert_eq!(
                limit.counts_addresses(),
                limit.setting().ends_with("_per_address"),
                "{limit:?}"
            );
        }
    }

    #[test]
    fn media_reads_are_the_only_exemption() {
        assert!(is_media_read(&Method::GET, "/media/sessions/x/seg/1.m4s"));
        assert!(is_media_read(&Method::HEAD, "/media/files/x"));
        assert!(!is_media_read(&Method::DELETE, "/media/sessions/x"));
        assert!(!is_media_read(&Method::GET, "/api/v1/media/x"));
        assert!(!is_media_read(&Method::POST, "/api/v1/playback/sessions"));
    }

    #[test]
    fn the_public_routes_come_from_the_document() {
        let public = public_paths();
        assert!(public.contains("/api/v1/auth/password"));
        assert!(public.contains("/api/v1/device-codes/token"));
        assert!(!public.contains("/api/v1/auth/session"));
        assert!(!public.contains("/api/v1/libraries"));
    }
}
