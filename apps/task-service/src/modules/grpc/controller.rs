//! gRPC controller — maps the generated TaskService RPCs onto the services.

use tonic::{Request, Response, Status};

use contracts::task::v1::{
    AssignTaskRequest, CreateProjectRequest, CreateTaskRequest, ListTasksRequest,
    ListTasksResponse, PageInfo, Project as PbProject, Task as PbTask, UpdateTaskRequest,
    task_service_server::TaskService,
};

use crate::modules::projects::{ProjectsService, entity::Project};
use crate::modules::tasks::{TasksService, entity::Task};

pub struct TaskController {
    projects: ProjectsService,
    tasks: TasksService,
}

impl TaskController {
    pub fn new(projects: ProjectsService, tasks: TasksService) -> Self {
        Self { projects, tasks }
    }
}

fn project_to_pb(p: Project) -> PbProject {
    PbProject {
        id: p.id.to_string(),
        name: p.name,
        owner_id: p.owner_id.to_string(),
    }
}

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

#[tonic::async_trait]
impl TaskService for TaskController {
    async fn create_project(
        &self,
        request: Request<CreateProjectRequest>,
    ) -> Result<Response<PbProject>, Status> {
        let r = request.into_inner();
        let project = self.projects.create(r.name, r.owner_id).await?;
        Ok(Response::new(project_to_pb(project)))
    }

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

    async fn list_tasks(
        &self,
        request: Request<ListTasksRequest>,
    ) -> Result<Response<ListTasksResponse>, Status> {
        let r = request.into_inner();
        let page = self.tasks.list(r.project_id, r.first, r.after).await?;
        Ok(Response::new(ListTasksResponse {
            tasks: page.tasks.into_iter().map(task_to_pb).collect(),
            page_info: Some(PageInfo {
                has_next_page: page.has_next_page,
                has_previous_page: page.has_previous_page,
                start_cursor: page.start_cursor.unwrap_or_default(),
                end_cursor: page.end_cursor.unwrap_or_default(),
            }),
        }))
    }
}
