//! Request and response bodies for the project routes.

use serde::{Deserialize, Serialize};

/// JSON body of `POST /projects`.
#[derive(Deserialize)]
pub struct CreateProjectBody {
    /// Project name.
    pub name: String,
    /// User id that will own the project; supplied by the client.
    pub owner_id: String,
}

/// Response data describing a project.
#[derive(Serialize)]
pub struct ProjectOut {
    /// Project UUID as a string.
    pub id: String,
    /// Project name.
    pub name: String,
    /// User id of the owner.
    pub owner_id: String,
}

#[cfg(test)]
#[path = "dto_tests.rs"]
mod tests;
