//! Pluggable notification delivery.

use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use crate::modules::jobs::entity::NotificationJob;

/// Code for a delivery provider that could not be reached.
pub const PROVIDER_UNAVAILABLE: &str = "provider_unavailable";
/// Code for a job whose attempt number exceeds the attempts this worker allows.
pub const RETRIES_EXHAUSTED: &str = "retries_exhausted";
/// Code for a failure forced by [`FailFirst`].
pub const FORCED_FAILURE: &str = "forced_failure";

/// Delivery failure carrying only a short public code, safe to show to clients.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotifyError {
    code: &'static str,
}

impl NotifyError {
    /// Creates an error with a short public `code` such as `provider_unavailable`.
    pub fn new(code: &'static str) -> Self {
        Self { code }
    }

    /// The short public error code.
    pub fn code(&self) -> &'static str {
        self.code
    }
}

impl fmt::Display for NotifyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code)
    }
}

impl std::error::Error for NotifyError {}

/// Boxed future returned by [`Notifier::send`], so the trait stays object safe.
pub type SendFuture<'a> = Pin<Box<dyn Future<Output = Result<(), NotifyError>> + Send + 'a>>;

/// Delivers one notification job to its recipient.
pub trait Notifier: Send + Sync {
    /// Attempts delivery of `job`; on failure returns a short public code.
    fn send<'a>(&'a self, job: &'a NotificationJob) -> SendFuture<'a>;
}

/// Stand-in notifier that logs a structured line instead of delivering.
#[derive(Debug, Clone, Copy, Default)]
pub struct LogNotifier;

impl Notifier for LogNotifier {
    fn send<'a>(&'a self, job: &'a NotificationJob) -> SendFuture<'a> {
        Box::pin(async move {
            tracing::info!(
                job_id = %job.job_id,
                task_id = %job.task_id,
                assignee_id = %job.recipient_id,
                attempt = job.attempt,
                "notify: task assigned"
            );
            Ok(())
        })
    }
}

/// Decorator that fails every attempt numbered `n` or lower, for demos and tests.
#[derive(Clone)]
pub struct FailFirst {
    /// Notifier used once the forced failures are over.
    pub inner: Arc<dyn Notifier>,
    /// Attempts `<= n` fail with [`FORCED_FAILURE`].
    pub n: u32,
}

impl Notifier for FailFirst {
    fn send<'a>(&'a self, job: &'a NotificationJob) -> SendFuture<'a> {
        Box::pin(async move {
            if job.attempt <= self.n {
                return Err(NotifyError::new(FORCED_FAILURE));
            }
            self.inner.send(job).await
        })
    }
}

#[cfg(test)]
#[path = "service_tests.rs"]
mod tests;
