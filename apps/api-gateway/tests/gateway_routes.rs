//! Gateway routes driven in-process against a fake gRPC backend (no infra needed).

mod common;

use axum::http::StatusCode;
use common::{
    EXPIRED_TOKEN, INVALID_TOKEN, TEST_USER_ID, UNAVAILABLE_TOKEN, app, app_with_backends_down,
    app_with_seen, json, send, send_auth, send_raw, send_with_token,
};
use serde_json::json;

#[tokio::test]
async fn health_returns_ok_when_backends_unreachable() {
    let app = app_with_backends_down().await;
    let res = send(&app, "GET", "/health", None).await;
    assert_eq!(res.status(), StatusCode::OK);
    assert!(res.headers().contains_key("x-request-id"));
}

#[tokio::test]
async fn returns_404_when_route_unknown() {
    let app = app().await;
    let res = send(&app, "GET", "/nope", None).await;
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
    assert!(res.headers().contains_key("x-request-id"));
}

#[tokio::test]
async fn returns_405_when_method_not_allowed() {
    let app = app().await;
    let res = send(&app, "GET", "/auth/login", None).await;
    assert_eq!(res.status(), StatusCode::METHOD_NOT_ALLOWED);
}

#[tokio::test]
async fn register_returns_token_and_user_envelope() {
    let app = app().await;
    let res = send(
        &app,
        "POST",
        "/auth/register",
        Some(json!({"email": "a@b.c", "name": "A", "password": "pw"})),
    )
    .await;
    assert_eq!(res.status(), StatusCode::OK);
    let rid = res.headers()["x-request-id"].to_str().unwrap().to_owned();
    let v = json(res).await;
    assert_eq!(v["data"]["token"], "tok-register");
    assert_eq!(v["data"]["user"]["email"], "a@b.c");
    assert_eq!(v["data"]["user"]["name"], "A");
    assert!(v["error"].is_null());
    assert_eq!(v["requestId"], rid);
}

#[tokio::test]
async fn register_never_exposes_password() {
    let app = app().await;
    let res = send(
        &app,
        "POST",
        "/auth/register",
        Some(json!({"email": "a@b.c", "name": "A", "password": "never-echo-this"})),
    )
    .await;
    let text = json(res).await.to_string();
    assert!(!text.contains("never-echo-this"));
}

#[tokio::test]
async fn register_returns_409_when_email_exists() {
    let app = app().await;
    let res = send(
        &app,
        "POST",
        "/auth/register",
        Some(json!({"email": "err:already_exists", "name": "A", "password": "pw"})),
    )
    .await;
    assert_eq!(res.status(), StatusCode::CONFLICT);
    let v = json(res).await;
    assert!(v["data"].is_null());
    assert_eq!(v["error"]["status"], "ALREADY_EXISTS");
    assert!(v["requestId"].is_string());
}

#[tokio::test]
async fn register_returns_400_when_backend_rejects_input() {
    let app = app().await;
    let res = send(
        &app,
        "POST",
        "/auth/register",
        Some(json!({"email": "err:invalid_argument", "name": "A", "password": "pw"})),
    )
    .await;
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    assert_eq!(json(res).await["error"]["status"], "INVALID_ARGUMENT");
}

#[tokio::test]
async fn login_returns_token_when_credentials_valid() {
    let app = app().await;
    let res = send(
        &app,
        "POST",
        "/auth/login",
        Some(json!({"email": "a@b.c", "password": "pw"})),
    )
    .await;
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(json(res).await["data"]["token"], "tok-login");
}

#[tokio::test]
async fn login_returns_401_when_credentials_wrong() {
    let app = app().await;
    let res = send(
        &app,
        "POST",
        "/auth/login",
        Some(json!({"email": "err:unauthenticated", "password": "pw"})),
    )
    .await;
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(json(res).await["error"]["status"], "UNAUTHENTICATED");
}

#[tokio::test]
async fn verify_returns_valid_true_when_token_good() {
    let app = app().await;
    let res = send(&app, "POST", "/auth/verify", Some(json!({"token": "good"}))).await;
    assert_eq!(res.status(), StatusCode::OK);
    let v = json(res).await;
    assert_eq!(v["data"]["valid"], true);
    assert_eq!(v["data"]["user_id"], TEST_USER_ID);
}

