//! Events module — publishes domain events to RabbitMQ.

pub mod publisher;

pub use publisher::EventPublisher;
