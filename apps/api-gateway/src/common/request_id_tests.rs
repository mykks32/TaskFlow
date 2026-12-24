//! Unit tests for `request_id.rs`; compiled only by `cargo test`.

use super::*;
use axum::Router;
use axum::http::{Request, StatusCode};
use axum::middleware::from_fn;
use axum::response::IntoResponse;
use axum::routing::get;
use tower::ServiceExt;

fn app() -> Router {
    Router::new()
        .route(
            "/json",
            get(|| async { axum::Json(serde_json::json!({"data": 1})) }),
        )
        .route(
            "/array",
            get(|| async { axum::Json(serde_json::json!([1, 2])) }),
        )
        .route("/text", get(|| async { "ok" }))
        .route(
            "/bad-json",
            get(|| async {
                ([(header::CONTENT_TYPE, "application/json")], "not json").into_response()
            }),
        )
        .layer(from_fn(middleware))
}

async fn call(uri: &str, id: Option<&str>) -> Response {
    let mut req = Request::builder().uri(uri);
    if let Some(id) = id {
        req = req.header(HEADER, id);
    }
    app()
        .oneshot(req.body(Body::empty()).unwrap())
        .await
        .unwrap()
}

async fn body_of(res: Response) -> Vec<u8> {
    to_bytes(res.into_body(), usize::MAX)
        .await
        .unwrap()
        .to_vec()
}

#[tokio::test]
async fn generates_uuid_when_header_absent() {
    let res = call("/text", None).await;
    let id = res.headers()[HEADER].to_str().unwrap();
    assert!(uuid::Uuid::parse_str(id).is_ok(), "{id}");
}

#[tokio::test]
async fn generates_distinct_ids_per_request() {
    let a = call("/text", None).await.headers()[HEADER].clone();
    let b = call("/text", None).await.headers()[HEADER].clone();
    assert_ne!(a, b);
}

#[tokio::test]
async fn echoes_incoming_id_when_valid() {
    let res = call("/text", Some("abc-123")).await;
    assert_eq!(res.headers()[HEADER], "abc-123");
}

#[tokio::test]
async fn generates_id_when_incoming_is_empty() {
    let res = call("/text", Some("")).await;
    let id = res.headers()[HEADER].to_str().unwrap();
    assert!(uuid::Uuid::parse_str(id).is_ok());
}

#[tokio::test]
async fn generates_id_when_incoming_is_not_visible_ascii() {
    let req = Request::builder()
        .uri("/text")
        .header(HEADER, HeaderValue::from_bytes(&[0xff, 0xfe]).unwrap())
        .body(Body::empty())
        .unwrap();
    let res = app().oneshot(req).await.unwrap();
    let id = res.headers()[HEADER].to_str().unwrap();
    assert!(uuid::Uuid::parse_str(id).is_ok());
}

#[tokio::test]
async fn injects_request_id_into_json_object_body() {
    let res = call("/json", Some("rid-1")).await;
    let v: serde_json::Value = serde_json::from_slice(&body_of(res).await).unwrap();
    assert_eq!(v["requestId"], "rid-1");
    assert_eq!(v["data"], 1);
}

#[tokio::test]
async fn leaves_json_array_body_unchanged() {
    let res = call("/array", Some("rid-1")).await;
    assert_eq!(res.headers()[HEADER], "rid-1");
    let v: serde_json::Value = serde_json::from_slice(&body_of(res).await).unwrap();
    assert_eq!(v, serde_json::json!([1, 2]));
}

#[tokio::test]
async fn leaves_non_json_body_untouched() {
    let res = call("/text", None).await;
    assert_eq!(body_of(res).await, b"ok");
}

#[tokio::test]
async fn passes_through_malformed_json_body() {
    let res = call("/bad-json", None).await;
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(body_of(res).await, b"not json");
}

#[tokio::test]
async fn sets_id_header_on_unknown_route_404() {
    let res = call("/nope", None).await;
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
    assert!(res.headers().contains_key(HEADER));
}

#[tokio::test]
async fn keeps_content_length_consistent_when_body_rewritten() {
    let res = call("/json", None).await;
    let declared = res
        .headers()
        .get(header::CONTENT_LENGTH)
        .map(|v| v.to_str().unwrap().parse::<usize>().unwrap());
    let len = body_of(res).await.len();
    assert!(declared.is_none_or(|d| d == len), "{declared:?} vs {len}");
}
