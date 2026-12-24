//! task-service — gRPC server for Projects, Tasks, Assignments (+ RabbitMQ events).

/// Process entrypoint; the real wiring lives in [`task_service::run`].
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    config::load();
    observability::init();

    task_service::run().await
}
