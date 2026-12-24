//! Unit tests for `lib.rs`; compiled only by `cargo test`.

use super::*;

/// `NotFound` renders a fixed message.
#[test]
fn displays_not_found_message_when_not_found() {
    assert_eq!(AppError::NotFound.to_string(), "not found");
}

/// `Unauthorized` renders a fixed message.
#[test]
fn displays_unauthorized_message_when_unauthorized() {
    assert_eq!(AppError::Unauthorized.to_string(), "unauthorized");
}

/// `BadRequest` includes the reason.
#[test]
fn displays_reason_when_bad_request() {
    assert_eq!(
        AppError::BadRequest("title is empty".into()).to_string(),
        "bad request: title is empty"
    );
}

/// `Internal` includes the detail.
#[test]
fn displays_detail_when_internal() {
    assert_eq!(
        AppError::Internal("db down".into()).to_string(),
        "internal error: db down"
    );
}

/// The `Result` alias carries `AppError` as its error type.
#[test]
fn result_alias_carries_app_error_when_err() {
    let r: Result<u8> = Err(AppError::NotFound);
    assert!(matches!(r, Err(AppError::NotFound)));
}
