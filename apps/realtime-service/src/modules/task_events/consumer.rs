//! RabbitMQ consumer: binds a shared durable queue to the events exchange (task and
//! notification-job events) and hands each message to the service, with bounded retries.

use std::time::Duration;

use futures_util::StreamExt;
use lapin::options::BasicCancelOptions;
use lapin::options::{
    BasicAckOptions, BasicConsumeOptions, BasicNackOptions, BasicQosOptions,
    ExchangeDeclareOptions, QueueBindOptions, QueueDeclareOptions,
};
use lapin::types::{AMQPValue, FieldTable};
use lapin::{Channel, Consumer, ExchangeKind};
use tokio::sync::watch;

use contracts::routing_key;

use crate::modules::task_events::service;
use crate::state::AppState;

/// Durable topic exchange that task-service and notification-worker publish events to.
const EXCHANGE: &str = "taskflow.events";
/// Durable queue shared by all realtime-service instances (competing consumers).
const QUEUE: &str = "realtime.task-events";
/// Messages older than this are dropped by the broker; stale events are useless live.
///
/// Changing this requires deleting the durable queue first, otherwise the broker rejects the
/// redeclare with `PRECONDITION_FAILED`.
const MESSAGE_TTL_MS: u32 = 60_000;
/// Unacked messages in flight per consumer.
const PREFETCH: u16 = 32;
/// Retries after the first failed attempt.
const RETRY_MAX: u32 = 3;

/// Runs the consumer until the delivery stream ends: [`setup`] followed by [`process`] with no stop signal.
///
/// # Errors
///
/// Fails on any broker error (declare, bind, consume, ack, nack) or a consumer stream error.
pub async fn run(channel: Channel, state: AppState) -> anyhow::Result<()> {
    let consumer = setup(&channel).await?;
    // The sender is held until `process` returns and never signalled, so `process` never stops early.
    let (_stop_tx, stop_rx) = watch::channel(false);
    process(&channel, consumer, state, stop_rx).await
}

/// Declares the exchange, queue and the `task.#` and `notification.#` bindings, sets the prefetch and starts consuming.
///
/// When this returns the queue exists, is bound and a consumer is registered, so events
/// published afterwards are delivered to the returned [`Consumer`].
///
/// # Errors
///
/// Fails on any broker error (declare, bind, qos, consume).
pub async fn setup(channel: &Channel) -> anyhow::Result<Consumer> {
    channel
        // Declarations are idempotent, so every instance can run them at startup.
        .exchange_declare(
            EXCHANGE,
            ExchangeKind::Topic,
            ExchangeDeclareOptions {
                durable: true,
                ..Default::default()
            },
            FieldTable::default(),
        )
        .await?;
    let mut args = FieldTable::default();
    args.insert("x-message-ttl".into(), AMQPValue::LongUInt(MESSAGE_TTL_MS));
    channel
        .queue_declare(
            QUEUE,
            QueueDeclareOptions {
                durable: true,
                ..Default::default()
            },
            args,
        )
        .await?;
    channel
        .queue_bind(
            QUEUE,
            EXCHANGE,
            // Matches every routing key beginning with `task.`.
            "task.#",
            QueueBindOptions::default(),
            FieldTable::default(),
        )
        .await?;
    channel
        .queue_bind(
            QUEUE,
            EXCHANGE,
            // Notification job lifecycle events, pushed to the same project rooms.
            routing_key::NOTIFICATION_PATTERN,
            QueueBindOptions::default(),
            FieldTable::default(),
        )
        .await?;
    channel
        .basic_qos(PREFETCH, BasicQosOptions::default())
        .await?;

    let consumer = channel
        .basic_consume(
            QUEUE,
            "realtime-service",
            BasicConsumeOptions::default(),
            FieldTable::default(),
        )
        .await?;
    tracing::info!(queue = QUEUE, "consuming task events");
    Ok(consumer)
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
/// Undecodable messages are acked and dropped. Redis failures are retried with linear backoff
/// (500ms * attempt) up to `RETRY_MAX` times, then nacked with `requeue: false`.
///
/// # Errors
///
/// Fails on any broker error (ack, nack, cancel) or a consumer stream error.
pub async fn process(
    channel: &Channel,
    mut consumer: Consumer,
    state: AppState,
    mut stop: watch::Receiver<bool>,
) -> anyhow::Result<()> {
    // Ends when the consumer stream closes (channel or connection lost) or stop is signalled.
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
            match service::handle(&state, &routing_key, &delivery.data).await {
                Ok(()) => {
                    delivery.ack(BasicAckOptions::default()).await?;
                    break;
                }
                // Retrying cannot fix a bad payload, so drop it.
                Err(e) if e.is_permanent() => {
                    tracing::error!(error = %e, routing_key = %routing_key, "undecodable event; dropping");
                    delivery.ack(BasicAckOptions::default()).await?;
                    break;
                }
                Err(e) if attempt <= RETRY_MAX => {
                    tracing::warn!(error = %e, routing_key = %routing_key, attempt, "publish failed; retrying");
                    tokio::time::sleep(Duration::from_millis(500 * u64::from(attempt))).await;
                }
                Err(e) => {
                    tracing::error!(error = %e, routing_key = %routing_key, "publish failed after retries; dropping");
                    delivery
                        .nack(BasicNackOptions {
                            requeue: false,
                            ..Default::default()
                        })
                        .await?;
                    break;
                }
            }
        }
    }
}
