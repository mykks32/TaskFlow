//! Application error type and its mapping to a gRPC `Status`.

use thiserror::Error;
use tonic::Status;

/// Result alias using [`AppError`] as the error type.
pub type Result<T> = std::result::Result<T, AppError>;

/// Domain error for the service; converted to a gRPC `Status` at the transport boundary.
#[derive(Debug, Error)]
pub enum AppError {
    /// The requested row does not exist. Maps to `NOT_FOUND`.
    #[error("not found")]
    NotFound,
    /// The caller is authenticated but not allowed to act on the resource. Maps to `PERMISSION_DENIED`.
    #[error("permission denied")]
    PermissionDenied,
    /// The caller sent a malformed or invalid value. Maps to `INVALID_ARGUMENT`.
    #[error("invalid argument: {0}")]
    InvalidArgument(String),
    /// An unexpected database failure. Maps to `INTERNAL` without leaking details.
    #[error(transparent)]
    Database(sqlx::Error),
    /// Any other server-side failure, such as event serialization or publishing. Maps to `INTERNAL`.
    #[error("{0}")]
    Internal(String),
}

/// Wraps any sqlx error as [`AppError::Database`] so `?` works in repositories.
impl From<sqlx::Error> for AppError {
    fn from(e: sqlx::Error) -> Self {
        AppError::Database(e)
    }
}

/// Maps domain errors to gRPC codes; internal errors are logged and returned as an opaque `INTERNAL`.
impl From<AppError> for Status {
    fn from(err: AppError) -> Self {
        match err {
            AppError::NotFound => Status::not_found(err.to_string()),
            AppError::PermissionDenied => Status::permission_denied(err.to_string()),
            AppError::InvalidArgument(_) => Status::invalid_argument(err.to_string()),
            // Log the real cause server-side but never expose it to clients.
            AppError::Database(_) | AppError::Internal(_) => {
                tracing::error!(error = %err, "internal error");
                Status::internal("internal error")
            }
        }
    }
}

#[cfg(test)]
#[path = "error_tests.rs"]
mod tests;
