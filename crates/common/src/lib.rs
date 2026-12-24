//! Shared error type, `Result` alias and HTTP response contracts for all services.

/// Universal HTTP response envelopes and cursor-pagination types.
pub mod response;

use thiserror::Error;

/// Result alias whose error type is [`AppError`].
pub type Result<T> = std::result::Result<T, AppError>;

/// Domain error shared by all services. The enum does not map itself to a
/// transport: each service converts it at its edge (HTTP status or gRPC code).
#[derive(Debug, Error)]
pub enum AppError {
    /// The requested resource does not exist. Maps to HTTP 404 / gRPC `NOT_FOUND`.
    #[error("not found")]
    NotFound,
    /// The caller is missing or has invalid credentials. Maps to HTTP 401 / gRPC `UNAUTHENTICATED`.
    #[error("unauthorized")]
    Unauthorized,
    /// The request is malformed or fails validation; the message says why.
    /// Maps to HTTP 400 / gRPC `INVALID_ARGUMENT`.
    #[error("bad request: {0}")]
    BadRequest(String),
    /// Unexpected server-side failure. Log the detail and avoid exposing it to
    /// clients. Maps to HTTP 500 / gRPC `INTERNAL`.
    #[error("internal error: {0}")]
    Internal(String),
}

/// Unit tests for the `AppError` messages.
#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;
