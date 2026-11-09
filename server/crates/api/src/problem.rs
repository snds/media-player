//! RFC 9457 problem documents, the only error format the JSON API uses (style guide section 6).
//!
//! Codes are listed here for now. The shared catalogue from CORE-080 replaces this list when the
//! core workspace provides it.

use std::collections::BTreeMap;

use axum::Json;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use mp_db::DbError;
use serde::Serialize;
use utoipa::ToSchema;

use crate::middleware::current_correlation_id;

/// An RFC 9457 problem document. Clients branch on `code`, never on the text.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[schema(example = json!({
    "type": "urn:mp-server:error:library-not-found",
    "title": "That library doesn't exist.",
    "status": 404,
    "code": "LIBRARY.NOT_FOUND",
    "retryable": false,
    "correlation_id": "req_01J9ZZZZZZZZZZZZZZZZZZZZZZ"
}))]
pub struct Problem {
    /// Identifies the problem type. A URN for now, because the product has no domain yet (DR-03).
    #[serde(rename = "type")]
    pub type_uri: String,
    /// Plain-language fallback text.
    pub title: String,
    /// The HTTP status, repeated.
    pub status: u16,
    /// The stable code that clients branch on.
    pub code: String,
    /// Whether trying again might work.
    pub retryable: bool,
    /// Links this response to the server's logs.
    pub correlation_id: String,
    /// The next step that would help, such as `sign_in` or `refresh`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
    /// Explanation for admins.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// For validation failures: which fields and why.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub errors: Vec<FieldError>,
    /// Values for the client's own translated message.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, String>,
}

/// One rejected field.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[schema(example = json!({"field": "limit", "code": "REQUEST.OUT_OF_RANGE"}))]
pub struct FieldError {
    /// The field or setting at fault.
    pub field: String,
    /// The stable code.
    pub code: String,
}

/// An error a handler can return.
#[derive(Debug, Clone)]
pub struct ApiError {
    status: StatusCode,
    code: &'static str,
    title: String,
    retryable: bool,
    errors: Vec<FieldError>,
    fix: Option<&'static str>,
    retry_after_secs: Option<u32>,
    /// Rarely set, so kept behind one pointer: an error travels in every `Result`.
    extra: Option<Box<Extra>>,
}

/// The parts of an [`ApiError`] few errors have.
#[derive(Debug, Clone, Default)]
struct Extra {
    detail: Option<String>,
    params: BTreeMap<String, String>,
}

impl ApiError {
    /// A new error with a status, a stable code and fallback text.
    pub fn new(status: StatusCode, code: &'static str, title: impl Into<String>) -> Self {
        Self {
            status,
            code,
            title: title.into(),
            retryable: false,
            errors: Vec::new(),
            fix: None,
            retry_after_secs: None,
            extra: None,
        }
    }

    /// Says what would help next.
    pub fn with_fix(mut self, fix: &'static str) -> Self {
        self.fix = Some(fix);
        self
    }

    /// Marks this as worth trying again.
    pub fn retryable(mut self) -> Self {
        self.retryable = true;
        self
    }

    /// Adds `Retry-After`, as every 429 must (style guide section 6).
    pub fn with_retry_after(mut self, seconds: u64) -> Self {
        self.retry_after_secs = Some(u32::try_from(seconds).unwrap_or(u32::MAX));
        self.retryable = true;
        self
    }

    /// Adds admin-only detail.
    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.extra.get_or_insert_default().detail = Some(detail.into());
        self
    }

    /// Adds a value for the client's own message, such as how many profiles a refusal concerns,
    /// so a client never has to read it out of the text.
    pub fn with_param(mut self, name: impl Into<String>, value: impl ToString) -> Self {
        self.extra
            .get_or_insert_default()
            .params
            .insert(name.into(), value.to_string());
        self
    }

    /// Adds a rejected field.
    pub fn with_field(mut self, field: impl Into<String>, code: impl Into<String>) -> Self {
        self.errors.push(FieldError {
            field: field.into(),
            code: code.into(),
        });
        self
    }

    /// A validation failure with one field.
    pub fn invalid_field(field: &str, code: &str, title: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, "REQUEST.INVALID", title).with_field(field, code)
    }

    /// Our bug or a failing dependency. The client learns nothing beyond the correlation ID.
    pub fn internal() -> Self {
        let mut error = Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "SERVER.INTERNAL",
            "Something went wrong on the server.",
        );
        error.retryable = true;
        error
    }

    /// The stable code, for unit tests.
    #[cfg(test)]
    pub(crate) fn code(&self) -> &'static str {
        self.code
    }

    /// The rejected fields, for unit tests.
    #[cfg(test)]
    pub(crate) fn field_errors(&self) -> &[FieldError] {
        &self.errors
    }
}

impl From<DbError> for ApiError {
    fn from(error: DbError) -> Self {
        tracing::error!(%error, "database error while handling a request");
        ApiError::internal()
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let slug = self.code.to_ascii_lowercase().replace(['.', '_'], "-");
        let extra = self.extra.map(|e| *e).unwrap_or_default();
        let problem = Problem {
            type_uri: format!("urn:mp-server:error:{slug}"),
            title: self.title,
            status: self.status.as_u16(),
            code: self.code.to_string(),
            retryable: self.retryable,
            correlation_id: current_correlation_id(),
            fix: self.fix.map(str::to_string),
            detail: extra.detail,
            errors: self.errors,
            params: extra.params,
        };
        let status = self.status;
        let mut response = (
            status,
            [(header::CONTENT_TYPE, "application/problem+json")],
            Json(problem),
        )
            .into_response();
        if let Some(seconds) = self.retry_after_secs {
            response
                .headers_mut()
                .insert(header::RETRY_AFTER, seconds.into());
        }
        if status == StatusCode::UNAUTHORIZED {
            response.headers_mut().insert(
                header::WWW_AUTHENTICATE,
                axum::http::HeaderValue::from_static("Bearer"),
            );
        }
        response
    }
}

pub(crate) async fn not_found() -> ApiError {
    ApiError::new(
        StatusCode::NOT_FOUND,
        "REQUEST.NOT_FOUND",
        "There's nothing at this address.",
    )
}

pub(crate) async fn method_not_allowed() -> ApiError {
    ApiError::new(
        StatusCode::METHOD_NOT_ALLOWED,
        "REQUEST.METHOD_NOT_ALLOWED",
        "This address doesn't support that method.",
    )
}
