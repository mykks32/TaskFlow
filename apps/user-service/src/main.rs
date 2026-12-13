//! user-service — Axum + gRPC. Users, Auth, JWT.

use axum::{Router, routing::get};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    config::load();
    observability::init();

    let port = config::env_or("USER_SERVICE_GRPC_PORT", "50051");
    let addr = format!("0.0.0.0:{port}");

    let app = Router::new().route("/health", get(|| async { "ok" }));

    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!("user-service listening on {addr}");
    axum::serve(listener, app).await?;

    Ok(())
}
