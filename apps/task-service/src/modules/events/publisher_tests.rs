//! Unit tests for `publisher.rs`; compiled only by `cargo test`.

use chrono::Utc;
use contracts::{TaskAssigned, TaskCreated, TaskUpdated, routing_key};
use serde_json::{Value, json};
use uuid::Uuid;

fn keys(v: &Value) -> Vec<&str> {
    let mut k: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    k.sort_unstable();
    k
}

#[test]
fn routing_keys_match_the_task_topic_convention() {
    assert_eq!(routing_key::TASK_CREATED, "task.created");
    assert_eq!(routing_key::TASK_UPDATED, "task.updated");
    assert_eq!(routing_key::TASK_ASSIGNED, "task.assigned");
}

#[test]
fn task_created_serializes_expected_json_when_round_tripped() {
    let ev = TaskCreated {
        task_id: Uuid::new_v4(),
        project_id: Uuid::new_v4(),
        created_by: Uuid::new_v4(),
        at: Utc::now(),
    };
    let v = serde_json::to_value(&ev).unwrap();
    assert_eq!(keys(&v), ["at", "created_by", "project_id", "task_id"]);
    assert_eq!(v["task_id"], json!(ev.task_id.to_string()));
    let back: TaskCreated = serde_json::from_value(v).unwrap();
    assert_eq!(back.task_id, ev.task_id);
    assert_eq!(back.project_id, ev.project_id);
    assert_eq!(back.created_by, ev.created_by);
    assert_eq!(back.at, ev.at);
}

#[test]
fn task_updated_serializes_expected_json_when_round_tripped() {
    let ev = TaskUpdated {
        task_id: Uuid::new_v4(),
        updated_by: Uuid::new_v4(),
        project_id: Some(Uuid::new_v4()),
        at: Utc::now(),
    };
    let v = serde_json::to_value(&ev).unwrap();
    assert_eq!(keys(&v), ["at", "project_id", "task_id", "updated_by"]);
    let back: TaskUpdated = serde_json::from_value(v).unwrap();
    assert_eq!(back.task_id, ev.task_id);
    assert_eq!(back.updated_by, ev.updated_by);
    assert_eq!(back.project_id, ev.project_id);
    assert_eq!(back.at, ev.at);
}

#[test]
fn task_assigned_serializes_expected_json_when_round_tripped() {
    let ev = TaskAssigned {
        task_id: Uuid::new_v4(),
        assignee_id: Uuid::new_v4(),
        assigned_by: Uuid::new_v4(),
        project_id: Some(Uuid::new_v4()),
        at: Utc::now(),
    };
    let v = serde_json::to_value(&ev).unwrap();
    assert_eq!(
        keys(&v),
        ["assigned_by", "assignee_id", "at", "project_id", "task_id"]
    );
    let back: TaskAssigned = serde_json::from_value(v).unwrap();
    assert_eq!(back.task_id, ev.task_id);
    assert_eq!(back.assignee_id, ev.assignee_id);
    assert_eq!(back.assigned_by, ev.assigned_by);
    assert_eq!(back.project_id, ev.project_id);
    assert_eq!(back.at, ev.at);
}

#[test]
fn task_created_deserialization_fails_when_field_is_missing() {
    let v = json!({"task_id": Uuid::new_v4().to_string()});
    assert!(serde_json::from_value::<TaskCreated>(v).is_err());
}

#[test]
fn needs_reconnect_is_true_when_channel_missing_or_disconnected() {
    assert!(super::needs_reconnect(None));
    assert!(super::needs_reconnect(Some(false)));
    assert!(!super::needs_reconnect(Some(true)));
}

#[test]
fn in_backoff_is_true_only_shortly_after_a_failed_reconnect() {
    use std::time::Duration;
    assert!(!super::in_backoff(None));
    assert!(super::in_backoff(Some(Duration::ZERO)));
    assert!(super::in_backoff(Some(
        super::RECONNECT_BACKOFF - Duration::from_millis(1)
    )));
    assert!(!super::in_backoff(Some(super::RECONNECT_BACKOFF)));
}
