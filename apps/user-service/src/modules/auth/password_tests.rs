//! Unit tests for `password.rs`; compiled only by `cargo test`.

use super::*;

#[test]
fn verify_succeeds_when_password_matches_hash() {
    let h = hash("correct horse").unwrap();
    assert!(verify("correct horse", &h));
}

#[test]
fn verify_fails_when_password_is_wrong() {
    let h = hash("correct horse").unwrap();
    assert!(!verify("battery staple", &h));
}

#[test]
fn hash_differs_when_same_password_is_hashed_twice() {
    let a = hash("same-input").unwrap();
    let b = hash("same-input").unwrap();
    assert_ne!(a, b);
    assert!(verify("same-input", &a));
    assert!(verify("same-input", &b));
}

#[test]
fn hash_is_argon2id_phc_string_and_does_not_contain_plaintext() {
    let h = hash("plaintext-secret").unwrap();
    assert!(h.starts_with("$argon2id$"));
    assert!(!h.contains("plaintext-secret"));
}

#[test]
fn verify_returns_false_when_hash_is_malformed() {
    assert!(!verify("pw", "not-a-phc-string"));
    assert!(!verify("pw", ""));
    assert!(!verify("pw", "$argon2id$garbage"));
}
