//! notification-worker — Async worker. Events, Notifications, Retries.

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    config::load();
    observability::init();

    tracing::info!("notification-worker started; waiting for events (Ctrl-C to stop)");

    // No RabbitMQ consumer yet — block until shutdown so the worker stays alive.
    tokio::signal::ctrl_c().await?;
    tracing::info!("notification-worker shutting down");

    Ok(())
}
