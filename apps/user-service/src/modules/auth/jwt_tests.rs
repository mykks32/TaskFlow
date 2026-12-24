//! Unit tests for `jwt.rs`; compiled only by `cargo test`.

use super::*;

const SECRET: &str = "unit-test-secret";

/// Sign arbitrary claims with `secret`, bypassing `Jwt::issue`.
fn sign(secret: &str, sub: &str, exp: i64) -> String {
    encode(
        &Header::default(),
        &Claims {
            sub: sub.to_string(),
            exp: exp as usize,
        },
        &EncodingKey::from_secret(secret.as_bytes()),
    )
    .unwrap()
}

#[test]
fn verify_returns_user_id_when_token_was_issued_by_same_secret() {
    let jwt = Jwt::new(SECRET.into(), 3600);
    let id = Uuid::new_v4();
    let token = jwt.issue(id).unwrap();
    assert_eq!(jwt.verify(&token), Some(id.to_string()));
}

#[test]
fn verify_returns_none_when_secret_differs() {
    let token = Jwt::new(SECRET.into(), 3600).issue(Uuid::new_v4()).unwrap();
    assert_eq!(Jwt::new("other-secret".into(), 3600).verify(&token), None);
}

#[test]
fn verify_returns_none_when_token_is_expired() {
    let jwt = Jwt::new(SECRET.into(), 3600);
    // Well past the 60s default leeway.
    let exp = (Utc::now() - Duration::hours(1)).timestamp();
    let token = sign(SECRET, &Uuid::new_v4().to_string(), exp);
    assert_eq!(jwt.verify(&token), None);
}

#[test]
fn verify_returns_none_when_issued_with_negative_lifetime() {
    let jwt = Jwt::new(SECRET.into(), -3600);
    let token = jwt.issue(Uuid::new_v4()).unwrap();
    assert_eq!(jwt.verify(&token), None);
}

#[test]
fn verify_returns_none_when_payload_is_tampered() {
    let jwt = Jwt::new(SECRET.into(), 3600);
    let token = jwt.issue(Uuid::new_v4()).unwrap();
    let mut parts: Vec<&str> = token.split('.').collect();
    // Swap in a payload for a different subject, keeping the old signature.
    let forged = sign(
        SECRET,
        &Uuid::new_v4().to_string(),
        Utc::now().timestamp() + 3600,
    );
    let forged_payload = forged.split('.').nth(1).unwrap();
    parts[1] = forged_payload;
    assert_eq!(jwt.verify(&parts.join(".")), None);
}

#[test]
fn verify_returns_none_when_signature_is_altered() {
    let jwt = Jwt::new(SECRET.into(), 3600);
    let token = jwt.issue(Uuid::new_v4()).unwrap();
    let (head, sig) = token.rsplit_once('.').unwrap();
    let flipped = if sig.starts_with('A') { "B" } else { "A" };
    let tampered = format!("{head}.{flipped}{}", &sig[1..]);
    assert_eq!(jwt.verify(&tampered), None);
}

#[test]
fn verify_returns_none_when_token_is_garbage() {
    let jwt = Jwt::new(SECRET.into(), 3600);
    for bad in ["", "garbage", "a.b.c", "....", "eyJhbGciOiJIUzI1NiJ9.e30."] {
        assert_eq!(jwt.verify(bad), None, "token {bad:?}");
    }
}

#[test]
fn verify_returns_none_when_token_is_unsigned_alg_none() {
    let jwt = Jwt::new(SECRET.into(), 3600);
    // {"alg":"none","typ":"JWT"} . {"sub":"x","exp":9999999999} . (empty)
    let token = "eyJhbGciOiJub25lIiwidHlwIjoiSldUIn0.eyJzdWIiOiJ4IiwiZXhwIjo5OTk5OTk5OTk5fQ.";
    assert_eq!(jwt.verify(token), None);
}

#[test]
fn verify_claims_returns_subject_and_expiry_when_token_is_fresh() {
    let jwt = Jwt::new(SECRET.into(), 3600);
    let id = Uuid::new_v4();
    let before = Utc::now().timestamp() + 3600;
    let token = jwt.issue(id).unwrap();
    let after = Utc::now().timestamp() + 3600;
    let (sub, exp) = jwt.verify_claims(&token).unwrap();
    assert_eq!(sub, id.to_string());
    assert!((before..=after).contains(&exp));
}

#[test]
fn verify_claims_returns_none_when_token_is_expired() {
    let jwt = Jwt::new(SECRET.into(), 3600);
    let exp = (Utc::now() - Duration::hours(1)).timestamp();
    let token = sign(SECRET, &Uuid::new_v4().to_string(), exp);
    assert_eq!(jwt.verify_claims(&token), None);
}

#[test]
fn verify_claims_returns_none_when_signature_is_altered() {
    let jwt = Jwt::new(SECRET.into(), 3600);
    let token = jwt.issue(Uuid::new_v4()).unwrap();
    let (head, sig) = token.rsplit_once('.').unwrap();
    let flipped = if sig.starts_with('A') { "B" } else { "A" };
    let tampered = format!("{head}.{flipped}{}", &sig[1..]);
    assert_eq!(jwt.verify_claims(&tampered), None);
}
