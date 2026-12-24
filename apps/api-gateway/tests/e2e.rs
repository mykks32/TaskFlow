//! End-to-end flow through the gateway router against the real backends.

mod common;

use api_gateway::state::AppState;
use axum::http::StatusCode;
use common::{json, send};
use contracts::task::v1::task_service_client::TaskServiceClient;
use contracts::user::v1::user_service_client::UserServiceClient;
use serde_json::json;
use tonic::transport::Channel;

fn client_channel(var: &str, default: &str) -> Channel {
    Channel::from_shared(config::env_or(var, default))
        .unwrap()
        .connect_lazy()
}

#[tokio::test]
#[ignore = "requires user-service and task-service running (make stack)"]
async fn full_flow_works_when_real_backends_running() {
    config::load();
    let state = AppState {
        users: UserServiceClient::new(client_channel(
            "USER_SERVICE_ADDR",
            "http://127.0.0.1:50051",
        )),
        tasks: TaskServiceClient::new(client_channel(
            "TASK_SERVICE_ADDR",
            "http://127.0.0.1:50052",
        )),
    };
    let app = api_gateway::modules::router(state).layer(axum::middleware::from_fn(
        api_gateway::common::request_id::middleware,
    ));

    let suffix = uuid::Uuid::new_v4().simple().to_string();
    let email = format!("e2e-{suffix}@example.com");
    let password = format!("pw-{suffix}");

    let res = send(
        &app,
        "POST",
        "/auth/register",
        Some(json!({"email": email, "name": "E2E", "password": password})),
    )
    .await;
    assert_eq!(res.status(), StatusCode::OK);
    let user_id = json(res).await["data"]["user"]["id"]
        .as_str()
        .unwrap()
        .to_owned();

    let res = send(
        &app,
        "POST",
        "/auth/login",
        Some(json!({"email": email, "password": password})),
    )
    .await;
    assert_eq!(res.status(), StatusCode::OK);
    let token = json(res).await["data"]["token"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(!token.is_empty());

    let res = send(
        &app,
        "POST",
        "/projects",
        Some(json!({"name": "e2e project", "owner_id": user_id})),
    )
    .await;
    assert_eq!(res.status(), StatusCode::OK);
    let project_id = json(res).await["data"]["id"].as_str().unwrap().to_owned();

    let res = send(
        &app,
        "POST",
        &format!("/projects/{project_id}/tasks"),
        Some(json!({"title": "first", "description": "keep me", "created_by": user_id})),
    )
    .await;
    assert_eq!(res.status(), StatusCode::OK);
    let task_id = json(res).await["data"]["id"].as_str().unwrap().to_owned();

    let res = send(&app, "GET", &format!("/projects/{project_id}/tasks"), None).await;
    assert_eq!(res.status(), StatusCode::OK);
    let v = json(res).await;
    assert_eq!(v["data"].as_array().unwrap().len(), 1);
    assert_eq!(v["data"][0]["id"], task_id);

    let res = send(
        &app,
        "PATCH",
        &format!("/tasks/{task_id}"),
        Some(json!({"title": "renamed", "description": "keep me", "status": "in_progress", "updated_by": user_id})),
    )
    .await;
    let status = res.status();
    let v = json(res).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    assert_eq!(v["data"]["title"], "renamed");

    let res = send(
        &app,
        "POST",
        &format!("/tasks/{task_id}/assign"),
        Some(json!({"assignee_id": user_id, "assigned_by": user_id})),
    )
    .await;
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(json(res).await["data"]["assignee_id"], user_id);

    let res = send(&app, "GET", &format!("/users/{user_id}"), None).await;
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(json(res).await["data"]["email"], email);
}
