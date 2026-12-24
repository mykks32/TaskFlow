//! user-service binary: loads config, starts tracing and runs the gRPC server.

/// Process entrypoint; the real wiring lives in [`user_service::run`].
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    config::load();
    observability::init();

    user_service::run().await
}
