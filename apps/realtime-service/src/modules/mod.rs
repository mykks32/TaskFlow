//! Feature modules.

/// Token extraction and project access checks for WebSocket connects.
pub mod auth;
/// Redis pub/sub publishing and the subscriber that feeds local rooms.
pub mod broadcast;
/// Per-room presence tracking in Redis.
pub mod presence;
/// WebSocket endpoint for joining project rooms.
pub mod rooms;
/// RabbitMQ task events fanned out to project rooms.
pub mod task_events;
