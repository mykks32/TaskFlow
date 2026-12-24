//! Cross-cutting concerns.

/// Shared RabbitMQ delivery loop with bounded retries and a stop signal.
pub mod consume;
/// Worker error type and `Result` alias.
pub mod error;
