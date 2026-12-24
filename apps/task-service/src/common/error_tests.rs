//! Unit tests for `error.rs`; compiled only by `cargo test`.

use super::*;
use tonic::Code;

#[test]
fn status_is_not_found_when_error_is_not_found() {
    let s = Status::from(AppError::NotFound);
    assert_eq!(s.code(), Code::NotFound);
    assert_eq!(s.message(), "not found");
}

#[test]
fn status_is_permission_denied_when_error_is_permission_denied() {
    let s = Status::from(AppError::PermissionDenied);
    assert_eq!(s.code(), Code::PermissionDenied);
    assert_eq!(s.message(), "permission denied");
}

#[test]
fn status_is_invalid_argument_when_error_is_invalid_argument() {
    let s = Status::from(AppError::InvalidArgument("title is required".into()));
    assert_eq!(s.code(), Code::InvalidArgument);
    assert!(s.message().contains("title is required"));
}

#[test]
fn status_is_opaque_internal_when_error_is_database() {
    let s = Status::from(AppError::Database(sqlx::Error::Protocol(
        "password=hunter2 host=db.internal".into(),
    )));
    assert_eq!(s.code(), Code::Internal);
    assert_eq!(s.message(), "internal error");
}

#[test]
fn status_is_opaque_internal_when_error_is_internal() {
    let s = Status::from(AppError::Internal("amqp://user:secret@broker".into()));
    assert_eq!(s.code(), Code::Internal);
    assert_eq!(s.message(), "internal error");
}

#[test]
fn app_error_is_database_when_converted_from_sqlx_error() {
    let e: AppError = sqlx::Error::RowNotFound.into();
    assert!(matches!(e, AppError::Database(_)));
    assert_eq!(Status::from(e).code(), Code::Internal);
}
