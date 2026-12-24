//! Unit tests for `lib.rs`; compiled only by `cargo test`.

use super::*;
use prost::Message;

fn at() -> DateTime<Utc> {
    "2026-01-02T03:04:05Z".parse().unwrap()
}

/// Routing keys are a wire contract and must not change.
#[test]
fn routing_keys_are_stable() {
    assert_eq!(routing_key::TASK_CREATED, "task.created");
    assert_eq!(routing_key::TASK_UPDATED, "task.updated");
    assert_eq!(routing_key::TASK_ASSIGNED, "task.assigned");
}

/// `TaskCreated` survives a JSON round trip.
#[test]
fn round_trips_json_when_task_created() {
    let e = TaskCreated {
        task_id: Uuid::new_v4(),
        project_id: Uuid::new_v4(),
        created_by: Uuid::new_v4(),
        at: at(),
    };
    let back: TaskCreated = serde_json::from_str(&serde_json::to_string(&e).unwrap()).unwrap();
    assert_eq!(
        (back.task_id, back.project_id, back.created_by, back.at),
        (e.task_id, e.project_id, e.created_by, e.at)
    );
}

/// `TaskUpdated` survives a JSON round trip.
#[test]
fn round_trips_json_when_task_updated() {
    let e = TaskUpdated {
        task_id: Uuid::new_v4(),
        updated_by: Uuid::new_v4(),
        project_id: Some(Uuid::new_v4()),
        at: at(),
    };
    let back: TaskUpdated = serde_json::from_str(&serde_json::to_string(&e).unwrap()).unwrap();
    assert_eq!(
        (back.task_id, back.updated_by, back.project_id, back.at),
        (e.task_id, e.updated_by, e.project_id, e.at)
    );
}

/// `TaskAssigned` survives a JSON round trip.
#[test]
fn round_trips_json_when_task_assigned() {
    let e = TaskAssigned {
        task_id: Uuid::new_v4(),
        assignee_id: Uuid::new_v4(),
        assigned_by: Uuid::new_v4(),
        project_id: Some(Uuid::new_v4()),
        at: at(),
    };
    let back: TaskAssigned = serde_json::from_str(&serde_json::to_string(&e).unwrap()).unwrap();
    assert_eq!(
        (
            back.task_id,
            back.assignee_id,
            back.assigned_by,
            back.project_id,
            back.at
        ),
        (e.task_id, e.assignee_id, e.assigned_by, e.project_id, e.at)
    );
}

/// The JSON wire format uses snake_case field names and an RFC 3339 timestamp.
#[test]
fn serializes_snake_case_fields_when_task_assigned() {
    let id = Uuid::nil();
    let e = TaskAssigned {
        task_id: id,
        assignee_id: id,
        assigned_by: id,
        project_id: None,
        at: at(),
    };
    let v = serde_json::to_value(e).unwrap();
    let nil = "00000000-0000-0000-0000-000000000000";
    assert_eq!(v["task_id"], nil);
    assert_eq!(v["assignee_id"], nil);
    assert_eq!(v["assigned_by"], nil);
    assert_eq!(v["at"], "2026-01-02T03:04:05Z");
}

