//! Unit tests for `repository.rs`; compiled only by `cargo test`.

use super::*;

#[test]
fn key_is_namespaced_by_job_id() {
    let id = Uuid::nil();
    assert_eq!(key(id), format!("notification:job:{id}"));
}

#[test]
fn status_text_round_trips_for_every_publishable_status() {
    for s in [
        NotificationStatus::Queued,
        NotificationStatus::Running,
        NotificationStatus::Succeeded,
        NotificationStatus::Failed,
    ] {
        assert_eq!(parse_status(status_str(s)), Some(s));
    }
}

#[test]
fn parse_status_rejects_unknown_text() {
    assert_eq!(parse_status("unknown"), None);
    assert_eq!(parse_status(""), None);
}
