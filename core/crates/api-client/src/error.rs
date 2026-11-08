//! What a call can fail with.

use crate::generated::Problem;
use crate::transport::TransportError;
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
