//! Cross-cutting concerns shared by all modules.

/// DTOs used by more than one feature module.
pub mod dto;
/// gRPC `Status` to HTTP error response mapping.
pub mod error;
/// Request-id and access-logging middleware.
pub mod request_id;
