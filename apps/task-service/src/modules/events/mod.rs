//! Events module — publishes domain events to RabbitMQ.

/// The RabbitMQ publisher.
pub mod publisher;

pub use publisher::{EventPublisher, ExchangeOptions};
