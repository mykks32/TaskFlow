//! Business logic for projects: input validation before persistence.

use uuid::Uuid;

use super::entity::{NewProject, Project};
use super::repository::ProjectsRepository;
use crate::common::error::{AppError, Result};

/// Project use cases; wraps the repository.
pub struct ProjectsService {
    repo: ProjectsRepository,
}

impl ProjectsService {
    /// Creates the service from its repository.
    pub fn new(repo: ProjectsRepository) -> Self {
        Self { repo }
    }

    /// Creates a project after validating the input.
    ///
    /// # Errors
    /// Returns `InvalidArgument` for an empty name or a malformed `owner_id` UUID.
    pub async fn create(&self, name: String, owner_id: String) -> Result<Project> {
        if name.is_empty() {
            return Err(AppError::InvalidArgument("name is required".into()));
        }
        let owner_id = Uuid::parse_str(&owner_id)
            .map_err(|_| AppError::InvalidArgument("invalid owner_id".into()))?;
        self.repo.create(&NewProject { name, owner_id }).await
    }

    /// Reports whether the user owns the project or is assigned a task in it.
    ///
    /// # Errors
    /// Returns `InvalidArgument` for a malformed `project_id` or `user_id` UUID.
    pub async fn has_access(&self, project_id: &str, user_id: &str) -> Result<bool> {
        let project_id = Uuid::parse_str(project_id)
            .map_err(|_| AppError::InvalidArgument("invalid project_id".into()))?;
        let user_id = Uuid::parse_str(user_id)
            .map_err(|_| AppError::InvalidArgument("invalid user_id".into()))?;
        self.repo.has_access(project_id, user_id).await
    }
}

#[cfg(test)]
#[path = "service_tests.rs"]
mod tests;
