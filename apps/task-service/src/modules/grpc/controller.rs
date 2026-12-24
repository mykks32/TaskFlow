//! gRPC controller: maps the generated `TaskService` RPCs onto the projects and tasks services.

use tonic::{Request, Response, Status};

use contracts::task::v1::{
    AssignTaskRequest, CheckProjectAccessRequest, CheckProjectAccessResponse, CreateProjectRequest,
    CreateTaskRequest, ListTasksRequest, ListTasksResponse, PageInfo, Project as PbProject,
    Task as PbTask, UpdateTaskRequest, task_service_server::TaskService,
};

use crate::modules::projects::{ProjectsService, entity::Project};
use crate::modules::tasks::{TasksService, entity::Task};

/// Implements the generated `TaskService` trait by delegating to the feature services.
///
/// `AppError` converts to `Status` via `?` (see `common::error`).
pub struct TaskController {
    projects: ProjectsService,
    tasks: TasksService,
}

impl TaskController {
    /// Creates the controller from its services.
    pub fn new(projects: ProjectsService, tasks: TasksService) -> Self {
        Self { projects, tasks }
    }
}

/// Converts a domain project into its protobuf message (UUIDs become strings).
fn project_to_pb(p: Project) -> PbProject {
    PbProject {
        id: p.id.to_string(),
        name: p.name,
        owner_id: p.owner_id.to_string(),
    }
}

/// Converts a domain task into its protobuf message; an unassigned task gets an empty `assignee_id`.
fn task_to_pb(t: Task) -> PbTask {
    PbTask {
        id: t.id.to_string(),
        project_id: t.project_id.to_string(),
        title: t.title,
        description: t.description,
        status: t.status,
        assignee_id: t.assignee_id.map(|u| u.to_string()).unwrap_or_default(),
    }
}

/// gRPC handlers; each unwraps the request and delegates to a service.
#[tonic::async_trait]
impl TaskService for TaskController {
    /// Creates a project owned by the caller (`owner_id`). Empty name or bad owner id gives `INVALID_ARGUMENT`.
    async fn create_project(
        &self,
        request: Request<CreateProjectRequest>,
    ) -> Result<Response<PbProject>, Status> {
        let r = request.into_inner();
        let project = self.projects.create(r.name, r.owner_id).await?;
        Ok(Response::new(project_to_pb(project)))
    }

    /// Creates a task in a project. Empty title or a bad caller gives `INVALID_ARGUMENT`; a non-member
    /// (or unknown project) gives `PERMISSION_DENIED`.
    async fn create_task(
        &self,
        request: Request<CreateTaskRequest>,
    ) -> Result<Response<PbTask>, Status> {
        let r = request.into_inner();
        let task = self
            .tasks
            .create(r.project_id, r.title, r.description, r.created_by)
            .await?;
        Ok(Response::new(task_to_pb(task)))
    }

    /// Updates a task. Invalid status gives `INVALID_ARGUMENT`; unknown task gives `NOT_FOUND`;
    /// a non-member gives `PERMISSION_DENIED`.
    async fn update_task(
        &self,
        request: Request<UpdateTaskRequest>,
    ) -> Result<Response<PbTask>, Status> {
        let r = request.into_inner();
        let task = self
            .tasks
            .update(r.id, r.title, r.description, r.status, r.updated_by)
            .await?;
        Ok(Response::new(task_to_pb(task)))
    }

    /// Assigns a task to a user. Unknown task gives `NOT_FOUND`; a caller who is not the
    /// project owner gives `PERMISSION_DENIED`.
    async fn assign_task(
        &self,
        request: Request<AssignTaskRequest>,
    ) -> Result<Response<PbTask>, Status> {
        let r = request.into_inner();
        let task = self
            .tasks
            .assign(r.id, r.assignee_id, r.assigned_by)
            .await?;
        Ok(Response::new(task_to_pb(task)))
    }

    /// Reports whether a user owns a project or is assigned a task in it. Bad UUIDs give
    /// `INVALID_ARGUMENT`; an unknown project is simply `allowed: false`.
    async fn check_project_access(
        &self,
        request: Request<CheckProjectAccessRequest>,
    ) -> Result<Response<CheckProjectAccessResponse>, Status> {
        let r = request.into_inner();
        let allowed = self.projects.has_access(&r.project_id, &r.user_id).await?;
        Ok(Response::new(CheckProjectAccessResponse { allowed }))
    }

    /// Lists a project's tasks one page at a time. A bad cursor or caller gives `INVALID_ARGUMENT`; a
    /// non-member (or unknown project) gives `PERMISSION_DENIED`.
    async fn list_tasks(
        &self,
        request: Request<ListTasksRequest>,
    ) -> Result<Response<ListTasksResponse>, Status> {
        let r = request.into_inner();
        let page = self
            .tasks
            .list(r.project_id, r.caller_id, r.first, r.after)
            .await?;
        Ok(Response::new(ListTasksResponse {
            tasks: page.tasks.into_iter().map(task_to_pb).collect(),
            // Missing cursors (empty page) are sent as empty strings, the protobuf default.
            page_info: Some(PageInfo {
                has_next_page: page.has_next_page,
                has_previous_page: page.has_previous_page,
                start_cursor: page.start_cursor.unwrap_or_default(),
                end_cursor: page.end_cursor.unwrap_or_default(),
            }),
        }))
    }
}
