//! AuthService, the auth module's public provider for passwords and JWTs.

use uuid::Uuid;

use super::jwt::Jwt;
use super::password;
use crate::common::error::Result;

/// Entry point other modules use for credential and token operations.
#[derive(Clone)]
pub struct AuthService {
    /// Token signer and verifier.
    jwt: Jwt,
}

impl AuthService {
    /// Build the service with the JWT secret and token lifetime in seconds.
    pub fn new(jwt_secret: String, jwt_expiry_secs: i64) -> Self {
        Self {
            jwt: Jwt::new(jwt_secret, jwt_expiry_secs),
        }
    }

    /// Hash a password for storage; see `password::hash`.
    ///
    /// # Errors
    /// Returns `AppError::Internal` if hashing fails.
    pub fn hash_password(&self, password: &str) -> Result<String> {
        password::hash(password)
    }

    /// Check a password against a stored hash; `false` on mismatch or bad hash.
    pub fn verify_password(&self, password: &str, hash: &str) -> bool {
        password::verify(password, hash)
    }

    /// Issue a signed token whose subject is `user_id`.
    ///
    /// # Errors
    /// Returns `AppError::Internal` if signing fails.
    pub fn issue_token(&self, user_id: Uuid) -> Result<String> {
        self.jwt.issue(user_id)
    }

    /// Return the user id from a valid, unexpired token, else `None`.
    pub fn verify_token(&self, token: &str) -> Option<String> {
        self.jwt.verify(token)
    }

    /// Return the user id and expiry (unix seconds) from a valid token, else `None`.
    pub fn verify_token_claims(&self, token: &str) -> Option<(String, i64)> {
        self.jwt.verify_claims(token)
    }
}
