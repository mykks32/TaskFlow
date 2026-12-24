//! Unit tests for `main.rs`; compiled only by `cargo test`.

use super::check_status;

/// 2xx status lines are healthy.
#[test]
fn accepts_2xx_status() {
    assert!(check_status("HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\nok").is_ok());
    assert!(check_status("HTTP/1.0 204 No Content\r\n\r\n").is_ok());
}

/// Non-2xx status lines are unhealthy and report the code.
#[test]
fn rejects_non_2xx_status() {
    assert_eq!(
        check_status("HTTP/1.1 503 Service Unavailable\r\n"),
        Err("HTTP status 503".into())
    );
    assert!(check_status("HTTP/1.1 404 Not Found\r\n").is_err());
}

/// Empty or non-HTTP responses are unhealthy.
#[test]
fn rejects_garbage_or_empty_response() {
    assert!(check_status("").is_err());
    assert!(check_status("hello").is_err());
}
