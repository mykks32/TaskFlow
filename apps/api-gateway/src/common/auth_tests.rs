//! Unit tests for `auth.rs`; compiled only by `cargo test`.

use super::*;
use axum::body::to_bytes;
use axum::http::{HeaderValue, StatusCode};
use contracts::task::v1::task_service_client::TaskServiceClient;
use contracts::user::v1::user_service_client::UserServiceClient;
use tonic::transport::Channel;

const NOW: i64 = 1_000;
const USER: &str = "6f1c1f0e-3b0a-4a54-9d63-0a1f2d3c4b5a";

fn headers(value: &str) -> HeaderMap {
    let mut h = HeaderMap::new();
    h.insert(header::AUTHORIZATION, HeaderValue::from_str(value).unwrap());
    h
}

fn verified(valid: bool, user_id: &str, expires_at: i64) -> VerifyTokenResponse {
    VerifyTokenResponse {
        valid,
        user_id: user_id.into(),
        expires_at,
    }
}

#[test]
fn parses_bearer_token() {
    let t = extract_bearer(&headers("Bearer abc.def.ghi")).unwrap();
    assert_eq!(t.as_str(), "abc.def.ghi");
}

#[test]
fn scheme_is_case_insensitive_and_whitespace_tolerant() {
    for v in ["bearer abc", "BEARER abc", "  Bearer   abc  "] {
        assert_eq!(extract_bearer(&headers(v)).unwrap().as_str(), "abc", "{v}");
    }
}

#[test]
fn rejects_missing_header() {
    assert_eq!(
        extract_bearer(&HeaderMap::new()).unwrap_err(),
        AuthError::Unauthorized
    );
}

#[test]
fn rejects_non_bearer_scheme_and_empty_token() {
    for v in ["Basic abc", "Bearer", "Bearer   ", "abc", "Token abc", ""] {
        assert_eq!(
            extract_bearer(&headers(v)).unwrap_err(),
            AuthError::Unauthorized,
            "{v:?}"
        );
    }
}

#[test]
fn rejects_non_utf8_header() {
    let mut h = HeaderMap::new();
    h.insert(
        header::AUTHORIZATION,
        HeaderValue::from_bytes(b"Bearer \xff\xfe").unwrap(),
    );
    assert_eq!(extract_bearer(&h).unwrap_err(), AuthError::Unauthorized);
}

#[test]
fn debug_output_redacts_the_token() {
    let t = extract_bearer(&headers("Bearer super-secret-jwt")).unwrap();
    let shown = format!("{t:?}");
    assert!(!shown.contains("super-secret-jwt"));
    assert!(shown.contains("redacted"));
}

#[test]
fn valid_unexpired_token_yields_user_id() {
    let got = decide(Some(Ok(verified(true, USER, NOW + 1))), NOW).unwrap();
    assert_eq!(got.to_string(), USER);
}

#[test]
fn valid_false_is_unauthorized() {
    let got = decide(Some(Ok(verified(false, "", 0))), NOW);
    assert_eq!(got, Err(AuthError::Unauthorized));
}

#[test]
fn expired_token_is_unauthorized_including_boundary() {
    for exp in [NOW - 1, NOW, 0] {
        let got = decide(Some(Ok(verified(true, USER, exp))), NOW);
        assert_eq!(got, Err(AuthError::Unauthorized), "expires_at={exp}");
    }
}

#[test]
fn unparsable_user_id_is_internal() {
    let got = decide(Some(Ok(verified(true, "user-1", NOW + 1))), NOW);
    assert_eq!(got, Err(AuthError::Internal));
}

#[test]
fn timeout_is_unavailable() {
    assert_eq!(decide(None, NOW), Err(AuthError::Unavailable));
}

#[test]
fn grpc_codes_map_to_auth_errors() {
    let cases = [
        (Code::Unauthenticated, AuthError::Unauthorized),
        (Code::InvalidArgument, AuthError::Unauthorized),
        (Code::PermissionDenied, AuthError::Unauthorized),
        (Code::Unavailable, AuthError::Unavailable),
        (Code::DeadlineExceeded, AuthError::Unavailable),
        (Code::Internal, AuthError::Internal),
        (Code::Unknown, AuthError::Internal),
    ];
    for (code, want) in cases {
        let got = decide(Some(Err(Status::new(code, "x"))), NOW);
        assert_eq!(got, Err(want), "{code:?}");
    }
}

async fn render(e: AuthError) -> (StatusCode, HeaderMap, serde_json::Value) {
    let res = e.into_response();
    let (status, headers) = (res.status(), res.headers().clone());
    let bytes = to_bytes(res.into_body(), usize::MAX).await.unwrap();
    (status, headers, serde_json::from_slice(&bytes).unwrap())
}

#[tokio::test]
async fn unauthorized_renders_401_envelope_with_challenge() {
    let (status, h, body) = render(AuthError::Unauthorized).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(h[header::WWW_AUTHENTICATE], "Bearer");
    assert!(body["data"].is_null());
    assert_eq!(body["error"]["status"], "UNAUTHENTICATED");
}

#[tokio::test]
async fn unavailable_renders_503_and_internal_renders_500() {
    let (status, _, body) = render(AuthError::Unavailable).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["error"]["status"], "UNAVAILABLE");
    let (status, _, body) = render(AuthError::Internal).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(body["error"]["status"], "INTERNAL");
}

fn dead_state() -> AppState {
    let chan = |_: ()| Channel::from_static("http://127.0.0.1:1").connect_lazy();
    AppState {
        users: UserServiceClient::new(chan(())),
        tasks: TaskServiceClient::new(chan(())),
    }
}

async fn extract(req: axum::http::Request<()>) -> Result<AuthUser, AuthError> {
    let (mut parts, ()) = req.into_parts();
    AuthUser::from_request_parts(&mut parts, &dead_state()).await
}

#[tokio::test]
async fn extractor_ignores_query_string_token() {
    let req = axum::http::Request::builder()
        .uri("/x?token=abc&access_token=abc")
        .body(())
        .unwrap();
    assert_eq!(extract(req).await, Err(AuthError::Unauthorized));
}

#[tokio::test]
async fn extractor_rejects_bad_scheme_without_calling_user_service() {
    let req = axum::http::Request::builder()
        .uri("/x")
        .header(header::AUTHORIZATION, "Basic abc")
        .body(())
        .unwrap();
    assert_eq!(extract(req).await, Err(AuthError::Unauthorized));
}

#[tokio::test]
async fn extractor_returns_unavailable_when_user_service_down() {
    let req = axum::http::Request::builder()
        .uri("/x")
        .header(header::AUTHORIZATION, "Bearer abc")
        .body(())
        .unwrap();
    assert_eq!(extract(req).await, Err(AuthError::Unavailable));
}
