//! realtime-service — WebSocket rooms, presence and broadcasting via Redis pub/sub.

use std::collections::HashMap;
use std::sync::Arc;

use anyhow::Context;
use axum::routing::get;
use axum::{Router, response::IntoResponse};
use redis::aio::ConnectionManager;
use tokio::sync::Mutex;

use realtime_service::modules::{redis_bridge, ws};
use realtime_service::state::AppState;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    config::load();
    observability::init();

    let port = config::env_or("REALTIME_SERVICE_PORT", "8082");
    let redis_url = config::env_or("REDIS_URL", "redis://localhost:6379");
    let ttl: u64 = config::env_or("PRESENCE_TTL_SECS", "30")
        .parse()
        .unwrap_or(30);

    let client = redis::Client::open(redis_url.clone()).context("invalid REDIS_URL")?;
    let publisher = ConnectionManager::new(client)
        .await
        .context("connecting to Redis")?;
    let rooms = Arc::new(Mutex::new(HashMap::new()));

    // Background: fan Redis `room:*` messages into local broadcast channels.
    tokio::spawn({
        let rooms = rooms.clone();
        let url = redis_url.clone();
        async move {
            if let Err(e) = redis_bridge::run_subscriber(url, rooms).await {
                tracing::error!(error = %e, "redis subscriber stopped");
            }
        }
    });

    let state = AppState {
        publisher,
        rooms,
        presence_ttl_secs: ttl,
    };
    let app = Router::new()
        .route("/health", get(health))
        .route("/ws", get(ws::handler))
        .with_state(state);

    let addr = format!("0.0.0.0:{port}");
    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .with_context(|| format!("binding {addr}"))?;
    tracing::info!("realtime-service listening on {addr} (ws: /ws?room=<name>)");

    axum::serve(listener, app).await.context("server error")?;
    Ok(())
}

async fn health() -> impl IntoResponse {
    "ok"
}
