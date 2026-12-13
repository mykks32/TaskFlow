//! UsersService — business logic for the users module.

use uuid::Uuid;

use super::entity::{NewUser, User};
use super::repository::UsersRepository;
use crate::common::error::{AppError, Result};
use crate::modules::auth::AuthService;

/// Result of a successful register/login: an issued token plus the user.
pub struct Authenticated {
    pub token: String,
    pub user: User,
}

pub struct UsersService {
    repo: UsersRepository,
    auth: AuthService,
}

impl UsersService {
    pub fn new(repo: UsersRepository, auth: AuthService) -> Self {
        Self { repo, auth }
    }

    pub async fn register(
        &self,
        email: String,
        name: String,
        password: String,
    ) -> Result<Authenticated> {
        if email.is_empty() || password.is_empty() {
            return Err(AppError::InvalidArgument(
                "email and password are required".into(),
            ));
        }
        let password_hash = self.auth.hash_password(&password)?;
        let id = self
            .repo
            .create(&NewUser {
                email: email.clone(),
                name: name.clone(),
                password_hash,
            })
            .await?;
        let token = self.auth.issue_token(id)?;
        Ok(Authenticated {
            token,
            user: User { id, email, name },
        })
    }

    pub async fn login(&self, email: String, password: String) -> Result<Authenticated> {
        let creds = self
            .repo
            .credentials_by_email(&email)
            .await?
            .ok_or(AppError::InvalidCredentials)?;
        if !self.auth.verify_password(&password, &creds.password_hash) {
            return Err(AppError::InvalidCredentials);
        }
        let token = self.auth.issue_token(creds.id)?;
        Ok(Authenticated {
            token,
            user: User {
                id: creds.id,
                email,
                name: creds.name,
            },
        })
    }

    pub async fn get(&self, id: Uuid) -> Result<User> {
        self.repo.find(id).await?.ok_or(AppError::NotFound)
    }

    pub fn verify_token(&self, token: &str) -> Option<String> {
        self.auth.verify_token(token)
    }
}
