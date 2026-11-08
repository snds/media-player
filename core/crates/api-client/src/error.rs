//! What a call can fail with.

use crate::generated::Problem;
use crate::transport::{TransportError, TransportErrorKind};
use core_errors::{Entry, ErrorCode};
use std::fmt;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq)]
pub enum ApiError {
    /// No answer from the server, after any retries.
    Transport(TransportError),
    /// The server answered with a problem document. Branch on `problem.code`.
    Problem {
        status: u16,
        problem: Box<Problem>,
        /// The server's `Retry-After`, when it sent one.
        retry_after: Option<Duration>,
    },
    /// An error status without a readable problem document.
    Status { status: u16 },
    /// A success status the spec doesn't list for this call, or a body that doesn't match it.
    Unexpected { status: u16, detail: String },
    /// The call needs the access token and the client has none.
    NotSignedIn,
    /// A path parameter is empty, or the client asked for one the spec doesn't have.
    BadInput(String),
}

impl ApiError {
    /// The stable problem code, when the server sent one.
    pub fn code(&self) -> Option<&str> {
        match self {
            ApiError::Problem { problem, .. } => Some(&problem.code),
            _ => None,
        }
    }

    /// This error's code in the shared catalogue (CORE-080). Every kind maps to one: a server
    /// problem to its own code, or to `API.UNKNOWN_PROBLEM` when this build doesn't know it.
    pub fn error_code(&self) -> ErrorCode {
        match self {
            ApiError::Transport(e) => match e.kind {
                TransportErrorKind::Connect => ErrorCode::NetServerUnreachable,
                TransportErrorKind::Timeout => ErrorCode::NetTimedOut,
                TransportErrorKind::Broken => ErrorCode::NetConnectionBroken,
                TransportErrorKind::Unsupported => ErrorCode::NetAddressUnsupported,
            },
            ApiError::Problem { problem, .. } => ErrorCode::from_server(&problem.code),
            ApiError::Status { .. } => ErrorCode::ApiUnreadableError,
            ApiError::Unexpected { .. } => ErrorCode::ApiUnexpectedAnswer,
            ApiError::NotSignedIn => ErrorCode::ApiNotSignedIn,
            ApiError::BadInput(_) => ErrorCode::ApiBadInput,
        }
    }

    /// The catalogue entry: severity, whether retrying can help, and the fix.
    pub fn entry(&self) -> &'static Entry {
        self.error_code().entry()
    }

    /// Whether trying again can help. The server's own flag wins when it sent one.
    pub fn retryable(&self) -> bool {
        match self {
            ApiError::Problem { problem, .. } => problem.retryable,
            _ => self.entry().retryable,
        }
    }

    /// The catalogue code of each rejected field in a validation problem, with the field.
    pub fn field_codes(&self) -> Vec<(&str, ErrorCode)> {
        match self {
            ApiError::Problem { problem, .. } => problem
                .errors
                .iter()
                .flatten()
                .map(|e| (e.field.as_str(), ErrorCode::from_server(&e.code)))
                .collect(),
            _ => Vec::new(),
        }
    }
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ApiError::Transport(e) => write!(f, "no answer from the server ({e})"),
            ApiError::Problem {
                status, problem, ..
            } => write!(f, "{status} {}: {}", problem.code, problem.title),
            ApiError::Status { status } => write!(f, "the server answered {status}"),
            ApiError::Unexpected { status, detail } => {
                write!(f, "unexpected answer ({status}): {detail}")
            }
            ApiError::NotSignedIn => f.write_str("not signed in"),
            ApiError::BadInput(why) => write!(f, "bad input: {why}"),
        }
    }
}

impl std::error::Error for ApiError {}

impl From<TransportError> for ApiError {
    fn from(e: TransportError) -> ApiError {
        ApiError::Transport(e)
    }
}
