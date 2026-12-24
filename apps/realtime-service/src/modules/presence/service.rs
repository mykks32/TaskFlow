//! Presence use-cases: membership changes and the control messages announcing them.

use crate::modules::broadcast::repository as broadcast_repo;
use crate::modules::presence::repository;
use crate::state::AppState;

/// Add a client to the room's presence set; returns the member count.
///
/// # Errors
///
/// Fails if any Redis command fails.
pub async fn join(state: &AppState, room: &str, client_id: &str) -> anyhow::Result<u64> {
    repository::join(state, room, client_id).await
}

/// Remove a client from the room's presence set; returns the member count.
///
/// # Errors
///
/// Fails if any Redis command fails.
pub async fn leave(state: &AppState, room: &str, client_id: &str) -> anyhow::Result<u64> {
    repository::leave(state, room, client_id).await
}

/// Publish a presence event (`"join"` or `"leave"`) with the given member count to the room's channel.
///
/// # Errors
///
/// Fails if the Redis PUBLISH fails.
pub async fn announce(
    state: &AppState,
    kind: &str,
    room: &str,
    client_id: &str,
    clients: u64,
) -> anyhow::Result<()> {
    let channel = broadcast_repo::channel(room);
    broadcast_repo::publish(state, &channel, &event(kind, room, client_id, clients)).await
}

/// Build a presence control message.
///
/// Shape: `{"type":"presence","event":"join"|"leave","room","client","clients":<count>}`, where
/// `clients` is the member count after the change.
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

#[cfg(test)]
#[path = "service_tests.rs"]
mod tests;
