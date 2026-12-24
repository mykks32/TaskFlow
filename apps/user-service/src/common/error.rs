//! Application error type and its mapping to a gRPC `Status`.

use thiserror::Error;
use tonic::Status;

/// Crate-wide result alias using [`AppError`].
pub type Result<T> = std::result::Result<T, AppError>;

/// Domain and infrastructure errors raised by the user service.
///
/// Converted to a gRPC [`Status`] at the controller boundary.
#[derive(Debug, Error)]
pub enum AppError {
    /// Registration with an email that already exists. Maps to `ALREADY_EXISTS`.
    #[error("email already registered")]
    EmailTaken,
    /// Unknown email or wrong password, with the same code and message for both. Maps to `UNAUTHENTICATED`.
    /// Response time still differs (an unknown email skips the password hash), so emails can be enumerated.
    #[error("invalid credentials")]
    InvalidCredentials,
    /// Requested user does not exist. Maps to `NOT_FOUND`.
    #[error("user not found")]
    NotFound,
    /// Malformed or missing client input. Maps to `INVALID_ARGUMENT`.
    #[error("invalid argument: {0}")]
    InvalidArgument(String),
    /// Unexpected database failure. Maps to `INTERNAL` without leaking details.
    #[error(transparent)]
    Database(sqlx::Error),
    /// Unexpected server-side failure (hashing, token signing). Maps to `INTERNAL`.
    #[error("{0}")]
    Internal(String),
}

/// Wraps any sqlx error as [`AppError::Database`] so `?` works on queries.
impl From<sqlx::Error> for AppError {
    fn from(e: sqlx::Error) -> Self {
        AppError::Database(e)
    }
}

/// Maps domain errors to gRPC status codes.
///
/// Internal errors are logged in full but returned to the client as a generic
/// message so database or crypto details are never exposed.
impl From<AppError> for Status {
    fn from(err: AppError) -> Self {
        match err {
            AppError::EmailTaken => Status::already_exists(err.to_string()),
            AppError::InvalidCredentials => Status::unauthenticated(err.to_string()),
            AppError::NotFound => Status::not_found(err.to_string()),
            AppError::InvalidArgument(_) => Status::invalid_argument(err.to_string()),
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
