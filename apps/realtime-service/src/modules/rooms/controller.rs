//! WebSocket handler: authenticates the caller, joins the project's room and forwards
//! broadcast messages to the client. Rooms are push-only.

use std::time::Duration;

use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use uuid::Uuid;

use crate::modules::auth::service::{self as auth_service, AuthError};
use crate::modules::presence::service as presence_service;
use crate::state::AppState;

/// Close code sent when the client's token expires mid-connection.
const CLOSE_TOKEN_EXPIRED: u16 = 4001;

/// Query string of the `/ws` endpoint.
#[derive(Debug, Deserialize)]
pub struct WsQuery {
    /// Project whose room to join.
    pub project_id: Uuid,
}

/// Upgrades `GET /ws?project_id=<uuid>` to a WebSocket joined to `project:<id>`.
///
/// The token comes from `Authorization: Bearer <jwt>` or `Sec-WebSocket-Protocol: bearer, <jwt>`
/// (the server then echoes `bearer`). Everything is checked before the upgrade and failures are
/// plain HTTP: 400 (missing or malformed `project_id`), 401 (missing, invalid or expired token),
/// 403 (no access to the project, or unknown project), 503 (user-service or task-service
/// unreachable).
pub async fn handler(
    State(state): State<AppState>,
    Query(q): Query<WsQuery>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Response {
    let token = match auth_service::extract_token(&headers) {
        Ok(t) => t,
        Err(e) => return auth_error_response(e),
    };
    let authorized = match auth_service::authorize(&state, &token, q.project_id).await {
        Ok(a) => a,
        Err(e) => return auth_error_response(e),
    };

    let room = format!("project:{}", q.project_id);
    let expires_in = expires_in(authorized.expires_at, now_unix());
    let ws = if token.via_subprotocol {
        ws.protocols(["bearer"])
    } else {
        ws
    };
    // Push-only: inbound frames are ignored, so keep them small.
    let ws = ws.max_message_size(4096).max_frame_size(4096);
    ws.on_upgrade(move |socket| handle_socket(socket, state, room, expires_in))
}

/// Maps an auth failure to its plain HTTP response.
fn auth_error_response(e: AuthError) -> Response {
    let status = match e {
        AuthError::Unauthorized => StatusCode::UNAUTHORIZED,
        AuthError::Forbidden => StatusCode::FORBIDDEN,
        AuthError::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
    };
    (status, e.to_string()).into_response()
}

/// Current unix time in seconds.
fn now_unix() -> i64 {
    chrono::Utc::now().timestamp()
}

/// Time left until `expires_at` (unix seconds); `None` when it is 0 (unknown).
fn expires_in(expires_at: i64, now: i64) -> Option<Duration> {
    if expires_at == 0 {
        return None;
    }
    Some(Duration::from_secs(
        (expires_at - now).max(0).unsigned_abs(),
    ))
}

/// Runs one client connection: announces the join, pushes room traffic to the client, then
/// announces the leave.
///
/// Outgoing frames are text JSON: `{"type":"task_event",...}` and `{"type":"presence",...}`.
/// Incoming text and binary frames are ignored. At token expiry the socket is closed with code
/// 4001. Presence errors are swallowed (count falls back to 0).
async fn handle_socket(
    socket: WebSocket,
    state: AppState,
    room: String,
    expires_in: Option<Duration>,
) {
    let client_id = Uuid::new_v4().to_string();
    let mut rx = state.join_room(&room).await;
    let (mut ws_tx, mut ws_rx) = socket.split();

    tracing::info!(room = %room, client = %client_id, "client joined");
    let count = presence_service::join(&state, &room, &client_id)
        .await
        .unwrap_or(0);
    let _ = presence_service::announce(&state, "join", &room, &client_id, count).await;

    // broadcast → this client's socket, until the token expires
    let mut send_task = tokio::spawn(async move {
        let expiry = async {
            match expires_in {
                Some(d) => tokio::time::sleep(d).await,
                None => std::future::pending().await,
            }
        };
        tokio::pin!(expiry);
        loop {
            tokio::select! {
                msg = rx.recv() => match msg {
                    Ok(msg) => {
                        if ws_tx.send(Message::Text(msg)).await.is_err() {
                            break;
                        }
                    }
                    // A slow client misses some messages; keep going.
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                    Err(_) => break,
                },
                () = &mut expiry => {
                    let _ = ws_tx
                        .send(Message::Close(Some(CloseFrame {
                            code: CLOSE_TOKEN_EXPIRED,
                            reason: "token expired".into(),
                        })))
                        .await;
                    break;
                }
            }
        }
    });

    // Push-only: drain inbound frames (pings are answered by the server) until the client closes.
    let mut recv_task = tokio::spawn(async move {
        while let Some(Ok(msg)) = ws_rx.next().await {
            if matches!(msg, Message::Close(_)) {
                break;
            }
        }
    });

    // When either direction ends, abort the other so the connection cleans up fully.
    // Whichever task ends first, abort the other and return its handle; a finished handle must not be awaited again.
    let remaining = tokio::select! {
        _ = &mut send_task => {
            recv_task.abort();
            recv_task
        }
        _ = &mut recv_task => {
            send_task.abort();
            send_task
        }
    };
    // Wait for the aborted task to finish so it has dropped its receiver.
    let _ = remaining.await;

    tracing::info!(room = %room, client = %client_id, "client left");
    // The send task owned the receiver and is done, so only other clients still count.
    {
        let mut rooms = state.rooms.lock().await;
        if rooms.get(&room).is_some_and(|t| t.receiver_count() == 0) {
            rooms.remove(&room);
        }
    }
    let count = presence_service::leave(&state, &room, &client_id)
        .await
        .unwrap_or(0);
    let _ = presence_service::announce(&state, "leave", &room, &client_id, count).await;
}

#[cfg(test)]
#[path = "controller_tests.rs"]
mod tests;
