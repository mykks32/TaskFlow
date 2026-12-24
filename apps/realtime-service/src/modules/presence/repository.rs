//! Presence tracking via a Redis set per room (`presence:<room>`).

use redis::AsyncCommands;

use crate::state::AppState;

fn key(room: &str) -> String {
    format!("presence:{room}")
}

/// Add a client to the room's presence set; returns the member count.
pub async fn join(state: &AppState, room: &str, client_id: &str) -> anyhow::Result<u64> {
    let mut conn = state.publisher.clone();
    let k = key(room);
    let _: () = conn.sadd(&k, client_id).await?;
    let _: () = conn.expire(&k, state.presence_ttl_secs as i64).await?;
    let count: u64 = conn.scard(&k).await?;
    Ok(count)
}

/// Remove a client from the room's presence set; returns the member count.
pub async fn leave(state: &AppState, room: &str, client_id: &str) -> anyhow::Result<u64> {
    let mut conn = state.publisher.clone();
    let k = key(room);
    let _: () = conn.srem(&k, client_id).await?;
    let count: u64 = conn.scard(&k).await?;
    Ok(count)
}

/// Build a presence control message.
pub fn event(event: &str, room: &str, client_id: &str, clients: u64) -> String {
    serde_json::json!({
        "type": "presence",
        "event": event,
        "room": room,
        "client": client_id,
        "clients": clients,
    })
    .to_string()
}
