//! HTTP routing for the gateway: one submodule per backend resource.

/// Register, login and token verification.
pub mod auth;
/// Project creation.
pub mod projects;
/// Task create, update, assign and list.
pub mod tasks;
/// User lookup.
pub mod users;

use axum::routing::{get, patch, post};
use axum::{Router, response::IntoResponse};

use crate::state::AppState;

/// Builds the route table and attaches the shared state.
///
/// None of these routes authenticate the caller; see the handlers for what is forwarded to the backends.
pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/health", get(health))
        // auth
        .route("/auth/register", post(auth::controller::register))
        .route("/auth/login", post(auth::controller::login))
        .route("/auth/verify", post(auth::controller::verify))
        // users
        .route("/users/:id", get(users::controller::get_user))
        // projects + tasks
        .route("/projects", post(projects::controller::create_project))
        .route(
            "/projects/:project_id/tasks",
            post(tasks::controller::create_task).get(tasks::controller::list_tasks),
        )
        .route("/tasks/:id", patch(tasks::controller::update_task))
        .route("/tasks/:id/assign", post(tasks::controller::assign_task))
        .with_state(state)
}

/// Liveness probe: always returns `200 ok` and does not check the backends.
async fn health() -> impl IntoResponse {
    "ok"
}
