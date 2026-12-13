//! ProjectsService — business logic for projects.

use uuid::Uuid;

use super::entity::{NewProject, Project};
use super::repository::ProjectsRepository;
use crate::common::error::{AppError, Result};

pub struct ProjectsService {
    repo: ProjectsRepository,
}

impl ProjectsService {
    pub fn new(repo: ProjectsRepository) -> Self {
        Self { repo }
    }

    pub async fn create(&self, name: String, owner_id: String) -> Result<Project> {
        if name.is_empty() {
            return Err(AppError::InvalidArgument("name is required".into()));
        }
        let owner_id = Uuid::parse_str(&owner_id)
            .map_err(|_| AppError::InvalidArgument("invalid owner_id".into()))?;
        self.repo.create(&NewProject { name, owner_id }).await
    }
}
