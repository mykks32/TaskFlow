//! Unit tests for `entity.rs`; compiled only by `cargo test`.

use super::*;
use chrono::TimeZone;

fn job(attempt: u32, max_attempts: u32) -> NotificationJob {
    NotificationJob {
        job_id: Uuid::new_v4(),
        kind: KIND_TASK_ASSIGNED.into(),
        task_id: Uuid::new_v4(),
        project_id: Uuid::new_v4(),
        recipient_id: Uuid::new_v4(),
        attempt,
        max_attempts,
        created_at: Utc::now(),
    }
}

#[test]
fn job_id_for_is_deterministic() {
    let (t, r) = (Uuid::new_v4(), Uuid::new_v4());
    let at = Utc.with_ymd_and_hms(2026, 1, 2, 3, 4, 5).unwrap();
    assert_eq!(
        job_id_for("task.assigned", t, r, at),
        job_id_for("task.assigned", t, r, at)
    );
}

#[test]
fn job_id_for_differs_when_any_input_differs() {
    let (t, r) = (Uuid::new_v4(), Uuid::new_v4());
    let at = Utc::now();
    let base = job_id_for("task.assigned", t, r, at);
    assert_ne!(base, job_id_for("task.assigned", Uuid::new_v4(), r, at));
    assert_ne!(base, job_id_for("task.assigned", t, Uuid::new_v4(), at));
    assert_ne!(
        base,
        job_id_for("task.assigned", t, r, at + chrono::Duration::nanoseconds(1))
    );
}

#[test]
fn delay_for_uses_tiers_then_repeats_the_last() {
    let ms = |a| delay_for(a, 1000).as_millis();
    assert_eq!(ms(1), 1000);
    assert_eq!(ms(2), 5000);
    assert_eq!(ms(3), 15000);
    assert_eq!(ms(4), 15000);
    assert_eq!(ms(100), 15000);
}

#[test]
fn delay_for_handles_attempt_zero_and_huge_base() {
    assert_eq!(delay_for(0, 10).as_millis(), 10);
    assert_eq!(delay_for(3, u64::MAX), Duration::from_millis(u64::MAX));
}

#[test]
fn delay_tiers_ms_lists_each_tier() {
    assert_eq!(delay_tiers_ms(50), vec![50, 250, 750]);
    assert_eq!(delay_tiers_ms(0), vec![0]);
}

#[test]
fn on_outcome_succeeds_on_ok() {
    assert_eq!(job(1, 6).on_outcome(Ok(()), 1000), Next::Succeeded);
}

#[test]
fn on_outcome_retries_with_next_attempt_and_delay() {
    let next = job(2, 6).on_outcome(Err(NotifyError::new("forced_failure")), 1000);
    assert_eq!(
        next,
        Next::Retry {
            attempt: 3,
            delay: Duration::from_millis(5000),
            error: "forced_failure".into()
        }
    );
}

#[test]
fn on_outcome_fails_on_the_last_attempt() {
    let next = job(6, 6).on_outcome(Err(NotifyError::new("provider_unavailable")), 1000);
    assert_eq!(
        next,
        Next::Failed {
            error: "provider_unavailable".into()
        }
    );
}

#[test]
fn on_outcome_fails_immediately_when_retry_max_is_zero() {
    let next = job(1, 1).on_outcome(Err(NotifyError::new("forced_failure")), 1000);
    assert!(matches!(next, Next::Failed { .. }));
}

#[test]
fn with_attempt_changes_only_the_attempt() {
    let j = job(1, 6);
    let n = j.with_attempt(4);
    assert_eq!(n.attempt, 4);
    assert_eq!(n.job_id, j.job_id);
}

#[test]
fn event_copies_job_fields() {
    let j = job(2, 6);
    let e = j.event(NotificationStatus::Queued, Some("x".into()), Utc::now());
    assert_eq!(e.job_id, j.job_id);
    assert_eq!(e.attempt, 2);
    assert_eq!(e.max_attempts, 6);
    assert_eq!(e.error.as_deref(), Some("x"));
}
