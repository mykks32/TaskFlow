//! task-service — Axum + gRPC. Projects, Tasks, Assignments.

use axum::{Router, routing::get};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    config::load();
    observability::init();

    let port = config::env_or("TASK_SERVICE_GRPC_PORT", "50052");
    let addr = format!("0.0.0.0:{port}");

    let app = Router::new().route("/health", get(|| async { "ok" }));

    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!("task-service listening on {addr}");
    axum::serve(listener, app).await?;

    Ok(())
}
