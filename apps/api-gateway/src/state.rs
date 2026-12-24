//! Shared application state (gRPC clients to backend services).

use contracts::task::v1::task_service_client::TaskServiceClient;
use contracts::user::v1::user_service_client::UserServiceClient;
use tonic::transport::Channel;

/// State cloned into each handler; the tonic clients are cheap to clone and share one channel.
#[derive(Clone)]
pub struct AppState {
    /// Client for user-service (register, login, token verification, user lookup).
    pub users: UserServiceClient<Channel>,
    /// Client for task-service (projects, tasks, assignments).
    pub tasks: TaskServiceClient<Channel>,
}
