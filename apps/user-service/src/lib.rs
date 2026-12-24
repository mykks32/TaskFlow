//! Library crate exposing the feature modules to the binary and integration tests.

/// Cross-cutting code such as errors.
pub mod common;
/// Feature modules (auth, users).
pub mod modules;

use anyhow::Context;
use sqlx::postgres::PgPoolOptions;
use tonic::transport::Server;

use crate::modules::auth::AuthService;
use crate::modules::users::{UsersController, UsersRepository, UsersService};
use contracts::user::v1::user_service_server::UserServiceServer;

/// Connects to Postgres, runs migrations and serves the gRPC API until the server stops.
///
/// Reads `USER_DATABASE_URL` and `JWT_SECRET` (required), `JWT_EXPIRY_SECS`
/// (default `3600`) and `USER_SERVICE_GRPC_PORT` (default `50051`).
///
/// # Errors
///
/// Returns an error if a required env var is missing, the database is
/// unreachable, migrations fail, the listen address is invalid, or the gRPC
/// server fails.
pub async fn run() -> anyhow::Result<()> {
    let database_url = config::env("USER_DATABASE_URL")?;
    let jwt_secret = config::env("JWT_SECRET")?;
    // An unparseable value silently falls back to one hour.
    let jwt_expiry_secs: i64 = config::env_or("JWT_EXPIRY_SECS", "3600")
        .parse()
        .unwrap_or(3600);
    let port = config::env_or("USER_SERVICE_GRPC_PORT", "50051");

    // Small pool; this service is lightly loaded.
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&database_url)
        .await
        .context("connecting to Postgres")?;

    // Migrations are embedded at compile time and run on every start.
    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .context("running migrations")?;

    // Composition root: wire the feature modules.
    let auth = AuthService::new(jwt_secret, jwt_expiry_secs);
    let users = UsersService::new(UsersRepository::new(pool), auth);
    let controller = UsersController::new(users);

    // Bind on all interfaces so the container port is reachable.
    let addr = format!("0.0.0.0:{port}")
        .parse()
        .context("parsing listen address")?;
    tracing::info!("user-service (gRPC) listening on {addr}");

    Server::builder()
        .add_service(UserServiceServer::new(controller))
        .serve(addr)
        .await
        .context("gRPC server error")?;

    Ok(())
}
