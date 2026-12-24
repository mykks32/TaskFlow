//! gRPC transport — adapts the generated TaskService onto the feature services.

/// The `TaskService` gRPC implementation.
pub mod controller;

pub use controller::TaskController;