/// Events published before `project_id` existed decode with `None`.
#[test]
fn decodes_none_project_id_when_old_json() {
    let nil = "00000000-0000-0000-0000-000000000000";
    let upd = format!(r#"{{"task_id":"{nil}","updated_by":"{nil}","at":"2026-01-02T03:04:05Z"}}"#);
    assert!(
        serde_json::from_str::<TaskUpdated>(&upd)
            .unwrap()
            .project_id
            .is_none()
    );
    let asg = format!(
        r#"{{"task_id":"{nil}","assignee_id":"{nil}","assigned_by":"{nil}","at":"2026-01-02T03:04:05Z"}}"#
    );
    assert!(
        serde_json::from_str::<TaskAssigned>(&asg)
            .unwrap()
            .project_id
            .is_none()
    );
}

/// Payloads missing a field are rejected.
#[test]
fn rejects_payload_when_field_missing() {
    let json = r#"{"task_id":"00000000-0000-0000-0000-000000000000"}"#;
    assert!(serde_json::from_str::<TaskUpdated>(json).is_err());
}

/// A user-service proto message encodes and decodes unchanged.
#[test]
fn round_trips_protobuf_when_user_message() {
    let msg = user::v1::GetUserRequest { id: "abc".into() };
    let bytes = msg.encode_to_vec();
    let back = user::v1::GetUserRequest::decode(bytes.as_slice()).unwrap();
    assert_eq!(back, msg);
}

/// A task-service proto message encodes and decodes unchanged.
#[test]
fn round_trips_protobuf_when_task_message() {
    let msg = task::v1::CreateTaskRequest {
        project_id: "p".into(),
        title: "t".into(),
        description: "d".into(),
        created_by: "u".into(),
    };
    let bytes = msg.encode_to_vec();
    let back = task::v1::CreateTaskRequest::decode(bytes.as_slice()).unwrap();
    assert_eq!(back, msg);
}

fn job_event(status: NotificationStatus, error: Option<String>) -> NotificationJobEvent {
    NotificationJobEvent {
        job_id: Uuid::nil(),
        task_id: Uuid::nil(),
        project_id: Uuid::nil(),
        recipient_id: Uuid::nil(),
        kind: "task_assigned".into(),
        status,
        attempt: 2,
        max_attempts: 5,
        error,
        at: at(),
    }
}

/// `NotificationJobEvent` keeps its exact JSON key set and values.
#[test]
fn round_trips_json_when_notification_job_event() {
    let e = job_event(NotificationStatus::Failed, Some("timeout".into()));
    let v = serde_json::to_value(&e).unwrap();
    let mut keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "at",
            "attempt",
            "error",
            "job_id",
            "kind",
            "max_attempts",
            "project_id",
            "recipient_id",
            "status",
            "task_id"
        ]
    );
    let back: NotificationJobEvent = serde_json::from_value(v).unwrap();
    assert_eq!(back.job_id, e.job_id);
    assert_eq!(back.kind, e.kind);
    assert_eq!(back.status, e.status);
    assert_eq!((back.attempt, back.max_attempts), (2, 5));
    assert_eq!(back.error, e.error);
    assert_eq!(back.at, e.at);
}

/// Statuses serialize as lowercase strings.
#[test]
fn serializes_lowercase_when_notification_status() {
    let s = |st| serde_json::to_value(st).unwrap();
    assert_eq!(s(NotificationStatus::Queued), "queued");
    assert_eq!(s(NotificationStatus::Running), "running");
    assert_eq!(s(NotificationStatus::Succeeded), "succeeded");
    assert_eq!(s(NotificationStatus::Failed), "failed");
}

/// A status string from a newer producer decodes to `Unknown`.
#[test]
fn decodes_unknown_when_status_unrecognised() {
    let st: NotificationStatus = serde_json::from_str(r#""paused""#).unwrap();
    assert_eq!(st, NotificationStatus::Unknown);
}

/// A missing `error` field decodes to `None`.
#[test]
fn decodes_none_error_when_field_absent() {
    let nil = "00000000-0000-0000-0000-000000000000";
    let json = format!(
        r#"{{"job_id":"{nil}","task_id":"{nil}","project_id":"{nil}","recipient_id":"{nil}","kind":"task_assigned","status":"queued","attempt":1,"max_attempts":5,"at":"2026-01-02T03:04:05Z"}}"#
    );
    let e: NotificationJobEvent = serde_json::from_str(&json).unwrap();
    assert!(e.error.is_none());
}

/// Each status maps to its routing key; `Unknown` has none.
#[test]
fn maps_routing_key_when_notification_status() {
    assert_eq!(routing_key::NOTIFICATION_QUEUED, "notification.queued");
    assert_eq!(routing_key::NOTIFICATION_RUNNING, "notification.running");
    assert_eq!(
        routing_key::NOTIFICATION_SUCCEEDED,
        "notification.succeeded"
    );
    assert_eq!(routing_key::NOTIFICATION_FAILED, "notification.failed");
    assert_eq!(routing_key::NOTIFICATION_PATTERN, "notification.#");
    assert_eq!(
        NotificationStatus::Queued.routing_key(),
        Some(routing_key::NOTIFICATION_QUEUED)
    );
    assert_eq!(
        NotificationStatus::Running.routing_key(),
        Some(routing_key::NOTIFICATION_RUNNING)
    );
    assert_eq!(
        NotificationStatus::Succeeded.routing_key(),
        Some(routing_key::NOTIFICATION_SUCCEEDED)
    );
    assert_eq!(
        NotificationStatus::Failed.routing_key(),
        Some(routing_key::NOTIFICATION_FAILED)
    );
    assert_eq!(NotificationStatus::Unknown.routing_key(), None);
}
