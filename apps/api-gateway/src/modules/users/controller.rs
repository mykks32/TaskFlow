//! User routes — proxy to user-service gRPC, wrapped in the standard envelope.

use axum::Json;
use axum::extract::{Path, State};
use common::response::ApiResponse;

use contracts::user::v1::GetUserRequest;

use crate::common::auth::AuthUser;
use crate::common::dto::UserOut;
use crate::common::error::ApiError;
use crate::state::AppState;

/// `GET /users/:id`: fetches a user by id from user-service.
///
/// Any authenticated user may read any user. A missing user maps to 404.
pub async fn get_user(
    _auth: AuthUser,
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
