//! realtime-service library — authenticated project WebSocket rooms backed by Redis pub/sub,
//! fed by task events from RabbitMQ.

/// Feature modules (auth, broadcast, presence, rooms, task events).
pub mod modules;
/// Shared application state.
pub mod state;

use std::collections::HashMap;
use std::sync::Arc;

use std::time::Duration;

use anyhow::Context;
use axum::Router;
use axum::response::IntoResponse;
use axum::routing::get;
use contracts::task::v1::task_service_client::TaskServiceClient;
use contracts::user::v1::user_service_client::UserServiceClient;
use redis::aio::ConnectionManager;
use tokio::sync::Mutex;
use tonic::transport::Channel;

use crate::modules::broadcast::repository as redis_bridge;
use crate::modules::rooms::controller as ws;
use crate::modules::task_events::consumer;
use crate::state::AppState;

/// Builds the HTTP router serving `/health` and `/ws` over the given state.
pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/ws", get(ws::handler))
        .with_state(state)
}

/// Starts the Redis subscriber and RabbitMQ consumer tasks and serves `/health` and `/ws` over HTTP.
///
/// Reads `REALTIME_SERVICE_PORT` (default `8082`), `REDIS_URL`, `RABBITMQ_URL` (required),
/// `USER_SERVICE_ADDR` and `TASK_SERVICE_ADDR` (defaults `http://localhost:50051` / `:50052`)
/// and `PRESENCE_TTL_SECS` (default `30`; unparsable values also fall back to `30`).
///
/// # Errors
///
/// Fails on a missing `RABBITMQ_URL`, an invalid `REDIS_URL` or service address, Redis
/// connection failure, bind failure or server error.
pub async fn run() -> anyhow::Result<()> {
    let port = config::env_or("REALTIME_SERVICE_PORT", "8082");
    let redis_url = config::env_or("REDIS_URL", "redis://localhost:6379");
    // Invalid or unparsable values fall back to a 30 second TTL.
    let ttl: u64 = config::env_or("PRESENCE_TTL_SECS", "30")
        .parse()
        .unwrap_or(30);

    let amqp_url = config::env("RABBITMQ_URL")?;
    let user_addr = config::env_or("USER_SERVICE_ADDR", "http://localhost:50051");
    let task_addr = config::env_or("TASK_SERVICE_ADDR", "http://localhost:50052");

    // Lazy channels: the service starts even if the backends aren't up yet.
    let users = UserServiceClient::new(
        Channel::from_shared(user_addr)
            .context("invalid USER_SERVICE_ADDR")?
            .connect_lazy(),
    );
    let tasks = TaskServiceClient::new(
        Channel::from_shared(task_addr)
            .context("invalid TASK_SERVICE_ADDR")?
            .connect_lazy(),
    );

    let client = redis::Client::open(redis_url.clone()).context("invalid REDIS_URL")?;
    let publisher = ConnectionManager::new(client)
        .await
        .context("connecting to Redis")?;
    let rooms = Arc::new(Mutex::new(HashMap::new()));

    // Background: fan Redis `room:*` messages into local broadcast channels.
    tokio::spawn(run_subscriber(redis_url.clone(), rooms.clone()));

    let state = AppState {
        publisher,
        rooms,
        presence_ttl_secs: ttl,
        users,
        tasks,
    };

    // Background: consume task events, reconnecting to RabbitMQ with backoff.
    tokio::spawn(run_consumer(amqp_url, state.clone()));

    let app = router(state);

    let addr = format!("0.0.0.0:{port}");
    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .with_context(|| format!("binding {addr}"))?;
    tracing::info!("realtime-service listening on {addr} (ws: /ws?project_id=<uuid>)");

    axum::serve(listener, app).await.context("server error")?;
    Ok(())
}

/// Runs the task-event consumer forever, reconnecting with exponential backoff (1s up to 30s).
async fn run_consumer(amqp_url: String, state: AppState) {
    let mut backoff = Duration::from_secs(1);
    loop {
        let result = async {
            let conn = messaging::connect(&amqp_url).await?;
            let channel = conn.create_channel().await.context("creating channel")?;
            let deliveries = consumer::setup(&channel).await?;
            // Consuming: later failures start the backoff over.
            backoff = Duration::from_secs(1);
            let (_stop_tx, stop_rx) = tokio::sync::watch::channel(false);
            consumer::process(&channel, deliveries, state.clone(), stop_rx).await
        }
        .await;
        match result {
            Ok(()) => tracing::warn!("task event consumer stopped; reconnecting"),
            Err(e) => tracing::error!(error = %e, "task event consumer failed; reconnecting"),
        }
        tokio::time::sleep(backoff).await;
        backoff = (backoff * 2).min(Duration::from_secs(30));
    }
}

/// Runs the Redis subscriber forever, reconnecting with exponential backoff (1s up to 30s).
async fn run_subscriber(redis_url: String, rooms: crate::state::Rooms) {
    let mut backoff = Duration::from_secs(1);
    loop {
        match redis_bridge::run_subscriber(redis_url.clone(), rooms.clone()).await {
            Ok(()) => {
                tracing::warn!("redis subscriber stopped; reconnecting");
                // It had connected and subscribed, so the next attempt starts from the shortest wait.
                backoff = Duration::from_secs(1);
            }
            Err(e) => tracing::error!(error = %e, "redis subscriber failed; reconnecting"),
        }
        tokio::time::sleep(backoff).await;
        backoff = (backoff * 2).min(Duration::from_secs(30));
    }
}

/// Liveness probe; always returns `ok`.
async fn health() -> impl IntoResponse {
    "ok"
}
