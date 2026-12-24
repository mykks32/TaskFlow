//! Tasks domain models.

use chrono::{DateTime, Utc};
use uuid::Uuid;

/// A task as returned to callers.
#[derive(Debug, Clone)]
pub struct Task {
    /// Primary key.
    pub id: Uuid,
    /// Owning project.
    pub project_id: Uuid,
    /// Short summary; required to be non-empty on create.
    pub title: String,
    /// Free-form details; may be empty.
    pub description: String,
    /// One of [`STATUSES`], read from the `task_status` enum as text.
    pub status: String,
    /// Assignee, only populated by an assign call; other queries leave it `None`.
    pub assignee_id: Option<Uuid>,
    /// Creation time; first half of the pagination sort key.
    pub created_at: DateTime<Utc>,
}

/// Input for inserting a task; status defaults in the database.
#[derive(Debug, Clone)]
pub struct NewTask {
    /// Project the task belongs to; must already exist.
    pub project_id: Uuid,
    /// Task title.
    pub title: String,
    /// Task description.
    pub description: String,
    /// User creating the task.
    pub created_by: Uuid,
}

/// Full replacement of a task's mutable fields.
#[derive(Debug, Clone)]
pub struct TaskUpdate {
    /// Task to update.
    pub id: Uuid,
    /// New title.
    pub title: String,
    /// New description.
    pub description: String,
    /// New status; must be one of [`STATUSES`].
    pub status: String,
}

/// Valid task statuses (mirrors the `task_status` enum).
pub const STATUSES: [&str; 3] = ["todo", "in_progress", "done"];
