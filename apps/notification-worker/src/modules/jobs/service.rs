//! Job lifecycle: enqueue, run, retry and status events.
//!
//! Delivery is at-least-once: a crash after `Notifier::send` but before the `succeeded`
//! status is stored can deliver the same notification twice.

use std::future::Future;
use std::time::Duration;

use chrono::Utc;
use contracts::{NotificationJobEvent, NotificationStatus};
use uuid::Uuid;

use crate::common::consume::Handler;
use crate::common::error::{AppError, Result};
use crate::modules::jobs::entity::{Next, NotificationJob};
use crate::modules::notifier::Notifier;
use crate::modules::notifier::service::RETRIES_EXHAUSTED;
use crate::state::AppState;

/// Confirmed publishing of jobs and status events.
pub trait JobBroker: Send + Sync {
    /// Publishes `job` to the work queue and waits for the broker's confirm.
    fn publish_job(&self, job: &NotificationJob) -> impl Future<Output = Result<()>> + Send;
    /// Publishes `job` to the delay tier for `delay` and waits for the broker's confirm.
    fn publish_delayed(
        &self,
        job: &NotificationJob,
        delay: Duration,
    ) -> impl Future<Output = Result<()>> + Send;
    /// Publishes a status event under its status's routing key and waits for the confirm.
    fn publish_status(
        &self,
        event: &NotificationJobEvent,
    ) -> impl Future<Output = Result<()>> + Send;
}

/// How long a fresh, unenqueued claim blocks other planners from taking the job over, in ms.
pub const CLAIM_LEASE_MS: u64 = 30_000;

/// Result of trying to claim a job id in the store.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Claim {
    /// This caller created the record.
    Created,
    /// A record exists, the job was never confirmed on the work queue, and the claim is older than
    /// [`CLAIM_LEASE_MS`].
    Pending,
    /// A record exists, is not enqueued and was claimed within the lease; another planner is
    /// probably still working on it.
    InProgress,
    /// A record exists and the job was confirmed on the work queue.
    Enqueued,
}

/// Storage of the current status of each job.
pub trait JobStore: Send + Sync {
    /// Atomically creates the record (`queued`, attempt 1, not enqueued, claimed now) if missing
    /// and reports what was found.
    fn claim(&self, job_id: Uuid) -> impl Future<Output = Result<Claim>> + Send;
    /// Atomically refreshes the claim, only while the record is still `queued` at attempt 1.
    /// Returns false when the job has moved on (it reached the consumer).
    fn requeue_if_unstarted(&self, job_id: Uuid) -> impl Future<Output = Result<bool>> + Send;
    /// Atomically sets the record to `running` for `running_attempt`, only while it is still
    /// `queued` at `queued_attempt`. Returns whether it applied.
    fn reset_if_queued(
        &self,
        job_id: Uuid,
        queued_attempt: u32,
        running_attempt: u32,
    ) -> impl Future<Output = Result<bool>> + Send;
    /// Marks the job as confirmed on the work queue.
    fn mark_enqueued(&self, job_id: Uuid) -> impl Future<Output = Result<()>> + Send;
    /// Atomically moves the job to `running` for `attempt`, unless its status is terminal or a
    /// later attempt is already stored. Returns whether this caller may run the attempt.
    fn begin_run(&self, job_id: Uuid, attempt: u32) -> impl Future<Output = Result<bool>> + Send;
    /// Stores the current status and attempt of `job_id`.
    fn set_status(
        &self,
        job_id: Uuid,
        status: NotificationStatus,
        attempt: u32,
    ) -> impl Future<Output = Result<()>> + Send;
    /// Deletes the stored record of `job_id`.
    fn clear(&self, job_id: Uuid) -> impl Future<Output = Result<()>> + Send;
    /// The stored status and attempt of `job_id`, if any.
    fn get_status(
        &self,
        job_id: Uuid,
    ) -> impl Future<Output = Result<Option<(NotificationStatus, u32)>>> + Send;
}

