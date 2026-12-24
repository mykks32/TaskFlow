//! task-service library: feature modules shared by the binary and the integration tests.

/// Cross-cutting code shared by every module (error type and gRPC status mapping).
pub mod common;
/// Feature modules: events, gRPC transport, projects and tasks.
pub mod modules;

use anyhow::Context;
use sqlx::postgres::PgPoolOptions;
use tonic::transport::Server;

use crate::modules::events::{EventPublisher, ExchangeOptions};
use crate::modules::grpc::TaskController;
use crate::modules::projects::{ProjectsRepository, ProjectsService};
use crate::modules::tasks::{TasksRepository, TasksService};
use contracts::task::v1::task_service_server::TaskServiceServer;

/// Durable topic exchange all domain events are published to; consumers bind their own queues to it.
const EXCHANGE: &str = "taskflow.events";

/// Boots the task service: connects Postgres and RabbitMQ, runs migrations, then serves gRPC.
///
/// Reads `TASK_DATABASE_URL`, `RABBITMQ_URL` and `TASK_SERVICE_GRPC_PORT` (default `50052`).
///
/// # Errors
///
/// Returns an error if a required env var is missing, a dependency is unreachable,
/// migrations fail, or the gRPC server stops with an error.
pub async fn run() -> anyhow::Result<()> {
    // Fails fast when required env vars are missing; the port has a default.
    let database_url = config::env("TASK_DATABASE_URL")?;
    let amqp_url = config::env("RABBITMQ_URL")?;
    let port = config::env_or("TASK_SERVICE_GRPC_PORT", "50052");

    // Small pool: this service is one of several sharing the Postgres instance.
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&database_url)
        .await
        .context("connecting to Postgres")?;
    // Migrations are embedded at compile time and applied on every start (forward-only).
    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .context("running migrations")?;

    // RabbitMQ: connect eagerly and declare the durable topic exchange; the publisher reconnects on drops.
    let events = EventPublisher::connect(
        &amqp_url,
        EXCHANGE,
        ExchangeOptions {
            durable: true,
            auto_delete: false,
        },
        "task-service",
    )
    .await
    .context("connecting publisher to RabbitMQ")?;

    // Composition root: wire repositories into services, then into the gRPC controller.
    let projects_repo = ProjectsRepository::new(pool.clone());
    let projects = ProjectsService::new(projects_repo.clone());
    let tasks = TasksService::new(TasksRepository::new(pool), projects_repo, events);
    let controller = TaskController::new(projects, tasks);

    // Listen on all interfaces so the container port can be published.
    let addr = format!("0.0.0.0:{port}")
        .parse()
        .context("parsing listen address")?;
    tracing::info!("task-service (gRPC) listening on {addr}");

    Server::builder()
        .add_service(TaskServiceServer::new(controller))
        .serve(addr)
        .await
        .context("gRPC server error")?;

    Ok(())
}
