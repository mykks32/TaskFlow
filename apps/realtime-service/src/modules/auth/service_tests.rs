//! Unit tests for `service.rs`; compiled only by `cargo test`.

use super::*;
use axum::http::HeaderValue;

fn headers(pairs: &[(&'static str, &str)]) -> HeaderMap {
    let mut h = HeaderMap::new();
    for (k, v) in pairs {
        h.append(*k, HeaderValue::from_str(v).unwrap());
    }
    h
}

#[test]
fn extract_token_reads_authorization_header_when_bearer() {
    let t = extract_token(&headers(&[("authorization", "Bearer abc.def.ghi")])).unwrap();
    assert_eq!(t.value, "abc.def.ghi");
    assert!(!t.via_subprotocol);
}

#[test]
fn extract_token_accepts_lowercase_scheme() {
    let t = extract_token(&headers(&[("authorization", "bearer tok")])).unwrap();
    assert_eq!(t.value, "tok");
}

#[test]
fn extract_token_reads_subprotocol_when_bearer_form() {
    let t = extract_token(&headers(&[("sec-websocket-protocol", "bearer, abc.def")])).unwrap();
    assert_eq!(t.value, "abc.def");
    assert!(t.via_subprotocol);
}

#[test]
fn extract_token_prefers_authorization_over_subprotocol() {
    let t = extract_token(&headers(&[
        ("authorization", "Bearer from-header"),
        ("sec-websocket-protocol", "bearer, from-proto"),
    ]))
    .unwrap();
    assert_eq!(t.value, "from-header");
}

#[test]
fn extract_token_fails_when_no_headers() {
    assert_eq!(
        extract_token(&HeaderMap::new()),
        Err(AuthError::Unauthorized)
    );
}

#[test]
fn extract_token_fails_when_scheme_is_not_bearer() {
    let h = headers(&[("authorization", "Basic dXNlcjpwYXNz")]);
    assert_eq!(extract_token(&h), Err(AuthError::Unauthorized));
}

#[test]
fn extract_token_fails_when_bearer_has_no_token() {
    for v in ["Bearer", "Bearer   ", "tokenonly"] {
        let h = headers(&[("authorization", v)]);
        assert_eq!(extract_token(&h), Err(AuthError::Unauthorized), "{v}");
    }
}

#[test]
fn extract_token_fails_when_subprotocol_has_no_token() {
    for v in ["bearer", "bearer,", "chat, json"] {
        let h = headers(&[("sec-websocket-protocol", v)]);
        assert_eq!(extract_token(&h), Err(AuthError::Unauthorized), "{v}");
    }
}

#[test]
fn extract_token_ignores_query_token_when_no_header() {
    // Only headers are consulted, so a `?token=` in the URI can never authenticate.
    let uri: axum::http::Uri = "/ws?project_id=x&token=secret".parse().unwrap();
    assert!(uri.query().unwrap().contains("token=secret"));
    assert_eq!(
        extract_token(&HeaderMap::new()),
        Err(AuthError::Unauthorized)
    );
}

#[test]
fn token_debug_redacts_value() {
    let t = Token {
        value: "supersecret".into(),
        via_subprotocol: false,
    };
    assert!(!format!("{t:?}").contains("supersecret"));
}

#[test]
fn is_expired_when_expiry_is_known_and_not_in_the_future() {
    assert!(is_expired(100, 100));
    assert!(is_expired(99, 100));
    assert!(!is_expired(101, 100));
}

#[test]
fn is_expired_false_when_expiry_unknown() {
    assert!(!is_expired(0, 100));
}
