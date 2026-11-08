//! When to try a request again, and how long to wait (CORE-021).
//!
//! The rules, in order. The full text is in `core/docs/api-client.md`.
//!
//! 1. Never more than [`RetryPolicy::max_attempts`] tries in all.
//! 2. No connection made (`Connect`): retry any method, because nothing reached the server.
//! 3. A `429` or `503` with a problem the server marks `retryable`: retry any method. The
//!    server refused before doing any work, so a `POST` can't run twice.
//! 4. A timeout, a broken connection, or a `500`, `502`, `503` or `504`: retry only methods
//!    that are safe to repeat (`GET`, `HEAD`, `PUT`, `DELETE`). A `POST` may already have run.
//! 5. A problem with `retryable: false` is never retried, whatever its status.
//! 6. The wait is "full jitter": a random time between zero and
//!    `min(max_delay, base_delay * 2^retry)`. A `Retry-After` in seconds replaces it, unless
//!    it's longer than [`RetryPolicy::max_retry_after`], when the client stops and reports it.

use crate::transport::{HttpResponse, TransportError, TransportErrorKind};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RetryPolicy {
    /// Tries in all, the first one included. 1 means never retry.
    pub max_attempts: u32,
    pub base_delay: Duration,
    pub max_delay: Duration,
    /// The longest `Retry-After` the client will wait for. Longer, and it gives up at once.
    pub max_retry_after: Duration,
    /// For one try, from connecting to the last byte of the answer.
    pub request_timeout: Duration,
}

impl Default for RetryPolicy {
    fn default() -> RetryPolicy {
        RetryPolicy {
            max_attempts: 3,
            base_delay: Duration::from_millis(250),
            max_delay: Duration::from_secs(4),
            max_retry_after: Duration::from_secs(10),
            request_timeout: Duration::from_secs(15),
        }
    }
}

/// Whether a method can be sent twice with the same effect as once (RFC 9110 section 9.2.2).
pub fn is_idempotent(method: &str) -> bool {
    matches!(method, "GET" | "HEAD" | "PUT" | "DELETE" | "OPTIONS")
}

/// What the client does after one try.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    /// Use this answer, or this error, as it is.
    Stop,
    /// Wait, then try again.
    RetryAfter(Duration),
    /// The server asked for a longer wait than the policy allows.
    WaitTooLong(Duration),
}

/// A source of random numbers in `0..=max`. Tests pass a fixed one.
pub trait Jitter: Send + Sync {
    fn pick(&self, max_ms: u64) -> u64;
}

/// Something that waits. Tests pass one that records instead of sleeping.
pub trait Sleeper: Send + Sync {
    fn sleep(&self, how_long: Duration);
}

/// Waits with the thread.
#[derive(Clone, Copy, Debug, Default)]
pub struct ThreadSleeper;

impl Sleeper for ThreadSleeper {
    fn sleep(&self, how_long: Duration) {
        std::thread::sleep(how_long);
    }
}

/// A small xorshift generator, seeded from the clock. Jitter only spreads retries out, so it
/// needs no cryptographic strength.
#[derive(Debug)]
pub struct ClockJitter {
    state: std::sync::Mutex<u64>,
}

impl Default for ClockJitter {
    fn default() -> ClockJitter {
        // WebAssembly in a browser has no system clock: `SystemTime::now` panics there, so a
        // client couldn't even be made. Jitter only spreads retries out, so a fixed seed does.
        if cfg!(target_arch = "wasm32") {
            return ClockJitter {
                state: std::sync::Mutex::new(0x9e37_79b9_7f4a_7c15),
            };
        }
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0x9e37_79b9_7f4a_7c15, |d| d.as_nanos() as u64)
            | 1;
        ClockJitter {
            state: std::sync::Mutex::new(seed),
        }
    }
}

impl Jitter for ClockJitter {
    fn pick(&self, max_ms: u64) -> u64 {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        *s ^= *s << 13;
        *s ^= *s >> 7;
        *s ^= *s << 17;
        if max_ms == u64::MAX {
            *s
        } else {
            *s % (max_ms + 1)
        }
    }
}

impl RetryPolicy {
    /// The jittered wait before retry number `retry` (0 for the first retry).
    pub fn backoff(&self, retry: u32, jitter: &dyn Jitter) -> Duration {
        let base = self.base_delay.as_millis() as u64;
        let cap = self.max_delay.as_millis() as u64;
        let ceiling = base.saturating_mul(1u64 << retry.min(32)).min(cap);
        Duration::from_millis(jitter.pick(ceiling))
    }

    /// After try number `attempt` (1 for the first) failed below HTTP.
    pub fn after_error(
        &self,
        method: &str,
        attempt: u32,
        error: &TransportError,
        jitter: &dyn Jitter,
    ) -> Next {
        if attempt >= self.max_attempts {
            return Next::Stop;
        }
        let may_retry = match error.kind {
            TransportErrorKind::Connect => true,
            TransportErrorKind::Timeout | TransportErrorKind::Broken => is_idempotent(method),
            TransportErrorKind::Unsupported => false,
        };
        if may_retry {
            Next::RetryAfter(self.backoff(attempt - 1, jitter))
        } else {
            Next::Stop
        }
    }

