//! Auth routes — proxy to user-service gRPC.

use axum::Json;
use axum::extract::State;

use contracts::user::v1::{LoginRequest, RegisterRequest, VerifyTokenRequest};

use super::dto::{AuthOut, LoginBody, RegisterBody, UserOut, VerifyBody, VerifyOut};
use crate::error::ApiError;
use crate::state::AppState;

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

pub async fn register(
    State(mut state): State<AppState>,
    Json(body): Json<RegisterBody>,
) -> Result<Json<AuthOut>, ApiError> {
    let resp = state
        .users
        .register(RegisterRequest {
            email: body.email,
            name: body.name,
            password: body.password,
        })
        .await?
        .into_inner();
    Ok(Json(to_auth(resp)))
}

pub async fn login(
    State(mut state): State<AppState>,
    Json(body): Json<LoginBody>,
) -> Result<Json<AuthOut>, ApiError> {
    let resp = state
        .users
        .login(LoginRequest {
            email: body.email,
            password: body.password,
        })
        .await?
        .into_inner();
    Ok(Json(to_auth(resp)))
}

pub async fn verify(
    State(mut state): State<AppState>,
    Json(body): Json<VerifyBody>,
) -> Result<Json<VerifyOut>, ApiError> {
    let resp = state
        .users
        .verify_token(VerifyTokenRequest { token: body.token })
        .await?
        .into_inner();
    Ok(Json(VerifyOut {
        valid: resp.valid,
        user_id: resp.user_id,
    }))
}
