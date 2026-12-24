//! RabbitMQ publisher that sends JSON-serialized domain events to a topic exchange.

use std::sync::Arc;
use std::time::{Duration, Instant};

use lapin::options::{BasicPublishOptions, ExchangeDeclareOptions};
use lapin::types::FieldTable;
use lapin::{BasicProperties, Channel, Connection, ConnectionProperties, ExchangeKind};
use serde::Serialize;
use tokio::sync::Mutex;

use crate::common::error::{AppError, Result};

/// Longest a reconnect (TCP connect, handshake, channel, exchange declare) may take.
const RECONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// After a failed reconnect, publishes fail immediately for this long instead of retrying.
const RECONNECT_BACKOFF: Duration = Duration::from_secs(5);

/// AMQP `delivery_mode` for persistent messages, which survive a broker restart in durable queues.
const PERSISTENT_DELIVERY_MODE: u8 = 2;

/// Declare options for the topic exchange the publisher owns.
#[derive(Clone, Copy, Debug)]
pub struct ExchangeOptions {
    /// Whether the exchange survives a broker restart.
    pub durable: bool,
    /// Whether the broker deletes the exchange once its last binding is gone.
    pub auto_delete: bool,
}

/// Everything needed to open a fresh connection and channel after the broker drops the old one.
#[derive(Clone)]
struct ConnectSettings {
    /// AMQP URL of the broker.
    amqp_url: String,
    /// Options used when (re)declaring the exchange.
    options: ExchangeOptions,
    /// Connection name shown in the broker's management UI.
    connection_name: String,
}

/// Connection state shared by all clones of a publisher.
struct State {
    /// Cached AMQP channel; `None` until (re)connected.
    channel: Option<Channel>,
    /// When the last reconnect attempt failed; cleared on success.
    last_failed_reconnect: Option<Instant>,
}

/// Publishes events to a fixed exchange, reconnecting lazily when the broker drops the channel.
#[derive(Clone)]
pub struct EventPublisher {
    /// Name of the exchange events are published to.
    exchange: String,
    /// Reconnect settings; `None` for a publisher built from an existing channel.
    settings: Option<ConnectSettings>,
    /// Cached channel and reconnect bookkeeping.
    state: Arc<Mutex<State>>,
}

/// Returns true while a failed reconnect is recent enough that a new attempt should be skipped.
///
/// `since_failure` is the time since the last failed reconnect, or `None` if there was none.
fn in_backoff(since_failure: Option<Duration>) -> bool {
    since_failure.is_some_and(|elapsed| elapsed < RECONNECT_BACKOFF)
}

/// Returns true when the cached channel is missing or no longer connected.
///
/// `connected` is the cached channel's state, or `None` when there is no channel.
fn needs_reconnect(connected: Option<bool>) -> bool {
    connected != Some(true)
}

impl EventPublisher {
    /// Creates a publisher for `exchange` on an existing channel; the exchange must already be declared.
    ///
    /// Cannot reconnect: once the channel dies, publishes fail. Prefer [`EventPublisher::connect`].
    pub fn new(channel: Channel, exchange: String) -> Self {
        Self {
            exchange,
            settings: None,
            state: Arc::new(Mutex::new(State {
                channel: Some(channel),
                last_failed_reconnect: None,
            })),
        }
    }

    /// Connects to RabbitMQ, declares the topic `exchange` and returns a self-healing publisher.
    ///
    /// Connects eagerly so startup fails fast; later drops are repaired on the next publish.
    ///
    /// # Errors
    /// Returns `Internal` if the connection, channel or exchange declaration fails.
    pub async fn connect(
        amqp_url: &str,
        exchange: &str,
        options: ExchangeOptions,
        connection_name: &str,
    ) -> Result<Self> {
        let settings = ConnectSettings {
            amqp_url: amqp_url.to_string(),
            options,
            connection_name: connection_name.to_string(),
        };
        let channel = open_channel(&settings, exchange).await?;
        Ok(Self {
            exchange: exchange.to_string(),
            settings: Some(settings),
            state: Arc::new(Mutex::new(State {
                channel: Some(channel),
                last_failed_reconnect: None,
            })),
        })
    }

