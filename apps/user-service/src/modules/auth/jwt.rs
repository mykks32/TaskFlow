//! JWT issuing and verification.

use chrono::{Duration, Utc};
use jsonwebtoken::{DecodingKey, EncodingKey, Header, Validation, decode, encode};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::common::error::{AppError, Result};

#[derive(Debug, Serialize, Deserialize)]
pub struct Claims {
    /// Subject — the user id.
    pub sub: String,
    /// Expiry (unix seconds).
    pub exp: usize,
}

#[derive(Clone)]
pub struct Jwt {
    secret: String,
    expiry_secs: i64,
}

impl Jwt {
    pub fn new(secret: String, expiry_secs: i64) -> Self {
        Self {
            secret,
            expiry_secs,
        }
    }

    /// Issue a signed token for `user_id`.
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
    pub fn verify(&self, token: &str) -> Option<String> {
        decode::<Claims>(
            token,
            &DecodingKey::from_secret(self.secret.as_bytes()),
            &Validation::default(),
        )
        .map(|data| data.claims.sub)
        .ok()
    }
}
