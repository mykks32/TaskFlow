//! task-service — Axum + gRPC. Projects, Tasks, Assignments.

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    config::load();
    observability::init();

    tracing::info!("task-service starting");

    Ok(())
}
