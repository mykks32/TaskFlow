//! Postgres data access for tasks.

use chrono::{DateTime, Utc};
use sqlx::PgPool;
use uuid::Uuid;

use super::entity::{NewTask, Task, TaskUpdate};
use crate::common::error::{AppError, Result};

/// One page of tasks plus whether another page follows.
pub struct TaskPage {
    /// At most `first` tasks, in `(created_at, id)` order.
    pub tasks: Vec<Task>,
    /// True when at least one more task exists after this page.
    pub has_next: bool,
}

/// Column tuple selected by every task query: id, project_id, title, description, status (as text), created_at.
type Row = (Uuid, Uuid, String, String, String, DateTime<Utc>);

/// Converts a database row into a [`Task`]; `assignee_id` is left unset.
fn row_to_task(r: Row) -> Task {
    Task {
        id: r.0,
        project_id: r.1,
        title: r.2,
        description: r.3,
        status: r.4,
        assignee_id: None,
        created_at: r.5,
    }
}

/// Data access for tasks over a shared Postgres pool.
#[derive(Clone)]
pub struct TasksRepository {
    pool: PgPool,
}

impl TasksRepository {
    /// Creates a repository backed by `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Inserts a task and returns it with its generated id and default status.
    ///
    /// # Errors
    /// Returns `InvalidArgument` if the project does not exist (foreign key violation),
    /// otherwise `Database`.
    pub async fn create(&self, new: &NewTask) -> Result<Task> {
        let row: Row = sqlx::query_as(
            "INSERT INTO tasks (project_id, title, description, created_by)
             VALUES ($1, $2, $3, $4)
             RETURNING id, project_id, title, description, status::text, created_at",
        )
        .bind(new.project_id)
        .bind(&new.title)
        .bind(&new.description)
        .bind(new.created_by)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| match e {
            // Postgres FK violation on project_id means the project is unknown.
            sqlx::Error::Database(db) if db.is_foreign_key_violation() => {
                AppError::InvalidArgument("project does not exist".into())
            }
            other => AppError::Database(other),
        })?;
        Ok(row_to_task(row))
    }

    /// Returns the project a task belongs to, or `None` if the task does not exist.
    ///
    /// # Errors
    /// Returns `Database` on query failure.
    pub async fn project_of(&self, task_id: Uuid) -> Result<Option<Uuid>> {
        let project: Option<Uuid> =
            sqlx::query_scalar("SELECT project_id FROM tasks WHERE id = $1")
                .bind(task_id)
                .fetch_optional(&self.pool)
                .await?;
        Ok(project)
    }

    /// Overwrites title, description and status of a task and bumps `updated_at`.
    ///
    /// # Errors
    /// Returns `NotFound` if no task has that id, otherwise `Database`.
    pub async fn update(&self, upd: &TaskUpdate) -> Result<Task> {
        let row: Option<Row> = sqlx::query_as(
            "UPDATE tasks SET title = $2, description = $3, status = $4::task_status, updated_at = now()
             WHERE id = $1
             RETURNING id, project_id, title, description, status::text, created_at",
        )
        .bind(upd.id)
        .bind(&upd.title)
        .bind(&upd.description)
        .bind(&upd.status)
        .fetch_optional(&self.pool)
        .await?;
        row.map(row_to_task).ok_or(AppError::NotFound)
    }

    /// Assigns a task to a user and returns the task with `assignee_id` set.
    ///
    /// Re-assigning to the same user refreshes `assigned_by` and `assigned_at` (upsert).
    /// The lookup and upsert are separate statements, not one transaction.
    ///
    /// # Errors
    /// Returns `NotFound` if the task does not exist, otherwise `Database`.
    pub async fn assign(
        &self,
        task_id: Uuid,
        assignee_id: Uuid,
        assigned_by: Uuid,
    ) -> Result<Task> {
        let row: Option<Row> = sqlx::query_as(
            "SELECT id, project_id, title, description, status::text, created_at FROM tasks WHERE id = $1",
        )
        .bind(task_id)
        .fetch_optional(&self.pool)
        .await?;
        let mut task = row.map(row_to_task).ok_or(AppError::NotFound)?;

        sqlx::query(
            "INSERT INTO task_assignments (task_id, assignee_id, assigned_by)
             VALUES ($1, $2, $3)
             ON CONFLICT (task_id, assignee_id) DO UPDATE SET assigned_by = EXCLUDED.assigned_by, assigned_at = now()",
        )
        .bind(task_id)
        .bind(assignee_id)
        .bind(assigned_by)
        .execute(&self.pool)
        .await?;

        task.assignee_id = Some(assignee_id);
        Ok(task)
    }

    /// Lists a project's tasks with keyset pagination ordered by `(created_at, id)`.
    ///
    /// Fetches `first + 1` rows so the extra row reveals whether another page follows
    /// without a count query; the extra row is dropped before returning. `after` is the
    /// last `(created_at, id)` of the previous page, compared as a row value so ties on
    /// `created_at` are broken by `id`.
    ///
    /// # Errors
    /// Returns `Database` on query failure.
    pub async fn list(
        &self,
        project_id: Uuid,
        first: i64,
        after: Option<(DateTime<Utc>, Uuid)>,
    ) -> Result<TaskPage> {
        // One extra row is the lookahead used to compute `has_next`.
        let limit = first + 1;
        let rows: Vec<Row> =
            match after {
                Some((ts, id)) => sqlx::query_as(
                    "SELECT id, project_id, title, description, status::text, created_at FROM tasks
                     WHERE project_id = $1 AND (created_at, id) > ($2, $3)
                     ORDER BY created_at, id
                     LIMIT $4",
                )
                .bind(project_id)
                .bind(ts)
                .bind(id)
                .bind(limit)
                .fetch_all(&self.pool)
                .await?,
                None => sqlx::query_as(
                    "SELECT id, project_id, title, description, status::text, created_at FROM tasks
                     WHERE project_id = $1
                     ORDER BY created_at, id
                     LIMIT $2",
                )
                .bind(project_id)
                .bind(limit)
                .fetch_all(&self.pool)
                .await?,
            };

        let mut tasks: Vec<Task> = rows.into_iter().map(row_to_task).collect();
        // Drop the lookahead row so callers get at most `first` tasks.
        let has_next = tasks.len() as i64 > first;
        if has_next {
            tasks.truncate(first as usize);
        }
        Ok(TaskPage { tasks, has_next })
    }
}
