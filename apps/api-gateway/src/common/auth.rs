//! Bearer-token authentication: the `AuthUser` extractor verifies the JWT with user-service.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::async_trait;
use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use axum::http::{HeaderMap, header};
use axum::response::{IntoResponse, Response};
use contracts::user::v1::{VerifyTokenRequest, VerifyTokenResponse};
use tonic::{Code, Status};
use uuid::Uuid;

use crate::common::error::{ApiError, unauthenticated};
use crate::state::AppState;

/// Upper bound for the user-service call made to verify a token.
const VERIFY_TIMEOUT: Duration = Duration::from_secs(5);

/// The authenticated caller, taken from a verified `Authorization: Bearer` token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuthUser(pub Uuid);

/// Why a request could not be authenticated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthError {
    /// Missing, malformed, invalid or expired token. HTTP 401.
    Unauthorized,
    /// user-service is unreachable or timed out. HTTP 503.
    Unavailable,
    /// user-service failed or returned unusable data. HTTP 500.
    Internal,
}

/// A bearer token taken from a request header.
#[derive(PartialEq, Eq)]
pub struct BearerToken(String);

impl BearerToken {
    /// The raw JWT. Never log it.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for BearerToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("BearerToken").field(&"<redacted>").finish()
    }
}

/// Renders the failure as an error envelope; messages are generic and never echo the token.
impl IntoResponse for AuthError {
    fn into_response(self) -> Response {
        match self {
            AuthError::Unauthorized => unauthenticated("missing or invalid bearer token"),
            AuthError::Unavailable => {
                ApiError(Status::unavailable("authentication service unavailable")).into_response()
            }
            AuthError::Internal => {
                ApiError(Status::internal("authentication failed")).into_response()
            }
        }
    }
}

/// Reads the token from `Authorization: Bearer <jwt>`.
///
/// The scheme is case-insensitive and the token must be non-empty. Only this header is
/// consulted: never the query string or the body.
///
/// # Errors
///
/// [`AuthError::Unauthorized`] when the header is absent, not UTF-8, not `Bearer`, or has no token.
pub fn extract_bearer(headers: &HeaderMap) -> Result<BearerToken, AuthError> {
    let value = headers
        .get(header::AUTHORIZATION)
        .ok_or(AuthError::Unauthorized)?
        .to_str()
        .map_err(|_| AuthError::Unauthorized)?;
    let (scheme, rest) = value
        .trim()
        .split_once(char::is_whitespace)
        .ok_or(AuthError::Unauthorized)?;
    let token = rest.trim();
    if !scheme.eq_ignore_ascii_case("bearer") || token.is_empty() {
        return Err(AuthError::Unauthorized);
    }
    Ok(BearerToken(token.to_string()))
}

/// Maps a failed `VerifyToken` call to an [`AuthError`].
///
/// `Unauthenticated`, `InvalidArgument` and `PermissionDenied` mean the token was rejected (401).
/// `Unavailable` and `DeadlineExceeded` mean user-service cannot answer (503). Any other code is
/// a user-service fault, not the caller's, so it is a 500 and does not blame the token.
pub fn classify_status(code: Code) -> AuthError {
    match code {
        Code::Unauthenticated | Code::InvalidArgument | Code::PermissionDenied => {
            AuthError::Unauthorized
        }
        Code::Unavailable | Code::DeadlineExceeded => AuthError::Unavailable,
        _ => AuthError::Internal,
    }
}

/// Turns the outcome of the verify call into the caller's id.
///
/// `outcome` is `None` when the call timed out. `now` is Unix seconds. A token whose
/// `expires_at` is at or before `now` is rejected, because user-service validates with leeway.
///
/// # Errors
///
/// See [`AuthError`]; an unparsable `user_id` from user-service is [`AuthError::Internal`].
pub fn decide(
    outcome: Option<Result<VerifyTokenResponse, Status>>,
    now: i64,
) -> Result<Uuid, AuthError> {
    let verified = match outcome {
        None => return Err(AuthError::Unavailable),
        Some(Err(status)) => return Err(classify_status(status.code())),
        Some(Ok(v)) => v,
    };
    if !verified.valid || verified.expires_at <= now {
        return Err(AuthError::Unauthorized);
    }
    Uuid::parse_str(&verified.user_id).map_err(|_| AuthError::Internal)
}

/// Current time in Unix seconds; 0 if the clock is before the epoch.
fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_secs()).ok())
        .unwrap_or(0)
}

/// Extracts and verifies the bearer token; use it before `Json` so a bad token wins over a 422.
#[async_trait]
impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AuthError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let token = extract_bearer(&parts.headers)?;
        let mut users = state.users.clone();
        let outcome = tokio::time::timeout(
            VERIFY_TIMEOUT,
            users.verify_token(VerifyTokenRequest {
                token: token.as_str().to_string(),
            }),
        )
        .await
        .ok()
        .map(|r| r.map(tonic::Response::into_inner));
        decide(outcome, unix_now()).map(AuthUser)
    }
}

#[cfg(test)]
#[path = "auth_tests.rs"]
mod tests;
