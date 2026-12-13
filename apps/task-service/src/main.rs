//! task-service — gRPC server for Projects, Tasks, Assignments (+ RabbitMQ events).

use anyhow::Context;
use lapin::options::ExchangeDeclareOptions;
use lapin::types::FieldTable;
use lapin::{Connection, ConnectionProperties, ExchangeKind};
use sqlx::postgres::PgPoolOptions;
use tonic::transport::Server;

use contracts::task::v1::task_service_server::TaskServiceServer;
use task_service::modules::events::EventPublisher;
use task_service::modules::grpc::TaskController;
use task_service::modules::projects::{ProjectsRepository, ProjectsService};
use task_service::modules::tasks::{TasksRepository, TasksService};

const EXCHANGE: &str = "taskflow.events";

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    config::load();
    observability::init();

    let database_url = config::env("TASK_DATABASE_URL")?;
    let amqp_url = config::env("RABBITMQ_URL")?;
    let port = config::env_or("TASK_SERVICE_GRPC_PORT", "50052");

    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&database_url)
        .await
        .context("connecting to Postgres")?;
    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .context("running migrations")?;

    // RabbitMQ: open a channel and declare the durable topic exchange.
    let conn = Connection::connect(&amqp_url, ConnectionProperties::default())
        .await
        .context("connecting to RabbitMQ")?;
    let channel = conn.create_channel().await.context("creating channel")?;
    channel
        .exchange_declare(
            EXCHANGE,
            ExchangeKind::Topic,
            ExchangeDeclareOptions {
                durable: true,
                ..Default::default()
            },
            FieldTable::default(),
        )
        .await
        .context("declaring exchange")?;
    let events = EventPublisher::new(channel, EXCHANGE.to_string());

    // Composition root.
    let projects = ProjectsService::new(ProjectsRepository::new(pool.clone()));
    let tasks = TasksService::new(TasksRepository::new(pool), events);
    let controller = TaskController::new(projects, tasks);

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