/// Records `status` for `job` and publishes the matching event.
async fn announce<B: JobBroker, S: JobStore>(
    store: &S,
    broker: &B,
    job: &NotificationJob,
    status: NotificationStatus,
    error: Option<String>,
) -> Result<()> {
    store.set_status(job.job_id, status, job.attempt).await?;
    broker
        .publish_status(&job.event(status, error, Utc::now()))
        .await
}

/// Publishes the `queued` event, then the job itself (status first, so `queued` reaches
/// subscribers ahead of the `running` the job consumer emits).
async fn publish_queued_and_job<B: JobBroker>(broker: &B, job: &NotificationJob) -> Result<()> {
    broker
        .publish_status(&job.event(NotificationStatus::Queued, None, Utc::now()))
        .await?;
    broker.publish_job(job).await
}

/// Claims `job`, announces `queued`, publishes it to the work queue, then marks it enqueued.
///
/// - Already enqueued (a redelivered event): skipped.
/// - Freshly claimed by another planner (within the lease): fails with [`AppError::InProgress`],
///   which the consumer treats as transient, so the event is requeued and checked again later.
/// - Created by this call: announced and published; on failure the record is cleared (best effort).
/// - Claimed earlier but never confirmed (crash, failed clear) and past the lease: re-announced
///   only if the record is still `queued` at attempt 1 (a conditional store operation). If the job
///   already reached the consumer, it is marked enqueued and nothing is published. A re-announce
///   may duplicate the attempt-1 message, which [`run_job`] tolerates.
///
/// # Errors
///
/// Fails on a Redis or broker error, or [`AppError::InProgress`]; the caller retries.
pub async fn plan_and_enqueue<B: JobBroker, S: JobStore>(
    store: &S,
    broker: &B,
    job: &NotificationJob,
) -> Result<()> {
    match store.claim(job.job_id).await? {
        Claim::Enqueued => {
            tracing::debug!(job_id = %job.job_id, "job already enqueued; skipping");
            Ok(())
        }
        Claim::InProgress => Err(AppError::InProgress),
        Claim::Created => {
            if let Err(e) = publish_queued_and_job(broker, job).await {
                // A record left behind would block re-planning until the lease runs out.
                if let Err(clear_err) = store.clear(job.job_id).await {
                    tracing::warn!(job_id = %job.job_id, error = %clear_err, "could not clear record of unqueued job");
                }
                return Err(e);
            }
            store.mark_enqueued(job.job_id).await
        }
        Claim::Pending => {
            if !store.requeue_if_unstarted(job.job_id).await? {
                tracing::debug!(job_id = %job.job_id, "job already started; marking enqueued");
                return store.mark_enqueued(job.job_id).await;
            }
            publish_queued_and_job(broker, job).await?;
            store.mark_enqueued(job.job_id).await
        }
    }
}

