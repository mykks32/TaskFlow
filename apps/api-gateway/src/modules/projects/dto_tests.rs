//! Unit tests for `dto.rs`; compiled only by `cargo test`.

use super::*;
use serde_json::json;

#[test]
fn create_project_body_parses_when_complete() {
    let b: CreateProjectBody =
        serde_json::from_value(json!({"name": "P", "owner_id": "o"})).unwrap();
    assert_eq!(b.name, "P");
    assert_eq!(b.owner_id, "o");
}

#[test]
fn create_project_body_rejects_missing_owner() {
    assert!(serde_json::from_value::<CreateProjectBody>(json!({"name": "P"})).is_err());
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
