//! HS256 JWT issuing and verification.

use chrono::{Duration, Utc};
use jsonwebtoken::{DecodingKey, EncodingKey, Header, Validation, decode, encode};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::common::error::{AppError, Result};

/// Claims embedded in every issued token.
#[derive(Debug, Serialize, Deserialize)]
pub struct Claims {
    /// Subject — the user id.
    pub sub: String,
    /// Expiry (unix seconds).
    pub exp: usize,
}

/// Signs and verifies tokens with a shared HMAC secret.
#[derive(Clone)]
pub struct Jwt {
    /// HMAC signing secret, loaded from `JWT_SECRET`.
    secret: String,
    /// Token lifetime in seconds.
    expiry_secs: i64,
}

impl Jwt {
    /// Create a signer with the given secret and token lifetime in seconds.
    pub fn new(secret: String, expiry_secs: i64) -> Self {
        Self {
            secret,
            expiry_secs,
        }
    }

    /// Issue a signed token for `user_id`, expiring `expiry_secs` from now.
    ///
    /// Uses the default header (HS256).
    ///
    /// # Errors
    /// Returns `AppError::Internal` if signing fails.
    pub fn issue(&self, user_id: Uuid) -> Result<String> {
        let exp = (Utc::now() + Duration::seconds(self.expiry_secs)).timestamp() as usize;
        let claims = Claims {
            sub: user_id.to_string(),
            exp,
        };
        encode(
            &Header::default(),
            &claims,
            &EncodingKey::from_secret(self.secret.as_bytes()),
        )
        .map_err(|e| AppError::Internal(format!("jwt encode: {e}")))
    }

    /// Verify a token, returning the subject (user id) if valid.
    ///
    /// Checks signature and expiry (default validation, HS256, 60s leeway).
    /// Any failure yields `None` so callers cannot distinguish the reason.
    pub fn verify(&self, token: &str) -> Option<String> {
        self.verify_claims(token).map(|(sub, _)| sub)
    }

    /// Verify a token, returning the subject (user id) and expiry (unix seconds).
    ///
    /// Same validation as [`Jwt::verify`]; any failure yields `None`.
    pub fn verify_claims(&self, token: &str) -> Option<(String, i64)> {
        decode::<Claims>(
            token,
            &DecodingKey::from_secret(self.secret.as_bytes()),
            &Validation::default(),
        )
        .map(|data| (data.claims.sub, data.claims.exp as i64))
        .ok()
    }
}

#[cfg(test)]
#[path = "jwt_tests.rs"]
mod tests;
