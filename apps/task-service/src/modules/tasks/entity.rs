//! Tasks domain models.

use chrono::{DateTime, Utc};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct Task {
    pub id: Uuid,
    pub project_id: Uuid,
    pub title: String,
    pub description: String,
    pub status: String,
    pub assignee_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct NewTask {
    pub project_id: Uuid,
    pub title: String,
    pub description: String,
    pub created_by: Uuid,
}

#[derive(Debug, Clone)]
pub struct TaskUpdate {
    pub id: Uuid,
    pub title: String,
    pub description: String,
    pub status: String,
}

/// Valid task statuses (mirrors the `task_status` enum).
pub const STATUSES: [&str; 3] = ["todo", "in_progress", "done"];
