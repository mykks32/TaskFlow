//! realtime-service — WebSocket. Rooms, Presence, Broadcasting.

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    config::load();
    observability::init();

    tracing::info!("realtime-service starting");

    Ok(())
}
