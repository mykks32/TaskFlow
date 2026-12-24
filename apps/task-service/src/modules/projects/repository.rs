//! Postgres data access for projects.

use sqlx::PgPool;
use uuid::Uuid;

use super::entity::{NewProject, Project};
use crate::common::error::Result;

/// Data access for projects over a shared Postgres pool.
#[derive(Clone)]
pub struct ProjectsRepository {
    pool: PgPool,
}

impl ProjectsRepository {
    /// Creates a repository backed by `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Inserts a project and returns it with the database-generated id.
    ///
    /// # Errors
    /// Returns `Database` on query failure.
    pub async fn create(&self, new: &NewProject) -> Result<Project> {
        let id: Uuid = sqlx::query_scalar(
            "INSERT INTO projects (name, owner_id) VALUES ($1, $2) RETURNING id",
        )
        .bind(&new.name)
        .bind(new.owner_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(Project {
            id,
            name: new.name.clone(),
            owner_id: new.owner_id,
        })
    }

    /// Reports whether `user_id` is the owner of the project.
    ///
    /// # Errors
    /// Returns `Database` on query failure.
    pub async fn is_owner(&self, project_id: Uuid, user_id: Uuid) -> Result<bool> {
        let owner: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM projects WHERE id = $1 AND owner_id = $2)",
        )
        .bind(project_id)
        .bind(user_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(owner)
    }

    /// Reports whether `user_id` owns the project or is assigned a task in it.
    ///
    /// # Errors
    /// Returns `Database` on query failure.
    pub async fn has_access(&self, project_id: Uuid, user_id: Uuid) -> Result<bool> {
        let allowed: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM projects WHERE id = $1 AND owner_id = $2) \
             OR EXISTS (SELECT 1 FROM task_assignments a JOIN tasks t ON t.id = a.task_id \
                        WHERE t.project_id = $1 AND a.assignee_id = $2)",
        )
        .bind(project_id)
        .bind(user_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(allowed)
    }
}
