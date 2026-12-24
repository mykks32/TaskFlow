//! Planner: turns task events into notification jobs.
//!
//! Only `task.assigned` creates a job (one for the assignee); other events create none.

use contracts::{TaskAssigned, routing_key};

use crate::common::consume::Handler;
use crate::common::error::{AppError, Result};
use crate::modules::jobs::entity::{KIND_TASK_ASSIGNED, NotificationJob, job_id_for};
use crate::modules::jobs::service::plan_and_enqueue;
use crate::state::AppState;

/// Decodes `payload` according to `routing_key` and returns the jobs to create, each starting at
/// attempt 1 with `max_attempts` attempts allowed.
///
/// Created/updated events, events without a project id and unknown keys produce no jobs.
///
/// # Errors
///
/// Returns [`AppError::InvalidPayload`] if a `task.assigned` body is not a valid event.
pub fn plan(routing_key: &str, payload: &[u8], max_attempts: u32) -> Result<Vec<NotificationJob>> {
    match routing_key {
        routing_key::TASK_ASSIGNED => {
            let e: TaskAssigned = serde_json::from_slice(payload)
                .map_err(|e| AppError::InvalidPayload(e.to_string()))?;
            let Some(project_id) = e.project_id else {
                tracing::warn!(task_id = %e.task_id, "task.assigned without project_id; no job");
                return Ok(Vec::new());
            };
            Ok(vec![NotificationJob {
                job_id: job_id_for(routing_key::TASK_ASSIGNED, e.task_id, e.assignee_id, e.at),
                kind: KIND_TASK_ASSIGNED.to_owned(),
                task_id: e.task_id,
                project_id,
                recipient_id: e.assignee_id,
                attempt: 1,
                max_attempts,
                created_at: e.at,
            }])
        }
        routing_key::TASK_CREATED | routing_key::TASK_UPDATED => Ok(Vec::new()),
        other => {
            tracing::warn!(routing_key = other, "ignoring unknown event");
            Ok(Vec::new())
        }
    }
}

/// Handler for the planner queue.
pub struct PlannerHandler(pub AppState);

impl Handler for PlannerHandler {
    async fn handle(&self, routing_key: &str, payload: &[u8]) -> Result<()> {
        let s = &self.0;
        for job in plan(routing_key, payload, s.cfg.max_attempts())? {
            plan_and_enqueue(&s.store, &s.broker, &job).await?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "service_tests.rs"]
mod tests;
