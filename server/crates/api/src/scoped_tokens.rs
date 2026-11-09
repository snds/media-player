//! Which routes each scope of a scoped token opens (SRV-221). The one list.
//!
//! A scoped token passes only on a route listed here for one of its scopes ([`opens`], checked in
//! `authn` before any handler runs). On a listed route the handler's own checks still apply, and a
//! scoped token passes those only with a permission its scopes grant (`mp_auth::TokenScope::grants`),
//! as its account and profile, with their ceiling, libraries and time windows. So both lists have to
//! agree for anything to happen, and a route nobody listed is closed to every scoped token.
//!
//! The API document is written from this list: each route here lists the `scoped_token` scheme, and
//! names the scope that opens it in `x-token-scope`, and no other route does ([`document_scopes`]).
//! OpenAPI allows scopes in a security requirement only for OAuth, so the scope goes in that field.

use axum::http::Method;
use mp_auth::{TokenScope, TokenScopes};

/// The name of the security scheme for scoped tokens.
pub(crate) const SCOPED_TOKEN_SCHEME: &str = "scoped_token";

/// Every route a scoped token may call: the scope that opens it, the method and the route as the
/// router writes it. Reading only, except starting a scan.
pub(crate) const ROUTES: &[(TokenScope, &str, &str)] = &[
    (TokenScope::LibraryRead, "GET", "/api/v1/libraries"),
    (
        TokenScope::LibraryRead,
        "GET",
        "/api/v1/libraries/{library_id}",
    ),
    (
        TokenScope::LibraryRead,
        "GET",
        "/api/v1/libraries/{library_id}/items",
    ),
    (TokenScope::LibraryRead, "GET", "/api/v1/items/{item_id}"),
    (TokenScope::LibraryRead, "GET", "/api/v1/search"),
    (
        TokenScope::LibraryScan,
        "POST",
        "/api/v1/libraries/{library_id}/scan",
    ),
    (TokenScope::LibraryScan, "GET", "/api/v1/jobs/{job_id}"),
    (
        TokenScope::PlaybackRead,
        "GET",
        "/api/v1/admin/playback-sessions",
    ),
];

/// Whether one of these scopes opens this route. `HEAD` counts as `GET`.
pub(crate) fn opens(scopes: &TokenScopes, method: &Method, route: &str) -> bool {
    let method = if method == Method::HEAD {
        "GET"
    } else {
        method.as_str()
    };
    ROUTES
        .iter()
        .any(|(scope, m, r)| *m == method && *r == route && scopes.contains(*scope))
}

/// The operation field that names the scope opening a route.
pub(crate) const TOKEN_SCOPE_FIELD: &str = "x-token-scope";

/// Adds the `scoped_token` scheme, and its scope in [`TOKEN_SCOPE_FIELD`], to each route on the list. A route the list names
/// that the document doesn't have is a mistake in the list, so it fails the build's own document test.
pub(crate) fn document_scopes(mut doc: utoipa::openapi::OpenApi) -> utoipa::openapi::OpenApi {
    use utoipa::openapi::security::SecurityRequirement;
    for (scope, method, route) in ROUTES {
        let Some(item) = doc.paths.paths.get_mut(*route) else {
            continue;
        };
        let operation = match *method {
            "GET" => item.get.as_mut(),
            "POST" => item.post.as_mut(),
            _ => None,
        };
        if let Some(operation) = operation {
            operation
                .security
                .get_or_insert_default()
                .push(SecurityRequirement::new(
                    SCOPED_TOKEN_SCHEME,
                    Vec::<String>::new(),
                ));
            operation
                .extensions
                .get_or_insert_default()
                .insert(TOKEN_SCOPE_FIELD.to_owned(), scope.as_str().into());
        }
    }
    doc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scope_opens_only_its_own_routes_and_head_reads_as_get() {
        let read = TokenScopes::new([TokenScope::LibraryRead]).unwrap();
        assert!(opens(&read, &Method::GET, "/api/v1/libraries"));
        assert!(opens(&read, &Method::HEAD, "/api/v1/items/{item_id}"));
        assert!(!opens(&read, &Method::POST, "/api/v1/libraries"));
        assert!(!opens(
            &read,
            &Method::POST,
            "/api/v1/libraries/{library_id}/scan"
        ));
        assert!(!opens(
            &read,
            &Method::GET,
            "/api/v1/admin/playback-sessions"
        ));
        let scan = TokenScopes::new([TokenScope::LibraryScan]).unwrap();
        assert!(opens(
            &scan,
            &Method::POST,
            "/api/v1/libraries/{library_id}/scan"
        ));
        assert!(!opens(&scan, &Method::GET, "/api/v1/libraries"));
    }

    #[test]
    fn every_scope_opens_something() {
        for scope in TokenScope::ALL {
            assert!(ROUTES.iter().any(|(s, _, _)| *s == scope), "{scope:?}");
        }
    }
}
