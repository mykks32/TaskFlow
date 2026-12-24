//! UsersService: business logic for registration, login and lookup.

use uuid::Uuid;

use super::entity::{NewUser, User};
use super::repository::UsersRepository;
use crate::common::error::{AppError, Result};
use crate::modules::auth::AuthService;

/// Result of a successful register/login: an issued token plus the user.
pub struct Authenticated {
    /// Signed JWT for the user.
    pub token: String,
    /// The authenticated user.
    pub user: User,
}

/// Orchestrates the repository and auth provider for user flows.
pub struct UsersService {
    /// Persistence layer.
    repo: UsersRepository,
    /// Password hashing and token issuing.
    auth: AuthService,
}

impl UsersService {
    /// Build the service from its collaborators.
    pub fn new(repo: UsersRepository, auth: AuthService) -> Self {
        Self { repo, auth }
    }

    /// Create an account and return a token for it.
    ///
    /// Only checks that email and password are non-empty; there is no format,
    /// length or case normalisation.
    ///
    /// # Errors
    /// `InvalidArgument` for empty email or password, `EmailTaken` for a
    /// duplicate, `Internal`/`Database` for infrastructure failures.
    pub async fn register(
        &self,
        email: String,
        name: String,
        password: String,
    ) -> Result<Authenticated> {
        // Empty strings are the only input rejected here.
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

    /// Authenticate by email and password and return a token.
    ///
    /// # Errors
    /// `InvalidCredentials` for both an unknown email and a wrong password, so
    /// responses do not reveal which emails are registered.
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

    /// Look up a user by id.
    ///
    /// # Errors
    /// `NotFound` if the id does not exist.
    pub async fn get(&self, id: Uuid) -> Result<User> {
        self.repo.find(id).await?.ok_or(AppError::NotFound)
    }

    /// Return the user id for a valid token, else `None`. Does not check that the user still exists.
    pub fn verify_token(&self, token: &str) -> Option<String> {
        self.auth.verify_token(token)
    }

    /// Like `verify_token`, but also returns the token expiry (unix seconds).
    pub fn verify_token_claims(&self, token: &str) -> Option<(String, i64)> {
        self.auth.verify_token_claims(token)
    }
}

#[cfg(test)]
#[path = "service_tests.rs"]
mod tests;
