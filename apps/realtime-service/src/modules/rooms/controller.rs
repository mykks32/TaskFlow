//! WebSocket handler: join a room, forward broadcast → client, and publish
//! client messages to Redis so every instance's subscribers broadcast them.

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::response::Response;
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;

use crate::modules::{presence, redis_bridge};
use crate::state::AppState;

#[derive(Deserialize)]
pub struct WsQuery {
    pub room: Option<String>,
}

pub async fn handler(
    State(state): State<AppState>,
    Query(q): Query<WsQuery>,
    ws: WebSocketUpgrade,
) -> Response {
    let room = q
        .room
        .filter(|r| !r.is_empty())
        .unwrap_or_else(|| "lobby".to_string());
    ws.on_upgrade(move |socket| handle_socket(socket, state, room))
}

async fn handle_socket(socket: WebSocket, state: AppState, room: String) {
    let client_id = uuid::Uuid::new_v4().to_string();
    let channel = redis_bridge::channel(&room);
    let tx = state.room_sender(&room).await;
    let mut rx = tx.subscribe();
    let (mut ws_tx, mut ws_rx) = socket.split();

    tracing::info!(room = %room, client = %client_id, "client joined");
    let count = presence::join(&state, &room, &client_id).await.unwrap_or(0);
    let _ = redis_bridge::publish(
        &state,
        &channel,
        &presence::event("join", &room, &client_id, count),
    )
    .await;

    // broadcast → this client's socket
    let mut send_task = tokio::spawn(async move {
        while let Ok(msg) = rx.recv().await {
            if ws_tx.send(Message::Text(msg)).await.is_err() {
                break;
            }
        }
    });

    // this client's socket → Redis (fanned back to all instances)
    let recv_state = state.clone();
    let recv_channel = channel.clone();
    let recv_room = room.clone();
    let recv_client = client_id.clone();
    let mut recv_task = tokio::spawn(async move {
        while let Some(Ok(msg)) = ws_rx.next().await {
            if let Message::Text(text) = msg {
                let envelope = redis_bridge::message_json(&recv_room, &recv_client, &text);
                let _ = redis_bridge::publish(&recv_state, &recv_channel, &envelope).await;
            }
        }
    });

    tokio::select! {
        _ = &mut send_task => recv_task.abort(),
        _ = &mut recv_task => send_task.abort(),
    }

    tracing::info!(room = %room, client = %client_id, "client left");
    let count = presence::leave(&state, &room, &client_id)
        .await
        .unwrap_or(0);
    let _ = redis_bridge::publish(
        &state,
        &channel,
        &presence::event("leave", &room, &client_id, count),
    )
    .await;
}
