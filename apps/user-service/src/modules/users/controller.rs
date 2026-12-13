//! gRPC controller — maps the generated UserService RPCs onto UsersService.

use tonic::{Request, Response, Status};
use uuid::Uuid;

use contracts::user::v1::{
    AuthResponse, GetUserRequest, LoginRequest, RegisterRequest, User as PbUser,
    VerifyTokenRequest, VerifyTokenResponse, user_service_server::UserService,
};

use super::entity::User;
use super::service::{Authenticated, UsersService};
use crate::common::error::AppError;

pub struct UsersController {
    users: UsersService,
}

impl UsersController {
    pub fn new(users: UsersService) -> Self {
        Self { users }
    }
}

fn to_pb(user: User) -> PbUser {
    PbUser {
        id: user.id.to_string(),
        email: user.email,
        name: user.name,
    }
}

fn to_auth(authed: Authenticated) -> AuthResponse {
    AuthResponse {
        token: authed.token,
        user: Some(to_pb(authed.user)),
    }
}

#[tonic::async_trait]
impl UserService for UsersController {
    async fn register(
        &self,
        request: Request<RegisterRequest>,
    ) -> Result<Response<AuthResponse>, Status> {
        let r = request.into_inner();
        let authed = self.users.register(r.email, r.name, r.password).await?;
        Ok(Response::new(to_auth(authed)))
    }

    async fn login(
        &self,
        request: Request<LoginRequest>,
    ) -> Result<Response<AuthResponse>, Status> {
        let r = request.into_inner();
        let authed = self.users.login(r.email, r.password).await?;
        Ok(Response::new(to_auth(authed)))
    }

    async fn get_user(&self, request: Request<GetUserRequest>) -> Result<Response<PbUser>, Status> {
        let id = Uuid::parse_str(&request.into_inner().id)
            .map_err(|_| AppError::InvalidArgument("invalid user id".into()))?;
        let user = self.users.get(id).await?;
        Ok(Response::new(to_pb(user)))
    }

    async fn verify_token(
        &self,
        request: Request<VerifyTokenRequest>,
    ) -> Result<Response<VerifyTokenResponse>, Status> {
        let resp = match self.users.verify_token(&request.into_inner().token) {
            Some(user_id) => VerifyTokenResponse {
                valid: true,
                user_id,
            },
            None => VerifyTokenResponse {
                valid: false,
                user_id: String::new(),
            },
        };
        Ok(Response::new(resp))
    }
}
