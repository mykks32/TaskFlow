//! RabbitMQ consumer for the planner: a durable queue bound to `task.#` only.

use lapin::options::{BasicConsumeOptions, BasicQosOptions, QueueBindOptions, QueueDeclareOptions};
use lapin::types::FieldTable;
use lapin::{Channel, Consumer};
use tokio::sync::watch;

use crate::common::consume;
use crate::modules::jobs::topology::scoped_args;
use crate::modules::task_events::service::PlannerHandler;
use crate::state::{AppState, WorkerConfig};

/// Binding pattern of the planner queue.
///
/// Must never match `notification.*`: the worker publishes those, so binding them here would
/// feed its own status events back into the planner.
pub const BIND_PATTERN: &str = "task.#";
/// Unacked events in flight per consumer.
const PREFETCH: u16 = 16;

/// Declares the queue and its `task.#` binding, sets the prefetch and starts consuming.
///
/// The exchange is declared by `Broker::declare`, which must run first. When this returns the
/// queue is bound and a consumer is registered.
///
/// # Errors
///
/// Fails on any broker error (declare, bind, qos, consume).
pub async fn setup(channel: &Channel, cfg: &WorkerConfig) -> anyhow::Result<Consumer> {
    let queue = cfg.task_events_queue();
    channel
        .queue_declare(
            &queue,
            QueueDeclareOptions {
                durable: true,
                ..Default::default()
            },
            scoped_args(cfg, FieldTable::default()),
        )
        .await?;
    channel
        .queue_bind(
            &queue,
            &cfg.exchange,
            BIND_PATTERN,
            QueueBindOptions::default(),
            FieldTable::default(),
        )
        .await?;
    channel
        .basic_qos(PREFETCH, BasicQosOptions::default())
        .await?;
    let consumer = channel
        .basic_consume(
            &queue,
            "notification-worker-planner",
            BasicConsumeOptions::default(),
            FieldTable::default(),
        )
        .await?;
    tracing::info!(queue = %queue, "consuming task events");
    Ok(consumer)
}

/// Processes task events until the stream ends or `stop` turns true; see [`consume::process`].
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
    consume::process(channel, consumer, &PlannerHandler(state), stop).await
}

#[cfg(test)]
#[path = "consumer_tests.rs"]
mod tests;
