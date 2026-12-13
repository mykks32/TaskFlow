//! Shared state: a Redis connection for publish/presence and the local per-room
//! broadcast fan-out.

use std::collections::HashMap;
use std::sync::Arc;

use redis::aio::ConnectionManager;
use tokio::sync::{Mutex, broadcast};

/// Local fan-out: room name → broadcast sender feeding every WS connection in
/// this process that's joined to that room.
pub type Rooms = Arc<Mutex<HashMap<String, broadcast::Sender<String>>>>;

#[derive(Clone)]
pub struct AppState {
    pub publisher: ConnectionManager,
    pub rooms: Rooms,
    pub presence_ttl_secs: u64,
}

impl AppState {
    /// Get (or create) the local broadcast sender for a room.
    pub async fn room_sender(&self, room: &str) -> broadcast::Sender<String> {
        let mut rooms = self.rooms.lock().await;
        rooms
            .entry(room.to_string())
            .or_insert_with(|| broadcast::channel(128).0)
            .clone()
    }
}
