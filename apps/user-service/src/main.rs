//! user-service — gRPC server for Users, Auth, JWT.

use anyhow::Context;
use sqlx::postgres::PgPoolOptions;
use tonic::transport::Server;

use contracts::user::v1::user_service_server::UserServiceServer;
use user_service::modules::auth::AuthService;
use user_service::modules::users::{UsersController, UsersRepository, UsersService};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    config::load();
    observability::init();

    let database_url = config::env("USER_DATABASE_URL")?;
    let jwt_secret = config::env("JWT_SECRET")?;
    let jwt_expiry_secs: i64 = config::env_or("JWT_EXPIRY_SECS", "3600")
        .parse()
        .unwrap_or(3600);
    let port = config::env_or("USER_SERVICE_GRPC_PORT", "50051");

    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&database_url)
        .await
        .context("connecting to Postgres")?;

    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .context("running migrations")?;

    // Composition root: wire the feature modules.
    let auth = AuthService::new(jwt_secret, jwt_expiry_secs);
    let users = UsersService::new(UsersRepository::new(pool), auth);
    let controller = UsersController::new(users);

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
