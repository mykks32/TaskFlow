//! WebSocket broadcast test: a message from one client reaches another in the
//! same room, relayed through Redis pub/sub.
//!
//! Requires Redis (`make up`). Ignored by default; run with:
//!   cargo test -p realtime-service -- --ignored

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::routing::get;
use futures_util::{SinkExt, StreamExt};
use redis::aio::ConnectionManager;
use tokio::sync::Mutex;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

use realtime_service::modules::redis_bridge::run_subscriber;
use realtime_service::modules::ws;
use realtime_service::state::AppState;

#[tokio::test]
#[ignore = "requires Redis (make up)"]
async fn broadcasts_between_two_clients() {
    let redis_url = std::env::var("REDIS_URL").unwrap_or_else(|_| "redis://localhost:6379".into());

    let client = redis::Client::open(redis_url.clone()).unwrap();
    let publisher = ConnectionManager::new(client).await.expect("connect redis");
    let rooms = Arc::new(Mutex::new(HashMap::new()));
    tokio::spawn({
        let rooms = rooms.clone();
        let url = redis_url.clone();
        async move {
            let _ = run_subscriber(url, rooms).await;
        }
    });

    let state = AppState {
        publisher,
        rooms,
        presence_ttl_secs: 30,
    };
    let app = Router::new()
        .route("/ws", get(ws::handler))
        .with_state(state);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:50271")
        .await
        .unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    tokio::time::sleep(Duration::from_millis(300)).await;

    let room = format!("test-{}", uuid::Uuid::new_v4());
    let url = format!("ws://127.0.0.1:50271/ws?room={room}");
    let (mut a, _) = connect_async(url.as_str()).await.expect("client A connect");
    let (mut b, _) = connect_async(url.as_str()).await.expect("client B connect");
    // Let both subscriptions settle.
    tokio::time::sleep(Duration::from_millis(400)).await;

    a.send(Message::Text("hello".to_string())).await.unwrap();

    // B should receive the chat message (skip presence control messages).
    let found = tokio::time::timeout(Duration::from_secs(3), async {
        while let Some(Ok(msg)) = b.next().await {
            if let Message::Text(t) = msg {
                let t = t.to_string();
                if t.contains("\"type\":\"message\"") && t.contains("hello") {
                    return true;
                }
            }
        }
        false
    })
    .await
    .unwrap_or(false);

    assert!(found, "client B did not receive the broadcast message");
}
