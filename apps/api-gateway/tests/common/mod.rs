//! Shared helpers: an in-process fake gRPC backend and request helpers.

#![allow(dead_code)]

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use api_gateway::state::AppState;
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Request, Response};
use axum::middleware::from_fn;
use contracts::task::v1::task_service_client::TaskServiceClient;
use contracts::task::v1::task_service_server::{TaskService, TaskServiceServer};
use contracts::task::v1::{
    AssignTaskRequest, CheckProjectAccessRequest, CheckProjectAccessResponse, CreateProjectRequest,
    CreateTaskRequest, ListTasksRequest, ListTasksResponse, PageInfo, Project, Task,
    UpdateTaskRequest,
};
use contracts::user::v1::user_service_client::UserServiceClient;
use contracts::user::v1::user_service_server::{UserService, UserServiceServer};
use contracts::user::v1::{
    AuthResponse, GetUserRequest, LoginRequest, RegisterRequest, User, VerifyTokenRequest,
    VerifyTokenResponse,
};
use tonic::transport::{Channel, Server};
use tonic::{Code, Request as GrpcRequest, Response as GrpcResponse, Status};
use tower::ServiceExt;

/// Token the fake user-service accepts.
pub const TEST_TOKEN: &str = "good";

/// User id the fake user-service returns for [`TEST_TOKEN`].
pub const TEST_USER_ID: &str = "6f1c1f0e-3b0a-4a54-9d63-0a1f2d3c4b5a";

/// Token the fake user-service answers with `valid = false`.
pub const INVALID_TOKEN: &str = "invalid";

/// Token the fake user-service reports as valid but already expired.
pub const EXPIRED_TOKEN: &str = "expired";

/// Token that makes the fake user-service fail with `Unavailable`.
pub const UNAVAILABLE_TOKEN: &str = "err:unavailable";

/// Turns a magic input like `err:not_found` into the matching gRPC error.
fn trigger(input: &str) -> Result<(), Status> {
    let Some(name) = input.strip_prefix("err:") else {
        return Ok(());
    };
    let code = match name {
        "not_found" => Code::NotFound,
        "already_exists" => Code::AlreadyExists,
        "unauthenticated" => Code::Unauthenticated,
        "invalid_argument" => Code::InvalidArgument,
        "permission_denied" => Code::PermissionDenied,
        "unavailable" => Code::Unavailable,
        _ => Code::Internal,
    };
    Err(Status::new(code, format!("fake {name}")))
}

#[derive(Default)]
pub struct FakeUsers;

#[tonic::async_trait]
impl UserService for FakeUsers {
    async fn register(
        &self,
        req: GrpcRequest<RegisterRequest>,
    ) -> Result<GrpcResponse<AuthResponse>, Status> {
        let r = req.into_inner();
        trigger(&r.email)?;
        Ok(GrpcResponse::new(AuthResponse {
            token: "tok-register".into(),
            user: Some(User {
                id: "user-1".into(),
                email: r.email,
                name: r.name,
            }),
        }))
    }

    async fn login(
        &self,
        req: GrpcRequest<LoginRequest>,
    ) -> Result<GrpcResponse<AuthResponse>, Status> {
        let r = req.into_inner();
        trigger(&r.email)?;
        Ok(GrpcResponse::new(AuthResponse {
            token: "tok-login".into(),
            user: Some(User {
                id: "user-1".into(),
                email: r.email,
                name: "Fake".into(),
            }),
        }))
    }

    async fn get_user(
        &self,
        req: GrpcRequest<GetUserRequest>,
    ) -> Result<GrpcResponse<User>, Status> {
        let r = req.into_inner();
        trigger(&r.id)?;
        Ok(GrpcResponse::new(User {
            id: r.id,
            email: "u@example.com".into(),
            name: "U".into(),
        }))
    }

    async fn verify_token(
        &self,
        req: GrpcRequest<VerifyTokenRequest>,
    ) -> Result<GrpcResponse<VerifyTokenResponse>, Status> {
        let r = req.into_inner();
        trigger(&r.token)?;
        let (valid, expires_at) = match r.token.as_str() {
            TEST_TOKEN => (true, 4_102_444_800),
            EXPIRED_TOKEN => (true, 1),
            _ => (false, 0),
        };
        Ok(GrpcResponse::new(VerifyTokenResponse {
            valid,
            user_id: if valid {
                TEST_USER_ID.into()
            } else {
                String::new()
            },
            expires_at,
        }))
    }
}

