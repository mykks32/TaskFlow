//! Shared in-process harness for the realtime integration tests.

#![allow(dead_code)]

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use contracts::task::v1::task_service_client::TaskServiceClient;
use contracts::task::v1::task_service_server::TaskServiceServer;
use contracts::task::v1::{CreateProjectRequest, CreateTaskRequest};
use contracts::user::v1::RegisterRequest;
use contracts::user::v1::user_service_client::UserServiceClient;
use contracts::user::v1::user_service_server::UserServiceServer;
use futures_util::StreamExt;
use lapin::options::ExchangeDeclareOptions;
use lapin::types::FieldTable;
use lapin::{Connection, ConnectionProperties, ExchangeKind};
use redis::aio::ConnectionManager;
use serde_json::Value;
use sqlx::postgres::PgPoolOptions;
use task_service::modules::events::EventPublisher;
use task_service::modules::grpc::TaskController;
use task_service::modules::projects::{ProjectsRepository, ProjectsService};
use task_service::modules::tasks::{TasksRepository, TasksService};
use tokio::net::TcpStream;
use tokio::sync::{Mutex, watch};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::{HeaderName, HeaderValue};
use tokio_tungstenite::tungstenite::{Error as WsError, Message};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};
use tonic::transport::server::TcpIncoming;
use tonic::transport::{Channel, Server};
use user_service::modules::auth::AuthService;
use user_service::modules::users::{UsersController, UsersRepository, UsersService};
use uuid::Uuid;

use realtime_service::modules::broadcast::repository as redis_bridge;
use realtime_service::modules::task_events::consumer;
use realtime_service::state::AppState;

pub const EXCHANGE: &str = "taskflow.events";
pub const FRAME_TIMEOUT: Duration = Duration::from_secs(10);

pub type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// Binds an in-process gRPC server on an ephemeral port and returns its URL.
pub async fn serve<S>(svc: S) -> String
where
    S: tonic::codegen::Service<
            tonic::codegen::http::Request<tonic::body::BoxBody>,
            Response = tonic::codegen::http::Response<tonic::body::BoxBody>,
            Error = std::convert::Infallible,
        > + tonic::server::NamedService
        + Clone
        + Send
        + Sync
        + 'static,
    S::Future: Send + 'static,
{
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let incoming = TcpIncoming::from_listener(listener, true, None).unwrap();
    tokio::spawn(async move {
        Server::builder()
            .add_service(svc)
            .serve_with_incoming(incoming)
            .await
            .unwrap();
    });
    format!("http://{addr}")
}

/// Real user-service and task-service gRPC servers plus clients for seeding data.
pub struct Backends {
    pub user_url: String,
    pub task_url: String,
    pub users: UserServiceClient<Channel>,
    pub tasks: TaskServiceClient<Channel>,
    pub _amqp: Connection,
}

impl Backends {
    /// Starts both servers; tokens issued by the user server live `jwt_ttl_secs`.
    pub async fn start(jwt_ttl_secs: i64) -> Self {
        let user_db = config::env("USER_DATABASE_URL").expect("USER_DATABASE_URL");
        let task_db = config::env("TASK_DATABASE_URL").expect("TASK_DATABASE_URL");
        let amqp_url = config::env("RABBITMQ_URL").expect("RABBITMQ_URL");

        let user_pool = PgPoolOptions::new()
            .max_connections(2)
            .connect(&user_db)
            .await
            .expect("connect user db");
        let task_pool = PgPoolOptions::new()
            .max_connections(4)
            .connect(&task_db)
            .await
            .expect("connect task db");

        let amqp = Connection::connect(&amqp_url, ConnectionProperties::default())
            .await
            .expect("connect rabbitmq");
        let channel = amqp.create_channel().await.unwrap();
        channel
            .exchange_declare(
                EXCHANGE,
                ExchangeKind::Topic,
                ExchangeDeclareOptions {
                    durable: true,
                    ..Default::default()
                },
                FieldTable::default(),
            )
            .await
            .unwrap();

        let user_url = serve(UserServiceServer::new(UsersController::new(
            UsersService::new(
                UsersRepository::new(user_pool),
                AuthService::new("test-secret".into(), jwt_ttl_secs),
            ),
        )))
        .await;
        let task_url = serve(TaskServiceServer::new(TaskController::new(
            ProjectsService::new(ProjectsRepository::new(task_pool.clone())),
            TasksService::new(
                TasksRepository::new(task_pool.clone()),
                ProjectsRepository::new(task_pool),
                EventPublisher::new(channel, EXCHANGE.into()),
            ),
        )))
        .await;

        Self {
            users: UserServiceClient::connect(user_url.clone()).await.unwrap(),
            tasks: TaskServiceClient::connect(task_url.clone()).await.unwrap(),
            user_url,
            task_url,
            _amqp: amqp,
        }
    }

