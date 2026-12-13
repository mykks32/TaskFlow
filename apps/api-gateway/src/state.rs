//! Shared application state (gRPC clients to backend services).

use contracts::user::v1::user_service_client::UserServiceClient;
use tonic::transport::Channel;

#[derive(Clone)]
pub struct AppState {
    pub users: UserServiceClient<Channel>,
}
