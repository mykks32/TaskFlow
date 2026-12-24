//! Auth routes — proxy to user-service gRPC, wrapped in the standard envelope.

use axum::Json;
use axum::extract::State;
use common::response::ApiResponse;

use contracts::user::v1::{LoginRequest, RegisterRequest, VerifyTokenRequest};

use super::dto::{AuthOut, LoginBody, RegisterBody, VerifyBody, VerifyOut};
use crate::common::dto::UserOut;
use crate::common::error::ApiError;
use crate::state::AppState;

/// Converts the gRPC auth response; a missing `user` becomes an empty default user.
fn to_auth(resp: contracts::user::v1::AuthResponse) -> AuthOut {
    let user = resp.user.unwrap_or_default();
    AuthOut {
        token: resp.token,
        user: UserOut {
            id: user.id,
            email: user.email,
            name: user.name,
        },
    }
}

/// `POST /auth/register`: creates a user and returns a token.
///
/// Validation and uniqueness live in user-service: a duplicate email maps to 409,
/// invalid input to 400.
pub async fn register(
    State(mut state): State<AppState>,
    Json(body): Json<RegisterBody>,
) -> Result<Json<ApiResponse<AuthOut>>, ApiError> {
    let resp = state
        .users
        .register(RegisterRequest {
            email: body.email,
            name: body.name,
            password: body.password,
        })
        .await?
        .into_inner();
    Ok(Json(ApiResponse::ok(to_auth(resp))))
}

/// `POST /auth/login`: exchanges email and password for a token.
///
/// Bad credentials surface as 401 from user-service.
pub async fn login(
    State(mut state): State<AppState>,
    Json(body): Json<LoginBody>,
) -> Result<Json<ApiResponse<AuthOut>>, ApiError> {
    let resp = state
        .users
        .login(LoginRequest {
            email: body.email,
            password: body.password,
        })
        .await?
        .into_inner();
    Ok(Json(ApiResponse::ok(to_auth(resp))))
}

/// `POST /auth/verify`: asks user-service whether a JWT is valid and for whom.
///
/// An invalid token is reported through `valid: false` in the body, not an HTTP error,
/// unless user-service returns an error status.
pub async fn verify(
    State(mut state): State<AppState>,
    Json(body): Json<VerifyBody>,
) -> Result<Json<ApiResponse<VerifyOut>>, ApiError> {
    let resp = state
        .users
        .verify_token(VerifyTokenRequest { token: body.token })
        .await?
        .into_inner();
    Ok(Json(ApiResponse::ok(VerifyOut {
        valid: resp.valid,
        user_id: resp.user_id,
    })))
}
