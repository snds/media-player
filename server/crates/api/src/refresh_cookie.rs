//! The refresh token as an `HttpOnly` cookie, for browsers that ask for it (WEB-105, threat model
//! TOK-3).
//!
//! A web page can't keep a secret from its own scripts in storage, so a browser that sends
//! `X-Token-Transport: cookie` (or `session-cookie`) gets its refresh token as a cookie that script
//! can't read, and the JSON answer leaves the refresh token out. Native apps send no such header and
//! keep the token in the body, as before.
//!
//! - **The cookie.** `mp_refresh`, `HttpOnly; Secure; SameSite=Strict`, set twice: once for
//!   `Path=/api/v1/auth/refresh` and once for `Path=/api/v1/auth/sign-out`, so no other route ever
//!   receives it. Each refresh replaces both. `cookie` gives it `Max-Age` equal to the refresh token's
//!   life. `session-cookie` is the shared-computer choice: no `Max-Age` or `Expires`, so the browser
//!   drops it when it closes. Which one it is gets fixed at sign-in and kept by every refresh, so a
//!   page can't turn a shared-computer sign-in into a lasting one. The value says which: the token
//!   alone, or the token after `shared.`.
//! - **`Secure` on plain-HTTP `localhost`.** Always set. Browsers count `http://localhost` as a
//!   secure context and keep `Secure` cookies there (Chrome, Edge and Firefox do; Safari's handling
//!   has varied, so a Safari developer may need HTTPS). The server only binds to this computer until
//!   SRV-228 brings HTTPS, so there's no plain-HTTP remote case to weaken it for.
//! - **CSRF defence.** The cookie is read only when the request also carries `X-Token-Transport`. A
//!   page on another site can't add that header without a CORS preflight, and this server answers no
//!   preflight. On top of that, a request with the header must come from this origin: `Sec-Fetch-Site`,
//!   when sent, must be `same-origin`, and `Origin`, when sent, must name the `Host` the request went
//!   to. At least one of the two must be there, which every current browser sends on a `POST`. A
//!   refused request leaves the cookie alone, so another site can't sign anyone out either. Bearer
//!   tokens and refresh tokens in a body never pass through here, so native clients are unaffected.
//! - **Sign-in.** The same check applies when a sign-in asks for the cookie, which blocks signing a
//!   victim's browser into an attacker's account from another site.
//!
//! No line of the log holds a cookie: the request log carries the route pattern and status only.

use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use mp_auth::{AuthError, REFRESH_TOKEN_LIFE_SECS};

use crate::problem::ApiError;

/// The request header a browser sends to use the cookie. Its values are [`PERSISTENT`] and [`SHARED`].
pub(crate) const TRANSPORT_HEADER: &str = "x-token-transport";
/// Keep the cookie for the refresh token's life.
pub(crate) const PERSISTENT: &str = "cookie";
/// Shared computer: drop the cookie when the browser closes.
pub(crate) const SHARED: &str = "session-cookie";
/// The cookie's name.
pub(crate) const COOKIE_NAME: &str = "mp_refresh";
/// The only paths the cookie is sent to.
pub(crate) const COOKIE_PATHS: [&str; 2] = ["/api/v1/auth/refresh", "/api/v1/auth/sign-out"];
/// What marks a shared-computer cookie's value.
const SHARED_MARK: &str = "shared.";

/// How long the browser keeps the cookie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Keep {
    /// Until the refresh token runs out.
    UntilItRunsOut,
    /// Until the browser closes (the shared-computer choice).
    UntilTheBrowserCloses,
}

fn refused() -> ApiError {
    ApiError::new(
        StatusCode::FORBIDDEN,
        "AUTH.COOKIE_REFUSED",
        "This request can't use the sign-in cookie.",
    )
}

/// Whether this request asks for the cookie, and how it should be kept. `None` is a native client,
/// and nothing here applies to it. A request that asks but fails the same-origin checks is refused.
pub(crate) fn requested(headers: &HeaderMap) -> Result<Option<Keep>, ApiError> {
    let Some(value) = headers.get(TRANSPORT_HEADER) else {
        return Ok(None);
    };
    let keep = match value.to_str().map(str::trim) {
        Ok(v) if v.eq_ignore_ascii_case(PERSISTENT) => Keep::UntilItRunsOut,
        Ok(v) if v.eq_ignore_ascii_case(SHARED) => Keep::UntilTheBrowserCloses,
        _ => return Err(refused()),
    };
    if headers.get_all(TRANSPORT_HEADER).iter().count() != 1 {
        return Err(refused());
    }
    same_origin(headers)?;
    Ok(Some(keep))
}

