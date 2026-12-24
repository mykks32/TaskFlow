//! Unit tests for `consume.rs`; compiled only by `cargo test`.

use super::*;

#[test]
fn decide_acks_on_success() {
    assert_eq!(decide(None, 1), Action::Ack);
}

#[test]
fn decide_acks_and_drops_permanent_errors() {
    let e = AppError::InvalidPayload("x".into());
    assert_eq!(decide(Some(&e), 1), Action::Ack);
}

#[test]
fn decide_retries_transient_errors_with_growing_backoff() {
    let e = AppError::Broker("down".into());
    assert_eq!(
        decide(Some(&e), 1),
        Action::Retry(Duration::from_millis(500))
    );
    assert_eq!(
        decide(Some(&e), 3),
        Action::Retry(Duration::from_millis(1500))
    );
}

#[test]
fn decide_requeues_transient_errors_after_retries_are_used() {
    let e = AppError::Broker("down".into());
    assert_eq!(
        decide(Some(&e), RETRY_MAX + 1),
        Action::Requeue(Duration::from_millis(500 * u64::from(RETRY_MAX + 1)))
    );
}

#[test]
fn decide_is_fatal_when_the_channel_is_closed_at_any_attempt() {
    let e = AppError::ChannelClosed("closed".into());
    assert_eq!(decide(Some(&e), 1), Action::Fatal);
    assert_eq!(decide(Some(&e), RETRY_MAX + 1), Action::Fatal);
}

#[test]
fn decide_retries_then_requeues_when_planning_is_in_progress() {
    assert!(matches!(
        decide(Some(&AppError::InProgress), 1),
        Action::Retry(_)
    ));
    assert!(matches!(
        decide(Some(&AppError::InProgress), RETRY_MAX + 1),
        Action::Requeue(_)
    ));
}
