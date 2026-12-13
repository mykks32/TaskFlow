//! Redis pub/sub bridge: publish messages, and a background subscriber that
//! fans every `room:*` message into the matching local broadcast channel.

use futures_util::StreamExt;
use redis::AsyncCommands;

use crate::state::{AppState, Rooms};

/// Redis channel name for a room.
pub fn channel(room: &str) -> String {
    format!("room:{room}")
}

/// Publish a payload to a room's Redis channel (seen by every instance).
pub async fn publish(state: &AppState, channel: &str, payload: &str) -> anyhow::Result<()> {
    let mut conn = state.publisher.clone();
    let _: () = conn.publish(channel, payload).await?;
    Ok(())
}

/// Wrap a chat message as a JSON envelope.
pub fn message_json(room: &str, from: &str, text: &str) -> String {
    serde_json::json!({ "type": "message", "room": room, "from": from, "data": text }).to_string()
}

/// Pattern-subscribe to `room:*` and forward each message into the local
/// broadcast sender for that room (if any connections are joined here).
pub async fn run_subscriber(redis_url: String, rooms: Rooms) -> anyhow::Result<()> {
    let client = redis::Client::open(redis_url)?;
    let mut pubsub = client.get_async_pubsub().await?;
    pubsub.psubscribe("room:*").await?;
    tracing::info!("subscribed to room:* on Redis");

    let mut stream = pubsub.on_message();
    while let Some(msg) = stream.next().await {
        let channel = msg.get_channel_name().to_string();
        let payload: String = msg.get_payload().unwrap_or_default();
        let room = channel
            .strip_prefix("room:")
            .unwrap_or(&channel)
            .to_string();

        let guard = rooms.lock().await;
        if let Some(tx) = guard.get(&room) {
            let _ = tx.send(payload);
        }
    }
    Ok(())
}
