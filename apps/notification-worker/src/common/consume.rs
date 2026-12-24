//! Shared delivery loop used by the planner and job consumers.

use std::future::Future;
use std::time::Duration;

use futures_util::StreamExt;
use lapin::options::{BasicAckOptions, BasicCancelOptions, BasicNackOptions};
use lapin::{Channel, Consumer};
use tokio::sync::watch;

use crate::common::error::{AppError, Result};

/// Retries after the first failed attempt for transient errors.
const RETRY_MAX: u32 = 3;

/// Handles one delivery body; implemented by each consumer's state wrapper.
pub trait Handler: Send + Sync {
    /// Handles a message published under `routing_key`.
    fn handle(&self, routing_key: &str, payload: &[u8]) -> impl Future<Output = Result<()>> + Send;
}

/// What to do with a delivery after a handler attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Acknowledge: handled, or permanently undecodable and dropped.
    Ack,
    /// Wait, then run the handler again in-process.
    Retry(Duration),
    /// Wait, then nack with requeue so the broker redelivers it.
    Requeue(Duration),
    /// The channel or connection is closed: stop and return an error so the process restarts.
    Fatal,
}

/// Decides the next step from the handler's error (`None` on success) and the 1-based attempt.
pub fn decide(error: Option<&AppError>, attempt: u32) -> Action {
    let delay = Duration::from_millis(500 * u64::from(attempt));
    match error {
        None => Action::Ack,
        Some(e) if e.is_fatal() => Action::Fatal,
        Some(e) if e.is_permanent() => Action::Ack,
        Some(_) if attempt <= RETRY_MAX => Action::Retry(delay),
        Some(_) => Action::Requeue(delay),
    }
}

/// Resolves when `stop` turns true; pends forever if the sender is dropped without stopping.
async fn stopped(stop: &mut watch::Receiver<bool>) {
    loop {
        if *stop.borrow_and_update() {
            return;
        }
        if stop.changed().await.is_err() {
            std::future::pending::<()>().await;
        }
    }
}

/// Processes deliveries until the stream ends or `stop` turns true.
///
/// The stop signal is checked between deliveries, so an in-flight delivery finishes (and is
/// acked) first; the consumer is then cancelled on the broker and `Ok(())` is returned.
/// Permanent errors are acked and dropped. Transient errors are retried with linear backoff
/// (500ms * attempt) up to `RETRY_MAX` times, then paused and nacked with `requeue: true` so
/// the broker redelivers them instead of losing them.
///
/// # Errors
///
/// Fails on any broker error (ack, nack, cancel), a consumer stream error, or a handler error that
/// means the channel or connection is closed (a requeue loop could never recover from it).
pub async fn process<H: Handler>(
    channel: &Channel,
    mut consumer: Consumer,
    handler: &H,
    mut stop: watch::Receiver<bool>,
) -> anyhow::Result<()> {
    loop {
        let delivery = tokio::select! {
            biased;
            () = stopped(&mut stop) => {
                channel
                    .basic_cancel(consumer.tag().as_str(), BasicCancelOptions::default())
                    .await?;
                return Ok(());
            }
            next = consumer.next() => match next {
                Some(d) => d?,
                None => return Ok(()),
            },
        };
        let routing_key = delivery.routing_key.as_str().to_owned();

        let mut attempt = 0u32;
        loop {
            attempt += 1;
            let result = handler.handle(&routing_key, &delivery.data).await;
            if let Err(e) = &result {
                tracing::warn!(error = %e, routing_key = %routing_key, attempt, "handler failed");
            }
            match decide(result.as_ref().err(), attempt) {
                Action::Ack => {
                    delivery.ack(BasicAckOptions::default()).await?;
                    break;
                }
                Action::Fatal => {
                    let reason = result.err().map(|e| e.to_string()).unwrap_or_default();
                    anyhow::bail!("channel or connection closed: {reason}");
                }
                Action::Retry(delay) => tokio::time::sleep(delay).await,
                Action::Requeue(delay) => {
                    // The pause keeps a persistently failing message from hot-looping.
                    tokio::time::sleep(delay).await;
                    delivery
                        .nack(BasicNackOptions {
                            requeue: true,
                            ..Default::default()
                        })
                        .await?;
                    break;
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "consume_tests.rs"]
mod tests;
