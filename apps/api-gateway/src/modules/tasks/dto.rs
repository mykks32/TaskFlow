//! Request and response bodies for the task routes.

use serde::{Deserialize, Serialize};

/// JSON body of `POST /projects/:project_id/tasks`.
#[derive(Deserialize)]
pub struct CreateTaskBody {
    /// Task title.
    pub title: String,
    /// Optional description; defaults to an empty string.
    #[serde(default)]
    pub description: String,
    /// User id creating the task; supplied by the client.
    pub created_by: String,
}

/// JSON body of `PATCH /tasks/:id`.
#[derive(Deserialize)]
pub struct UpdateTaskBody {
    /// New title.
    pub title: String,
    /// New description; defaults to an empty string, which overwrites any existing one.
    #[serde(default)]
    pub description: String,
    /// New status; allowed values are validated by task-service.
    pub status: String,
    /// User id making the change; supplied by the client.
    pub updated_by: String,
}

/// JSON body of `POST /tasks/:id/assign`.
#[derive(Deserialize)]
pub struct AssignTaskBody {
    /// User id to assign the task to.
    pub assignee_id: String,
    /// User id performing the assignment; supplied by the client.
    pub assigned_by: String,
}

/// Response data describing a task.
#[derive(Serialize)]
pub struct TaskOut {
    /// Task UUID as a string.
    pub id: String,
    /// Id of the owning project.
    pub project_id: String,
    /// Task title.
    pub title: String,
    /// Task description; may be empty.
    pub description: String,
    /// Current status as stored by task-service.
    pub status: String,
    /// Assigned user id; empty when unassigned.
    pub assignee_id: String,
}

#[cfg(test)]
#[path = "dto_tests.rs"]
mod tests;
