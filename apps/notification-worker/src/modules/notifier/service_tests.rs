//! Unit tests for `service.rs`; compiled only by `cargo test`.

use super::*;
use chrono::Utc;
use uuid::Uuid;

fn job(attempt: u32) -> NotificationJob {
    NotificationJob {
        job_id: Uuid::new_v4(),
        kind: "task_assigned".into(),
        task_id: Uuid::new_v4(),
        project_id: Uuid::new_v4(),
        recipient_id: Uuid::new_v4(),
        attempt,
        max_attempts: 6,
        created_at: Utc::now(),
    }
}

fn fail_first(n: u32) -> FailFirst {
    FailFirst {
        inner: Arc::new(LogNotifier),
        n,
    }
}

#[tokio::test]
async fn log_notifier_succeeds() {
    assert!(LogNotifier.send(&job(1)).await.is_ok());
}

#[tokio::test]
async fn fail_first_fails_while_attempt_is_within_n() {
    let err = fail_first(2).send(&job(2)).await.unwrap_err();
    assert_eq!(err.code(), FORCED_FAILURE);
}

#[tokio::test]
async fn fail_first_delegates_once_attempt_exceeds_n() {
    assert!(fail_first(2).send(&job(3)).await.is_ok());
}

#[tokio::test]
async fn fail_first_with_zero_never_fails() {
    assert!(fail_first(0).send(&job(1)).await.is_ok());
}

#[test]
fn notify_error_displays_only_its_code() {
    assert_eq!(
        NotifyError::new(PROVIDER_UNAVAILABLE).to_string(),
        "provider_unavailable"
    );
}
