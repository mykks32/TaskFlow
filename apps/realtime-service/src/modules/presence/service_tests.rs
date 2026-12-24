//! Unit tests for `service.rs`; compiled only by `cargo test`.

use super::*;

fn parse(s: &str) -> serde_json::Value {
    serde_json::from_str(s).expect("valid json")
}

#[test]
fn event_has_presence_shape_when_client_joins() {
    let v = parse(&event("join", "lobby", "c1", 3));
    assert_eq!(
        v,
        serde_json::json!({
            "type": "presence",
            "event": "join",
            "room": "lobby",
            "client": "c1",
            "clients": 3,
        })
    );
}

#[test]
fn event_reports_leave_with_zero_clients_when_last_client_leaves() {
    let v = parse(&event("leave", "r", "c1", 0));
    assert_eq!(v["event"], "leave");
    assert_eq!(v["clients"], 0);
}

#[test]
fn event_escapes_special_characters_when_room_contains_quotes() {
    let v = parse(&event("join", "a\"b\\c", "c1", 1));
    assert_eq!(v["room"], "a\"b\\c");
}
