//! Presence data access via a Redis set per room (`presence:<room>`).

use redis::AsyncCommands;

use crate::state::AppState;

/// Redis set key holding the client ids present in a room.
fn key(room: &str) -> String {
    format!("presence:{room}")
}

/// Add a client to the room's presence set; returns the member count.
///
/// Resets the key TTL to `presence_ttl_secs` on every join. The TTL is not refreshed afterwards, so
/// the whole set expires that long after the latest join even if clients are still connected.
///
/// # Errors
///
/// Fails if any Redis command fails.
pub async fn join(state: &AppState, room: &str, client_id: &str) -> anyhow::Result<u64> {
    let mut conn = state.publisher.clone();
    let k = key(room);
    let _: () = conn.sadd(&k, client_id).await?;
    let _: () = conn.expire(&k, state.presence_ttl_secs as i64).await?;
    let count: u64 = conn.scard(&k).await?;
    Ok(count)
}

/// Remove a client from the room's presence set; returns the member count.
///
/// # Errors
///
/// Fails if any Redis command fails.
pub async fn leave(state: &AppState, room: &str, client_id: &str) -> anyhow::Result<u64> {
    let mut conn = state.publisher.clone();
    let k = key(room);
    let _: () = conn.srem(&k, client_id).await?;
    let count: u64 = conn.scard(&k).await?;
    Ok(count)
}

#[cfg(test)]
#[path = "repository_tests.rs"]
mod tests;
