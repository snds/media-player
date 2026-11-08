//! Silent refresh (CORE-024), against the shared fake server: an expired access token is
//! refreshed once and the call sent once more; many callers at once cause one refresh; a
//! refused refresh is told to the keeper once and ends every later call with no request; the
//! new refresh token goes only to the keeper.

use core_api_client::{ApiClient, ApiError, PlainHttp, Refresher, TokenKeeper, TokenRefresher};
use core_errors::ErrorCode;
use core_sim_server::{Conditions, Scenario, SimServer, kept_tokens};
use std::sync::{Arc, Barrier, Mutex};
use std::time::Duration;

/// A keeper in memory, that writes down what it was told.
#[derive(Default)]
struct Kept {
    refresh: Mutex<Option<String>>,
    /// Every pair a refresh gave, in order.
    pairs: Mutex<Vec<(String, String)>>,
    refused: Mutex<Vec<ErrorCode>>,
    /// When set, keeping a new refresh token fails.
    cant_keep: std::sync::atomic::AtomicBool,
}

/// The refresher owns its keeper; the test keeps a handle on what it wrote down.
struct Keeper(Arc<Kept>);

impl Kept {
    fn refresh_token(&self) -> Option<String> {
        self.refresh.lock().unwrap().clone()
    }
}

impl TokenKeeper for Keeper {
    fn refresh_token(&self) -> Option<String> {
        self.0.refresh_token()
    }

    fn refreshed(&self, access: &str, refresh: &str) -> Result<(), String> {
        let kept = &self.0;
        kept.pairs
            .lock()
            .unwrap()
            .push((access.to_owned(), refresh.to_owned()));
        if kept.cant_keep.load(std::sync::atomic::Ordering::SeqCst) {
            return Err("the keychain is locked".to_owned());
        }
        *kept.refresh.lock().unwrap() = Some(refresh.to_owned());
        Ok(())
    }

    fn refused(&self, error: &ApiError) {
        self.0.refused.lock().unwrap().push(error.error_code());
    }
}

/// A client signed in with the kept access token, refreshing through a keeper that holds the
/// kept refresh token.
fn signed_in(
    sim: &SimServer,
) -> (
    Arc<ApiClient<PlainHttp>>,
    Arc<TokenRefresher<PlainHttp>>,
    Arc<Kept>,
) {
    let (access, refresh) = kept_tokens();
    let kept = Arc::new(Kept::default());
    *kept.refresh.lock().unwrap() = Some(refresh);
    let refresher = Arc::new(TokenRefresher::new(
        ApiClient::new(sim.url(), PlainHttp::default()),
        Box::new(Keeper(Arc::clone(&kept))),
    ));
    refresher.use_token(&access);
    let client = Arc::new(ApiClient::new(sim.url(), PlainHttp::default()));
    client.set_access_token(Some(access));
    client.set_refresher(Some(Arc::clone(&refresher) as Arc<dyn Refresher>));
    (client, refresher, kept)
}

fn refreshes(sim: &SimServer) -> usize {
    sim.seen()
        .iter()
        .filter(|s| s.method == "POST" && s.target == "/api/v1/auth/refresh")
        .count()
}

fn sessions(sim: &SimServer) -> usize {
    sim.seen()
        .iter()
        .filter(|s| s.target == "/api/v1/auth/session")
        .count()
}

#[test]
fn an_expired_token_is_refreshed_once_and_the_call_sent_once_more() {
    let sim = SimServer::start(Scenario::TokenExpired, Conditions::none());
    let (client, refresher, kept) = signed_in(&sim);
    assert!(
        client.session().is_ok(),
        "the call succeeds after a refresh"
    );
    assert_eq!(refreshes(&sim), 1);
    assert_eq!(sessions(&sim), 2, "the first try, and one more");
    assert_eq!(refresher.granted(), 1);
    let pairs = kept.pairs.lock().unwrap().clone();
    assert_eq!(pairs.len(), 1);
    // The client uses the new access token, and the keeper holds the new refresh token.
    assert_eq!(client.access_token(), Some(pairs[0].0.clone()));
    assert_eq!(kept.refresh_token(), Some(pairs[0].1.clone()));
    assert_ne!(kept.refresh_token(), Some(kept_tokens().1));
    // Calls after it need no refresh.
    assert!(client.list_libraries(None, None).is_ok());
    assert_eq!(refreshes(&sim), 1);
    assert!(sim.violations().is_empty(), "{:?}", sim.violations());
}

