//! Argon2 password hashing.

use argon2::password_hash::{SaltString, rand_core::OsRng};
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier};

use crate::common::error::{AppError, Result};

/// Hash a plaintext password with a random salt.
///
/// Uses Argon2 with the crate's default parameters (Argon2id). The result is a
/// PHC string that embeds the salt and parameters.
///
/// # Errors
/// Returns `AppError::Internal` if hashing fails.
pub fn hash(password: &str) -> Result<String> {
    // Fresh salt from the OS CSPRNG for every hash.
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| AppError::Internal(format!("password hash: {e}")))
}

/// Verify a plaintext password against a stored PHC hash string.
///
/// Returns `false` for a wrong password and also for an unparseable hash, so
/// a corrupt row fails closed. The comparison is done by the argon2 crate.
pub fn verify(password: &str, hash: &str) -> bool {
    PasswordHash::new(hash)
        .map(|parsed| {
            Argon2::default()
                .verify_password(password.as_bytes(), &parsed)
                .is_ok()
        })
        .unwrap_or(false)
}

#[cfg(test)]
#[path = "password_tests.rs"]
mod tests;
