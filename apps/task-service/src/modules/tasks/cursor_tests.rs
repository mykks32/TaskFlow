//! Unit tests for `cursor.rs`; compiled only by `cargo test`.

use super::*;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::TimeZone;

fn sample() -> (DateTime<Utc>, Uuid) {
    let ts = Utc
        .with_ymd_and_hms(2025, 3, 14, 15, 9, 26)
        .unwrap()
        .with_timezone(&Utc)
        + chrono::Duration::microseconds(123_456);
    (
        ts,
        Uuid::parse_str("67e55044-10b1-426f-9247-bb680e5fe0c8").unwrap(),
    )
}

fn assert_invalid(result: Result<(DateTime<Utc>, Uuid)>) {
    match result {
        Err(AppError::InvalidArgument(msg)) => assert_eq!(msg, "invalid cursor"),
        other => panic!("expected invalid cursor error, got {other:?}"),
    }
}

#[test]
fn decode_returns_original_position_when_cursor_was_encoded() {
    let (ts, id) = sample();
    let decoded = decode(&encode(ts, id)).unwrap();
    assert_eq!(decoded, (ts, id));
}

#[test]
fn encode_is_deterministic_when_called_twice_with_same_input() {
    let (ts, id) = sample();
    assert_eq!(encode(ts, id), encode(ts, id));
}

#[test]
fn encode_differs_when_ids_differ() {
    let (ts, id) = sample();
    assert_ne!(encode(ts, id), encode(ts, Uuid::nil()));
}

#[test]
fn encode_is_url_safe_when_used_in_a_query_string() {
    for i in 0..500u128 {
        let ts = sample().0 + chrono::Duration::seconds(i as i64 * 977);
        let id = Uuid::from_u128(i.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let c = encode(ts, id);
        assert!(
            c.chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_'),
            "cursor {c} contains characters that need URL escaping"
        );
    }
}

#[test]
fn decode_rejects_cursor_when_input_is_empty() {
    assert_invalid(decode(""));
}

#[test]
fn decode_rejects_cursor_when_input_is_not_base64() {
    assert_invalid(decode("!!! not base64 !!!"));
    assert_invalid(decode("abc+/="));
}

#[test]
fn decode_rejects_cursor_when_payload_is_not_utf8() {
    assert_invalid(decode(
        &URL_SAFE_NO_PAD.encode([0xff, 0xfe, 0xfd, b'|', 0xc0]),
    ));
}

#[test]
fn decode_rejects_cursor_when_separator_is_missing() {
    assert_invalid(decode(&URL_SAFE_NO_PAD.encode("2025-03-14T15:09:26+00:00")));
}

#[test]
fn decode_rejects_cursor_when_timestamp_is_invalid() {
    let id = Uuid::nil();
    assert_invalid(decode(&URL_SAFE_NO_PAD.encode(format!("yesterday|{id}"))));
}

#[test]
fn decode_rejects_cursor_when_uuid_is_invalid() {
    assert_invalid(decode(
        &URL_SAFE_NO_PAD.encode("2025-03-14T15:09:26+00:00|not-a-uuid"),
    ));
}

#[test]
fn decode_rejects_cursor_when_it_is_truncated() {
    let (ts, id) = sample();
    let full = encode(ts, id);
    for len in 0..full.len() {
        // Every strict prefix must fail cleanly rather than panic or decode to a wrong position.
        if let Ok(decoded) = decode(&full[..len]) {
            panic!("prefix of length {len} decoded to {decoded:?}");
        }
    }
}
