//! NotificationService — turns task events into notifications.
//!
//! This is a stand-in: it logs a structured "notify" line per event. Swap the
//! log calls for real email/push delivery later.

use contracts::{TaskAssigned, TaskCreated, TaskUpdated, routing_key};

use crate::common::error::{AppError, Result};

#[derive(Clone, Default)]
pub struct NotificationService;

impl NotificationService {
    pub fn new() -> Self {
        Self
    }

    pub async fn handle(&self, routing_key: &str, payload: &[u8]) -> Result<()> {
        match routing_key {
            routing_key::TASK_CREATED => {
                let e: TaskCreated = decode(payload)?;
                tracing::info!(task_id = %e.task_id, project_id = %e.project_id, created_by = %e.created_by, "notify: task created");
            }
            routing_key::TASK_UPDATED => {
                let e: TaskUpdated = decode(payload)?;
                tracing::info!(task_id = %e.task_id, updated_by = %e.updated_by, "notify: task updated");
            }
            routing_key::TASK_ASSIGNED => {
                let e: TaskAssigned = decode(payload)?;
                tracing::info!(task_id = %e.task_id, assignee_id = %e.assignee_id, "notify: task assigned");
            }
            other => {
                tracing::warn!(routing_key = other, "ignoring unknown event");
            }
        }
        Ok(())
    }
}

fn decode<T: serde::de::DeserializeOwned>(payload: &[u8]) -> Result<T> {
    serde_json::from_slice(payload).map_err(|e| AppError::InvalidPayload(e.to_string()))
}
