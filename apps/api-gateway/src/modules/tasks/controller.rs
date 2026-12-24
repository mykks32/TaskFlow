//! Task routes — proxy to task-service gRPC. List uses the cursor-paginated
//! `{ data, meta, links }` envelope.

use axum::Json;
use axum::extract::{OriginalUri, Path, Query, State};
use common::response::{ApiResponse, CursorParams, PageLinks, PageMeta, PaginatedResponse};

use contracts::task::v1::{
    AssignTaskRequest, CreateTaskRequest, ListTasksRequest, Task as PbTask, UpdateTaskRequest,
};

use super::dto::{AssignTaskBody, CreateTaskBody, TaskOut, UpdateTaskBody};
use crate::error::ApiError;
use crate::state::AppState;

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

pub async fn create_task(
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
            created_by: body.created_by,
        })
        .await?
        .into_inner();
    Ok(Json(ApiResponse::ok(task_out(t))))
}

pub async fn update_task(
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
            updated_by: body.updated_by,
        })
        .await?
        .into_inner();
    Ok(Json(ApiResponse::ok(task_out(t))))
}

pub async fn assign_task(
    State(mut state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<AssignTaskBody>,
) -> Result<Json<ApiResponse<TaskOut>>, ApiError> {
    let t = state
        .tasks
        .assign_task(AssignTaskRequest {
            id,
            assignee_id: body.assignee_id,
            assigned_by: body.assigned_by,
        })
        .await?
        .into_inner();
    Ok(Json(ApiResponse::ok(task_out(t))))
}

pub async fn list_tasks(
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
        })
        .await?
        .into_inner();
    let page = resp.page_info.unwrap_or_default();
    let tasks: Vec<TaskOut> = resp.tasks.into_iter().map(task_out).collect();

    let page_size = if first == 0 { 20 } else { first };
    let next = (page.has_next_page && !page.end_cursor.is_empty()).then(|| {
        format!(
            "{}?first={}&after={}",
            uri.path(),
            page_size,
            page.end_cursor
        )
    });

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
