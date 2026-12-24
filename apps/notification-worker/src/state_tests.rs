//! Unit tests for `state.rs`; compiled only by `cargo test`.

use super::*;

#[test]
fn default_config_matches_documented_values() {
    let cfg = WorkerConfig::default();
    assert_eq!(cfg.retry_max, 5);
    assert_eq!(cfg.retry_base_ms, 1000);
    assert_eq!(cfg.max_attempts(), 6);
    assert_eq!(cfg.queue_prefix, "");
    assert_eq!(cfg.exchange, "taskflow.events");
    assert!(!cfg.is_test_scoped());
}

#[test]
fn queue_names_have_no_prefix_by_default() {
    let cfg = WorkerConfig::default();
    assert_eq!(cfg.jobs_queue(), "notifications.jobs");
    assert_eq!(cfg.task_events_queue(), "notifications.task-events");
    assert_eq!(cfg.delay_queue(5000), "notifications.jobs.delay.5000");
}

#[test]
fn queue_names_all_carry_the_prefix() {
    let cfg = WorkerConfig {
        queue_prefix: "t1.".into(),
        ..Default::default()
    };
    assert_eq!(cfg.jobs_queue(), "t1.notifications.jobs");
    assert_eq!(cfg.task_events_queue(), "t1.notifications.task-events");
    assert_eq!(cfg.delay_queue(50), "t1.notifications.jobs.delay.50");
}

#[test]
fn max_attempts_does_not_overflow() {
    let cfg = WorkerConfig {
        retry_max: u32::MAX,
        ..Default::default()
    };
    assert_eq!(cfg.max_attempts(), u32::MAX);
}
