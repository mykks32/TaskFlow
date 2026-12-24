//! Turns task and notification-job events into project-room envelopes and publishes them to Redis.

use contracts::{NotificationJobEvent, TaskAssigned, TaskCreated, TaskUpdated, routing_key};
use serde::Serialize;
use thiserror::Error;
use uuid::Uuid;

use crate::modules::broadcast::repository;
use crate::state::AppState;

/// Why an event could not be delivered.
#[derive(Debug, Error)]
pub enum EventError {
    /// The body does not match the event type; retrying cannot help.
    #[error("invalid event payload: {0}")]
    Decode(String),
    /// Publishing to Redis failed; worth retrying.
    #[error("publish failed: {0}")]
    Publish(#[from] anyhow::Error),
}

impl EventError {
    /// True when retrying cannot succeed.
    pub fn is_permanent(&self) -> bool {
        matches!(self, Self::Decode(_))
    }
}

/// Envelope `type` for task events.
const TASK_EVENT: &str = "task_event";
/// Envelope `type` for notification job events.
const NOTIFICATION_EVENT: &str = "notification_event";

/// A ready-to-publish room message.
#[derive(Debug, PartialEq, Eq)]
pub struct RoomEvent {
    /// Room name, `project:<id>`.
    pub room: String,
    /// Serialized JSON envelope.
    pub payload: String,
}

/// Builds the room envelope for an event.
///
/// Shape: `{"type":"task_event","room":"project:<id>","event":"task.updated","data":<event JSON>}`.
/// `notification.*` keys use `"type":"notification_event"` instead.
/// Returns `Ok(None)` for unknown routing keys and for events without a `project_id`.
///
/// # Errors
///
/// [`EventError::Decode`] when the JSON does not match the event type for the key.
pub fn build_room_event(
    routing_key: &str,
    payload: &[u8],
) -> Result<Option<RoomEvent>, EventError> {
    let (kind, project_id, data) = match routing_key {
        routing_key::TASK_CREATED => {
            let e: TaskCreated = decode(payload)?;
            (TASK_EVENT, Some(e.project_id), to_value(&e)?)
        }
        routing_key::TASK_UPDATED => {
            let e: TaskUpdated = decode(payload)?;
            (TASK_EVENT, e.project_id, to_value(&e)?)
        }
        routing_key::TASK_ASSIGNED => {
            let e: TaskAssigned = decode(payload)?;
            (TASK_EVENT, e.project_id, to_value(&e)?)
        }
        routing_key::NOTIFICATION_QUEUED
        | routing_key::NOTIFICATION_RUNNING
        | routing_key::NOTIFICATION_SUCCEEDED
        | routing_key::NOTIFICATION_FAILED => {
            let e: NotificationJobEvent = decode(payload)?;
            (NOTIFICATION_EVENT, Some(e.project_id), to_value(&e)?)
        }
        other => {
            tracing::warn!(routing_key = other, "ignoring unknown event");
            return Ok(None);
        }
    };
    let Some(project_id) = project_id else {
        tracing::warn!(routing_key, "event has no project_id; skipping");
        return Ok(None);
    };
    Ok(Some(room_event(kind, project_id, routing_key, data)))
}

/// Decodes the event and publishes its envelope to the project's room channel.
///
/// # Errors
///
/// [`EventError::Decode`] for a bad body, [`EventError::Publish`] when Redis fails.
pub async fn handle(state: &AppState, routing_key: &str, payload: &[u8]) -> Result<(), EventError> {
    if let Some(ev) = build_room_event(routing_key, payload)? {
        repository::publish(state, &repository::channel(&ev.room), &ev.payload).await?;
    }
    Ok(())
}

/// Wraps event data in the room envelope with the given `type`.
fn room_event(kind: &str, project_id: Uuid, event: &str, data: serde_json::Value) -> RoomEvent {
    let room = format!("project:{project_id}");
    let payload = serde_json::json!({
        "type": kind,
        "room": room,
        "event": event,
        "data": data,
    })
    .to_string();
    RoomEvent { room, payload }
}

/// Deserializes a JSON event body.
fn decode<T: serde::de::DeserializeOwned>(payload: &[u8]) -> Result<T, EventError> {
    serde_json::from_slice(payload).map_err(|e| EventError::Decode(e.to_string()))
}

/// Serializes an event into a JSON value.
fn to_value<T: Serialize>(event: &T) -> Result<serde_json::Value, EventError> {
    serde_json::to_value(event).map_err(|e| EventError::Decode(e.to_string()))
}

#[cfg(test)]
#[path = "service_tests.rs"]
mod tests;
