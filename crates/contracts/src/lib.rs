//! contracts — shared gRPC definitions (generated from `proto/`) and the
//! event payloads exchanged over RabbitMQ.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Generated gRPC code for the user service (`proto/user.proto`).
pub mod user {
    pub mod v1 {
        tonic::include_proto!("user.v1");
    }
}

/// Generated gRPC code for the task service (`proto/task.proto`).
pub mod task {
    pub mod v1 {
        tonic::include_proto!("task.v1");
    }
}

/// RabbitMQ routing keys for task events.
pub mod routing_key {
    pub const TASK_CREATED: &str = "task.created";
    pub const TASK_UPDATED: &str = "task.updated";
    pub const TASK_ASSIGNED: &str = "task.assigned";
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskCreated {
    pub task_id: Uuid,
    pub project_id: Uuid,
    pub created_by: Uuid,
    pub at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskUpdated {
    pub task_id: Uuid,
    pub updated_by: Uuid,
    pub at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskAssigned {
    pub task_id: Uuid,
    pub assignee_id: Uuid,
    pub assigned_by: Uuid,
    pub at: DateTime<Utc>,
}
