//! Unit tests for `service.rs`; compiled only by `cargo test`.

use super::*;

#[test]
fn parse_uuid_returns_value_when_input_is_valid() {
    let id = Uuid::new_v4();
    assert_eq!(parse_uuid(&id.to_string(), "task id").unwrap(), id);
}

#[test]
fn parse_uuid_names_field_when_input_is_invalid() {
    match parse_uuid("nope", "project_id") {
        Err(AppError::InvalidArgument(msg)) => assert_eq!(msg, "invalid project_id"),
        other => panic!("expected InvalidArgument, got {other:?}"),
    }
}

#[test]
fn parse_uuid_rejects_input_when_empty() {
    assert!(matches!(
        parse_uuid("", "task id"),
        Err(AppError::InvalidArgument(_))
    ));
}

#[test]
fn parse_uuid_rejects_input_when_it_has_surrounding_whitespace() {
    let id = format!(" {} ", Uuid::new_v4());
    assert!(parse_uuid(&id, "task id").is_err());
}

#[test]
fn ensure_allowed_passes_when_access_is_granted() {
    assert!(ensure_allowed(true).is_ok());
}

#[test]
fn ensure_allowed_is_permission_denied_when_access_is_not_granted() {
    assert!(matches!(
        ensure_allowed(false),
        Err(AppError::PermissionDenied)
    ));
}

#[test]
fn parse_uuid_names_caller_field_when_caller_is_empty() {
    match parse_uuid("", "caller_id") {
        Err(AppError::InvalidArgument(msg)) => assert_eq!(msg, "invalid caller_id"),
        other => panic!("expected InvalidArgument, got {other:?}"),
    }
}
