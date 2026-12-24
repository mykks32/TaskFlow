//! Task event consumption: turns `task.assigned` into notification jobs.

/// RabbitMQ queue wiring for the planner.
pub mod consumer;
/// Pure planning of jobs from events, and enqueueing.
pub mod service;
