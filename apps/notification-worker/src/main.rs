//! notification-worker — Async worker. Events, Notifications, Retries.

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    config::load();
    observability::init();

    tracing::info!("notification-worker starting");

    Ok(())
}