/// `Sec-Fetch-Site` and `Origin` must both say this origin, when sent, and at least one must be sent.
fn same_origin(headers: &HeaderMap) -> Result<(), ApiError> {
    let one = |name: header::HeaderName| -> Result<Option<&str>, ApiError> {
        let mut values = headers.get_all(name).iter();
        match (values.next(), values.next()) {
            (None, _) => Ok(None),
            (Some(v), None) => v.to_str().map(Some).map_err(|_| refused()),
            _ => Err(refused()),
        }
    };
    let fetch_site = one(header::HeaderName::from_static("sec-fetch-site"))?;
    let origin = one(header::ORIGIN)?;
    if fetch_site.is_none() && origin.is_none() {
        return Err(refused());
    }
    if fetch_site.is_some_and(|site| !site.trim().eq_ignore_ascii_case("same-origin")) {
        return Err(refused());
    }
    if let Some(origin) = origin {
        let host = one(header::HOST)?.ok_or_else(refused)?;
        let authority = origin
            .trim()
            .split_once("://")
            .map(|(_, rest)| rest)
            .filter(|rest| !rest.is_empty() && !rest.contains('/'))
            .ok_or_else(refused)?;
        if !authority.eq_ignore_ascii_case(host.trim()) {
            return Err(refused());
        }
    }
    Ok(())
}

/// The refresh token in the request's cookie, and how its cookie is kept. Exactly one `mp_refresh`
/// must be there: a second one, which a cookie set for a wider path could add, makes it unusable.
pub(crate) fn read(headers: &HeaderMap) -> Result<(String, Keep), ApiError> {
    let mut found = None;
    for line in headers.get_all(header::COOKIE) {
        let line = line.to_str().map_err(|_| AuthError::TokenInvalid)?;
        for pair in line.split(';') {
            let Some((name, value)) = pair.trim().split_once('=') else {
                continue;
            };
            if name.trim() == COOKIE_NAME {
                if found.is_some() {
                    return Err(AuthError::TokenInvalid.into());
                }
                found = Some(value.trim());
            }
        }
    }
    let value = found.ok_or(AuthError::TokenInvalid)?;
    Ok(match value.strip_prefix(SHARED_MARK) {
        Some(token) => (token.to_owned(), Keep::UntilTheBrowserCloses),
        None => (value.to_owned(), Keep::UntilItRunsOut),
    })
}

fn cookie(value: &str, path: &str, max_age: Option<i64>) -> HeaderValue {
    let mut text = format!("{COOKIE_NAME}={value}; Path={path}; HttpOnly; Secure; SameSite=Strict");
    if let Some(secs) = max_age {
        text.push_str(&format!("; Max-Age={secs}"));
    }
    // A token is letters, digits and `_`, so this never fails.
    HeaderValue::from_str(&text).expect("a cookie made of token characters")
}

/// The `Set-Cookie` values that hand a browser this refresh token, one per path.
pub(crate) fn set(token: &str, keep: Keep) -> Vec<HeaderValue> {
    let (value, max_age) = match keep {
        Keep::UntilItRunsOut => (token.to_owned(), Some(REFRESH_TOKEN_LIFE_SECS)),
        Keep::UntilTheBrowserCloses => (format!("{SHARED_MARK}{token}"), None),
    };
    COOKIE_PATHS
        .iter()
        .map(|path| cookie(&value, path, max_age))
        .collect()
}

/// The `Set-Cookie` values that make a browser forget the cookie on both paths.
pub(crate) fn clear() -> Vec<HeaderValue> {
    COOKIE_PATHS
        .iter()
        .map(|path| cookie("", path, Some(0)))
        .collect()
}

