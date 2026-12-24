//! Shared worker state and configuration.

use std::sync::Arc;

use crate::modules::jobs::repository::RedisJobStore;
use crate::modules::jobs::topology::Broker;
use crate::modules::notifier::Notifier;

/// Default durable topic exchange for task events and notification status events.
pub const DEFAULT_EXCHANGE: &str = "taskflow.events";
/// Base name of the work queue.
const JOBS_QUEUE: &str = "notifications.jobs";
/// Base name of the planner's task-events queue.
const TASK_EVENTS_QUEUE: &str = "notifications.task-events";

/// Worker settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkerConfig {
    /// Retries after the first attempt; a job runs `retry_max + 1` times at most.
    pub retry_max: u32,
    /// Base retry delay in milliseconds; delays are this times 1, 5, 15.
    pub retry_base_ms: u64,
    /// Prepended to every queue name the worker declares; empty in production, set by tests
    /// so concurrent runs do not share queues.
    pub queue_prefix: String,
    /// Topic exchange for task events and status events; tests use a unique one.
    pub exchange: String,
}

impl Default for WorkerConfig {
    fn default() -> Self {
        Self {
            retry_max: 5,
            retry_base_ms: 1000,
            queue_prefix: String::new(),
            exchange: DEFAULT_EXCHANGE.to_owned(),
        }
    }
}

impl WorkerConfig {
    /// Attempts allowed per job.
    pub fn max_attempts(&self) -> u32 {
        self.retry_max.saturating_add(1)
    }

    /// True when queues are prefixed, which only tests do.
    pub fn is_test_scoped(&self) -> bool {
        !self.queue_prefix.is_empty()
    }

    /// Name of the work queue.
    pub fn jobs_queue(&self) -> String {
        format!("{}{JOBS_QUEUE}", self.queue_prefix)
    }

    /// Name of the planner's task-events queue.
    pub fn task_events_queue(&self) -> String {
        format!("{}{TASK_EVENTS_QUEUE}", self.queue_prefix)
    }

    /// Name of the delay queue that holds jobs for `delay_ms` before returning them to the work queue.
    pub fn delay_queue(&self, delay_ms: u64) -> String {
        format!("{}.delay.{delay_ms}", self.jobs_queue())
    }
}

/// State shared by the planner and job consumers.
#[derive(Clone)]
pub struct AppState {
    /// Redis job status storage.
    pub store: RedisJobStore,
    /// Confirmed publisher for jobs and status events.
    pub broker: Broker,
    /// Delivers notifications.
    pub notifier: Arc<dyn Notifier>,
    /// Worker settings.
    pub cfg: WorkerConfig,
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
