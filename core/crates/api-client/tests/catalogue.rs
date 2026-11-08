//! Every `ApiError` maps to an entry in the shared error catalogue (CORE-080).
//!
//! `ApiError::error_code` matches every kind with no catch-all, so a new kind won't compile
//! until it has a code. These tests check each mapping is the right one.

use core_api_client::ApiError;
use core_api_client::generated::{FieldError, Problem};
use core_api_client::transport::{TransportError, TransportErrorKind};
use core_errors::{ErrorCode, FixAction, Severity, Source};

fn problem(code: &str, retryable: bool, fields: &[(&str, &str)]) -> ApiError {
    let errors = (!fields.is_empty()).then(|| {
        fields
            .iter()
            .map(|(field, code)| FieldError {
                field: (*field).to_owned(),
                code: (*code).to_owned(),
            })
            .collect()
    });
    ApiError::Problem {
        status: 400,
        problem: Box::new(Problem {
            code: code.to_owned(),
            correlation_id: "req_test".to_owned(),
            detail: None,
            errors,
            fix: None,
            params: None,
            retryable,
            status: 400,
            title: "A test problem.".to_owned(),
            r#type: "urn:mp-server:error:test".to_owned(),
        }),
        retry_after: None,
    }
}

#[test]
fn every_kind_without_a_server_code_has_its_own() {
    let transport = |kind| ApiError::Transport(TransportError::new(kind, "test"));
    let cases = [
        (
            transport(TransportErrorKind::Connect),
            ErrorCode::NetServerUnreachable,
        ),
        (
            transport(TransportErrorKind::Timeout),
            ErrorCode::NetTimedOut,
        ),
        (
            transport(TransportErrorKind::Broken),
            ErrorCode::NetConnectionBroken,
        ),
        (
            transport(TransportErrorKind::Unsupported),
            ErrorCode::NetAddressUnsupported,
        ),
        (
            ApiError::Status { status: 502 },
            ErrorCode::ApiUnreadableError,
        ),
        (
            ApiError::Unexpected {
                status: 200,
                detail: "test".to_owned(),
            },
            ErrorCode::ApiUnexpectedAnswer,
        ),
        (ApiError::NotSignedIn, ErrorCode::ApiNotSignedIn),
        (
            ApiError::BadInput("test".to_owned()),
            ErrorCode::ApiBadInput,
        ),
    ];
    for (error, code) in cases {
        assert_eq!(error.error_code(), code, "{error}");
        assert_eq!(error.entry().source, Source::Client, "{error}");
        assert_eq!(error.retryable(), code.entry().retryable, "{error}");
    }
    // The client's own codes are all used, so none is dead.
    let client_codes = core_errors::CATALOGUE
        .iter()
        .filter(|e| e.source == Source::Client)
        .count();
    assert_eq!(client_codes, 9, "8 kinds above and API.UNKNOWN_PROBLEM");
}

#[test]
fn a_server_problem_maps_to_its_own_code() {
    let e = problem("AUTH.TOKEN_REVOKED", false, &[]);
    assert_eq!(e.error_code(), ErrorCode::AuthTokenRevoked);
    assert_eq!(e.entry().severity, Severity::Blocking);
    assert_eq!(e.entry().fix, Some(FixAction::SignIn));
}

#[test]
fn an_unknown_problem_still_has_an_entry() {
    let e = problem("LIBRARY.FROM_A_NEWER_SERVER", true, &[]);
    assert_eq!(e.error_code(), ErrorCode::ApiUnknownProblem);
    assert!(e.entry().fix.is_some());
    // The server said it's worth trying again, and that wins over the catalogue.
    assert!(e.retryable());
    assert!(!ErrorCode::ApiUnknownProblem.entry().retryable);
}

#[test]
fn the_servers_retryable_flag_wins() {
    // The catalogue says SERVER.INTERNAL is retryable, but this answer says no.
    let e = problem("SERVER.INTERNAL", false, &[]);
    assert!(ErrorCode::ServerInternal.entry().retryable);
    assert!(!e.retryable());
}

#[test]
fn each_rejected_field_maps_too() {
    let e = problem(
        "REQUEST.INVALID",
        false,
        &[
            ("limit", "REQUEST.OUT_OF_RANGE"),
            ("folders[0]", "LIBRARY.FOLDER_NOT_ABSOLUTE"),
            ("x", "NOT.KNOWN_HERE"),
        ],
    );
    assert_eq!(
        e.field_codes(),
        [
            ("limit", ErrorCode::RequestOutOfRange),
            ("folders[0]", ErrorCode::LibraryFolderNotAbsolute),
            ("x", ErrorCode::ApiUnknownProblem),
        ]
    );
    assert!(ApiError::NotSignedIn.field_codes().is_empty());
}
