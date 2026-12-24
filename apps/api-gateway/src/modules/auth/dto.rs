//! Request and response bodies for the auth routes.

use serde::{Deserialize, Serialize};

use crate::common::dto::UserOut;

/// JSON body of `POST /auth/register`.
#[derive(Deserialize)]
pub struct RegisterBody {
    pub email: String,
    pub name: String,
    pub password: String,
}

/// JSON body of `POST /auth/login`.
#[derive(Deserialize)]
pub struct LoginBody {
    pub email: String,
    pub password: String,
}

/// JSON body of `POST /auth/verify`.
#[derive(Deserialize)]
pub struct VerifyBody {
    pub token: String,
}

/// Response data for register and login.
#[derive(Serialize)]
pub struct AuthOut {
    /// Signed JWT to send to authenticated services.
    pub token: String,
    /// The authenticated user.
    pub user: UserOut,
}

/// Response data for token verification.
#[derive(Serialize)]
pub struct VerifyOut {
    /// Whether the token is valid.
    pub valid: bool,
    /// Id of the token's subject; empty when `valid` is false.
    pub user_id: String,
}

#[cfg(test)]
#[path = "dto_tests.rs"]
mod tests;
