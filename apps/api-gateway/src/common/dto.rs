//! DTOs shared by several feature modules.

use serde::Serialize;

/// Public view of a user; never includes the password hash.
#[derive(Serialize)]
pub struct UserOut {
    /// User UUID as a string.
    pub id: String,
    /// Login email address.
    pub email: String,
    /// Display name.
    pub name: String,
}

#[cfg(test)]
#[path = "dto_tests.rs"]
mod tests;
