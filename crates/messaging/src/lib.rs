//! messaging — RabbitMQ (AMQP) connection helpers shared across services.

use anyhow::Context;
use lapin::{Connection, ConnectionProperties};

/// Open an AMQP connection to RabbitMQ at `amqp_url`.
pub async fn connect(amqp_url: &str) -> anyhow::Result<Connection> {
    let conn = Connection::connect(amqp_url, ConnectionProperties::default())
        .await
        .context("failed to connect to RabbitMQ")?;
    tracing::info!("connected to RabbitMQ");
    Ok(conn)
}
