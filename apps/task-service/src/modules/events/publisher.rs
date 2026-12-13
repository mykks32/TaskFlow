//! RabbitMQ event publisher.

use lapin::options::BasicPublishOptions;
use lapin::{BasicProperties, Channel};
use serde::Serialize;

use crate::common::error::{AppError, Result};

#[derive(Clone)]
pub struct EventPublisher {
    channel: Channel,
    exchange: String,
}

impl EventPublisher {
    pub fn new(channel: Channel, exchange: String) -> Self {
        Self { channel, exchange }
    }

    /// Publish a JSON-serialized event to the exchange under `routing_key`.
    pub async fn publish<T: Serialize>(&self, routing_key: &str, event: &T) -> Result<()> {
        let payload = serde_json::to_vec(event)
            .map_err(|e| AppError::Internal(format!("serialize event: {e}")))?;
        self.channel
            .basic_publish(
                &self.exchange,
                routing_key,
                BasicPublishOptions::default(),
                &payload,
                BasicProperties::default(),
            )
            .await
            .map_err(|e| AppError::Internal(format!("publish {routing_key}: {e}")))?;
        Ok(())
    }
}
