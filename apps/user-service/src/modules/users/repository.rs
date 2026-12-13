//! Postgres data access for users.

use sqlx::PgPool;
use uuid::Uuid;

use super::entity::{Credentials, NewUser, User};
use crate::common::error::{AppError, Result};

#[derive(Clone)]
pub struct UsersRepository {
    pool: PgPool,
}

impl UsersRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Insert a user, returning the new id. Maps a unique-violation to `EmailTaken`.
    pub async fn create(&self, new: &NewUser) -> Result<Uuid> {
        sqlx::query_scalar::<_, Uuid>(
            "INSERT INTO users (email, name, password_hash) VALUES ($1, $2, $3) RETURNING id",
        )
        .bind(&new.email)
        .bind(&new.name)
        .bind(&new.password_hash)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(db) if db.is_unique_violation() => AppError::EmailTaken,
            other => AppError::Database(other),
        })
    }

    /// Load credentials by email (for login).
    pub async fn credentials_by_email(&self, email: &str) -> Result<Option<Credentials>> {
        let row = sqlx::query_as::<_, (Uuid, String, String)>(
            "SELECT id, name, password_hash FROM users WHERE email = $1",
        )
        .bind(email)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|(id, name, password_hash)| Credentials {
            id,
            name,
            password_hash,
        }))
    }

    /// Fetch a user by id.
    pub async fn find(&self, id: Uuid) -> Result<Option<User>> {
        let row = sqlx::query_as::<_, (Uuid, String, String)>(
            "SELECT id, email, name FROM users WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|(id, email, name)| User { id, email, name }))
    }
}
