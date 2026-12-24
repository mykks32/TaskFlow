//! Maps a backend gRPC `Status` onto an HTTP response using the shared envelope.

use axum::Json;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use common::response::ApiResponse;
use tonic::{Code, Status};

/// Error returned by handlers; wraps the backend's gRPC status so `?` works on tonic calls.
pub struct ApiError(pub Status);

/// Lets handlers propagate a failed gRPC call with `?`.
impl From<Status> for ApiError {
    fn from(status: Status) -> Self {
        ApiError(status)
    }
}

/// Builds a 401 `UNAUTHENTICATED` envelope with a `WWW-Authenticate: Bearer` challenge.
pub fn unauthenticated(message: &str) -> Response {
    let body = ApiResponse::<()>::error("UNAUTHENTICATED", message);
    let mut res = (StatusCode::UNAUTHORIZED, Json(body)).into_response();
    res.headers_mut()
        .insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
    res
}

/// Renders the status as an error envelope.
///
/// Mapping: `AlreadyExists` 409, `Unauthenticated` 401, `PermissionDenied` 403,
/// `NotFound` 404, `InvalidArgument` 400, `Unavailable` and `DeadlineExceeded` 503, anything else 500.
/// The backend's message is passed through to the client as-is.
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (http, status) = match self.0.code() {
            Code::AlreadyExists => (StatusCode::CONFLICT, "ALREADY_EXISTS"),
            Code::Unauthenticated => (StatusCode::UNAUTHORIZED, "UNAUTHENTICATED"),
            Code::PermissionDenied => (StatusCode::FORBIDDEN, "PERMISSION_DENIED"),
            Code::NotFound => (StatusCode::NOT_FOUND, "NOT_FOUND"),
            Code::InvalidArgument => (StatusCode::BAD_REQUEST, "INVALID_ARGUMENT"),
            Code::Unavailable | Code::DeadlineExceeded => {
                (StatusCode::SERVICE_UNAVAILABLE, "UNAVAILABLE")
            }
            _ => (StatusCode::INTERNAL_SERVER_ERROR, "INTERNAL"),
        };
        let body = ApiResponse::<()>::error(status, self.0.message());
        (http, Json(body)).into_response()
    }
}

#[cfg(test)]
#[path = "error_tests.rs"]
mod tests;
