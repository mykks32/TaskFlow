//! RabbitMQ topology for jobs and confirmed publishing.

use std::time::Duration;

use contracts::NotificationJobEvent;
use lapin::options::{
    BasicPublishOptions, ConfirmSelectOptions, ExchangeDeclareOptions, ExchangeDeleteOptions,
    QueueDeclareOptions, QueueDeleteOptions,
};
use lapin::types::{AMQPValue, FieldTable};
use lapin::{BasicProperties, Channel, ExchangeKind};

use crate::common::error::{AppError, Result};
use crate::modules::jobs::entity::{NotificationJob, delay_tiers_ms};
use crate::modules::jobs::service::JobBroker;
use crate::state::{DEFAULT_EXCHANGE, WorkerConfig};

/// Milliseconds after which an unused test queue (non-empty prefix) is deleted by the broker.
const TEST_QUEUE_EXPIRES_MS: u32 = 120_000;

/// Fails unless `cfg` has a queue prefix, so production queues can never be deleted by mistake.
///
/// # Errors
///
/// Returns an error when `cfg.queue_prefix` is empty.
pub fn ensure_test_scoped(cfg: &WorkerConfig) -> anyhow::Result<()> {
    anyhow::ensure!(cfg.is_test_scoped(), "refusing to delete unprefixed queues");
    Ok(())
}

/// Deletes every queue the worker declares for `cfg` (and the exchange when it is not the default).
///
/// Meant for tests to call on shutdown; production never deletes its queues. Refuses (before any
/// broker call) when the queue prefix is empty.
///
/// # Errors
///
/// Fails on any broker error.
pub async fn delete_queues(channel: &Channel, cfg: &WorkerConfig) -> anyhow::Result<()> {
    ensure_test_scoped(cfg)?;
    let mut queues = vec![cfg.task_events_queue(), cfg.jobs_queue()];
    queues.extend(
        delay_tiers_ms(cfg.retry_base_ms)
            .into_iter()
            .map(|ms| cfg.delay_queue(ms)),
    );
    for q in queues {
        channel
            .queue_delete(&q, QueueDeleteOptions::default())
            .await?;
    }
    if cfg.exchange != DEFAULT_EXCHANGE {
        channel
            .exchange_delete(&cfg.exchange, ExchangeDeleteOptions::default())
            .await?;
    }
    Ok(())
}

/// Publisher on a channel in confirm mode; every publish waits for the broker's confirm.
#[derive(Clone)]
pub struct Broker {
    channel: Channel,
    cfg: WorkerConfig,
}

/// Adds `x-expires` to `args` when `cfg` is test scoped, so leftover test queues delete themselves.
///
/// Production configs (empty prefix) get `args` back unchanged.
pub fn scoped_args(cfg: &WorkerConfig, mut args: FieldTable) -> FieldTable {
    if cfg.is_test_scoped() {
        args.insert(
            "x-expires".into(),
            AMQPValue::LongUInt(TEST_QUEUE_EXPIRES_MS),
        );
    }
    args
}

/// Queue arguments that make `queue` a delay tier returning messages to `jobs_queue` after `ttl_ms`.
pub fn delay_queue_args(ttl_ms: u64, jobs_queue: &str) -> FieldTable {
    let mut args = FieldTable::default();
    args.insert(
        "x-message-ttl".into(),
        AMQPValue::LongUInt(u32::try_from(ttl_ms).unwrap_or(u32::MAX)),
    );
    args.insert(
        "x-dead-letter-exchange".into(),
        AMQPValue::LongString("".into()),
    );
    args.insert(
        "x-dead-letter-routing-key".into(),
        AMQPValue::LongString(jobs_queue.into()),
    );
    args
}

impl Broker {
    /// Switches `channel` to confirm mode and declares the exchange, work queue and delay tiers.
    ///
    /// Declarations are idempotent, so every instance can run them at startup.
    ///
    /// # Errors
    ///
    /// Fails on any broker error.
    pub async fn declare(channel: Channel, cfg: &WorkerConfig) -> anyhow::Result<Self> {
        channel
            .confirm_select(ConfirmSelectOptions::default())
            .await?;
        channel
            .exchange_declare(
                &cfg.exchange,
                ExchangeKind::Topic,
                ExchangeDeclareOptions {
                    durable: true,
                    ..Default::default()
                },
                FieldTable::default(),
            )
            .await?;
        let durable = QueueDeclareOptions {
            durable: true,
            ..Default::default()
        };
        let jobs_queue = cfg.jobs_queue();
        channel
            .queue_declare(
                &jobs_queue,
                durable,
                scoped_args(cfg, FieldTable::default()),
            )
            .await?;
        for ms in delay_tiers_ms(cfg.retry_base_ms) {
            channel
                .queue_declare(
                    &cfg.delay_queue(ms),
                    durable,
                    scoped_args(cfg, delay_queue_args(ms, &jobs_queue)),
                )
                .await?;
        }
        Ok(Self {
            channel,
            cfg: cfg.clone(),
        })
    }

    /// Publishes a persistent JSON message and waits for the broker's confirm.
    async fn publish(&self, exchange: &str, routing_key: &str, body: &[u8]) -> Result<()> {
        let props = BasicProperties::default()
            .with_delivery_mode(2)
            .with_content_type("application/json".into());
        let confirm = self
            .channel
            .basic_publish(
                exchange,
                routing_key,
                BasicPublishOptions::default(),
                body,
                props,
            )
            .await?
            .await?;
        if confirm.is_nack() {
            return Err(AppError::Broker("publish not confirmed".into()));
        }
        Ok(())
    }
}

impl JobBroker for Broker {
    async fn publish_job(&self, job: &NotificationJob) -> Result<()> {
        let body = serde_json::to_vec(job).map_err(|e| AppError::Broker(e.to_string()))?;
        self.publish("", &self.cfg.jobs_queue(), &body).await
    }

    async fn publish_delayed(&self, job: &NotificationJob, delay: Duration) -> Result<()> {
        let body = serde_json::to_vec(job).map_err(|e| AppError::Broker(e.to_string()))?;
        let ms = u64::try_from(delay.as_millis()).unwrap_or(u64::MAX);
        self.publish("", &self.cfg.delay_queue(ms), &body).await
    }

    async fn publish_status(&self, event: &NotificationJobEvent) -> Result<()> {
        let key = event
            .status
            .routing_key()
            .ok_or_else(|| AppError::Broker("status has no routing key".into()))?;
        let body = serde_json::to_vec(event).map_err(|e| AppError::Broker(e.to_string()))?;
        self.publish(&self.cfg.exchange.clone(), key, &body).await
    }
}

#[cfg(test)]
#[path = "topology_tests.rs"]
mod tests;
