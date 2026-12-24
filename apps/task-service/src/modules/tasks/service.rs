//! Business logic for tasks: input validation, persistence calls and event publishing.

use chrono::Utc;
use uuid::Uuid;

use super::cursor;
use super::entity::{NewTask, STATUSES, Task, TaskUpdate};
use super::repository::TasksRepository;
use crate::common::error::{AppError, Result};
use crate::modules::events::EventPublisher;
use crate::modules::projects::ProjectsRepository;
use contracts::{TaskAssigned, TaskCreated, TaskUpdated, routing_key};

/// One page of a `list` call plus cursor metadata.
pub struct ListPage {
    /// Tasks on this page, in `(created_at, id)` order.
    pub tasks: Vec<Task>,
    /// True when more tasks follow the last one on this page.
    pub has_next_page: bool,
    /// True when the request supplied an `after` cursor (i.e. this is not the first page).
    pub has_previous_page: bool,
    /// Cursor of the first task, or `None` for an empty page.
    pub start_cursor: Option<String>,
    /// Cursor of the last task; pass as `after` to fetch the next page. `None` for an empty page.
    pub end_cursor: Option<String>,
}

/// Task use cases; owns the repositories and the event publisher.
///
/// Every action authorizes the caller against the task's project before any write or event.
pub struct TasksService {
    repo: TasksRepository,
    projects: ProjectsRepository,
    events: EventPublisher,
}

impl TasksService {
    /// Creates the service from its repositories (tasks and project access) and event publisher.
    pub fn new(
        repo: TasksRepository,
        projects: ProjectsRepository,
        events: EventPublisher,
    ) -> Self {
        Self {
            repo,
            projects,
            events,
        }
    }

    /// Requires the caller to own the project or be assigned a task in it.
    async fn require_member(&self, project_id: Uuid, caller: Uuid) -> Result<()> {
        ensure_allowed(self.projects.has_access(project_id, caller).await?)
    }

    /// Requires the caller to be the project owner.
    async fn require_owner(&self, project_id: Uuid, caller: Uuid) -> Result<()> {
        ensure_allowed(self.projects.is_owner(project_id, caller).await?)
    }

    /// Returns the project of a task, or `NotFound` if the task does not exist.
    async fn project_of(&self, task_id: Uuid) -> Result<Uuid> {
        self.repo
            .project_of(task_id)
            .await?
            .ok_or(AppError::NotFound)
    }

    /// Creates a task and publishes `TaskCreated` after the insert succeeds.
    ///
    /// IDs arrive as strings from gRPC and are parsed here. Event publishing is best effort.
    ///
    /// # Errors
    /// Returns `InvalidArgument` for an empty title or a missing or malformed UUID, and
    /// `PermissionDenied` if the caller is not a member of the project (or it does not exist).
    pub async fn create(
        &self,
        project_id: String,
        title: String,
        description: String,
        created_by: String,
    ) -> Result<Task> {
        if title.is_empty() {
            return Err(AppError::InvalidArgument("title is required".into()));
        }
        let project_id = parse_uuid(&project_id, "project_id")?;
        let created_by = parse_uuid(&created_by, "created_by")?;
        self.require_member(project_id, created_by).await?;

        let task = self
            .repo
            .create(&NewTask {
                project_id,
                title,
                description,
                created_by,
            })
            .await?;

        self.emit(
            routing_key::TASK_CREATED,
            &TaskCreated {
                task_id: task.id,
                project_id,
                created_by,
                at: Utc::now(),
            },
        )
        .await;
        Ok(task)
    }

    /// Replaces a task's title, description and status, then publishes `TaskUpdated`.
    ///
    /// # Errors
    /// Returns `InvalidArgument` for a missing or malformed UUID or a status outside [`STATUSES`],
    /// `NotFound` if the task does not exist and `PermissionDenied` if the caller is not a member.
    pub async fn update(
        &self,
        id: String,
        title: String,
        description: String,
        status: String,
        updated_by: String,
    ) -> Result<Task> {
        let id = parse_uuid(&id, "task id")?;
        let updated_by = parse_uuid(&updated_by, "updated_by")?;
        if !STATUSES.contains(&status.as_str()) {
            return Err(AppError::InvalidArgument(format!(
                "invalid status '{status}'"
            )));
        }

        let project_id = self.project_of(id).await?;
        self.require_member(project_id, updated_by).await?;

        let task = self
            .repo
            .update(&TaskUpdate {
                id,
                title,
                description,
                status,
            })
            .await?;

        self.emit(
            routing_key::TASK_UPDATED,
            &TaskUpdated {
                task_id: id,
                updated_by,
                project_id: Some(task.project_id),
                at: Utc::now(),
            },
        )
        .await;
        Ok(task)
    }

