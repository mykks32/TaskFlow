//! user-service — Axum + gRPC. Users, Auth, JWT.

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    config::load();
    observability::init();

    tracing::info!("user-service starting");

    Ok(())
}