    /// After try number `attempt` got an answer. `retryable` is the problem's own flag, if
    /// the answer was a problem document.
    pub fn after_response(
        &self,
        method: &str,
        attempt: u32,
        response: &HttpResponse,
        retryable: Option<bool>,
        jitter: &dyn Jitter,
    ) -> Next {
        if attempt >= self.max_attempts || retryable == Some(false) {
            return Next::Stop;
        }
        let may_retry = match response.status {
            429 => retryable == Some(true),
            503 => retryable == Some(true) || is_idempotent(method),
            500 | 502 | 504 => is_idempotent(method),
            _ => false,
        };
        if !may_retry {
            return Next::Stop;
        }
        match retry_after(response) {
            Some(wait) if wait > self.max_retry_after => Next::WaitTooLong(wait),
            Some(wait) => Next::RetryAfter(wait),
            None => Next::RetryAfter(self.backoff(attempt - 1, jitter)),
        }
    }
}

/// `Retry-After` in whole seconds. The HTTP-date form isn't used by our server, so it's
/// ignored, and the client falls back to its own backoff.
pub fn retry_after(response: &HttpResponse) -> Option<Duration> {
    response
        .header("retry-after")
        .and_then(|v| v.trim().parse::<u64>().ok())
        .map(Duration::from_secs)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Max;
    impl Jitter for Max {
        fn pick(&self, max_ms: u64) -> u64 {
            max_ms
        }
    }

    fn answer(status: u16, retry_after: Option<&str>) -> HttpResponse {
        HttpResponse {
            status,
            headers: retry_after
                .map(|v| vec![("retry-after".to_owned(), v.to_owned())])
                .unwrap_or_default(),
            body: vec![],
        }
    }

    #[test]
    fn backoff_doubles_up_to_the_cap() {
        let p = RetryPolicy::default();
        let waits: Vec<u128> = (0..6).map(|n| p.backoff(n, &Max).as_millis()).collect();
        assert_eq!(waits, [250, 500, 1000, 2000, 4000, 4000]);
        assert_eq!(p.backoff(200, &Max), p.max_delay);
    }

    #[test]
    fn clock_jitter_stays_in_range() {
        let j = ClockJitter::default();
        assert!((0..1000).all(|_| j.pick(7) <= 7));
        assert_eq!(j.pick(0), 0);
    }

    #[test]
    fn a_post_is_only_retried_when_nothing_ran() {
        let p = RetryPolicy::default();
        let timeout = TransportError::new(TransportErrorKind::Timeout, "slow");
        let refused = TransportError::new(TransportErrorKind::Connect, "refused");
        assert_eq!(p.after_error("POST", 1, &timeout, &Max), Next::Stop);
        assert!(matches!(
            p.after_error("POST", 1, &refused, &Max),
            Next::RetryAfter(_)
        ));
        assert!(matches!(
            p.after_error("GET", 1, &timeout, &Max),
            Next::RetryAfter(_)
        ));
        assert_eq!(
            p.after_response("POST", 1, &answer(500, None), None, &Max),
            Next::Stop
        );
        assert_eq!(
            p.after_response("POST", 1, &answer(502, None), None, &Max),
            Next::Stop
        );
        assert_eq!(
            p.after_response("POST", 1, &answer(503, Some("2")), Some(true), &Max),
            Next::RetryAfter(Duration::from_secs(2))
        );
        assert_eq!(
            p.after_response("POST", 1, &answer(429, Some("1")), None, &Max),
            Next::Stop
        );
    }

    #[test]
    fn retryable_false_and_the_attempt_limit_always_stop() {
        let p = RetryPolicy::default();
        assert_eq!(
            p.after_response("GET", 1, &answer(503, None), Some(false), &Max),
            Next::Stop
        );
        assert_eq!(
            p.after_response("GET", 3, &answer(503, None), None, &Max),
            Next::Stop
        );
        let refused = TransportError::new(TransportErrorKind::Connect, "refused");
        assert_eq!(p.after_error("GET", 3, &refused, &Max), Next::Stop);
        assert_eq!(
            p.after_response("GET", 1, &answer(404, None), None, &Max),
            Next::Stop
        );
    }

    #[test]
    fn a_long_retry_after_is_reported_not_waited_for() {
        let p = RetryPolicy::default();
        assert_eq!(
            p.after_response("GET", 1, &answer(503, Some("60")), Some(true), &Max),
            Next::WaitTooLong(Duration::from_secs(60))
        );
        // A date isn't read, so the client's own backoff is used.
        assert_eq!(
            p.after_response(
                "GET",
                2,
                &answer(503, Some("Wed, 21 Oct 2026 07:28:00 GMT")),
                None,
                &Max
            ),
            Next::RetryAfter(Duration::from_millis(500))
        );
    }
}
