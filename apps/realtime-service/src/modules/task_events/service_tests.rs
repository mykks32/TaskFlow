//! Unit tests for `service.rs`; compiled only by `cargo test`.

use super::*;
use chrono::Utc;
use contracts::{NotificationJobEvent, NotificationStatus};

fn parse(ev: &RoomEvent) -> serde_json::Value {
    serde_json::from_str(&ev.payload).unwrap()
}

#[test]
fn build_room_event_wraps_task_created() {
    let project = Uuid::new_v4();
    let task = Uuid::new_v4();
    let e = TaskCreated {
        task_id: task,
        project_id: project,
        created_by: Uuid::new_v4(),
        at: Utc::now(),
    };
    let ev = build_room_event(routing_key::TASK_CREATED, &serde_json::to_vec(&e).unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(ev.room, format!("project:{project}"));
    let v = parse(&ev);
    assert_eq!(v["type"], "task_event");
    assert_eq!(v["room"], ev.room.as_str());
    assert_eq!(v["event"], "task.created");
    assert_eq!(v["data"]["task_id"], task.to_string());
    assert_eq!(v["data"]["project_id"], project.to_string());
}

#[test]
fn build_room_event_wraps_task_updated() {
    let project = Uuid::new_v4();
    let e = TaskUpdated {
        task_id: Uuid::new_v4(),
        updated_by: Uuid::new_v4(),
        project_id: Some(project),
        at: Utc::now(),
    };
    let ev = build_room_event(routing_key::TASK_UPDATED, &serde_json::to_vec(&e).unwrap())
        .unwrap()
        .unwrap();
    let v = parse(&ev);
    assert_eq!(v["event"], "task.updated");
    assert_eq!(v["room"], format!("project:{project}"));
    assert_eq!(v["data"]["project_id"], project.to_string());
}

#[test]
fn build_room_event_wraps_task_assigned() {
    let project = Uuid::new_v4();
    let assignee = Uuid::new_v4();
    let e = TaskAssigned {
        task_id: Uuid::new_v4(),
        assignee_id: assignee,
        assigned_by: Uuid::new_v4(),
        project_id: Some(project),
        at: Utc::now(),
    };
    let ev = build_room_event(routing_key::TASK_ASSIGNED, &serde_json::to_vec(&e).unwrap())
        .unwrap()
        .unwrap();
    let v = parse(&ev);
    assert_eq!(v["event"], "task.assigned");
    assert_eq!(v["data"]["assignee_id"], assignee.to_string());
}

#[test]
fn build_room_event_skips_when_project_id_is_none() {
    let e = TaskUpdated {
        task_id: Uuid::new_v4(),
        updated_by: Uuid::new_v4(),
        project_id: None,
        at: Utc::now(),
    };
    let r = build_room_event(routing_key::TASK_UPDATED, &serde_json::to_vec(&e).unwrap());
    assert!(r.unwrap().is_none());
}

#[test]
fn build_room_event_skips_old_payload_without_project_id() {
    let body = format!(
        r#"{{"task_id":"{}","updated_by":"{}","at":"2024-01-01T00:00:00Z"}}"#,
        Uuid::new_v4(),
        Uuid::new_v4()
    );
    let r = build_room_event(routing_key::TASK_UPDATED, body.as_bytes());
    assert!(r.unwrap().is_none());
}

#[test]
fn build_room_event_is_permanent_error_when_json_is_bad() {
    let err = build_room_event(routing_key::TASK_CREATED, b"not json").unwrap_err();
    assert!(err.is_permanent());
}

#[test]
fn build_room_event_is_permanent_error_when_fields_are_missing() {
    let err = build_room_event(routing_key::TASK_ASSIGNED, b"{}").unwrap_err();
    assert!(err.is_permanent());
}

#[test]
fn build_room_event_is_noop_when_key_is_unknown() {
    assert!(
        build_room_event("task.deleted", b"garbage")
            .unwrap()
            .is_none()
    );
}

#[test]
fn publish_error_is_not_permanent() {
    let err = EventError::Publish(anyhow::anyhow!("redis down"));
    assert!(!err.is_permanent());
}

fn job_event(project: Uuid, status: NotificationStatus) -> NotificationJobEvent {
    NotificationJobEvent {
        job_id: Uuid::new_v4(),
        task_id: Uuid::new_v4(),
        project_id: project,
        recipient_id: Uuid::new_v4(),
        kind: "task_assigned".to_owned(),
        status,
        attempt: 1,
        max_attempts: 6,
        error: None,
        at: Utc::now(),
    }
}

#[test]
fn build_room_event_wraps_notification_succeeded() {
    let project = Uuid::new_v4();
    let e = job_event(project, NotificationStatus::Succeeded);
    let ev = build_room_event(
        routing_key::NOTIFICATION_SUCCEEDED,
        &serde_json::to_vec(&e).unwrap(),
    )
    .unwrap()
    .unwrap();
    assert_eq!(ev.room, format!("project:{project}"));
    let v = parse(&ev);
    assert_eq!(v["type"], "notification_event");
    assert_eq!(v["room"], ev.room.as_str());
    assert_eq!(v["event"], "notification.succeeded");
    assert_eq!(v["data"]["job_id"], e.job_id.to_string());
    assert_eq!(v["data"]["status"], "succeeded");
}

#[test]
fn build_room_event_wraps_notification_queued() {
    let project = Uuid::new_v4();
    let e = job_event(project, NotificationStatus::Queued);
    let ev = build_room_event(
        routing_key::NOTIFICATION_QUEUED,
        &serde_json::to_vec(&e).unwrap(),
    )
    .unwrap()
    .unwrap();
    let v = parse(&ev);
    assert_eq!(v["type"], "notification_event");
    assert_eq!(v["event"], "notification.queued");
    assert_eq!(v["room"], format!("project:{project}"));
}

#[test]
fn build_room_event_wraps_notification_failed_with_error() {
    let project = Uuid::new_v4();
    let mut e = job_event(project, NotificationStatus::Failed);
    e.error = Some("forced_failure".to_owned());
    let ev = build_room_event(
        routing_key::NOTIFICATION_FAILED,
        &serde_json::to_vec(&e).unwrap(),
    )
    .unwrap()
    .unwrap();
    let v = parse(&ev);
    assert_eq!(v["type"], "notification_event");
    assert_eq!(v["event"], "notification.failed");
    assert_eq!(v["data"]["error"], "forced_failure");
}

#[test]
fn build_room_event_is_permanent_error_when_notification_json_is_bad() {
    let err = build_room_event(routing_key::NOTIFICATION_SUCCEEDED, b"not json").unwrap_err();
    assert!(err.is_permanent());
    let err = build_room_event(routing_key::NOTIFICATION_RUNNING, b"{}").unwrap_err();
    assert!(err.is_permanent());
}

#[test]
fn build_room_event_is_noop_when_notification_key_is_unknown() {
    assert!(
        build_room_event("notification.foo", b"garbage")
            .unwrap()
            .is_none()
    );
}
