//! Users module — registration, login, lookup, token verification.

/// gRPC controller.
pub mod controller;
/// Domain models.
pub mod entity;
/// Postgres data access.
pub mod repository;
/// Business logic.
pub mod service;

/// Re-export of the gRPC controller.
pub use controller::UsersController;
/// Re-export of the repository.
pub use repository::UsersRepository;
/// Re-export of the service.
pub use service::UsersService;
