//! api-gateway binary: loads config, starts tracing and runs the HTTP server.

/// Process entrypoint; the real wiring lives in [`api_gateway::run`].
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    config::load();
    observability::init();

    api_gateway::run().await
}
