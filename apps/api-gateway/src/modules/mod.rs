//! HTTP routing for the gateway.

pub mod auth;
pub mod dto;
pub mod projects;
pub mod tasks;
pub mod users;

use axum::routing::{get, patch, post};
use axum::{Router, response::IntoResponse};

use crate::state::AppState;

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/health", get(health))
        // auth
        .route("/auth/register", post(auth::register))
        .route("/auth/login", post(auth::login))
        .route("/auth/verify", post(auth::verify))
        // users
        .route("/users/:id", get(users::get_user))
        // projects + tasks
        .route("/projects", post(projects::create_project))
        .route(
            "/projects/:project_id/tasks",
            post(tasks::create_task).get(tasks::list_tasks),
        )
        .route("/tasks/:id", patch(tasks::update_task))
        .route("/tasks/:id/assign", post(tasks::assign_task))
        .with_state(state)
}

async fn health() -> impl IntoResponse {
    "ok"
}
