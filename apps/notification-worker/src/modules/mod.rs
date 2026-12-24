//! Feature modules.

/// Notification jobs: queueing, execution, retries and status events.
pub mod jobs;
/// Delivery of a notification to its recipient.
pub mod notifier;
/// Consumption of `task.*` events and the jobs they trigger.
pub mod task_events;
