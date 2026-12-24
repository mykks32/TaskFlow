//! Feature modules.

/// RabbitMQ event publishing.
pub mod events;
/// gRPC transport adapter for the generated `TaskService`.
pub mod grpc;
/// Projects: creation and persistence.
pub mod projects;
/// Tasks: CRUD, assignment and cursor-paginated listing.
pub mod tasks;
