//! Unit tests for `repository.rs`; compiled only by `cargo test`.

use super::*;

#[test]
fn key_is_prefixed_with_presence_when_given_room_name() {
    assert_eq!(key("lobby"), "presence:lobby");
}

#[test]
fn key_differs_when_rooms_differ() {
    assert_ne!(key("a"), key("b"));
}
