//! Users domain models.

use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct User {
    pub id: Uuid,
    pub email: String,
    pub name: String,
}

/// Data required to insert a new user.
#[derive(Debug, Clone)]
pub struct NewUser {
    pub email: String,
    pub name: String,
    pub password_hash: String,
}

/// A user's stored credentials, loaded for login.
#[derive(Debug, Clone)]
pub struct Credentials {
    pub id: Uuid,
    pub name: String,
    pub password_hash: String,
}
