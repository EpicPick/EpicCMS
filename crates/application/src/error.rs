//! Application errors and their Problem Details representation.
use epiccms_domain::ValidationIssue;
use epiccms_shared_contracts::Problem;

pub type AppResult<T> = Result<T, AppError>;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("authentication required: {0}")]
    Unauthorized(String),
    #[error("forbidden: {0}")]
    Forbidden(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("bad request: {0}")]
    BadRequest(String),
    #[error("validation failed")]
    Validation(Vec<ValidationIssue>),
    #[error("conflict: {message}")]
    Conflict {
        message: String,
        current_version: Option<i32>,
    },
    #[error("precondition failed: {message}")]
    PreconditionFailed {
        message: String,
        current_version: Option<i32>,
    },
    #[error("payload too large: {0}")]
    PayloadTooLarge(String),
    #[error("unsupported media type: {0}")]
    UnsupportedMedia(String),
    #[error("rate limited")]
    RateLimited,
    #[error("quota exceeded: {0}")]
    QuotaExceeded(String),
    #[error("service unavailable: {0}")]
    Unavailable(String),
    #[error("internal error")]
    Internal(String),
}

impl AppError {
    pub fn not_found(what: &str) -> Self {
        AppError::NotFound(format!("{what} not found"))
    }
    pub fn bad(msg: impl Into<String>) -> Self {
        AppError::BadRequest(msg.into())
    }
    pub fn forbidden(msg: impl Into<String>) -> Self {
        AppError::Forbidden(msg.into())
    }
    pub fn conflict(msg: impl Into<String>) -> Self {
        AppError::Conflict {
            message: msg.into(),
            current_version: None,
        }
    }
    pub fn invalid(path: &str, code: &str, message: impl Into<String>) -> Self {
        AppError::Validation(vec![ValidationIssue::new(path, code, message)])
    }

    pub fn status(&self) -> u16 {
        match self {
            AppError::Unauthorized(_) => 401,
            AppError::Forbidden(_) => 403,
            AppError::NotFound(_) => 404,
            AppError::BadRequest(_) => 400,
            AppError::Validation(_) => 422,
            AppError::Conflict { .. } => 409,
            AppError::PreconditionFailed { .. } => 412,
            AppError::PayloadTooLarge(_) => 413,
            AppError::UnsupportedMedia(_) => 415,
            AppError::RateLimited | AppError::QuotaExceeded(_) => 429,
            AppError::Unavailable(_) => 503,
            AppError::Internal(_) => 500,
        }
    }

    pub fn code(&self) -> &'static str {
        match self {
            AppError::Unauthorized(_) => "unauthorized",
            AppError::Forbidden(_) => "forbidden",
            AppError::NotFound(_) => "not-found",
            AppError::BadRequest(_) => "bad-request",
            AppError::Validation(_) => "validation-failed",
            AppError::Conflict { .. } => "conflict",
            AppError::PreconditionFailed { .. } => "precondition-failed",
            AppError::PayloadTooLarge(_) => "payload-too-large",
            AppError::UnsupportedMedia(_) => "unsupported-media-type",
            AppError::RateLimited => "rate-limited",
            AppError::QuotaExceeded(_) => "quota-exceeded",
            AppError::Unavailable(_) => "unavailable",
            AppError::Internal(_) => "internal",
        }
    }

    /// Problem Details body. Internal details are never exposed.
    pub fn problem(&self, request_id: Option<String>) -> Problem {
        let (detail, errors, current_version) = match self {
            AppError::Validation(issues) => (
                Some("the request did not pass validation".to_string()),
                issues.clone(),
                None,
            ),
            AppError::Conflict {
                message,
                current_version,
            }
            | AppError::PreconditionFailed {
                message,
                current_version,
            } => (Some(message.clone()), vec![], *current_version),
            AppError::Internal(_) => (Some("an internal error occurred".into()), vec![], None),
            AppError::RateLimited => (Some("too many requests".into()), vec![], None),
            AppError::Unauthorized(m)
            | AppError::Forbidden(m)
            | AppError::NotFound(m)
            | AppError::BadRequest(m)
            | AppError::PayloadTooLarge(m)
            | AppError::UnsupportedMedia(m)
            | AppError::QuotaExceeded(m)
            | AppError::Unavailable(m) => (Some(m.clone()), vec![], None),
        };
        Problem {
            kind: format!("https://epiccms.dev/problems/{}", self.code()),
            title: self.code().replace('-', " "),
            status: self.status(),
            detail,
            request_id,
            errors,
            current_version,
        }
    }
}

impl From<sqlx::Error> for AppError {
    fn from(e: sqlx::Error) -> Self {
        match &e {
            sqlx::Error::PoolTimedOut => AppError::Unavailable("database pool exhausted".into()),
            _ if epiccms_persistence::is_unique_violation(&e) => {
                AppError::conflict("a resource with the same unique key already exists")
            }
            _ => {
                tracing::error!(error = %e, "database error");
                AppError::Internal(e.to_string())
            }
        }
    }
}

impl From<epiccms_storage::StorageError> for AppError {
    fn from(e: epiccms_storage::StorageError) -> Self {
        match e {
            epiccms_storage::StorageError::NotFound => AppError::not_found("object"),
            other => {
                tracing::error!(error = %other, "storage error");
                AppError::Unavailable("object storage unavailable".into())
            }
        }
    }
}

#[cfg(feature = "axum")]
mod http {
    use super::AppError;
    use axum::http::{HeaderValue, StatusCode, header};
    use axum::response::{IntoResponse, Response};

    /// Error enriched with the request id, rendered as `application/problem+json`.
    pub struct ApiError {
        pub error: AppError,
        pub request_id: Option<String>,
    }

    impl From<AppError> for ApiError {
        fn from(error: AppError) -> Self {
            ApiError {
                error,
                request_id: None,
            }
        }
    }

    impl IntoResponse for ApiError {
        fn into_response(self) -> Response {
            let status = StatusCode::from_u16(self.error.status())
                .unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
            let body = serde_json::to_vec(&self.error.problem(self.request_id)).unwrap_or_default();
            let mut res = (status, body).into_response();
            res.headers_mut().insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/problem+json"),
            );
            if matches!(self.error, AppError::Unauthorized(_)) {
                res.headers_mut().insert(
                    header::WWW_AUTHENTICATE,
                    HeaderValue::from_static("Bearer realm=\"epiccms\""),
                );
            }
            res
        }
    }

    impl IntoResponse for AppError {
        fn into_response(self) -> Response {
            ApiError::from(self).into_response()
        }
    }
}

#[cfg(feature = "axum")]
pub use http::ApiError;
