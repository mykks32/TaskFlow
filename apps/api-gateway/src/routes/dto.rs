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
