//! api-gateway — public HTTP entrypoint; proxies to gRPC services.

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    config::load();
    observability::init();

    tracing::info!("api-gateway starting");

    Ok(())
}
