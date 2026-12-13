//! Application error type and its mapping to a gRPC `Status`.

use thiserror::Error;
use tonic::Status;

pub type Result<T> = std::result::Result<T, AppError>;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("email already registered")]
    EmailTaken,
    #[error("invalid credentials")]
    InvalidCredentials,
    #[error("user not found")]
    NotFound,
    #[error("invalid argument: {0}")]
    InvalidArgument(String),
    #[error(transparent)]
    Database(sqlx::Error),
    #[error("{0}")]
    Internal(String),
}

impl From<sqlx::Error> for AppError {
    fn from(e: sqlx::Error) -> Self {
        AppError::Database(e)
    }
}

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