/// Runs one attempt of `job`, then records and announces the result.
///
/// Skips without publishing when the stored status is terminal or a later attempt is already
/// stored (a stale or duplicate message); the check and the move to `running` are one atomic
/// store operation. Running the same attempt twice after a crash mid-send is possible
/// (at-least-once). On a failed attempt with retries left, `queued` (next attempt, with the error
/// code) is announced first and the next attempt goes to a delay queue after, so `queued`
/// precedes the next `running`. If the delay publish fails, the record is reset to `running` for
/// the current attempt (best effort, and only while it is still `queued` at the next attempt) and
/// the error returned, so the redelivery runs the attempt again.
///
/// # Errors
///
/// Fails on a Redis or broker error; the caller retries.
pub async fn run_job<B: JobBroker, S: JobStore>(
    store: &S,
    broker: &B,
    notifier: &dyn Notifier,
    job: &NotificationJob,
    base_ms: u64,
) -> Result<()> {
    if !store.begin_run(job.job_id, job.attempt).await? {
        tracing::debug!(job_id = %job.job_id, attempt = job.attempt, "stale or finished job; skipping");
        return Ok(());
    }
    broker
        .publish_status(&job.event(NotificationStatus::Running, None, Utc::now()))
        .await?;
    let outcome = notifier.send(job).await;
    match job.on_outcome(outcome, base_ms) {
        Next::Succeeded => announce(store, broker, job, NotificationStatus::Succeeded, None).await,
        Next::Retry {
            attempt,
            delay,
            error,
        } => {
            let next = job.with_attempt(attempt);
            announce(
                store,
                broker,
                &next,
                NotificationStatus::Queued,
                Some(error),
            )
            .await?;
            if let Err(e) = broker.publish_delayed(&next, delay).await {
                // Without the reset, the redelivered current attempt would look stale.
                if let Err(reset_err) = store
                    .reset_if_queued(job.job_id, next.attempt, job.attempt)
                    .await
                {
                    tracing::warn!(job_id = %job.job_id, error = %reset_err, "could not reset status after failed retry publish");
                }
                return Err(e);
            }
            Ok(())
        }
        Next::Failed { error } => {
            announce(store, broker, job, NotificationStatus::Failed, Some(error)).await
        }
    }
}

/// Result of checking a job's attempt numbers against this worker's limit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Checked {
    /// The job is valid to run (with `max_attempts` capped).
    Valid(NotificationJob),
    /// The attempt number is above the allowed maximum; the job must be failed.
    Exhausted(NotificationJob),
    /// The attempt number is 0; the message is malformed and must be dropped.
    Invalid,
}

/// Caps `job.max_attempts` at `cap` (this worker's limit) and checks the attempt number, so a
/// forged message cannot extend its own retries.
pub fn sanitize(mut job: NotificationJob, cap: u32) -> Checked {
    job.max_attempts = job.max_attempts.min(cap);
    if job.attempt == 0 {
        Checked::Invalid
    } else if job.attempt > job.max_attempts {
        Checked::Exhausted(job)
    } else {
        Checked::Valid(job)
    }
}

/// Fails a job whose attempt number is above the allowed maximum, with `retries_exhausted`.
///
/// Skips when the job is already terminal or a later attempt is stored.
///
/// # Errors
///
/// Fails on a Redis or broker error; the caller retries.
pub async fn fail_exhausted<B: JobBroker, S: JobStore>(
    store: &S,
    broker: &B,
    job: &NotificationJob,
) -> Result<()> {
    if !store.begin_run(job.job_id, job.attempt).await? {
        return Ok(());
    }
    announce(
        store,
        broker,
        job,
        NotificationStatus::Failed,
        Some(RETRIES_EXHAUSTED.to_owned()),
    )
    .await
}

/// Handler for the job work queue.
pub struct JobsHandler(pub AppState);

impl Handler for JobsHandler {
    async fn handle(&self, _routing_key: &str, payload: &[u8]) -> Result<()> {
        let job: NotificationJob =
            serde_json::from_slice(payload).map_err(|e| AppError::InvalidPayload(e.to_string()))?;
        let s = &self.0;
        let job = match sanitize(job, s.cfg.max_attempts()) {
            Checked::Valid(job) => job,
            Checked::Exhausted(job) => {
                tracing::warn!(job_id = %job.job_id, attempt = job.attempt, "attempt above the allowed maximum; failing job");
                return fail_exhausted(&s.store, &s.broker, &job).await;
            }
            Checked::Invalid => {
                tracing::warn!("job with attempt 0; dropping");
                return Ok(());
            }
        };
        run_job(
            &s.store,
            &s.broker,
            s.notifier.as_ref(),
            &job,
            s.cfg.retry_base_ms,
        )
        .await
    }
}

#[cfg(test)]
#[path = "service_tests.rs"]
mod tests;
