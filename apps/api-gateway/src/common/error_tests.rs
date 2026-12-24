//! Unit tests for `error.rs`; compiled only by `cargo test`.

use super::*;
use axum::body::to_bytes;

async fn render(status: Status) -> (StatusCode, serde_json::Value) {
    let res = ApiError(status).into_response();
    let code = res.status();
    let bytes = to_bytes(res.into_body(), usize::MAX).await.unwrap();
    (code, serde_json::from_slice(&bytes).unwrap())
}

#[tokio::test]
async fn maps_each_handled_code_to_its_http_status() {
    let cases = [
        (Code::AlreadyExists, StatusCode::CONFLICT, "ALREADY_EXISTS"),
        (
            Code::Unauthenticated,
            StatusCode::UNAUTHORIZED,
            "UNAUTHENTICATED",
        ),
        (
            Code::PermissionDenied,
            StatusCode::FORBIDDEN,
            "PERMISSION_DENIED",
        ),
        (Code::NotFound, StatusCode::NOT_FOUND, "NOT_FOUND"),
        (
            Code::InvalidArgument,
            StatusCode::BAD_REQUEST,
            "INVALID_ARGUMENT",
        ),
        (
            Code::Unavailable,
            StatusCode::SERVICE_UNAVAILABLE,
            "UNAVAILABLE",
        ),
    ];
    for (code, http, label) in cases {
        let (got, body) = render(Status::new(code, "msg")).await;
        assert_eq!(got, http, "{code:?}");
        assert_eq!(body["error"]["status"], label);
    }
}

#[tokio::test]
async fn maps_unhandled_codes_to_500_internal() {
    for code in [Code::Internal, Code::Unknown, Code::DataLoss, Code::Aborted] {
        let (got, body) = render(Status::new(code, "x")).await;
        assert_eq!(got, StatusCode::INTERNAL_SERVER_ERROR, "{code:?}");
        assert_eq!(body["error"]["status"], "INTERNAL");
    }
}

#[tokio::test]
async fn returns_error_envelope_with_backend_message_and_null_data() {
    let (_, body) = render(Status::not_found("user 42 not found")).await;
    assert!(body["data"].is_null());
    assert_eq!(body["error"]["message"], "user 42 not found");
}

#[tokio::test]
async fn deadline_exceeded_maps_to_503() {
    let (got, body) = render(Status::deadline_exceeded("slow")).await;
    assert_eq!(got, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["error"]["status"], "UNAVAILABLE");
}

#[tokio::test]
async fn unauthenticated_helper_sets_challenge_header_and_envelope() {
    let res = unauthenticated("no token");
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(res.headers()[header::WWW_AUTHENTICATE], "Bearer");
    let bytes = to_bytes(res.into_body(), usize::MAX).await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert!(body["data"].is_null());
    assert_eq!(body["error"]["status"], "UNAUTHENTICATED");
    assert_eq!(body["error"]["message"], "no token");
}

#[test]
fn converts_status_into_api_error_via_from() {
    let err: ApiError = Status::not_found("x").into();
    assert_eq!(err.0.code(), Code::NotFound);
}
