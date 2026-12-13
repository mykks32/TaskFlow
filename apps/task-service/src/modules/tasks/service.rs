//! TasksService — business logic + event publishing for tasks.

use chrono::Utc;
use uuid::Uuid;

use super::cursor;
use super::entity::{NewTask, STATUSES, Task, TaskUpdate};
use super::repository::TasksRepository;
use crate::common::error::{AppError, Result};
use crate::modules::events::EventPublisher;
use contracts::{TaskAssigned, TaskCreated, TaskUpdated, routing_key};

/// One page of a `list` call plus cursor metadata.
pub struct ListPage {
    pub tasks: Vec<Task>,
    pub has_next_page: bool,
    pub has_previous_page: bool,
    pub start_cursor: Option<String>,
    pub end_cursor: Option<String>,
}

pub struct TasksService {
    repo: TasksRepository,
    events: EventPublisher,
}

impl TasksService {
    pub fn new(repo: TasksRepository, events: EventPublisher) -> Self {
        Self { repo, events }
    }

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
                at: Utc::now(),
            },
        )
        .await;
        Ok(task)
    }

    pub async fn assign(
        &self,
        id: String,
        assignee_id: String,
        assigned_by: String,
    ) -> Result<Task> {
        let id = parse_uuid(&id, "task id")?;
        let assignee_id = parse_uuid(&assignee_id, "assignee_id")?;
        let assigned_by = parse_uuid(&assigned_by, "assigned_by")?;

        let task = self.repo.assign(id, assignee_id, assigned_by).await?;

        self.emit(
            routing_key::TASK_ASSIGNED,
            &TaskAssigned {
                task_id: id,
                assignee_id,
                assigned_by,
                at: Utc::now(),
            },
        )
        .await;
        Ok(task)
    }

    pub async fn list(&self, project_id: String, first: u32, after: String) -> Result<ListPage> {
        let project_id = parse_uuid(&project_id, "project_id")?;
        let first = if first == 0 { 20 } else { first.min(100) } as i64;
        let after = if after.is_empty() {
            None
        } else {
            Some(cursor::decode(&after)?)
        };

        let page = self.repo.list(project_id, first, after).await?;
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

    /// Publish an event; a broker hiccup is logged, never fails the request.
    async fn emit<T: serde::Serialize>(&self, routing_key: &str, event: &T) {
        if let Err(e) = self.events.publish(routing_key, event).await {
            tracing::warn!(error = %e, routing_key, "failed to publish event");
        }
    }
}

fn parse_uuid(value: &str, field: &str) -> Result<Uuid> {
    Uuid::parse_str(value).map_err(|_| AppError::InvalidArgument(format!("invalid {field}")))
}
