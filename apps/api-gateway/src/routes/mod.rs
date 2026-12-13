//! HTTP routing for the gateway.

pub mod auth;
pub mod dto;
pub mod users;

use axum::routing::{get, post};
use axum::{Router, response::IntoResponse};

use crate::state::AppState;

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/auth/register", post(auth::register))
        .route("/auth/login", post(auth::login))
        .route("/auth/verify", post(auth::verify))
        .route("/users/:id", get(users::get_user))
        .with_state(state)
}

async fn health() -> impl IntoResponse {
    "ok"
}
