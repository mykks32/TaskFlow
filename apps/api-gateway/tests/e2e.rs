//! End-to-end flow through the gateway router against the real backends.

mod common;

use api_gateway::state::AppState;
use axum::Router;
use axum::http::StatusCode;
use common::{json, send, send_with_token};
use contracts::task::v1::task_service_client::TaskServiceClient;
use contracts::user::v1::user_service_client::UserServiceClient;
use serde_json::json;
use tonic::transport::Channel;

fn client_channel(var: &str, default: &str) -> Channel {
    Channel::from_shared(config::env_or(var, default))
        .unwrap()
        .connect_lazy()
}

fn gateway() -> Router {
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
    api_gateway::modules::router(state).layer(axum::middleware::from_fn(
        api_gateway::common::request_id::middleware,
    ))
}

/// Registers a fresh user and returns `(user_id, token, email)`.
async fn register(app: &Router, label: &str) -> (String, String, String) {
    let suffix = uuid::Uuid::new_v4().simple().to_string();
    let email = format!("e2e-{label}-{suffix}@example.com");
    let res = send(
        app,
        "POST",
        "/auth/register",
        Some(json!({"email": email, "name": label, "password": format!("pw-{suffix}")})),
    )
    .await;
    assert_eq!(res.status(), StatusCode::OK);
    let v = json(res).await;
    let id = v["data"]["user"]["id"].as_str().unwrap().to_owned();
    let token = v["data"]["token"].as_str().unwrap().to_owned();
    assert!(!token.is_empty());
    (id, token, email)
}

/// Sends a JSON request with a bearer token and returns the status and body.
async fn call(
    app: &Router,
    method: &str,
    uri: &str,
    token: Option<&str>,
    body: Option<serde_json::Value>,
) -> (StatusCode, serde_json::Value) {
    let raw = body.map(|b| b.to_string());
    let res = send_with_token(app, method, uri, token, raw.as_deref()).await;
    let status = res.status();
    (status, json(res).await)
}

#[tokio::test]
#[ignore = "requires user-service and task-service running (make stack)"]
async fn project_authorization_holds_when_real_backends_running() {
    let app = gateway();
    let (a_id, a_token, a_email) = register(&app, "a").await;
    let (b_id, b_token, _) = register(&app, "b").await;

    let (status, v) = call(
        &app,
        "POST",
        "/projects",
        Some(&a_token),
        Some(json!({"name": "e2e project"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{v}");
    assert_eq!(v["data"]["owner_id"], a_id);
    let project_id = v["data"]["id"].as_str().unwrap().to_owned();

    let (status, v) = call(
        &app,
        "POST",
        &format!("/projects/{project_id}/tasks"),
        Some(&a_token),
        Some(json!({"title": "first", "description": "keep me"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{v}");
    let task_id = v["data"]["id"].as_str().unwrap().to_owned();

    let list_uri = format!("/projects/{project_id}/tasks");
    let task_uri = format!("/tasks/{task_id}");
    let assign_uri = format!("/tasks/{task_id}/assign");
    let update_body = json!({"title": "renamed", "status": "done"});
    let assign_b = json!({"assignee_id": b_id});

    // B is an outsider: every project-scoped route is forbidden.
    let (status, v) = call(
        &app,
        "POST",
        &assign_uri,
        Some(&b_token),
        Some(assign_b.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{v}");
    assert_eq!(v["error"]["status"], "PERMISSION_DENIED");
    let (status, _) = call(&app, "GET", &list_uri, Some(&b_token), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = call(
        &app,
        "PATCH",
        &task_uri,
        Some(&b_token),
        Some(update_body.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Without a token every protected route is 401.
    let (status, _) = call(&app, "POST", &assign_uri, None, Some(assign_b.clone())).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = call(&app, "GET", &list_uri, None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = call(&app, "PATCH", &task_uri, None, Some(update_body.clone())).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = call(&app, "GET", &format!("/users/{a_id}"), None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // The owner works, and a forged identity in the body is ignored.
    let (status, v) = call(
        &app,
        "PATCH",
        &task_uri,
        Some(&a_token),
        Some(json!({"title": "renamed", "status": "in_progress", "updated_by": b_id})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{v}");
    assert_eq!(v["data"]["title"], "renamed");
    let (status, v) = call(&app, "GET", &format!("/users/{a_id}"), Some(&b_token), None).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    assert_eq!(v["data"]["email"], a_email);

    // A assigns B, which makes B a member who can list but still cannot assign.
    let (status, v) = call(
        &app,
        "POST",
        &assign_uri,
        Some(&a_token),
        Some(assign_b.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{v}");
    assert_eq!(v["data"]["assignee_id"], b_id);
    let (status, v) = call(&app, "GET", &list_uri, Some(&b_token), None).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    assert_eq!(v["data"][0]["id"], task_id);
    let (status, _) = call(&app, "POST", &assign_uri, Some(&b_token), Some(assign_b)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}
