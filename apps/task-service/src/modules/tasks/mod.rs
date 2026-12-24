//! Tasks module — tasks, assignments, cursor-paginated listing.

/// Opaque keyset pagination cursor encoding.
pub mod cursor;
/// Task domain models and valid statuses.
pub mod entity;
/// Postgres queries for tasks and assignments.
pub mod repository;
/// Validation, business rules and event publishing for tasks.
pub mod service;

pub use repository::TasksRepository;
pub use service::TasksService;
