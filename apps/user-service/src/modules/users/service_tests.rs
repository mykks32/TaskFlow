//! Unit tests for `service.rs`; compiled only by `cargo test`.

use super::*;
use sqlx::postgres::PgPoolOptions;

/// Service backed by a lazy pool to an unreachable address; any query would error with `Database`.
fn service_without_db() -> UsersService {
    let pool = PgPoolOptions::new()
        .acquire_timeout(std::time::Duration::from_millis(200))
        .connect_lazy("postgres://u:p@127.0.0.1:1/none")
        .unwrap();
    UsersService::new(
        UsersRepository::new(pool),
        AuthService::new("unit-secret".into(), 3600),
    )
}

#[tokio::test]
async fn register_rejects_with_invalid_argument_when_email_empty() {
    let r = service_without_db()
        .register(String::new(), "N".into(), "pw".into())
        .await;
    assert!(matches!(r, Err(AppError::InvalidArgument(_))));
}

#[tokio::test]
async fn register_rejects_with_invalid_argument_when_password_empty() {
    let r = service_without_db()
        .register("a@example.com".into(), "N".into(), String::new())
        .await;
    assert!(matches!(r, Err(AppError::InvalidArgument(_))));
}

#[tokio::test]
async fn verify_token_returns_user_id_when_token_issued_by_service_auth() {
    let svc = service_without_db();
    let id = Uuid::new_v4();
    let token = AuthService::new("unit-secret".into(), 3600)
        .issue_token(id)
        .unwrap();
    assert_eq!(svc.verify_token(&token), Some(id.to_string()));
}

#[tokio::test]
async fn verify_token_returns_none_when_token_invalid() {
    assert_eq!(service_without_db().verify_token("nope"), None);
}
