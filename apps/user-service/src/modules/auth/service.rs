//! AuthService — the auth module's public provider (password + JWT).

use uuid::Uuid;

use super::jwt::Jwt;
use super::password;
use crate::common::error::Result;

#[derive(Clone)]
pub struct AuthService {
    jwt: Jwt,
}

impl AuthService {
    pub fn new(jwt_secret: String, jwt_expiry_secs: i64) -> Self {
        Self {
            jwt: Jwt::new(jwt_secret, jwt_expiry_secs),
        }
    }

    pub fn hash_password(&self, password: &str) -> Result<String> {
        password::hash(password)
    }

    pub fn verify_password(&self, password: &str, hash: &str) -> bool {
        password::verify(password, hash)
    }

    pub fn issue_token(&self, user_id: Uuid) -> Result<String> {
        self.jwt.issue(user_id)
    }

    pub fn verify_token(&self, token: &str) -> Option<String> {
        self.jwt.verify(token)
    }
}
