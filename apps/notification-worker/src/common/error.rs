//! Worker error type.

use thiserror::Error;

/// Result alias using the worker's [`AppError`].
pub type Result<T> = std::result::Result<T, AppError>;

/// Errors raised while handling a task event or a notification job.
#[derive(Debug, Error)]
pub enum AppError {
    /// The message body could not be deserialized into the expected type.
    #[error("invalid event payload: {0}")]
    InvalidPayload(String),
    /// A Redis command failed.
    #[error("redis error: {0}")]
    Redis(#[from] redis::RedisError),
    /// A RabbitMQ publish failed or was not confirmed by the broker.
    #[error("broker error: {0}")]
    Broker(String),
    /// The channel or connection is closed; no retry on it can succeed.
    #[error("channel closed: {0}")]
    ChannelClosed(String),
    /// Another planner holds a fresh claim on this job; try again later.
    #[error("job planning in progress")]
    InProgress,
}

impl From<lapin::Error> for AppError {
    fn from(e: lapin::Error) -> Self {
        match e {
            lapin::Error::InvalidChannel(_)
            | lapin::Error::InvalidChannelState(_)
            | lapin::Error::InvalidConnectionState(_)
            | lapin::Error::IOError(_) => Self::ChannelClosed(e.to_string()),
            other => Self::Broker(other.to_string()),
        }
    }
}

impl AppError {
    /// True when retrying the same message cannot succeed, so it should be dropped.
    pub fn is_permanent(&self) -> bool {
        matches!(self, Self::InvalidPayload(_))
    }

    /// True when the channel or connection is gone, so the process should exit and restart.
    pub fn is_fatal(&self) -> bool {
        matches!(self, Self::ChannelClosed(_))
    }
}

#[cfg(test)]
#[path = "error_tests.rs"]
mod tests;
