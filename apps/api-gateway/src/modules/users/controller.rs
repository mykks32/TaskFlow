//! User routes — proxy to user-service gRPC, wrapped in the standard envelope.

use axum::Json;
use axum::extract::{Path, State};
use common::response::ApiResponse;

use contracts::user::v1::GetUserRequest;

use super::dto::UserOut;
use crate::error::ApiError;
use crate::state::AppState;

pub async fn get_user(
    State(mut state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<ApiResponse<UserOut>>, ApiError> {
    let user = state
        .users
        .get_user(GetUserRequest { id })
        .await?
        .into_inner();
    Ok(Json(ApiResponse::ok(UserOut {
        id: user.id,
        email: user.email,
        name: user.name,
    })))
}
