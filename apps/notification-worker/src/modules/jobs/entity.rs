//! Notification job type and its pure decisions.

use std::time::Duration;

use chrono::{DateTime, SecondsFormat, Utc};
use contracts::{NotificationJobEvent, NotificationStatus};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::modules::notifier::NotifyError;

/// Job kind for a task assignment notification.
pub const KIND_TASK_ASSIGNED: &str = "task_assigned";

/// Retry delay tiers as multiples of the base delay; later attempts reuse the last tier.
pub const DELAY_MULTIPLIERS: [u64; 3] = [1, 5, 15];

/// Fixed namespace for deriving job ids; never change it, ids must stay stable across releases.
const JOB_NAMESPACE: Uuid = Uuid::from_u128(0x7b0c_5e1a_3d42_4f6b_9a18_2c5d_e0f1_a3b7);

/// One notification to deliver, carried as JSON on the work queue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationJob {
    /// Deterministic id, see [`job_id_for`].
    pub job_id: Uuid,
    /// Kind of notification, for example [`KIND_TASK_ASSIGNED`].
    pub kind: String,
    /// Task the notification is about.
    pub task_id: Uuid,
    /// Project the task belongs to.
    pub project_id: Uuid,
    /// User to notify.
    pub recipient_id: Uuid,
    /// Number of the current attempt, starting at 1.
    pub attempt: u32,
    /// Attempts allowed before the job fails.
    pub max_attempts: u32,
    /// When the triggering event happened (UTC).
    pub created_at: DateTime<Utc>,
}

/// What to do after an attempt finished.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Next {
    /// Delivered; the job is done.
    Succeeded,
    /// Failed with retries left: enqueue `attempt` after `delay`.
    Retry {
        /// Number of the next attempt.
        attempt: u32,
        /// How long to wait before it runs.
        delay: Duration,
        /// Public error code of the failed attempt.
        error: String,
    },
    /// Failed with no retries left.
    Failed {
        /// Public error code of the final attempt.
        error: String,
    },
}

/// Derives the job id from the triggering event, so a redelivered event maps to the same job.
pub fn job_id_for(routing_key: &str, task_id: Uuid, recipient_id: Uuid, at: DateTime<Utc>) -> Uuid {
    let name = format!(
        "{routing_key}:{task_id}:{recipient_id}:{}",
        at.to_rfc3339_opts(SecondsFormat::Nanos, true)
    );
    Uuid::new_v5(&JOB_NAMESPACE, name.as_bytes())
}

/// Delay before the attempt following `failed_attempt` (1-based): `base_ms` times 1, 5, 15, then 15.
pub fn delay_for(failed_attempt: u32, base_ms: u64) -> Duration {
    let last = DELAY_MULTIPLIERS.len() - 1;
    let idx = usize::try_from(failed_attempt.saturating_sub(1))
        .unwrap_or(last)
        .min(last);
    Duration::from_millis(base_ms.saturating_mul(DELAY_MULTIPLIERS[idx]))
}

/// Every distinct delay (in ms) that [`delay_for`] can produce for `base_ms`.
pub fn delay_tiers_ms(base_ms: u64) -> Vec<u64> {
    let mut tiers: Vec<u64> = DELAY_MULTIPLIERS
        .iter()
        .map(|m| base_ms.saturating_mul(*m))
        .collect();
    tiers.dedup();
    tiers
}

impl NotificationJob {
    /// Copy of this job for attempt `attempt`.
    pub fn with_attempt(&self, attempt: u32) -> Self {
        Self {
            attempt,
            ..self.clone()
        }
    }

    /// Decides the next step after an attempt that ended with `outcome`.
    pub fn on_outcome(&self, outcome: Result<(), NotifyError>, base_ms: u64) -> Next {
        match outcome {
            Ok(()) => Next::Succeeded,
            Err(e) if self.attempt < self.max_attempts => Next::Retry {
                attempt: self.attempt + 1,
                delay: delay_for(self.attempt, base_ms),
                error: e.code().to_owned(),
            },
            Err(e) => Next::Failed {
                error: e.code().to_owned(),
            },
        }
    }

    /// Builds the status event for this job at `at`.
    pub fn event(
        &self,
        status: NotificationStatus,
        error: Option<String>,
        at: DateTime<Utc>,
    ) -> NotificationJobEvent {
        NotificationJobEvent {
            job_id: self.job_id,
            task_id: self.task_id,
            project_id: self.project_id,
            recipient_id: self.recipient_id,
            kind: self.kind.clone(),
            status,
            attempt: self.attempt,
            max_attempts: self.max_attempts,
            error,
            at,
        }
    }
}

#[cfg(test)]
#[path = "entity_tests.rs"]
mod tests;
