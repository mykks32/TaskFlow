//! RabbitMQ (AMQP) connection helper shared by services.

use anyhow::Context;
use lapin::{Connection, ConnectionProperties};

/// Opens an AMQP connection to RabbitMQ at `amqp_url` (e.g. `amqp://user:pass@host:5672/%2f`).
///
/// Create channels from the returned connection. It does not reconnect on
/// its own.
///
/// # Errors
/// Returns an error if the broker is unreachable or rejects the connection.
pub async fn connect(amqp_url: &str) -> anyhow::Result<Connection> {
    let conn = Connection::connect(amqp_url, ConnectionProperties::default())
        .await
        .context("failed to connect to RabbitMQ")?;
    tracing::info!("connected to RabbitMQ");
    Ok(conn)
}
