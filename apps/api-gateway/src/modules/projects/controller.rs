//! Project routes — proxy to task-service gRPC.

use axum::Json;
use axum::extract::State;
use common::response::ApiResponse;

use contracts::task::v1::CreateProjectRequest;

use super::dto::{CreateProjectBody, ProjectOut};
use crate::common::auth::AuthUser;
use crate::common::error::ApiError;
use crate::state::AppState;

/// `POST /projects`: creates a project in task-service.
///
/// The authenticated caller becomes the owner; any `owner_id` in the body is ignored.
pub async fn create_project(
    AuthUser(caller): AuthUser,
    State(mut state): State<AppState>,
    Json(body): Json<CreateProjectBody>,
) -> Result<Json<ApiResponse<ProjectOut>>, ApiError> {
    let p = state
        .tasks
        .create_project(CreateProjectRequest {
            name: body.name,
            owner_id: caller.to_string(),
        })
        .await?
        .into_inner();
    Ok(Json(ApiResponse::ok(ProjectOut {
        id: p.id,
        name: p.name,
        owner_id: p.owner_id,
    })))
}