    /// Publishes a JSON-serialized event to the exchange under `routing_key`.
    ///
    /// Events are sent as persistent (`delivery_mode` 2) `application/json` messages.
    ///
    /// Does not wait for a broker confirm: the publish future resolves once the frame is sent.
    /// Reconnects first if the channel is gone, and reconnects and retries once if the publish fails.
    /// Without publisher confirms a retry can duplicate an event, and a half-open TCP connection is
    /// only noticed at the heartbeat, so events sent in that window can be lost.
    ///
    /// A reconnect is bounded by a timeout, and after a failed one publishes fail immediately for a
    /// short backoff so callers are not blocked behind a dead broker.
    ///
    /// # Errors
    /// Returns `Internal` if serialization, reconnecting or the publish call fails.
    pub async fn publish<T: Serialize>(&self, routing_key: &str, event: &T) -> Result<()> {
        let payload = serde_json::to_vec(event)
            .map_err(|e| AppError::Internal(format!("serialize event: {e}")))?;

        let channel = self.current_channel().await?;
        let first_err = match self.send(&channel, routing_key, &payload).await {
            Ok(()) => return Ok(()),
            Err(e) => e,
        };
        if self.settings.is_none() {
            return Err(first_err);
        }

        tracing::warn!(error = %first_err, "publish failed; reconnecting and retrying once");
        let channel = {
            let mut state = self.state.lock().await;
            // Keep a channel another publish already replaced; drop only a dead one.
            if state
                .channel
                .as_ref()
                .is_some_and(|c| !c.status().connected())
            {
                state.channel = None;
            }
            self.ensure_channel(&mut state).await?
        };
        self.send(&channel, routing_key, &payload).await
    }

    /// Returns the cached channel, reconnecting first if it is missing or dead.
    async fn current_channel(&self) -> Result<Channel> {
        let mut state = self.state.lock().await;
        self.ensure_channel(&mut state).await
    }

    /// Returns a usable channel from `state`, reconnecting (bounded, with backoff) if needed.
    async fn ensure_channel(&self, state: &mut State) -> Result<Channel> {
        let connected = state.channel.as_ref().map(|c| c.status().connected());
        if !needs_reconnect(connected)
            && let Some(channel) = &state.channel
        {
            return Ok(channel.clone());
        }
        let Some(settings) = &self.settings else {
            return state
                .channel
                .clone()
                .ok_or_else(|| AppError::Internal("publisher has no channel".into()));
        };
        if in_backoff(state.last_failed_reconnect.map(|t| t.elapsed())) {
            return Err(AppError::Internal(
                "RabbitMQ unavailable; reconnect backing off".into(),
            ));
        }

        let opened =
            tokio::time::timeout(RECONNECT_TIMEOUT, open_channel(settings, &self.exchange))
                .await
                .unwrap_or_else(|_| {
                    Err(AppError::Internal("reconnect to RabbitMQ timed out".into()))
                });
        match opened {
            Ok(channel) => {
                state.channel = Some(channel.clone());
                state.last_failed_reconnect = None;
                Ok(channel)
            }
            Err(e) => {
                state.last_failed_reconnect = Some(Instant::now());
                Err(e)
            }
        }
    }

    /// Sends one already-serialized event on `channel`.
    async fn send(&self, channel: &Channel, routing_key: &str, payload: &[u8]) -> Result<()> {
        channel
            .basic_publish(
                &self.exchange,
                routing_key,
                BasicPublishOptions::default(),
                payload,
                BasicProperties::default()
                    .with_delivery_mode(PERSISTENT_DELIVERY_MODE)
                    .with_content_type("application/json".into()),
            )
            .await
            .map_err(|e| AppError::Internal(format!("publish {routing_key}: {e}")))?;
        Ok(())
    }
}

/// Connects, opens a channel and declares the topic `exchange` on it.
async fn open_channel(settings: &ConnectSettings, exchange: &str) -> Result<Channel> {
    let conn = Connection::connect(
        &settings.amqp_url,
        ConnectionProperties::default()
            .with_connection_name(settings.connection_name.clone().into()),
    )
    .await
    .map_err(|e| AppError::Internal(format!("connecting to RabbitMQ: {e}")))?;
    let channel = conn
        .create_channel()
        .await
        .map_err(|e| AppError::Internal(format!("creating channel: {e}")))?;
    channel
        .exchange_declare(
            exchange,
            ExchangeKind::Topic,
            ExchangeDeclareOptions {
                durable: settings.options.durable,
                auto_delete: settings.options.auto_delete,
                ..Default::default()
            },
            FieldTable::default(),
        )
        .await
        .map_err(|e| AppError::Internal(format!("declaring exchange: {e}")))?;
    Ok(channel)
}

#[cfg(test)]
#[path = "publisher_tests.rs"]
mod tests;
