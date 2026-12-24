//! Project routes — proxy to task-service gRPC.

use axum::Json;
use axum::extract::State;
use common::response::ApiResponse;

use contracts::task::v1::CreateProjectRequest;

use super::dto::{CreateProjectBody, ProjectOut};
use crate::common::error::ApiError;
use crate::state::AppState;

/// `POST /projects`: creates a project in task-service.
///
/// The owner is taken from the request body, not from an authenticated identity.
pub async fn create_project(
    State(mut state): State<AppState>,
    Json(body): Json<CreateProjectBody>,
) -> Result<Json<ApiResponse<ProjectOut>>, ApiError> {
    let p = state
        .tasks
        .create_project(CreateProjectRequest {
            name: body.name,
            owner_id: body.owner_id,
        })
        .await?
        .into_inner();
    Ok(Json(ApiResponse::ok(ProjectOut {
        id: p.id,
        name: p.name,
        owner_id: p.owner_id,
    })))
}
