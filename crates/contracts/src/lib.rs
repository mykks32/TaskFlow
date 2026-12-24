//! Shared gRPC definitions (generated from `proto/`) and RabbitMQ event payloads.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Generated gRPC code for the user service (`proto/user.proto`).
pub mod user {
    /// Version 1 of the user API: messages, `UserService` client and server.
    pub mod v1 {
        tonic::include_proto!("user.v1");
    }
}

/// Generated gRPC code for the task service (`proto/task.proto`).
pub mod task {
    /// Version 1 of the task API: messages, `TaskService` client and server.
    pub mod v1 {
        tonic::include_proto!("task.v1");
    }
}

/// RabbitMQ routing keys for task events.
///
/// Publish each event below with the key of the same name, and bind consumer
/// queues to these keys.
pub mod routing_key {
    /// Key for [`TaskCreated`](crate::TaskCreated).
    pub const TASK_CREATED: &str = "task.created";
    /// Key for [`TaskUpdated`](crate::TaskUpdated).
    pub const TASK_UPDATED: &str = "task.updated";
    /// Key for [`TaskAssigned`](crate::TaskAssigned).
    pub const TASK_ASSIGNED: &str = "task.assigned";
    /// Key for a [`NotificationJobEvent`](crate::NotificationJobEvent) whose
    /// status is [`Queued`](crate::NotificationStatus::Queued).
    pub const NOTIFICATION_QUEUED: &str = "notification.queued";
    /// Key for a [`NotificationJobEvent`](crate::NotificationJobEvent) whose
    /// status is [`Running`](crate::NotificationStatus::Running).
    pub const NOTIFICATION_RUNNING: &str = "notification.running";
    /// Key for a [`NotificationJobEvent`](crate::NotificationJobEvent) whose
    /// status is [`Succeeded`](crate::NotificationStatus::Succeeded).
    pub const NOTIFICATION_SUCCEEDED: &str = "notification.succeeded";
    /// Key for a [`NotificationJobEvent`](crate::NotificationJobEvent) whose
    /// status is [`Failed`](crate::NotificationStatus::Failed).
    pub const NOTIFICATION_FAILED: &str = "notification.failed";
    /// Binding pattern that matches every notification job status key.
    pub const NOTIFICATION_PATTERN: &str = "notification.#";
}

/// Event published under [`routing_key::TASK_CREATED`] when a task is created.
/// The payload is serialized as JSON.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskCreated {
    /// Id of the new task.
    pub task_id: Uuid,
    /// Id of the project the task belongs to.
    pub project_id: Uuid,
    /// Id of the user who created the task.
    pub created_by: Uuid,
    /// When the task was created (UTC).
    pub at: DateTime<Utc>,
}

/// Event published under [`routing_key::TASK_UPDATED`] when a task's fields
/// change. The payload is serialized as JSON.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskUpdated {
    /// Id of the updated task.
    pub task_id: Uuid,
    /// Id of the user who made the update.
    pub updated_by: Uuid,
    /// Id of the project the task belongs to; `None` for events published
    /// before this field existed.
    #[serde(default)]
    pub project_id: Option<Uuid>,
    /// When the update happened (UTC).
    pub at: DateTime<Utc>,
}

/// Event published under [`routing_key::TASK_ASSIGNED`] when a task is
/// assigned to a user. The payload is serialized as JSON.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskAssigned {
    /// Id of the assigned task.
    pub task_id: Uuid,
    /// Id of the user the task is assigned to.
    pub assignee_id: Uuid,
    /// Id of the user who made the assignment.
    pub assigned_by: Uuid,
    /// Id of the project the task belongs to; `None` for events published
    /// before this field existed.
    #[serde(default)]
    pub project_id: Option<Uuid>,
    /// When the assignment happened (UTC).
    pub at: DateTime<Utc>,
}

/// Lifecycle status of a notification job. Serialized as lowercase strings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NotificationStatus {
    /// The job is waiting in the work queue.
    Queued,
    /// A worker is attempting to deliver the notification.
    Running,
    /// The notification was delivered.
    Succeeded,
    /// All attempts were used up without delivery.
    Failed,
    /// A status this version does not know; produced only when decoding.
    #[serde(other)]
    Unknown,
}

impl NotificationStatus {
    /// Routing key to publish an event with this status under, or `None` for
    /// [`Unknown`](Self::Unknown), which must never be published.
    pub fn routing_key(&self) -> Option<&'static str> {
        match self {
            Self::Queued => Some(routing_key::NOTIFICATION_QUEUED),
            Self::Running => Some(routing_key::NOTIFICATION_RUNNING),
            Self::Succeeded => Some(routing_key::NOTIFICATION_SUCCEEDED),
            Self::Failed => Some(routing_key::NOTIFICATION_FAILED),
            Self::Unknown => None,
        }
    }
}

/// Event published when a notification job changes status, under the key from
/// [`NotificationStatus::routing_key`]. The payload is serialized as JSON.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationJobEvent {
    /// Id of the notification job.
    pub job_id: Uuid,
    /// Id of the task the notification is about.
    pub task_id: Uuid,
    /// Id of the project the task belongs to.
    pub project_id: Uuid,
    /// Id of the user to notify.
    pub recipient_id: Uuid,
    /// Kind of notification, for example `"task_assigned"`.
    pub kind: String,
    /// Status of the job at `at`.
    pub status: NotificationStatus,
    /// Number of the current attempt, starting at 1.
    pub attempt: u32,
    /// Maximum number of attempts before the job fails.
    pub max_attempts: u32,
    /// Short public error code for a failed attempt; never internal error
    /// text. `None` when there is no error.
    #[serde(default)]
    pub error: Option<String>,
    /// When the status changed (UTC).
    pub at: DateTime<Utc>,
}

/// Unit tests for event payloads, routing keys and generated proto types.
#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;
