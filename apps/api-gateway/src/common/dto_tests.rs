//! Unit tests for `dto.rs`; compiled only by `cargo test`.

use super::*;

#[test]
fn user_out_serializes_without_password_field() {
    let v = serde_json::to_value(UserOut {
        id: "1".into(),
        email: "e".into(),
        name: "n".into(),
    })
    .unwrap();
    assert_eq!(v, serde_json::json!({"id": "1", "email": "e", "name": "n"}));
}
