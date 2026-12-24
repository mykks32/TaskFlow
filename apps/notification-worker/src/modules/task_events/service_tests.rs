//! Unit tests for `service.rs`; compiled only by `cargo test`.

use super::*;
use chrono::Utc;
use contracts::{TaskCreated, TaskUpdated};
use uuid::Uuid;

fn assigned(project_id: Option<Uuid>) -> TaskAssigned {
    TaskAssigned {
        task_id: Uuid::new_v4(),
        project_id,
        assignee_id: Uuid::new_v4(),
        assigned_by: Uuid::new_v4(),
        at: Utc::now(),
    }
}

#[test]
fn plan_creates_one_job_for_the_assignee() {
    let e = assigned(Some(Uuid::new_v4()));
    let body = serde_json::to_vec(&e).unwrap();
    let jobs = plan(routing_key::TASK_ASSIGNED, &body, 6).unwrap();
    assert_eq!(jobs.len(), 1);
    let j = &jobs[0];
    assert_eq!(j.recipient_id, e.assignee_id);
    assert_eq!(j.task_id, e.task_id);
    assert_eq!(Some(j.project_id), e.project_id);
    assert_eq!((j.attempt, j.max_attempts), (1, 6));
    assert_eq!(j.kind, "task_assigned");
}

#[test]
fn plan_gives_the_same_job_id_for_a_redelivered_event() {
    let body = serde_json::to_vec(&assigned(Some(Uuid::new_v4()))).unwrap();
    let a = plan(routing_key::TASK_ASSIGNED, &body, 6).unwrap();
    let b = plan(routing_key::TASK_ASSIGNED, &body, 6).unwrap();
    assert_eq!(a[0].job_id, b[0].job_id);
}

#[test]
fn plan_creates_no_job_when_project_id_is_missing() {
    let body = serde_json::to_vec(&assigned(None)).unwrap();
    assert!(
        plan(routing_key::TASK_ASSIGNED, &body, 6)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn plan_creates_no_job_for_created_or_updated() {
    let created = TaskCreated {
        task_id: Uuid::new_v4(),
        project_id: Uuid::new_v4(),
        created_by: Uuid::new_v4(),
        at: Utc::now(),
    };
    let updated = TaskUpdated {
        task_id: Uuid::new_v4(),
        project_id: Some(Uuid::new_v4()),
        updated_by: Uuid::new_v4(),
        at: Utc::now(),
    };
    let c = serde_json::to_vec(&created).unwrap();
    let u = serde_json::to_vec(&updated).unwrap();
    assert!(plan(routing_key::TASK_CREATED, &c, 6).unwrap().is_empty());
    assert!(plan(routing_key::TASK_UPDATED, &u, 6).unwrap().is_empty());
}

#[test]
fn plan_creates_no_job_for_unknown_keys() {
    assert!(plan("task.deleted", b"not json", 6).unwrap().is_empty());
}

#[test]
fn plan_rejects_malformed_assigned_payloads() {
    for body in [&b"not json"[..], b"", br#"{"task_id":"x"}"#] {
        let err = plan(routing_key::TASK_ASSIGNED, body, 6).unwrap_err();
        assert!(matches!(err, AppError::InvalidPayload(_)));
    }
}
