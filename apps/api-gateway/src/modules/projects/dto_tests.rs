//! Unit tests for `dto.rs`; compiled only by `cargo test`.

use super::*;
use serde_json::json;

#[test]
fn create_project_body_parses_with_name_only() {
    let b: CreateProjectBody = serde_json::from_value(json!({"name": "P"})).unwrap();
    assert_eq!(b.name, "P");
}

#[test]
fn create_project_body_ignores_unknown_owner_id() {
    let b: CreateProjectBody =
        serde_json::from_value(json!({"name": "P", "owner_id": "someone-else"})).unwrap();
    assert_eq!(b.name, "P");
}

#[test]
fn create_project_body_rejects_missing_name() {
    assert!(serde_json::from_value::<CreateProjectBody>(json!({})).is_err());
}

#[test]
fn project_out_serializes_all_fields() {
    let v = serde_json::to_value(ProjectOut {
        id: "i".into(),
        name: "n".into(),
        owner_id: "o".into(),
    })
    .unwrap();
    assert_eq!(v, json!({"id": "i", "name": "n", "owner_id": "o"}));
}
