//! Tasks module — tasks, assignments, cursor-paginated listing.

pub mod cursor;
pub mod entity;
pub mod repository;
pub mod service;

pub use repository::TasksRepository;
pub use service::TasksService;
