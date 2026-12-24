//! Shared harness for the task-service integration tests: real Postgres, real RabbitMQ and an
//! in-process gRPC server on an ephemeral port.

use std::time::{Duration, Instant};

use contracts::task::v1::{
    CreateProjectRequest, CreateTaskRequest, task_service_client::TaskServiceClient,
    task_service_server::TaskServiceServer,
};
use lapin::options::{
    BasicAckOptions, BasicGetOptions, ExchangeDeclareOptions, QueueBindOptions, QueueDeclareOptions,
};
use lapin::types::FieldTable;
use lapin::{Channel, Connection, ConnectionProperties, ExchangeKind};
use sqlx::postgres::PgPoolOptions;
use task_service::modules::events::EventPublisher;
use task_service::modules::grpc::TaskController;
use task_service::modules::projects::{ProjectsRepository, ProjectsService};
use task_service::modules::tasks::{TasksRepository, TasksService};
use tonic::transport::Channel as GrpcChannel;
use tonic::transport::Server;
use tonic::transport::server::TcpIncoming;

const EXCHANGE: &str = "taskflow.events";

/// A running server plus a client and a queue that captures every `task.#` event.
pub struct Harness {
    pub client: TaskServiceClient<GrpcChannel>,
    events: Channel,
    queue: String,
    _conn: Connection,
}

/// A received event: routing key and decoded JSON body.
pub struct Event {
    pub routing_key: String,
    pub body: serde_json::Value,
}

impl Harness {
    /// Connects to infra using the same env vars as the service and starts the gRPC server on 127.0.0.1:0.
    pub async fn start() -> Self {
        let db = config::env("TASK_DATABASE_URL").expect("TASK_DATABASE_URL");
        let amqp = config::env("RABBITMQ_URL").expect("RABBITMQ_URL");

        let pool = PgPoolOptions::new()
            .max_connections(4)
            .connect(&db)
            .await
            .expect("connect postgres");
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();

        let conn = Connection::connect(&amqp, ConnectionProperties::default())
            .await
            .expect("connect rabbitmq");
        let publish_channel = conn.create_channel().await.unwrap();
        publish_channel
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

        // Bind an exclusive, auto-deleted queue before any action so no event is missed.
        let events = conn.create_channel().await.unwrap();
        let queue = events
            .queue_declare(
                "",
                QueueDeclareOptions {
                    exclusive: true,
                    auto_delete: true,
                    ..Default::default()
                },
                FieldTable::default(),
            )
            .await
            .unwrap()
            .name()
            .as_str()
            .to_string();
        events
            .queue_bind(
                &queue,
                EXCHANGE,
                "task.#",
                QueueBindOptions::default(),
                FieldTable::default(),
            )
            .await
            .unwrap();

        let controller = TaskController::new(
            ProjectsService::new(ProjectsRepository::new(pool.clone())),
            TasksService::new(
                TasksRepository::new(pool.clone()),
                ProjectsRepository::new(pool),
                EventPublisher::new(publish_channel, EXCHANGE.into()),
            ),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let incoming = TcpIncoming::from_listener(listener, true, None).unwrap();
        tokio::spawn(async move {
            Server::builder()
                .add_service(TaskServiceServer::new(controller))
                .serve_with_incoming(incoming)
                .await
                .unwrap();
        });

        let client = TaskServiceClient::connect(format!("http://{addr}"))
            .await
            .expect("connect client");
        Self {
            client,
            events,
            queue,
            _conn: conn,
        }
    }

    /// Creates a project and returns `(project_id, owner_id)`.
    pub async fn project(&mut self) -> (String, String) {
        let owner = uuid::Uuid::new_v4().to_string();
        let p = self
            .client
            .create_project(CreateProjectRequest {
                name: "Test project".into(),
                owner_id: owner.clone(),
            })
            .await
            .unwrap()
            .into_inner();
        (p.id, owner)
    }

    /// Creates a task titled `title` and returns its id.
    pub async fn task(&mut self, project_id: &str, owner: &str, title: &str) -> String {
        self.client
            .create_task(CreateTaskRequest {
                project_id: project_id.into(),
                title: title.into(),
                description: String::new(),
                created_by: owner.into(),
            })
            .await
            .unwrap()
            .into_inner()
            .id
    }

    /// Waits up to 10 seconds for the event whose body has `task_id` and the given routing key.
    /// Events for other tasks (from parallel tests) are skipped.
    pub async fn event_for(&self, task_id: &str, routing_key: &str) -> Event {
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            let msg = self
                .events
                .basic_get(&self.queue, BasicGetOptions::default())
                .await
                .unwrap();
            match msg {
                Some(m) => {
                    m.delivery.ack(BasicAckOptions::default()).await.unwrap();
                    let body: serde_json::Value =
                        serde_json::from_slice(&m.delivery.data).expect("event is JSON");
                    let key = m.delivery.routing_key.to_string();
                    if body["task_id"] == task_id && key == routing_key {
                        return Event {
                            routing_key: key,
                            body,
                        };
                    }
                }
                None => tokio::time::sleep(Duration::from_millis(25)).await,
            }
        }
        panic!("no {routing_key} event for task {task_id} within 10s");
    }
}
