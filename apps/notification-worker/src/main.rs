//! notification-worker binary: loads config, starts tracing and runs the event consumer.

/// Process entrypoint; the real wiring lives in [`notification_worker::run`].
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    config::load();
    observability::init();

    notification_worker::run().await
}
