//! Shared state: a Redis connection for publish/presence and the local per-room
//! broadcast fan-out.

use std::collections::HashMap;
use std::sync::Arc;

use contracts::task::v1::task_service_client::TaskServiceClient;
use contracts::user::v1::user_service_client::UserServiceClient;
use redis::aio::ConnectionManager;
use tokio::sync::{Mutex, broadcast};
use tonic::transport::Channel;

/// Local fan-out: room name → broadcast sender feeding every WS connection in
/// this process that's joined to that room.
pub type Rooms = Arc<Mutex<HashMap<String, broadcast::Sender<String>>>>;

/// State cloned into every request handler.
#[derive(Clone)]
pub struct AppState {
    /// Auto-reconnecting Redis connection used for PUBLISH and presence commands.
    pub publisher: ConnectionManager,
    /// Local room fan-out map, fed by the Redis subscriber.
    pub rooms: Rooms,
    /// Expiry in seconds applied to each `presence:<room>` key on join.
    pub presence_ttl_secs: u64,
    /// Client for user-service, used to verify tokens on connect.
    pub users: UserServiceClient<Channel>,
    /// Client for task-service, used to check project access on connect.
    pub tasks: TaskServiceClient<Channel>,
}

impl AppState {
    /// Get (or create) the local broadcast sender for a room.
    ///
    /// The channel buffers 128 messages; a receiver that falls further behind gets a `Lagged` error.
    /// The socket cleanup removes the entry when the last client leaves.
    pub async fn room_sender(&self, room: &str) -> broadcast::Sender<String> {
        let mut rooms = self.rooms.lock().await;
        rooms
            .entry(room.to_string())
            .or_insert_with(|| broadcast::channel(128).0)
            .clone()
    }

    /// Get (or create) a room and subscribe to it in one step.
    ///
    /// Subscribing while the lock is held means the new client already counts in
    /// `receiver_count()` before the socket cleanup can see the room as empty and remove it.
    pub async fn join_room(&self, room: &str) -> broadcast::Receiver<String> {
        let mut rooms = self.rooms.lock().await;
        rooms
            .entry(room.to_string())
            .or_insert_with(|| broadcast::channel(128).0)
            .subscribe()
    }
}
