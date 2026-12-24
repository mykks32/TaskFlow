//! gRPC controller mapping the generated UserService RPCs onto UsersService.

use tonic::{Request, Response, Status};
use uuid::Uuid;

use contracts::user::v1::{
    AuthResponse, GetUserRequest, LoginRequest, RegisterRequest, User as PbUser,
    VerifyTokenRequest, VerifyTokenResponse, user_service_server::UserService,
};

use super::entity::User;
use super::service::{Authenticated, UsersService};
use crate::common::error::AppError;

/// Implements the `UserService` gRPC trait; holds no logic of its own.
pub struct UsersController {
    /// Business logic delegate.
    users: UsersService,
}

impl UsersController {
    /// Wrap a `UsersService` for serving over gRPC.
    pub fn new(users: UsersService) -> Self {
        Self { users }
    }
}

/// Convert a domain user to its protobuf form.
fn to_pb(user: User) -> PbUser {
    PbUser {
        id: user.id.to_string(),
        email: user.email,
        name: user.name,
    }
}

/// Convert a successful authentication to the protobuf response.
fn to_auth(authed: Authenticated) -> AuthResponse {
    AuthResponse {
        token: authed.token,
        user: Some(to_pb(authed.user)),
    }
}

/// gRPC handlers; `AppError`s convert to `Status` through `?`.
#[tonic::async_trait]
impl UserService for UsersController {
    /// Create an account and return a token (`ALREADY_EXISTS` on duplicate email).
    async fn register(
        &self,
        request: Request<RegisterRequest>,
    ) -> Result<Response<AuthResponse>, Status> {
        let r = request.into_inner();
        let authed = self.users.register(r.email, r.name, r.password).await?;
        Ok(Response::new(to_auth(authed)))
    }

    /// Authenticate and return a token (`UNAUTHENTICATED` on bad credentials).
    async fn login(
        &self,
        request: Request<LoginRequest>,
    ) -> Result<Response<AuthResponse>, Status> {
        let r = request.into_inner();
        let authed = self.users.login(r.email, r.password).await?;
        Ok(Response::new(to_auth(authed)))
    }

    /// Fetch a user by UUID (`INVALID_ARGUMENT` if malformed, `NOT_FOUND` if absent).
    async fn get_user(&self, request: Request<GetUserRequest>) -> Result<Response<PbUser>, Status> {
        let id = Uuid::parse_str(&request.into_inner().id)
            .map_err(|_| AppError::InvalidArgument("invalid user id".into()))?;
        let user = self.users.get(id).await?;
        Ok(Response::new(to_pb(user)))
    }

    /// Report whether a token is valid and for which user; an invalid token is
    /// a normal response with `valid: false`, not an error.
    async fn verify_token(
        &self,
        request: Request<VerifyTokenRequest>,
    ) -> Result<Response<VerifyTokenResponse>, Status> {
        let resp = match self.users.verify_token_claims(&request.into_inner().token) {
            Some((user_id, expires_at)) => VerifyTokenResponse {
                valid: true,
                user_id,
                expires_at,
            },
            None => VerifyTokenResponse {
                valid: false,
                user_id: String::new(),
                expires_at: 0,
            },
        };
        Ok(Response::new(resp))
    }
}
