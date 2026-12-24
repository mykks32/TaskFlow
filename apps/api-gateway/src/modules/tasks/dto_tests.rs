//! Unit tests for `dto.rs`; compiled only by `cargo test`.

use super::*;
use serde_json::json;

#[test]
fn create_task_body_defaults_description_to_empty() {
    let b: CreateTaskBody = serde_json::from_value(json!({"title": "t"})).unwrap();
    assert_eq!(b.description, "");
}

#[test]
fn create_task_body_rejects_missing_title() {
    assert!(serde_json::from_value::<CreateTaskBody>(json!({})).is_err());
}

#[test]
fn create_task_body_ignores_unknown_created_by() {
    let b: CreateTaskBody =
        serde_json::from_value(json!({"title": "t", "created_by": "someone-else"})).unwrap();
    assert_eq!(b.title, "t");
}

#[test]
fn update_task_body_requires_title_and_status() {
    assert!(serde_json::from_value::<UpdateTaskBody>(json!({"title": "t"})).is_err());
    assert!(serde_json::from_value::<UpdateTaskBody>(json!({"status": "done"})).is_err());
}

#[test]
fn update_task_body_parses_and_ignores_updated_by() {
    let b: UpdateTaskBody = serde_json::from_value(
        json!({"title": "t", "description": "d", "status": "done", "updated_by": "x"}),
    )
    .unwrap();
    assert_eq!((b.description.as_str(), b.status.as_str()), ("d", "done"));
}

#[test]
fn assign_task_body_requires_assignee_id_and_ignores_assigned_by() {
    assert!(serde_json::from_value::<AssignTaskBody>(json!({"assigned_by": "x"})).is_err());
    let b: AssignTaskBody =
        serde_json::from_value(json!({"assignee_id": "a", "assigned_by": "x"})).unwrap();
    assert_eq!(b.assignee_id, "a");
}

#[test]
fn task_out_serializes_all_fields() {
    let v = serde_json::to_value(TaskOut {
        id: "1".into(),
        project_id: "p".into(),
        title: "t".into(),
        description: "d".into(),
        status: "todo".into(),
        assignee_id: "".into(),
    })
    .unwrap();
    assert_eq!(
        v,
        json!({"id": "1", "project_id": "p", "title": "t", "description": "d", "status": "todo", "assignee_id": ""})
    );
}
