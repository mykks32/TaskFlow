//! Unit tests for `error.rs`; compiled only by `cargo test`.

use super::*;
use tonic::Code;

#[test]
fn status_is_already_exists_when_email_taken() {
    let s: Status = AppError::EmailTaken.into();
    assert_eq!(s.code(), Code::AlreadyExists);
    assert_eq!(s.message(), "email already registered");
}

#[test]
fn status_is_unauthenticated_when_credentials_invalid() {
    let s: Status = AppError::InvalidCredentials.into();
    assert_eq!(s.code(), Code::Unauthenticated);
    assert_eq!(s.message(), "invalid credentials");
}

#[test]
fn status_is_not_found_when_user_missing() {
    let s: Status = AppError::NotFound.into();
    assert_eq!(s.code(), Code::NotFound);
}

#[test]
fn status_is_invalid_argument_when_input_bad() {
    let s: Status = AppError::InvalidArgument("bad id".into()).into();
    assert_eq!(s.code(), Code::InvalidArgument);
    assert!(s.message().contains("bad id"));
}

#[test]
fn status_is_internal_without_details_when_database_fails() {
    let s: Status = AppError::from(sqlx::Error::PoolTimedOut).into();
    assert_eq!(s.code(), Code::Internal);
    assert_eq!(s.message(), "internal error");
}

#[test]
fn status_is_internal_without_details_when_internal_error_raised() {
    let s: Status = AppError::Internal("password hash: secret detail".into()).into();
    assert_eq!(s.code(), Code::Internal);
    assert_eq!(s.message(), "internal error");
    assert!(!s.message().contains("secret detail"));
}

#[test]
fn app_error_is_database_when_converted_from_sqlx_error() {
    assert!(matches!(
        AppError::from(sqlx::Error::RowNotFound),
        AppError::Database(_)
    ));
}
