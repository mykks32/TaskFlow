//! api-gateway — public HTTP entrypoint; proxies to gRPC services.

use axum::{Router, routing::get};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    config::load();
    observability::init();

    let port = config::env_or("API_GATEWAY_PORT", "8080");
    let addr = format!("0.0.0.0:{port}");

    let app = Router::new().route("/health", get(|| async { "ok" }));

    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!("api-gateway listening on {addr}");
    axum::serve(listener, app).await?;

    Ok(())
}
