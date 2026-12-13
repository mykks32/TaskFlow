//! Worker error type.

use thiserror::Error;

pub type Result<T> = std::result::Result<T, AppError>;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("invalid event payload: {0}")]
    InvalidPayload(String),
}
