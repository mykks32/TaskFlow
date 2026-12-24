//! Projects module: creating and persisting projects.

/// Project domain models.
pub mod entity;
/// Postgres queries for projects.
pub mod repository;
/// Validation and business rules for projects.
pub mod service;

pub use repository::ProjectsRepository;
pub use service::ProjectsService;
