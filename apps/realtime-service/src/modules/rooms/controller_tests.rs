//! Unit tests for `controller.rs`; compiled only by `cargo test`.

use super::*;
use axum::http::Uri;

fn parse(uri: &str) -> Result<Query<WsQuery>, axum::extract::rejection::QueryRejection> {
    Query::<WsQuery>::try_from_uri(&uri.parse::<Uri>().unwrap())
}

#[test]
fn query_parses_when_project_id_is_a_uuid() {
    let id = Uuid::new_v4();
    let q = parse(&format!("/ws?project_id={id}")).unwrap();
    assert_eq!(q.0.project_id, id);
}

#[test]
fn query_rejected_when_project_id_is_missing() {
    let r = parse("/ws").unwrap_err();
    assert_eq!(r.into_response().status(), StatusCode::BAD_REQUEST);
}

#[test]
fn query_rejected_when_project_id_is_malformed() {
    let r = parse("/ws?project_id=not-a-uuid").unwrap_err();
    assert_eq!(r.into_response().status(), StatusCode::BAD_REQUEST);
}

#[test]
fn query_rejected_when_only_legacy_room_is_given() {
    assert!(parse("/ws?room=demo").is_err());
}

#[test]
fn query_has_no_token_field_when_token_param_is_sent() {
    let id = Uuid::new_v4();
    let q = parse(&format!("/ws?project_id={id}&token=abc")).unwrap();
    assert_eq!(q.0.project_id, id);
}

#[test]
fn auth_errors_map_to_http_statuses() {
    let s = |e| auth_error_response(e).status();
    assert_eq!(s(AuthError::Unauthorized), StatusCode::UNAUTHORIZED);
    assert_eq!(s(AuthError::Forbidden), StatusCode::FORBIDDEN);
    assert_eq!(s(AuthError::Unavailable), StatusCode::SERVICE_UNAVAILABLE);
}

#[test]
fn expires_in_is_none_when_expiry_is_zero() {
    assert_eq!(expires_in(0, 1_000), None);
}

#[test]
fn expires_in_is_remaining_seconds_when_in_future() {
    assert_eq!(expires_in(1_060, 1_000), Some(Duration::from_secs(60)));
}

#[test]
fn expires_in_is_zero_when_already_past() {
    assert_eq!(expires_in(900, 1_000), Some(Duration::ZERO));
}
