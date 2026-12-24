//! Unit tests for `dto.rs`; compiled only by `cargo test`.

use super::*;
use serde_json::json;

#[test]
fn register_body_parses_when_all_fields_present() {
    let b: RegisterBody =
        serde_json::from_value(json!({"email": "a@b.c", "name": "A", "password": "pw"})).unwrap();
    assert_eq!(
        (b.email.as_str(), b.name.as_str(), b.password.as_str()),
        ("a@b.c", "A", "pw")
    );
}

#[test]
fn register_body_rejects_missing_password() {
    assert!(serde_json::from_value::<RegisterBody>(json!({"email": "a", "name": "A"})).is_err());
}

#[test]
fn login_body_rejects_missing_email() {
    assert!(serde_json::from_value::<LoginBody>(json!({"password": "pw"})).is_err());
}

#[test]
fn verify_body_rejects_wrong_type() {
    assert!(serde_json::from_value::<VerifyBody>(json!({"token": 5})).is_err());
}

#[test]
fn auth_out_serializes_token_and_user() {
    let out = AuthOut {
        token: "t".into(),
        user: UserOut {
            id: "1".into(),
            email: "e".into(),
            name: "n".into(),
        },
    };
    let v = serde_json::to_value(out).unwrap();
    assert_eq!(
        v,
        json!({"token": "t", "user": {"id": "1", "email": "e", "name": "n"}})
    );
}

#[test]
fn verify_out_serializes_snake_case_fields() {
    let v = serde_json::to_value(VerifyOut {
        valid: true,
        user_id: "u".into(),
    })
    .unwrap();
    assert_eq!(v, json!({"valid": true, "user_id": "u"}));
}
