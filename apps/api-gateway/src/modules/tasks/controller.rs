//! Task routes — proxy to task-service gRPC. List uses the cursor-paginated
//! `{ data, meta, links }` envelope.

use axum::Json;
use axum::extract::{OriginalUri, Path, Query, State};
use common::response::{ApiResponse, CursorParams, PageLinks, PageMeta, PaginatedResponse};

use contracts::task::v1::{
    AssignTaskRequest, CreateTaskRequest, ListTasksRequest, Task as PbTask, UpdateTaskRequest,
};

use super::dto::{AssignTaskBody, CreateTaskBody, TaskOut, UpdateTaskBody};
use crate::common::auth::AuthUser;
use crate::common::error::ApiError;
use crate::state::AppState;

/// Converts the gRPC task message into the JSON response shape.
fn task_out(t: PbTask) -> TaskOut {
    TaskOut {
        id: t.id,
        project_id: t.project_id,
        title: t.title,
        description: t.description,
        status: t.status,
        assignee_id: t.assignee_id,
    }
}

/// `POST /projects/:project_id/tasks`: creates a task in a project.
///
/// `created_by` is the authenticated caller; task-service authorizes it. A body `created_by` is ignored.
pub async fn create_task(
    AuthUser(caller): AuthUser,
    State(mut state): State<AppState>,
    Path(project_id): Path<String>,
    Json(body): Json<CreateTaskBody>,
) -> Result<Json<ApiResponse<TaskOut>>, ApiError> {
    let t = state
        .tasks
        .create_task(CreateTaskRequest {
            project_id,
            title: body.title,
            description: body.description,
            created_by: caller.to_string(),
        })
        .await?
        .into_inner();
    Ok(Json(ApiResponse::ok(task_out(t))))
}

/// `PATCH /tasks/:id`: replaces title, description and status of a task.
///
/// `title` and `status` are required; `updated_by` is the authenticated caller. An omitted `description` is sent as empty
/// and overwrites the stored one, so this behaves like a full update, not a partial one.
pub async fn update_task(
    AuthUser(caller): AuthUser,
    State(mut state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<UpdateTaskBody>,
) -> Result<Json<ApiResponse<TaskOut>>, ApiError> {
    let t = state
        .tasks
        .update_task(UpdateTaskRequest {
            id,
            title: body.title,
            description: body.description,
            status: body.status,
            updated_by: caller.to_string(),
        })
        .await?
        .into_inner();
    Ok(Json(ApiResponse::ok(task_out(t))))
}

/// `POST /tasks/:id/assign`: the authenticated caller sets the assignee, which makes task-service emit a `TaskAssigned` event.
pub async fn assign_task(
    AuthUser(caller): AuthUser,
    State(mut state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<AssignTaskBody>,
) -> Result<Json<ApiResponse<TaskOut>>, ApiError> {
    let t = state
        .tasks
        .assign_task(AssignTaskRequest {
            id,
            assignee_id: body.assignee_id,
            assigned_by: caller.to_string(),
        })
        .await?
        .into_inner();
    Ok(Json(ApiResponse::ok(task_out(t))))
}

/// `GET /projects/:project_id/tasks`: one page of tasks using cursor pagination.
///
/// Query: `first` (page size; 0 or absent lets task-service pick 20, max 100) and
/// `after` (cursor from a previous `endCursor`). The response carries `meta` and
/// `links`, with `links.next` set only when more pages exist.
pub async fn list_tasks(
    AuthUser(caller): AuthUser,
    State(mut state): State<AppState>,
    Path(project_id): Path<String>,
    Query(params): Query<CursorParams>,
    OriginalUri(uri): OriginalUri,
) -> Result<Json<PaginatedResponse<TaskOut>>, ApiError> {
    let first = params.first.unwrap_or(0);
    let after = params.after.unwrap_or_default();

    let resp = state
        .tasks
        .list_tasks(ListTasksRequest {
            project_id,
            first,
            after,
            caller_id: caller.to_string(),
        })
        .await?
        .into_inner();
    let page = resp.page_info.unwrap_or_default();
    let tasks: Vec<TaskOut> = resp.tasks.into_iter().map(task_out).collect();

    // Mirrors task-service's default page size so the next link keeps the same size.
    let page_size = if first == 0 { 20 } else { first };
    let next = (page.has_next_page && !page.end_cursor.is_empty()).then(|| {
        format!(
            "{}?first={}&after={}",
            uri.path(),
            page_size,
            page.end_cursor
        )
    });

    // Empty cursors from gRPC mean "none"; expose them as null.
    let meta = PageMeta {
        count: None,
        has_next_page: page.has_next_page,
        has_previous_page: page.has_previous_page,
        start_cursor: (!page.start_cursor.is_empty()).then_some(page.start_cursor),
        end_cursor: (!page.end_cursor.is_empty()).then_some(page.end_cursor),
    };
    let links = PageLinks {
        self_: uri.to_string(),
        previous: None,
        next,
    };

    Ok(Json(PaginatedResponse::new(tasks, meta, links)))
}