#[tokio::test]
async fn verify_returns_valid_false_with_200_when_token_bad() {
    let app = app().await;
    let res = send(&app, "POST", "/auth/verify", Some(json!({"token": "bad"}))).await;
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(json(res).await["data"]["valid"], false);
}

#[tokio::test]
async fn get_user_returns_user_envelope() {
    let app = app().await;
    let res = send_auth(&app, "GET", "/users/abc", None).await;
    assert_eq!(res.status(), StatusCode::OK);
    let v = json(res).await;
    assert_eq!(v["data"]["id"], "abc");
    assert_eq!(v["data"]["email"], "u@example.com");
}

#[tokio::test]
async fn get_user_returns_404_when_user_missing() {
    let app = app().await;
    let res = send_auth(&app, "GET", "/users/err:not_found", None).await;
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
    let v = json(res).await;
    assert_eq!(v["error"]["status"], "NOT_FOUND");
    assert_eq!(v["error"]["message"], "fake not_found");
}

#[tokio::test]
async fn get_user_returns_500_when_backend_internal_error() {
    let app = app().await;
    let res = send_auth(&app, "GET", "/users/err:boom", None).await;
    assert_eq!(res.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(json(res).await["error"]["status"], "INTERNAL");
}

#[tokio::test]
async fn get_user_returns_503_when_backend_reports_unavailable() {
    let app = app().await;
    let res = send_auth(&app, "GET", "/users/err:unavailable", None).await;
    assert_eq!(res.status(), StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn get_user_returns_503_when_user_service_down() {
    let app = app_with_backends_down().await;
    let res = send_auth(&app, "GET", "/users/abc", None).await;
    assert_eq!(res.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert!(res.headers().contains_key("x-request-id"));
}

#[tokio::test]
async fn create_project_returns_403_when_backend_denies() {
    let app = app().await;
    let res = send_auth(
        &app,
        "POST",
        "/projects",
        Some(json!({"name": "err:permission_denied", "owner_id": "u"})),
    )
    .await;
    assert_eq!(res.status(), StatusCode::FORBIDDEN);
    assert_eq!(json(res).await["error"]["status"], "PERMISSION_DENIED");
}

#[tokio::test]
async fn create_project_returns_project_envelope() {
    let app = app().await;
    let res = send_auth(
        &app,
        "POST",
        "/projects",
        Some(json!({"name": "P", "owner_id": "u1"})),
    )
    .await;
    assert_eq!(res.status(), StatusCode::OK);
    let v = json(res).await;
    assert_eq!(
        v["data"],
        json!({"id": "proj-1", "name": "P", "owner_id": TEST_USER_ID})
    );
}

#[tokio::test]
async fn create_project_returns_503_when_task_service_down() {
    let app = app_with_backends_down().await;
    let res = send_auth(
        &app,
        "POST",
        "/projects",
        Some(json!({"name": "P", "owner_id": "u1"})),
    )
    .await;
    assert_eq!(res.status(), StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn create_task_returns_task_with_project_from_path() {
    let app = app().await;
    let res = send_auth(
        &app,
        "POST",
        "/projects/p9/tasks",
        Some(json!({"title": "T", "description": "D", "created_by": "u"})),
    )
    .await;
    assert_eq!(res.status(), StatusCode::OK);
    let v = json(res).await;
    assert_eq!(v["data"]["project_id"], "p9");
    assert_eq!(v["data"]["title"], "T");
    assert_eq!(v["data"]["description"], "D");
}

#[tokio::test]
async fn create_task_forwards_empty_description_when_omitted() {
    let app = app().await;
    let res = send_auth(
        &app,
        "POST",
        "/projects/p9/tasks",
        Some(json!({"title": "T", "created_by": "u"})),
    )
    .await;
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(json(res).await["data"]["description"], "");
}

#[tokio::test]
async fn create_task_returns_404_when_project_missing() {
    let app = app().await;
    let res = send_auth(
        &app,
        "POST",
        "/projects/p9/tasks",
        Some(json!({"title": "err:not_found", "created_by": "u"})),
    )
    .await;
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn update_task_returns_updated_fields() {
    let app = app().await;
    let res = send_auth(
        &app,
        "PATCH",
        "/tasks/t7",
        Some(json!({"title": "New", "description": "Desc", "status": "done", "updated_by": "u"})),
    )
    .await;
    assert_eq!(res.status(), StatusCode::OK);
    let v = json(res).await;
    assert_eq!(v["data"]["id"], "t7");
    assert_eq!(v["data"]["title"], "New");
    assert_eq!(v["data"]["status"], "done");
    assert_eq!(v["data"]["description"], "Desc");
}

#[tokio::test]
async fn update_task_returns_404_when_task_missing() {
    let app = app().await;
    let res = send_auth(
        &app,
        "PATCH",
        "/tasks/t7",
        Some(json!({"title": "err:not_found", "status": "done", "updated_by": "u"})),
    )
    .await;
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn assign_task_returns_task_with_assignee() {
    let app = app().await;
    let res = send_auth(
        &app,
        "POST",
        "/tasks/t7/assign",
        Some(json!({"assignee_id": "u2", "assigned_by": "u1"})),
    )
    .await;
    assert_eq!(res.status(), StatusCode::OK);
    let v = json(res).await;
    assert_eq!(v["data"]["id"], "t7");
    assert_eq!(v["data"]["assignee_id"], "u2");
}

#[tokio::test]
async fn assign_task_returns_404_when_task_missing() {
    let app = app().await;
    let res = send_auth(
        &app,
        "POST",
        "/tasks/err:not_found/assign",
        Some(json!({"assignee_id": "u2", "assigned_by": "u1"})),
    )
    .await;
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn list_tasks_returns_paginated_envelope_without_next_on_last_page() {
    let app = app().await;
    let res = send_auth(&app, "GET", "/projects/last/tasks", None).await;
    assert_eq!(res.status(), StatusCode::OK);
    let v = json(res).await;
    assert_eq!(v["data"].as_array().unwrap().len(), 1);
    assert_eq!(v["meta"]["hasNextPage"], false);
    assert_eq!(v["meta"]["startCursor"], "c1");
    assert_eq!(v["meta"]["endCursor"], "c2");
    assert_eq!(v["links"]["self"], "/projects/last/tasks");
    assert!(v["links"]["next"].is_null());
    assert!(v["links"]["previous"].is_null());
}

#[tokio::test]
async fn list_tasks_returns_null_cursors_when_page_empty() {
    let app = app().await;
    let v = json(send_auth(&app, "GET", "/projects/empty/tasks", None).await).await;
    assert_eq!(v["data"].as_array().unwrap().len(), 0);
    assert!(v["meta"]["startCursor"].is_null());
    assert!(v["meta"]["endCursor"].is_null());
    assert!(v["links"]["next"].is_null());
}

#[tokio::test]
async fn list_tasks_builds_next_link_with_default_page_size_when_first_absent() {
    let app = app().await;
    let v = json(send_auth(&app, "GET", "/projects/more/tasks", None).await).await;
    assert_eq!(v["meta"]["hasNextPage"], true);
    assert_eq!(v["links"]["next"], "/projects/more/tasks?first=20&after=c2");
}

#[tokio::test]
async fn list_tasks_keeps_requested_page_size_in_next_link() {
    let app = app().await;
    let v = json(send_auth(&app, "GET", "/projects/more/tasks?first=5", None).await).await;
    assert_eq!(v["links"]["next"], "/projects/more/tasks?first=5&after=c2");
    assert_eq!(v["links"]["self"], "/projects/more/tasks?first=5");
}

#[tokio::test]
async fn list_tasks_forwards_first_and_after_to_backend() {
    let app = app().await;
    let v = json(send_auth(&app, "GET", "/projects/last/tasks?first=3&after=zz", None).await).await;
    assert_eq!(v["data"][0]["title"], "first=3;after=zz");
}

#[tokio::test]
async fn list_tasks_returns_400_when_first_not_a_number() {
    let app = app().await;
    let res = send_auth(&app, "GET", "/projects/last/tasks?first=abc", None).await;
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn list_tasks_returns_404_when_project_missing() {
    let app = app().await;
    let res = send_auth(&app, "GET", "/projects/err:not_found/tasks", None).await;
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn returns_4xx_when_json_malformed() {
    let app = app().await;
    let res = send_raw(&app, "POST", "/auth/login", "{not json").await;
    assert!(res.status().is_client_error(), "{}", res.status());
    assert!(res.headers().contains_key("x-request-id"));
}

#[tokio::test]
async fn returns_422_when_required_field_missing() {
    let app = app().await;
    let res = send(&app, "POST", "/auth/login", Some(json!({"email": "a@b.c"}))).await;
    assert_eq!(res.status(), StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn returns_415_when_content_type_missing() {
    let app = app().await;
    let res = send(&app, "POST", "/auth/login", None).await;
    assert_eq!(res.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
}

#[tokio::test]
async fn echoes_incoming_request_id_on_response() {
    let app = app().await;
    let req = axum::http::Request::builder()
        .uri("/health")
        .header("x-request-id", "client-id-1")
        .body(axum::body::Body::empty())
        .unwrap();
    let res = tower::ServiceExt::oneshot(app, req).await.unwrap();
    assert_eq!(res.headers()["x-request-id"], "client-id-1");
}

/// Every protected route as `(method, uri, body)`.
const PROTECTED: [(&str, &str, Option<&str>); 6] = [
    ("POST", "/projects", Some(r#"{"name":"P"}"#)),
    ("POST", "/projects/p9/tasks", Some(r#"{"title":"T"}"#)),
    (
        "PATCH",
        "/tasks/t7",
        Some(r#"{"title":"T","status":"done"}"#),
    ),
    ("POST", "/tasks/t7/assign", Some(r#"{"assignee_id":"u2"}"#)),
    ("GET", "/projects/p9/tasks", None),
    ("GET", "/users/abc", None),
];

/// Every protected task route as `(method, uri, body)` that a fake backend can be told to deny.
const FORBIDDEN: [(&str, &str, &str); 4] = [
    (
        "POST",
        "/projects/p9/tasks",
        r#"{"title":"err:permission_denied"}"#,
    ),
    (
        "PATCH",
        "/tasks/t7",
        r#"{"title":"err:permission_denied","status":"done"}"#,
    ),
    (
        "POST",
        "/tasks/err:permission_denied/assign",
        r#"{"assignee_id":"u2"}"#,
    ),
    ("GET", "/projects/err:permission_denied/tasks", ""),
];

#[tokio::test]
async fn protected_routes_return_401_with_challenge_when_token_missing() {
    let app = app().await;
    for (method, uri, body) in PROTECTED {
        let res = send_with_token(&app, method, uri, None, body).await;
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED, "{method} {uri}");
        assert_eq!(
            res.headers()["www-authenticate"],
            "Bearer",
            "{method} {uri}"
        );
        assert_eq!(json(res).await["error"]["status"], "UNAUTHENTICATED");
    }
}

#[tokio::test]
async fn protected_routes_return_401_when_token_invalid() {
    let app = app().await;
    for (method, uri, body) in PROTECTED {
        let res = send_with_token(&app, method, uri, Some(INVALID_TOKEN), body).await;
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED, "{method} {uri}");
        assert_eq!(res.headers()["www-authenticate"], "Bearer");
    }
}

#[tokio::test]
async fn protected_routes_return_401_when_token_expired() {
    let app = app().await;
    for (method, uri, body) in PROTECTED {
        let res = send_with_token(&app, method, uri, Some(EXPIRED_TOKEN), body).await;
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED, "{method} {uri}");
        assert_eq!(res.headers()["www-authenticate"], "Bearer");
    }
}

#[tokio::test]
async fn protected_routes_return_503_when_user_service_unavailable() {
    let app = app().await;
    for (method, uri, body) in PROTECTED {
        let res = send_with_token(&app, method, uri, Some(UNAVAILABLE_TOKEN), body).await;
        assert_eq!(
            res.status(),
            StatusCode::SERVICE_UNAVAILABLE,
            "{method} {uri}"
        );
    }
}

#[tokio::test]
async fn protected_routes_return_503_when_user_service_down() {
    let app = app_with_backends_down().await;
    for (method, uri, body) in PROTECTED {
        let res = send_with_token(&app, method, uri, Some(common::TEST_TOKEN), body).await;
        assert_eq!(
            res.status(),
            StatusCode::SERVICE_UNAVAILABLE,
            "{method} {uri}"
        );
    }
}

#[tokio::test]
async fn protected_routes_return_401_when_scheme_is_not_bearer() {
    let app = app().await;
    let req = axum::http::Request::builder()
        .uri("/users/abc")
        .header("authorization", "Basic not-base64")
        .body(axum::body::Body::empty())
        .unwrap();
    let res = tower::ServiceExt::oneshot(app, req).await.unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn protected_routes_return_401_when_token_only_in_query() {
    let app = app().await;
    let res = send(&app, "GET", "/users/abc?token=good", None).await;
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn task_routes_return_403_when_task_service_denies_caller() {
    let app = app().await;
    for (method, uri, body) in FORBIDDEN {
        let raw = (!body.is_empty()).then_some(body);
        let res = send_with_token(&app, method, uri, Some(common::TEST_TOKEN), raw).await;
        assert_eq!(res.status(), StatusCode::FORBIDDEN, "{method} {uri}");
        assert_eq!(json(res).await["error"]["status"], "PERMISSION_DENIED");
    }
}

#[tokio::test]
async fn public_routes_work_without_token() {
    let app = app().await;
    let res = send(&app, "GET", "/health", None).await;
    assert_eq!(res.status(), StatusCode::OK);
    let res = send(
        &app,
        "POST",
        "/auth/register",
        Some(json!({"email": "a@b.c", "name": "A", "password": "pw"})),
    )
    .await;
    assert_eq!(res.status(), StatusCode::OK);
    let res = send(
        &app,
        "POST",
        "/auth/login",
        Some(json!({"email": "a@b.c", "password": "pw"})),
    )
    .await;
    assert_eq!(res.status(), StatusCode::OK);
    let res = send(&app, "POST", "/auth/verify", Some(json!({"token": "good"}))).await;
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn forwards_token_user_when_body_sends_other_identity() {
    let (app, seen) = app_with_seen().await;
    let other = "11111111-1111-4111-8111-111111111111";
    let calls = [
        ("POST", "/projects", json!({"name": "P", "owner_id": other})),
        (
            "POST",
            "/projects/p9/tasks",
            json!({"title": "T", "created_by": other}),
        ),
        (
            "PATCH",
            "/tasks/t7",
            json!({"title": "T", "status": "done", "updated_by": other}),
        ),
        (
            "POST",
            "/tasks/t7/assign",
            json!({"assignee_id": "u2", "assigned_by": other}),
        ),
    ];
    for (method, uri, body) in calls {
        let res = send_auth(&app, method, uri, Some(body)).await;
        assert_eq!(res.status(), StatusCode::OK, "{method} {uri}");
    }
    let res = send_auth(&app, "GET", "/projects/p9/tasks", None).await;
    assert_eq!(res.status(), StatusCode::OK);

    let seen = seen.lock().unwrap().clone();
    let ops: Vec<_> = seen.iter().map(|(op, _)| *op).collect();
    assert_eq!(
        ops,
        [
            "create_project",
            "create_task",
            "update_task",
            "assign_task",
            "list_tasks"
        ]
    );
    for (op, identity) in seen {
        assert_eq!(identity, TEST_USER_ID, "{op}");
    }
}

#[tokio::test]
async fn returns_401_not_422_when_token_bad_and_body_invalid() {
    let app = app().await;
    for token in [None, Some(INVALID_TOKEN), Some(EXPIRED_TOKEN)] {
        let res = send_with_token(&app, "POST", "/projects", token, Some("{not json")).await;
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED, "{token:?}");
        let res = send_with_token(&app, "POST", "/projects/p9/tasks", token, Some("{}")).await;
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED, "{token:?}");
    }
}

#[tokio::test]
async fn returns_422_when_token_good_and_body_missing_fields() {
    let app = app().await;
    let res = send_with_token(
        &app,
        "POST",
        "/projects/p9/tasks",
        Some(common::TEST_TOKEN),
        Some("{}"),
    )
    .await;
    assert_eq!(res.status(), StatusCode::UNPROCESSABLE_ENTITY);
}
