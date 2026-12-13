//! Postgres data access for projects.

use sqlx::PgPool;
use uuid::Uuid;

use super::entity::{NewProject, Project};
use crate::common::error::Result;

#[derive(Clone)]
pub struct ProjectsRepository {
    pool: PgPool,
}

impl ProjectsRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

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
}