/// Hands back the kept access token, which the fake treats as expired, as if a refresh had
/// given one that ran out at once.
struct GivesAnExpiredOne;

impl Refresher for GivesAnExpiredOne {
    fn fresh_token(&self, _: Option<&str>) -> Result<String, ApiError> {
        Ok(kept_tokens().0)
    }
}

#[test]
fn a_call_that_still_fails_after_the_refresh_is_not_sent_a_third_time() {
    let sim = SimServer::start(Scenario::TokenExpired, Conditions::none());
    let client = ApiClient::new(sim.url(), PlainHttp::default());
    client.set_access_token(Some(kept_tokens().0));
    client.set_refresher(Some(Arc::new(GivesAnExpiredOne)));
    let e = client.session().unwrap_err();
    assert_eq!(e.error_code(), ErrorCode::AuthTokenExpired);
    assert_eq!(sessions(&sim), 2, "the first try, and one more");
}

#[test]
fn many_callers_at_once_cause_one_refresh() {
    const CALLERS: usize = 8;
    // A slow server, so every caller sends the expired token before the first refresh ends.
    let sim = SimServer::start(
        Scenario::TokenExpired,
        Conditions::none().with_latency(Duration::from_millis(60), Duration::ZERO),
    );
    let (client, refresher, kept) = signed_in(&sim);
    // A second client for the same server, sharing the refresher, as the core's progress
    // reports do.
    let other = Arc::new(ApiClient::new(sim.url(), PlainHttp::default()));
    other.set_access_token(Some(kept_tokens().0));
    other.set_refresher(Some(Arc::clone(&refresher) as Arc<dyn Refresher>));
    let start = Arc::new(Barrier::new(CALLERS));
    let callers: Vec<_> = (0..CALLERS)
        .map(|n| {
            let client = if n % 2 == 0 {
                Arc::clone(&client)
            } else {
                Arc::clone(&other)
            };
            let start = Arc::clone(&start);
            std::thread::spawn(move || {
                start.wait();
                client.session().map(|_| ())
            })
        })
        .collect();
    for caller in callers {
        assert_eq!(caller.join().unwrap(), Ok(()));
    }
    assert_eq!(refreshes(&sim), 1, "one refresh for {CALLERS} callers");
    assert_eq!(refresher.granted(), 1);
    assert_eq!(kept.pairs.lock().unwrap().len(), 1);
    assert!(
        kept.refused.lock().unwrap().is_empty(),
        "nothing was reused"
    );
    assert!(sim.violations().is_empty(), "{:?}", sim.violations());
}

#[test]
fn a_refused_refresh_is_told_once_and_ends_every_later_call_with_no_request() {
    let sim = SimServer::start(Scenario::TokenExpired, Conditions::none());
    sim.api.revoke_refresh_tokens();
    let (client, _, kept) = signed_in(&sim);
    let e = client.session().unwrap_err();
    assert_eq!(e.error_code(), ErrorCode::AuthTokenRevoked);
    assert_eq!(*kept.refused.lock().unwrap(), [ErrorCode::AuthTokenRevoked]);
    assert_eq!(refreshes(&sim), 1);
    let before = sim.seen().len();
    for _ in 0..3 {
        let e = client.list_libraries(None, None).unwrap_err();
        assert_eq!(e.error_code(), ErrorCode::AuthTokenRevoked);
    }
    assert_eq!(
        refreshes(&sim),
        1,
        "a refused refresh token is never sent again"
    );
    assert_eq!(kept.refused.lock().unwrap().len(), 1, "told once");
    // Each later call still goes out once with the old token, and stops at its answer.
    assert_eq!(sim.seen().len(), before + 3);
}

