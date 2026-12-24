//! RabbitMQ consumer for the job work queue.

use lapin::options::{BasicConsumeOptions, BasicQosOptions};
use lapin::types::FieldTable;
use lapin::{Channel, Consumer};
use tokio::sync::watch;

use crate::common::consume;
use crate::modules::jobs::service::JobsHandler;
use crate::state::AppState;

/// Unacked jobs in flight per consumer.
const PREFETCH: u16 = 8;

/// Sets the prefetch and starts consuming the work queue (declared by `Broker::declare`).
///
/// When this returns a consumer is registered, so jobs published afterwards are delivered to it.
///
/// # Errors
///
/// Fails on any broker error (qos, consume).
pub async fn setup(channel: &Channel, queue: &str) -> anyhow::Result<Consumer> {
    channel
        .basic_qos(PREFETCH, BasicQosOptions::default())
        .await?;
    let consumer = channel
        .basic_consume(
            queue,
            "notification-worker-jobs",
            BasicConsumeOptions::default(),
            FieldTable::default(),
        )
        .await?;
    tracing::info!(queue, "consuming notification jobs");
    Ok(consumer)
}

/// Processes jobs until the stream ends or `stop` turns true; see [`consume::process`].
///
/// # Errors
///
/// Fails on any broker error or a consumer stream error.
pub async fn process(
    channel: &Channel,
    consumer: Consumer,
    state: AppState,
    stop: watch::Receiver<bool>,
) -> anyhow::Result<()> {
    consume::process(channel, consumer, &JobsHandler(state), stop).await
}
