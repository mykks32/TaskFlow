//! api-gateway — public HTTP entrypoint; proxies REST calls to gRPC services.

mod error;
mod request_id;
mod routes;
mod state;

use anyhow::Context;
use axum::middleware;
use axum::routing::get;
use tonic::transport::Channel;

use contracts::task::v1::task_service_client::TaskServiceClient;
use contracts::user::v1::user_service_client::UserServiceClient;
use state::AppState;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    config::load();
    observability::init();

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

    let addr = format!("0.0.0.0:{port}");
    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .with_context(|| format!("binding {addr}"))?;
    tracing::info!("api-gateway listening on {addr} (user={user_addr}, task={task_addr})");

    let metrics = observability::metrics::init();
    let app = routes::router(state)
        .route(
            "/metrics",
            get(move || {
                let m = metrics.clone();
                async move { m.render() }
            }),
        )
        .layer(middleware::from_fn(request_id::middleware));

    axum::serve(listener, app)
        .await
        .context("http server error")?;

    Ok(())
}
