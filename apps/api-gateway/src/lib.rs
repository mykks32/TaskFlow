//! api-gateway library: wires gRPC clients, routes and middleware; shared by the binary and integration tests.

/// Cross-cutting pieces (error mapping, shared DTOs, request-id middleware).
pub mod common;
/// Feature modules, one per backend resource, plus the top-level router.
pub mod modules;
/// Shared application state injected into every handler.
pub mod state;

use anyhow::Context;
use axum::middleware;
use axum::routing::get;
use tonic::transport::Channel;

use crate::state::AppState;
use contracts::task::v1::task_service_client::TaskServiceClient;
use contracts::user::v1::user_service_client::UserServiceClient;

/// Builds the gRPC clients and HTTP router, then serves until the server stops.
///
/// Reads `API_GATEWAY_PORT` (default `8080`), `USER_SERVICE_ADDR` and
/// `TASK_SERVICE_ADDR`. Also exposes Prometheus metrics at `/metrics`.
///
/// # Errors
///
/// Returns an error if a backend address is not a valid URI, the listen port
/// cannot be bound, or the HTTP server fails.
pub async fn run() -> anyhow::Result<()> {
    let port = config::env_or("API_GATEWAY_PORT", "8080");
    let user_addr = config::env_or("USER_SERVICE_ADDR", "http://localhost:50051");
    let task_addr = config::env_or("TASK_SERVICE_ADDR", "http://localhost:50052");

    // Lazy channels: the gateway starts even if the backends aren't up yet.
    let user_channel = Channel::from_shared(user_addr.clone())
        .context("invalid USER_SERVICE_ADDR")?
        .connect_lazy();
    let task_channel = Channel::from_shared(task_addr.clone())
        .context("invalid TASK_SERVICE_ADDR")?
        .connect_lazy();
    let state = AppState {
        users: UserServiceClient::new(user_channel),
        tasks: TaskServiceClient::new(task_channel),
    };

    // Bind on all interfaces so the container port mapping works.
    let addr = format!("0.0.0.0:{port}");
    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .with_context(|| format!("binding {addr}"))?;
    tracing::info!("api-gateway listening on {addr} (user={user_addr}, task={task_addr})");

    let metrics = observability::metrics::init();
    let app = crate::modules::router(state)
        .route(
            "/metrics",
            get(move || {
                let m = metrics.clone();
                async move { m.render() }
            }),
        )
        // Added after the routes so it wraps all of them, including /metrics.
        .layer(middleware::from_fn(crate::common::request_id::middleware));

    axum::serve(listener, app)
        .await
        .context("http server error")?;

    Ok(())
}
