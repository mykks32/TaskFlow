//! Delivery of a notification to its recipient.

/// The `Notifier` trait, its error and the built-in implementations.
pub mod service;

pub use service::{FailFirst, LogNotifier, Notifier, NotifyError};
