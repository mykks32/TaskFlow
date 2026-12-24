//! Unit tests for `repository.rs`; compiled only by `cargo test`.

use super::*;

#[test]
fn channel_is_prefixed_with_room_when_given_room_name() {
    assert_eq!(channel("lobby"), "room:lobby");
}

#[test]
fn channel_differs_when_rooms_differ() {
    assert_ne!(channel("a"), channel("b"));
}

#[test]
fn channel_matches_subscriber_pattern_when_room_is_empty() {
    assert!(channel("").starts_with("room:"));
}
