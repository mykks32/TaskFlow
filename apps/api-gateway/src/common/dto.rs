//! Request/response bodies for the gateway's REST surface.

use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
pub struct RegisterBody {
    pub email: String,
    pub name: String,
    pub password: String,
}

#[derive(Deserialize)]
pub struct LoginBody {
    pub email: String,
    pub password: String,
}

#[derive(Deserialize)]
pub struct VerifyBody {
    pub token: String,
}

#[derive(Serialize)]
pub struct UserOut {
    pub id: String,
    pub email: String,
    pub name: String,
}

#[derive(Serialize)]
pub struct AuthOut {
    pub token: String,
    pub user: UserOut,
}

#[derive(Serialize)]
pub struct VerifyOut {
    pub valid: bool,
    pub user_id: String,
}

// ── Projects / tasks ────────────────────────────────────────────────────────

#[derive(Deserialize)]
pub struct CreateProjectBody {
    pub name: String,
    pub owner_id: String,
}

#[derive(Serialize)]
pub struct ProjectOut {
    pub id: String,
    pub name: String,
    pub owner_id: String,
}

#[derive(Deserialize)]
pub struct CreateTaskBody {
    pub title: String,
    #[serde(default)]
    pub description: String,
    pub created_by: String,
}

#[derive(Deserialize)]
pub struct UpdateTaskBody {
    pub title: String,
    #[serde(default)]
    pub description: String,
    pub status: String,
    pub updated_by: String,
}

#[derive(Deserialize)]
pub struct AssignTaskBody {
    pub assignee_id: String,
    pub assigned_by: String,
}

#[derive(Serialize)]
pub struct TaskOut {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub description: String,
    pub status: String,
    pub assignee_id: String,
}