    /// Assigns a task to a user, then publishes `TaskAssigned`.
    ///
    /// # Errors
    /// Returns `InvalidArgument` for a missing or malformed UUID, `NotFound` if the task does not
    /// exist and `PermissionDenied` if the caller is not the project owner.
    pub async fn assign(
        &self,
        id: String,
        assignee_id: String,
        assigned_by: String,
    ) -> Result<Task> {
        let id = parse_uuid(&id, "task id")?;
        let assignee_id = parse_uuid(&assignee_id, "assignee_id")?;
        let assigned_by = parse_uuid(&assigned_by, "assigned_by")?;

        let project_id = self.project_of(id).await?;
        self.require_owner(project_id, assigned_by).await?;

        let task = self.repo.assign(id, assignee_id, assigned_by).await?;

        self.emit(
            routing_key::TASK_ASSIGNED,
            &TaskAssigned {
                task_id: id,
                assignee_id,
                assigned_by,
                project_id: Some(task.project_id),
                at: Utc::now(),
            },
        )
        .await;
        Ok(task)
    }

    /// Returns one page of a project's tasks.
    ///
    /// `first` defaults to 20 when 0 and is capped at 100. `after` is an opaque cursor
    /// from a previous page's `end_cursor`; empty means start from the beginning.
    ///
    /// # Errors
    /// Returns `InvalidArgument` for a missing or malformed project id, caller id or cursor, and
    /// `PermissionDenied` if the caller is not a member of the project (or it does not exist).
    pub async fn list(
        &self,
        project_id: String,
        caller_id: String,
        first: u32,
        after: String,
    ) -> Result<ListPage> {
        let project_id = parse_uuid(&project_id, "project_id")?;
        let caller_id = parse_uuid(&caller_id, "caller_id")?;
        // 0 means "unspecified": use the default of 20; otherwise cap at 100.
        let first = if first == 0 { 20 } else { first.min(100) } as i64;
        let after = if after.is_empty() {
            None
        } else {
            Some(cursor::decode(&after)?)
        };
        self.require_member(project_id, caller_id).await?;

        let page = self.repo.list(project_id, first, after).await?;
        // Cursors are built from the first and last task so clients can page in either direction.
        let start_cursor = page
            .tasks
            .first()
            .map(|t| cursor::encode(t.created_at, t.id));
        let end_cursor = page
            .tasks
            .last()
            .map(|t| cursor::encode(t.created_at, t.id));

        Ok(ListPage {
            has_previous_page: after.is_some(),
            has_next_page: page.has_next,
            start_cursor,
            end_cursor,
            tasks: page.tasks,
        })
    }

    /// Publishes an event after the database write; a broker failure is logged and never fails the request.
    ///
    /// Delivery is therefore at-most-once: the write is not rolled back if publishing fails.
    async fn emit<T: serde::Serialize>(&self, routing_key: &str, event: &T) {
        if let Err(e) = self.events.publish(routing_key, event).await {
            tracing::warn!(error = %e, routing_key, "failed to publish event");
        }
    }
}

/// Turns an access lookup result into `Ok` or `PermissionDenied`.
fn ensure_allowed(allowed: bool) -> Result<()> {
    if allowed {
        Ok(())
    } else {
        Err(AppError::PermissionDenied)
    }
}

/// Parses `value` as a UUID, naming `field` in the `InvalidArgument` error.
fn parse_uuid(value: &str, field: &str) -> Result<Uuid> {
    Uuid::parse_str(value).map_err(|_| AppError::InvalidArgument(format!("invalid {field}")))
}

#[cfg(test)]
#[path = "service_tests.rs"]
mod tests;
