//! realtime-service — WebSocket. Rooms, Presence, Broadcasting.

use axum::{Router, routing::get};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    config::load();
    observability::init();

    let port = config::env_or("REALTIME_SERVICE_PORT", "8081");
    let addr = format!("0.0.0.0:{port}");

    let app = Router::new().route("/health", get(|| async { "ok" }));

    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!("realtime-service listening on {addr}");
    axum::serve(listener, app).await?;

    Ok(())
}
