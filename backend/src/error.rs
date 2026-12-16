//! API errors: `{ "error": { "code", "message", "details" } }` plus a status.

use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Serialize;
use serde_json::{Value, json};

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("sign in first")]
    Unauthorized,
    #[error("username or password is wrong")]
    InvalidCredentials,
    #[error("{0}")]
    Forbidden(&'static str),
    #[error("request origin not allowed")]
    OriginMismatch,
    #[error("not found")]
    NotFound,
    #[error("invalid request body: {0}")]
    InvalidBody(String),
    #[error("some fields are invalid")]
    Validation(Value),
    #[error("{message}")]
    Conflict {
        code: &'static str,
        message: &'static str,
    },
    /// 409 with extra details, e.g. `edit_conflict` with the current record.
    #[error("{message}")]
    ConflictWith {
        code: &'static str,
        message: &'static str,
        details: Value,
    },
    #[error("too many attempts; try again in {retry_after_seconds} s")]
    Throttled {
        code: &'static str,
        retry_after_seconds: u64,
    },
    #[error("this feature is turned off in Settings")]
    FeatureDisabled,
    /// 401: the passkey's answer didn't check out (or its challenge expired).
    #[error("the passkey wasn't accepted; try again")]
    PasskeyFailed,
    /// 503: the OpenID Connect provider can't be reached.
    #[error("the sign-in provider can't be reached")]
    OidcUnavailable,
    /// 403: password sign-in is turned off (OIDC_DISABLE_PASSWORD), except for the first admin.
    #[error("password sign-in is turned off; use the sign-in provider")]
    PasswordDisabled,
    #[error("the file is larger than {max_mb} MB")]
    TooLarge { max_mb: usize },
    #[error("uploads can't be saved right now")]
    StorageUnavailable(String),
    #[error("database unavailable")]
    DatabaseUnavailable(#[source] sqlx::Error),
    #[error("internal error")]
    Database(sqlx::Error),
    #[error("internal error")]
    Internal(String),
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ErrorBody {
    pub error: ErrorDetail,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ErrorDetail {
    /// Stable machine-readable code, e.g. `invalid_credentials`.
    pub code: String,
    pub message: String,
    #[schema(value_type = Object)]
    pub details: Value,
}

impl AppError {
    fn parts(&self) -> (StatusCode, &'static str, Value) {
        use AppError::*;
        match self {
            Unauthorized => (StatusCode::UNAUTHORIZED, "unauthorized", json!({})),
            InvalidCredentials => (StatusCode::UNAUTHORIZED, "invalid_credentials", json!({})),
            Forbidden(_) => (StatusCode::FORBIDDEN, "forbidden", json!({})),
            OriginMismatch => (StatusCode::FORBIDDEN, "origin_mismatch", json!({})),
            NotFound => (StatusCode::NOT_FOUND, "not_found", json!({})),
            FeatureDisabled => (StatusCode::NOT_FOUND, "feature_disabled", json!({})),
            PasskeyFailed => (StatusCode::UNAUTHORIZED, "passkey_failed", json!({})),
            OidcUnavailable => (
                StatusCode::SERVICE_UNAVAILABLE,
                "oidc_unavailable",
                json!({}),
            ),
            PasswordDisabled => (StatusCode::FORBIDDEN, "password_disabled", json!({})),
            InvalidBody(_) => (StatusCode::BAD_REQUEST, "invalid_body", json!({})),
            Validation(fields) => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "validation_failed",
                json!({ "fields": fields }),
            ),
            Conflict { code, .. } => (StatusCode::CONFLICT, code, json!({})),
            ConflictWith { code, details, .. } => (StatusCode::CONFLICT, code, details.clone()),
            Throttled {
                code,
                retry_after_seconds,
            } => (
                StatusCode::TOO_MANY_REQUESTS,
                code,
                json!({ "retry_after_seconds": retry_after_seconds }),
            ),
            DatabaseUnavailable(_) => (
                StatusCode::SERVICE_UNAVAILABLE,
                "database_unavailable",
                json!({}),
            ),
            TooLarge { max_mb } => (
                StatusCode::PAYLOAD_TOO_LARGE,
                "too_large",
                json!({ "max_mb": max_mb }),
            ),
            StorageUnavailable(_) => (
                StatusCode::SERVICE_UNAVAILABLE,
                "storage_unavailable",
                json!({}),
            ),
            Database(_) | Internal(_) => (StatusCode::INTERNAL_SERVER_ERROR, "internal", json!({})),
        }
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        match &self {
            AppError::DatabaseUnavailable(e) | AppError::Database(e) => {
                tracing::error!(error = %e, "database error")
            }
            AppError::Internal(e) => tracing::error!(error = %e, "internal error"),
            AppError::StorageUnavailable(e) => tracing::error!(error = %e, "upload storage"),
            _ => {}
        }
        let (status, code, details) = self.parts();
        let body = ErrorBody {
            error: ErrorDetail {
                code: code.into(),
                message: self.to_string(),
                details,
            },
        };
        let mut resp = (status, Json(body)).into_response();
        if let AppError::Throttled {
            retry_after_seconds,
            ..
        } = self
        {
            resp.headers_mut()
                .insert(axum::http::header::RETRY_AFTER, retry_after_seconds.into());
        }
        resp
    }
}

/// Postgres unique violation (23505) on the named constraint.
pub fn is_unique_violation(e: &sqlx::Error, constraint: &str) -> bool {
    matches!(e, sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") && d.constraint() == Some(constraint))
}

/// One field's validation error.
pub fn invalid(field: &str, msg: &str) -> AppError {
    AppError::Validation(json!({ field: msg }))
}

/// Our own SQLSTATEs from the triggers in migration 0016 become 4xx answers;
/// anything else is a 500.
impl From<sqlx::Error> for AppError {
    fn from(e: sqlx::Error) -> Self {
        if let sqlx::Error::Database(d) = &e {
            match d.code().as_deref() {
                Some("BT001") => {
                    let col = d
                        .try_downcast_ref::<sqlx::postgres::PgDatabaseError>()
                        .and_then(|p| p.column())
                        .unwrap_or("at")
                        .to_owned();
                    return invalid(&col, "can't be before the birth");
                }
                Some("BT002") => {
                    return AppError::Conflict {
                        code: "id_conflict",
                        message: "that id is already used",
                    };
                }
                _ => {}
            }
        }
        AppError::Database(e)
    }
}
