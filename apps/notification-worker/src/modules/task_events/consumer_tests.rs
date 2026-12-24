//! Unit tests for `consumer.rs`; compiled only by `cargo test`.

use super::*;

#[test]
fn bind_pattern_is_task_hash_only() {
    assert_eq!(BIND_PATTERN, "task.#");
}

#[test]
fn bind_pattern_cannot_match_notification_keys() {
    assert!(!BIND_PATTERN.starts_with("notification"));
    assert_ne!(BIND_PATTERN, contracts::routing_key::NOTIFICATION_PATTERN);
}