    /// Registers a fresh user and returns `(user_id, token)`.
    pub async fn register(&mut self) -> (String, String) {
        let r = self
            .users
            .register(RegisterRequest {
                email: format!("rt-{}@example.com", Uuid::new_v4()),
                name: "Realtime Test".into(),
                password: "secret123".into(),
            })
            .await
            .expect("register")
            .into_inner();
        (r.user.expect("user").id, r.token)
    }

    /// Creates a project owned by `owner` and returns its id.
    pub async fn project(&mut self, owner: &str) -> String {
        self.tasks
            .create_project(CreateProjectRequest {
                name: format!("rt-{}", Uuid::new_v4()),
                owner_id: owner.into(),
            })
            .await
            .expect("create project")
            .into_inner()
            .id
    }

    /// Creates a task and returns its id.
    pub async fn task(&mut self, project: &str, by: &str) -> String {
        self.tasks
            .create_task(CreateTaskRequest {
                project_id: project.into(),
                title: "t".into(),
                description: String::new(),
                created_by: by.into(),
            })
            .await
            .expect("create task")
            .into_inner()
            .id
    }
}

/// A running realtime-service app (router, Redis subscriber and RabbitMQ consumer).
pub struct App {
    pub addr: SocketAddr,
    pub stop: watch::Sender<bool>,
    consumer_task: Option<tokio::task::JoinHandle<()>>,
}

impl Drop for App {
    // Fallback when a test fails before `shutdown`: abort so the consumer does not outlive it.
    fn drop(&mut self) {
        if let Some(task) = self.consumer_task.take() {
            task.abort();
        }
    }
}

impl App {
    /// Starts an app wired to `backends`. `consume` controls whether it joins the shared queue.
    pub async fn start(backends: &Backends, consume: bool) -> Self {
        let redis_url = config::env_or("REDIS_URL", "redis://localhost:6379");
        let amqp_url = config::env("RABBITMQ_URL").expect("RABBITMQ_URL");
        let client = redis::Client::open(redis_url.clone()).unwrap();
        let publisher = ConnectionManager::new(client).await.expect("connect redis");
        let rooms = Arc::new(Mutex::new(HashMap::new()));
        let state = AppState {
            publisher,
            rooms: rooms.clone(),
            presence_ttl_secs: 30,
            users: UserServiceClient::new(
                Channel::from_shared(backends.user_url.clone())
                    .unwrap()
                    .connect_lazy(),
            ),
            tasks: TaskServiceClient::new(
                Channel::from_shared(backends.task_url.clone())
                    .unwrap()
                    .connect_lazy(),
            ),
        };

        tokio::spawn({
            let rooms = rooms.clone();
            async move {
                let _ = redis_bridge::run_subscriber(redis_url, rooms).await;
            }
        });

        // Publish probes until this app's subscriber forwards one, so no later event is lost to
        // a subscription that is not yet established.
        let probe_room = format!("probe-{}", Uuid::new_v4());
        let mut probe_rx = state.join_room(&probe_room).await;
        let channel = redis_bridge::channel(&probe_room);
        let ready = tokio::time::timeout(FRAME_TIMEOUT, async {
            loop {
                redis_bridge::publish(&state, &channel, "probe")
                    .await
                    .unwrap();
                if tokio::time::timeout(Duration::from_millis(100), probe_rx.recv())
                    .await
                    .is_ok()
                {
                    return;
                }
            }
        })
        .await;
        assert!(ready.is_ok(), "redis subscriber never became ready");

        let (stop_tx, stop_rx) = watch::channel(false);
        let consumer_task = if consume {
            let conn = messaging::connect(&amqp_url).await.expect("amqp connect");
            let channel = conn.create_channel().await.unwrap();
            // Once setup returns, the queue is declared and bound, so events are never unrouted.
            let amqp_consumer = consumer::setup(&channel).await.expect("consumer setup");
            let state = state.clone();
            Some(tokio::spawn(async move {
                let _ = consumer::process(&channel, amqp_consumer, state, stop_rx).await;
                let _ = conn.close(200, "test done").await;
            }))
        } else {
            None
        };

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let app = realtime_service::router(state);
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        Self {
            addr,
            stop: stop_tx,
            consumer_task,
        }
    }

