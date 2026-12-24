//! realtime-service binary: loads config, starts tracing and runs the WebSocket server.

/// Process entrypoint; the real wiring lives in [`realtime_service::run`].
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    config::load();
    observability::init();

    realtime_service::run().await
}
