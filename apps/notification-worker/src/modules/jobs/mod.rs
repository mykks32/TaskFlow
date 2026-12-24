//! Notification jobs: queueing, execution, retries and status events.

/// RabbitMQ consumer for the job work queue.
pub mod consumer;
/// Job type and pure decisions (id, outcome handling, retry delay).
pub mod entity;
/// Redis storage of the current job status.
pub mod repository;
/// Job lifecycle logic.
pub mod service;
/// RabbitMQ topology and confirmed publishing.
pub mod topology;