/// Adds these `Set-Cookie` values to a response, and keeps it out of every cache.
pub(crate) fn with(response: impl IntoResponse, cookies: Vec<HeaderValue>) -> Response {
    let mut response = response.into_response();
    let headers = response.headers_mut();
    for value in cookies {
        headers.append(header::SET_COOKIE, value);
    }
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in pairs {
            map.append(
                header::HeaderName::from_bytes(name.as_bytes()).unwrap(),
                HeaderValue::from_str(value).unwrap(),
            );
        }
        map
    }

    const HOST: (&str, &str) = ("host", "127.0.0.1:8096");
    const ORIGIN: (&str, &str) = ("origin", "http://127.0.0.1:8096");

    #[test]
    fn no_header_is_a_native_client() {
        assert_eq!(requested(&headers(&[HOST])).unwrap(), None);
    }

    #[test]
    fn the_header_value_picks_how_the_cookie_is_kept() {
        let ask = |v| requested(&headers(&[HOST, ORIGIN, ("x-token-transport", v)]));
        assert_eq!(ask("cookie").unwrap(), Some(Keep::UntilItRunsOut));
        assert_eq!(
            ask("Session-Cookie").unwrap(),
            Some(Keep::UntilTheBrowserCloses)
        );
        assert!(ask("body").is_err());
        assert!(ask("").is_err());
    }

    #[test]
    fn only_this_origin_may_ask() {
        let t = ("x-token-transport", "cookie");
        let fine = [
            vec![HOST, ORIGIN, t],
            vec![HOST, ("sec-fetch-site", "same-origin"), t],
            vec![HOST, ORIGIN, ("sec-fetch-site", "same-origin"), t],
            vec![HOST, ("origin", "HTTP://127.0.0.1:8096"), t],
        ];
        for case in fine {
            assert!(requested(&headers(&case)).is_ok(), "{case:?}");
        }
        let refused = [
            // Neither signal: a browser always sends one on a POST.
            vec![HOST, t],
            vec![HOST, ("origin", "http://evil.example"), t],
            vec![HOST, ("origin", "http://127.0.0.1:9999"), t],
            vec![HOST, ("origin", "http://127.0.0.1:8096.evil.example"), t],
            vec![HOST, ("origin", "null"), t],
            vec![HOST, ("origin", "http://127.0.0.1:8096/path"), t],
            vec![HOST, ORIGIN, ("sec-fetch-site", "same-site"), t],
            vec![HOST, ORIGIN, ("sec-fetch-site", "cross-site"), t],
            vec![HOST, ORIGIN, ("sec-fetch-site", "none"), t],
            vec![HOST, ("sec-fetch-site", "cross-site"), t],
            vec![ORIGIN, t],
            vec![HOST, ORIGIN, ORIGIN, t],
            vec![HOST, ORIGIN, t, t],
        ];
        for case in refused {
            assert!(requested(&headers(&case)).is_err(), "{case:?}");
        }
    }

    #[test]
    fn the_cookie_is_read_once_and_says_how_it_is_kept() {
        let read_from = |c: &str| read(&headers(&[("cookie", c)]));
        assert_eq!(
            read_from("a=1; mp_refresh=mpr_x; b=2").unwrap(),
            ("mpr_x".to_owned(), Keep::UntilItRunsOut)
        );
        assert_eq!(
            read_from("mp_refresh=shared.mpr_x").unwrap(),
            ("mpr_x".to_owned(), Keep::UntilTheBrowserCloses)
        );
        assert!(read_from("mp_refresh=mpr_x; mp_refresh=mpr_y").is_err());
        assert!(read_from("other=mpr_x").is_err());
        assert!(read(&headers(&[])).is_err());
    }

    #[test]
    fn cookies_are_http_only_secure_strict_and_on_two_paths() {
        let lasting = set("mpr_x", Keep::UntilItRunsOut);
        assert_eq!(
            lasting[0],
            "mp_refresh=mpr_x; Path=/api/v1/auth/refresh; HttpOnly; Secure; SameSite=Strict; Max-Age=7776000"
        );
        assert_eq!(
            lasting[1],
            "mp_refresh=mpr_x; Path=/api/v1/auth/sign-out; HttpOnly; Secure; SameSite=Strict; Max-Age=7776000"
        );
        let shared = set("mpr_x", Keep::UntilTheBrowserCloses);
        for value in &shared {
            let text = value.to_str().unwrap();
            assert!(
                !text.contains("Max-Age") && !text.contains("Expires"),
                "{text}"
            );
            assert!(text.starts_with("mp_refresh=shared.mpr_x;"), "{text}");
        }
        for value in clear() {
            assert!(value.to_str().unwrap().ends_with("Max-Age=0"));
        }
    }
}
