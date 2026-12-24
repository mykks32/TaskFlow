//! Unit tests for `service.rs`; compiled only by `cargo test`.

use super::*;
use sqlx::postgres::PgPoolOptions;

// A lazy pool never connects, so these tests prove validation fails before any database access.
fn service() -> ProjectsService {
    let pool = PgPoolOptions::new()
        .acquire_timeout(std::time::Duration::from_millis(200))
        .connect_lazy("postgres://nobody@127.0.0.1:1/none")
        .unwrap();
    ProjectsService::new(ProjectsRepository::new(pool))
}

#[tokio::test]
async fn create_rejects_project_when_name_is_empty() {
    let err = service()
        .create(String::new(), Uuid::new_v4().to_string())
        .await
        .unwrap_err();
    assert!(matches!(err, AppError::InvalidArgument(m) if m == "name is required"));
}

#[tokio::test]
async fn create_rejects_project_when_owner_id_is_not_a_uuid() {
    let err = service()
        .create("Sprint".into(), "not-a-uuid".into())
        .await
        .unwrap_err();
    assert!(matches!(err, AppError::InvalidArgument(m) if m == "invalid owner_id"));
}

#[tokio::test]
async fn create_rejects_project_when_owner_id_is_empty() {
    let err = service()
        .create("Sprint".into(), String::new())
        .await
        .unwrap_err();
    assert!(matches!(err, AppError::InvalidArgument(_)));
}

#[tokio::test]
async fn has_access_rejects_when_project_id_is_not_a_uuid() {
    let err = service()
        .has_access("nope", &Uuid::new_v4().to_string())
        .await
        .unwrap_err();
    assert!(matches!(err, AppError::InvalidArgument(m) if m == "invalid project_id"));
}

#[tokio::test]
async fn has_access_rejects_when_user_id_is_not_a_uuid() {
    let err = service()
        .has_access(&Uuid::new_v4().to_string(), "")
        .await
        .unwrap_err();
    assert!(matches!(err, AppError::InvalidArgument(m) if m == "invalid user_id"));
}
