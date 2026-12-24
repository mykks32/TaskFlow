//! RabbitMQ consumer — binds a durable queue to the task-events exchange and
//! dispatches each message to the NotificationService, with bounded retries.

use std::time::Duration;

use futures_util::StreamExt;
use lapin::options::{
    BasicAckOptions, BasicConsumeOptions, BasicNackOptions, ExchangeDeclareOptions,
    QueueBindOptions, QueueDeclareOptions,
};
use lapin::types::FieldTable;
use lapin::{Channel, ExchangeKind};

use crate::modules::notifications::NotificationService;

const EXCHANGE: &str = "taskflow.events";
const QUEUE: &str = "notifications.task-events";

pub async fn run(
    channel: Channel,
    service: NotificationService,
    retry_max: u32,
) -> anyhow::Result<()> {
    channel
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
    channel
        .queue_declare(
            QUEUE,
            QueueDeclareOptions {
                durable: true,
                ..Default::default()
            },
            FieldTable::default(),
        )
        .await?;
    channel
        .queue_bind(
            QUEUE,
            EXCHANGE,
            "task.#",
            QueueBindOptions::default(),
            FieldTable::default(),
        )
        .await?;

    let mut consumer = channel
        .basic_consume(
            QUEUE,
            "notification-worker",
            BasicConsumeOptions::default(),
            FieldTable::default(),
        )
        .await?;
    tracing::info!(queue = QUEUE, "consuming task events");

    while let Some(delivery) = consumer.next().await {
        let delivery = delivery?;
        let routing_key = delivery.routing_key.as_str().to_owned();

        let mut attempt = 0u32;
        loop {
            attempt += 1;
            match service.handle(&routing_key, &delivery.data).await {
                Ok(()) => {
                    delivery.ack(BasicAckOptions::default()).await?;
                    break;
                }
                Err(e) if attempt <= retry_max => {
                    tracing::warn!(error = %e, routing_key = %routing_key, attempt, "handler failed; retrying");
                    tokio::time::sleep(Duration::from_millis(500 * attempt as u64)).await;
                }
                Err(e) => {
                    tracing::error!(error = %e, routing_key = %routing_key, "handler failed after retries; dropping");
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

    Ok(())
}