    /// Stops the consumer after it acks any in-flight delivery, so nothing is redelivered to
    /// another test's consumer.
    pub async fn shutdown(mut self) {
        let _ = self.stop.send(true);
        if let Some(task) = self.consumer_task.take() {
            let abort = task.abort_handle();
            // A consumer that does not stop in time is aborted so it cannot take another test's deliveries.
            if tokio::time::timeout(Duration::from_secs(5), task)
                .await
                .is_err()
            {
                abort.abort();
            }
        }
    }

    /// Opens a WebSocket to `project_id` with the given extra headers.
    pub async fn connect_raw(
        &self,
        project_id: &str,
        headers: &[(&str, String)],
    ) -> Result<
        (
            Ws,
            tokio_tungstenite::tungstenite::http::Response<Option<Vec<u8>>>,
        ),
        WsError,
    > {
        let mut req = format!("ws://{}/ws?project_id={project_id}", self.addr)
            .into_client_request()
            .unwrap();
        for (k, v) in headers {
            req.headers_mut().insert(
                HeaderName::from_bytes(k.as_bytes()).unwrap(),
                HeaderValue::from_str(v).unwrap(),
            );
        }
        tokio::time::timeout(FRAME_TIMEOUT, tokio_tungstenite::connect_async(req))
            .await
            .expect("connect timed out")
    }

    /// Connects with a bearer token and waits for the join presence frame, which proves the
    /// Redis subscriber is live before any event is produced.
    pub async fn join(&self, project_id: &str, token: &str) -> Ws {
        let (mut ws, _) = self
            .connect_raw(project_id, &[("authorization", format!("Bearer {token}"))])
            .await
            .expect("ws connect");
        let frame = next_json(&mut ws).await;
        assert_eq!(frame["type"], "presence");
        assert_eq!(frame["event"], "join");
        ws
    }
}

/// Reads the next text frame as JSON, failing after `FRAME_TIMEOUT`.
pub async fn next_json(ws: &mut Ws) -> Value {
    loop {
        let msg = tokio::time::timeout(FRAME_TIMEOUT, ws.next())
            .await
            .expect("timed out waiting for a frame")
            .expect("socket closed")
            .expect("socket error");
        match msg {
            Message::Text(t) => return serde_json::from_str(&t).expect("frame is JSON"),
            Message::Ping(_) | Message::Pong(_) => {}
            other => panic!("unexpected frame: {other:?}"),
        }
    }
}

/// Next frame that is a `task_event`, skipping presence frames.
pub async fn next_task_event(ws: &mut Ws) -> Value {
    loop {
        let v = next_json(ws).await;
        if v["type"] == "task_event" {
            return v;
        }
    }
}

/// Asserts no further text frame arrives within a short window.
pub async fn assert_no_task_event(ws: &mut Ws) {
    let res = tokio::time::timeout(Duration::from_millis(800), async {
        loop {
            match ws.next().await {
                Some(Ok(Message::Text(t))) => {
                    let v: Value = serde_json::from_str(&t).unwrap();
                    if v["type"] == "task_event" {
                        return v;
                    }
                }
                Some(Ok(_)) => {}
                _ => return Value::Null,
            }
        }
    })
    .await;
    if let Ok(v) = res {
        assert!(v.is_null(), "unexpected extra task_event: {v}");
    }
}

/// HTTP status of a failed upgrade.
pub fn status_of(err: WsError) -> u16 {
    match err {
        WsError::Http(resp) => resp.status().as_u16(),
        other => panic!("expected an HTTP rejection, got {other:?}"),
    }
}