#[test]
fn a_refresh_that_gets_no_answer_keeps_the_sign_in_for_the_next_try() {
    let sim = SimServer::start(Scenario::TokenExpired, Conditions::none());
    let (client, _, kept) = signed_in(&sim);
    // A refresher whose own client points nowhere: the refresh gets no answer.
    let nowhere = Arc::new(TokenRefresher::new(
        ApiClient::new(&core_sim_server::closed_address(), PlainHttp::default()),
        Box::new(Keeper(Arc::clone(&kept))),
    ));
    nowhere.use_token(&kept_tokens().0);
    client.set_refresher(Some(Arc::clone(&nowhere) as Arc<dyn Refresher>));
    let e = client.session().unwrap_err();
    assert_eq!(e.error_code(), ErrorCode::NetServerUnreachable);
    assert!(kept.refused.lock().unwrap().is_empty(), "not a refusal");
    assert_eq!(
        kept.refresh_token(),
        Some(kept_tokens().1),
        "kept as it was"
    );
    // The server answers again: the same refresh token works.
    let (_, refresher, _) = signed_in(&sim);
    client.set_refresher(Some(refresher as Arc<dyn Refresher>));
    assert!(client.session().is_ok());
}

#[test]
fn a_refresh_token_the_keeper_cant_keep_is_used_from_memory_and_never_sent_twice() {
    let sim = SimServer::start(Scenario::TokenExpired, Conditions::none());
    let (client, refresher, kept) = signed_in(&sim);
    kept.cant_keep
        .store(true, std::sync::atomic::Ordering::SeqCst);
    assert!(client.session().is_ok());
    // The keeper still holds the old, used one. Run the new access token out too.
    assert_eq!(kept.refresh_token(), Some(kept_tokens().1));
    sim.api.expire_access_tokens();
    assert!(client.session().is_ok(), "refreshed with the one in memory");
    assert_eq!(refresher.granted(), 2);
    assert!(
        kept.refused.lock().unwrap().is_empty(),
        "the used one wasn't sent"
    );
}

#[test]
fn with_no_token_the_first_call_refreshes_and_without_a_refresher_it_is_not_signed_in() {
    let sim = SimServer::start(Scenario::SignedIn, Conditions::none());
    // After a restart: the keeper has the refresh token, and nothing else is known.
    let kept = Arc::new(Kept::default());
    *kept.refresh.lock().unwrap() = Some(kept_tokens().1);
    let refresher = Arc::new(TokenRefresher::new(
        ApiClient::new(sim.url(), PlainHttp::default()),
        Box::new(Keeper(Arc::clone(&kept))),
    ));
    let client = ApiClient::new(sim.url(), PlainHttp::default());
    client.set_refresher(Some(refresher as Arc<dyn Refresher>));
    assert!(client.session().is_ok(), "the kept refresh token signs in");
    assert_eq!(refreshes(&sim), 1);
    assert_eq!(sessions(&sim), 1, "no try went out without a token");
    let plain = ApiClient::new(sim.url(), PlainHttp::default());
    assert_eq!(plain.session().unwrap_err(), ApiError::NotSignedIn);
}

#[test]
fn a_keeper_with_nothing_kept_leaves_the_expired_answer_as_it_was() {
    let sim = SimServer::start(Scenario::TokenExpired, Conditions::none());
    let (client, _, kept) = signed_in(&sim);
    *kept.refresh.lock().unwrap() = None;
    let e = client.session().unwrap_err();
    assert_eq!(e.error_code(), ErrorCode::AuthTokenExpired);
    assert_eq!(refreshes(&sim), 0);
}
