//! Authentication for `/ws`: pulls the JWT from request headers, verifies it with
//! user-service and checks project access with task-service.

use std::time::Duration;

use axum::http::{HeaderMap, header};
use contracts::task::v1::CheckProjectAccessRequest;
use contracts::user::v1::VerifyTokenRequest;
use thiserror::Error;
use uuid::Uuid;

use crate::state::AppState;

/// Upper bound for each upstream gRPC call made while connecting.
const UPSTREAM_TIMEOUT: Duration = Duration::from_secs(5);

/// Why a connection was refused.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum AuthError {
    /// No token, or the token is malformed, invalid or expired. HTTP 401.
    #[error("unauthorized")]
    Unauthorized,
    /// The user may not join the project (or it does not exist). HTTP 403.
    #[error("forbidden")]
    Forbidden,
    /// A backing service could not be reached. HTTP 503.
    #[error("upstream unavailable")]
    Unavailable,
}

/// A bearer token and where it came from.
#[derive(Clone, PartialEq, Eq)]
pub struct Token {
    /// The raw JWT. Never log it.
    pub value: String,
    /// True when it came from `Sec-WebSocket-Protocol`, so the server must echo `bearer`.
    pub via_subprotocol: bool,
}

impl std::fmt::Debug for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Token")
            .field("value", &"<redacted>")
            .field("via_subprotocol", &self.via_subprotocol)
            .finish()
    }
}

/// A verified connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Authorized {
    /// The authenticated user.
    pub user_id: Uuid,
    /// Token expiry in unix seconds; 0 when unknown.
    pub expires_at: i64,
}

/// Reads the token from `Authorization: Bearer <jwt>` or `Sec-WebSocket-Protocol: bearer, <jwt>`.
///
/// The `Authorization` header wins when present. Query strings are never consulted.
///
/// # Errors
///
/// [`AuthError::Unauthorized`] when no token is present or the header is malformed.
pub fn extract_token(headers: &HeaderMap) -> Result<Token, AuthError> {
    if let Some(value) = headers.get(header::AUTHORIZATION) {
        let value = value.to_str().map_err(|_| AuthError::Unauthorized)?;
        let (scheme, rest) = value
            .trim()
            .split_once(char::is_whitespace)
            .ok_or(AuthError::Unauthorized)?;
        let token = rest.trim();
        if !scheme.eq_ignore_ascii_case("bearer") || token.is_empty() {
            return Err(AuthError::Unauthorized);
        }
        return Ok(Token {
            value: token.to_string(),
            via_subprotocol: false,
        });
    }

    for value in headers.get_all(header::SEC_WEBSOCKET_PROTOCOL) {
        let Ok(value) = value.to_str() else { continue };
        let mut parts = value.split(',').map(str::trim);
        while let Some(part) = parts.next() {
            if part.eq_ignore_ascii_case("bearer") {
                return match parts.next() {
                    Some(token) if !token.is_empty() => Ok(Token {
                        value: token.to_string(),
                        via_subprotocol: true,
                    }),
                    _ => Err(AuthError::Unauthorized),
                };
            }
        }
    }
    Err(AuthError::Unauthorized)
}

/// True when `expires_at` (unix seconds; 0 means unknown) is at or before `now`.
///
/// user-service validates with leeway, so a just-expired token can still verify.
fn is_expired(expires_at: i64, now: i64) -> bool {
    expires_at != 0 && expires_at <= now
}

/// Verifies `token` with user-service, then checks the user may join `project_id`.
///
/// # Errors
///
/// [`AuthError::Unauthorized`] for an invalid token, [`AuthError::Forbidden`] when access is
/// denied, [`AuthError::Unavailable`] when either gRPC call fails or times out.
pub async fn authorize(
    state: &AppState,
    token: &Token,
    project_id: Uuid,
) -> Result<Authorized, AuthError> {
    let mut users = state.users.clone();
    let verified = tokio::time::timeout(
        UPSTREAM_TIMEOUT,
        users.verify_token(VerifyTokenRequest {
            token: token.value.clone(),
        }),
    )
    .await
    .map_err(|_| AuthError::Unavailable)?
    .map_err(|s| match s.code() {
        tonic::Code::Unauthenticated | tonic::Code::InvalidArgument => AuthError::Unauthorized,
        _ => AuthError::Unavailable,
    })?
    .into_inner();
    if !verified.valid {
        return Err(AuthError::Unauthorized);
    }
    if is_expired(verified.expires_at, chrono::Utc::now().timestamp()) {
        return Err(AuthError::Unauthorized);
    }
    let user_id = Uuid::parse_str(&verified.user_id).map_err(|_| AuthError::Unauthorized)?;

    let mut tasks = state.tasks.clone();
    let access = tokio::time::timeout(
        UPSTREAM_TIMEOUT,
        tasks.check_project_access(CheckProjectAccessRequest {
            project_id: project_id.to_string(),
            user_id: user_id.to_string(),
        }),
    )
    .await
    .map_err(|_| AuthError::Unavailable)?
    .map_err(|s| match s.code() {
        tonic::Code::InvalidArgument => AuthError::Forbidden,
        _ => AuthError::Unavailable,
    })?
    .into_inner();
    if !access.allowed {
        return Err(AuthError::Forbidden);
    }

    Ok(Authorized {
        user_id,
        expires_at: verified.expires_at,
    })
}

#[cfg(test)]
#[path = "service_tests.rs"]
mod tests;