/// Identity fields the fake task-service received, as `(operation, identity)` in call order.
pub type Seen = Arc<Mutex<Vec<(&'static str, String)>>>;

#[derive(Default)]
pub struct FakeTasks {
    seen: Seen,
}

impl FakeTasks {
    fn record(&self, op: &'static str, identity: &str) {
        self.seen.lock().unwrap().push((op, identity.to_owned()));
    }
}

fn task(id: &str, project: &str, title: &str, desc: &str, status: &str, assignee: &str) -> Task {
    Task {
        id: id.into(),
        project_id: project.into(),
        title: title.into(),
        description: desc.into(),
        status: status.into(),
        assignee_id: assignee.into(),
    }
}

#[tonic::async_trait]
impl TaskService for FakeTasks {
    async fn create_project(
        &self,
        req: GrpcRequest<CreateProjectRequest>,
    ) -> Result<GrpcResponse<Project>, Status> {
        let r = req.into_inner();
        self.record("create_project", &r.owner_id);
        trigger(&r.name)?;
        Ok(GrpcResponse::new(Project {
            id: "proj-1".into(),
            name: r.name,
            owner_id: r.owner_id,
        }))
    }

    async fn create_task(
        &self,
        req: GrpcRequest<CreateTaskRequest>,
    ) -> Result<GrpcResponse<Task>, Status> {
        let r = req.into_inner();
        self.record("create_task", &r.created_by);
        trigger(&r.title)?;
        Ok(GrpcResponse::new(task(
            "task-1",
            &r.project_id,
            &r.title,
            &r.description,
            "todo",
            "",
        )))
    }

    async fn update_task(
        &self,
        req: GrpcRequest<UpdateTaskRequest>,
    ) -> Result<GrpcResponse<Task>, Status> {
        let r = req.into_inner();
        self.record("update_task", &r.updated_by);
        trigger(&r.title)?;
        Ok(GrpcResponse::new(task(
            &r.id,
            "proj-1",
            &r.title,
            &r.description,
            &r.status,
            "",
        )))
    }

    async fn assign_task(
        &self,
        req: GrpcRequest<AssignTaskRequest>,
    ) -> Result<GrpcResponse<Task>, Status> {
        let r = req.into_inner();
        self.record("assign_task", &r.assigned_by);
        trigger(&r.id)?;
        Ok(GrpcResponse::new(task(
            &r.id,
            "proj-1",
            "t",
            "",
            "todo",
            &r.assignee_id,
        )))
    }

    async fn check_project_access(
        &self,
        req: GrpcRequest<CheckProjectAccessRequest>,
    ) -> Result<GrpcResponse<CheckProjectAccessResponse>, Status> {
        trigger(&req.into_inner().project_id)?;
        Ok(GrpcResponse::new(CheckProjectAccessResponse {
            allowed: true,
        }))
    }

    /// Project `empty` returns no tasks; `more` returns one task and a next page;
    /// anything else returns one task on the last page. The task title echoes `first` and `after`.
    async fn list_tasks(
        &self,
        req: GrpcRequest<ListTasksRequest>,
    ) -> Result<GrpcResponse<ListTasksResponse>, Status> {
        let r = req.into_inner();
        self.record("list_tasks", &r.caller_id);
        trigger(&r.project_id)?;
        if r.project_id == "empty" {
            return Ok(GrpcResponse::new(ListTasksResponse {
                tasks: vec![],
                page_info: Some(PageInfo::default()),
            }));
        }
        let title = format!("first={};after={}", r.first, r.after);
        let has_next = r.project_id == "more";
        Ok(GrpcResponse::new(ListTasksResponse {
            tasks: vec![task("task-1", &r.project_id, &title, "", "todo", "")],
            page_info: Some(PageInfo {
                has_next_page: has_next,
                has_previous_page: !r.after.is_empty(),
                start_cursor: "c1".into(),
                end_cursor: "c2".into(),
            }),
        }))
    }
}

/// Serves `svc` on an OS-assigned port and returns its address.
async fn serve<F>(add: F) -> SocketAddr
where
    F: FnOnce(&mut Server) -> tonic::transport::server::Router + Send + 'static,
{
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let incoming = futures_util::stream::unfold(listener, |l| async move {
        let conn = l.accept().await.map(|(s, _)| s);
        Some((conn, l))
    });
    let mut server = Server::builder();
    let router = add(&mut server);
    tokio::spawn(async move {
        let _ = router.serve_with_incoming(incoming).await;
    });
    addr
}

fn lazy(addr: SocketAddr) -> Channel {
    Channel::from_shared(format!("http://{addr}"))
        .unwrap()
        .connect_lazy()
}

/// Starts both fake backends and returns the gateway router wired to them,
/// with the request-id middleware applied as in production.
pub async fn app() -> Router {
    app_with_seen().await.0
}

/// Like [`app`], also returning what the fake task-service received.
pub async fn app_with_seen() -> (Router, Seen) {
    let users = serve(|s| s.add_service(UserServiceServer::new(FakeUsers))).await;
    let fake = FakeTasks::default();
    let seen = fake.seen.clone();
    let tasks = serve(|s| s.add_service(TaskServiceServer::new(fake))).await;
    (build(users, tasks), seen)
}

/// Router whose backends point at an address nothing listens on.
pub async fn app_with_backends_down() -> Router {
    // Port 1 needs root to bind, so no parallel test's fake server can ever take it.
    let dead: SocketAddr = "127.0.0.1:1".parse().unwrap();
    build(dead, dead)
}

fn build(users: SocketAddr, tasks: SocketAddr) -> Router {
    let state = AppState {
        users: UserServiceClient::new(lazy(users)),
        tasks: TaskServiceClient::new(lazy(tasks)),
    };
    api_gateway::modules::router(state).layer(from_fn(api_gateway::common::request_id::middleware))
}

/// Sends one request; `body` is sent as JSON when given.
pub async fn send(
    app: &Router,
    method: &str,
    uri: &str,
    body: Option<serde_json::Value>,
) -> Response<Body> {
    let mut b = Request::builder().method(method).uri(uri);
    let body = match body {
        Some(v) => {
            b = b.header("content-type", "application/json");
            Body::from(v.to_string())
        }
        None => Body::empty(),
    };
    app.clone().oneshot(b.body(body).unwrap()).await.unwrap()
}

/// Sends a raw string body with a JSON content type.
pub async fn send_raw(app: &Router, method: &str, uri: &str, raw: &str) -> Response<Body> {
    let req = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(Body::from(raw.to_owned()))
        .unwrap();
    app.clone().oneshot(req).await.unwrap()
}

/// Like [`send`], with `Authorization: Bearer` set to [`TEST_TOKEN`].
pub async fn send_auth(
    app: &Router,
    method: &str,
    uri: &str,
    body: Option<serde_json::Value>,
) -> Response<Body> {
    let mut b = Request::builder()
        .method(method)
        .uri(uri)
        .header("authorization", format!("Bearer {TEST_TOKEN}"));
    let body = match body {
        Some(v) => {
            b = b.header("content-type", "application/json");
            Body::from(v.to_string())
        }
        None => Body::empty(),
    };
    app.clone().oneshot(b.body(body).unwrap()).await.unwrap()
}

/// Sends one request with an optional bearer `token` and an optional raw JSON body.
pub async fn send_with_token(
    app: &Router,
    method: &str,
    uri: &str,
    token: Option<&str>,
    raw_body: Option<&str>,
) -> Response<Body> {
    let mut b = Request::builder().method(method).uri(uri);
    if let Some(t) = token {
        b = b.header("authorization", format!("Bearer {t}"));
    }
    let body = match raw_body {
        Some(v) => {
            b = b.header("content-type", "application/json");
            Body::from(v.to_owned())
        }
        None => Body::empty(),
    };
    app.clone().oneshot(b.body(body).unwrap()).await.unwrap()
}

/// Parses the response body as JSON; panics with the raw body if it isn't JSON.
pub async fn json(res: Response<Body>) -> serde_json::Value {
    let bytes = to_bytes(res.into_body(), usize::MAX).await.unwrap();
    serde_json::from_slice(&bytes).unwrap_or_else(|e| {
        panic!(
            "body is not JSON ({e}): {}",
            String::from_utf8_lossy(&bytes)
        )
    })
}
