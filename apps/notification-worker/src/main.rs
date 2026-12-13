//! notification-worker — consumes Task* events from RabbitMQ and notifies.

use anyhow::Context;
use lapin::{Connection, ConnectionProperties};

use notification_worker::modules::consumer;
use notification_worker::modules::notifications::NotificationService;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    config::load();
    observability::init();

    let amqp_url = config::env("RABBITMQ_URL")?;
    let retry_max: u32 = config::env_or("NOTIFICATION_RETRY_MAX", "5")
        .parse()
        .unwrap_or(5);

    let conn = Connection::connect(&amqp_url, ConnectionProperties::default())
        .await
        .context("connecting to RabbitMQ")?;
    let channel = conn.create_channel().await.context("creating channel")?;

    tracing::info!("notification-worker started (retry_max={retry_max})");
    consumer::run(channel, NotificationService::new(), retry_max).await?;

    Ok(())
}
