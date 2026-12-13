//! api-gateway — public HTTP entrypoint; proxies REST calls to gRPC services.

mod error;
mod request_id;
mod routes;
mod state;

use anyhow::Context;
use axum::middleware;
use axum::routing::get;
use tonic::transport::Channel;

use contracts::user::v1::user_service_client::UserServiceClient;
use state::AppState;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    config::load();
    observability::init();

    let port = config::env_or("API_GATEWAY_PORT", "8080");
    let user_addr = config::env_or("USER_SERVICE_ADDR", "http://localhost:50051");

    // Lazy channel: the gateway starts even if user-service isn't up yet.
    let channel = Channel::from_shared(user_addr.clone())
        .context("invalid USER_SERVICE_ADDR")?
        .connect_lazy();
    let state = AppState {
        users: UserServiceClient::new(channel),
    };

    let addr = format!("0.0.0.0:{port}");
    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .with_context(|| format!("binding {addr}"))?;
    tracing::info!("api-gateway listening on {addr} -> user-service at {user_addr}");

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
