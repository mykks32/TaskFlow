//! End-to-end gRPC test for the task service (projects, tasks, assignment,
//! cursor pagination, events).
//!
//! Requires Postgres + RabbitMQ (`make up`). Ignored by default; run with:
//!   cargo test -p task-service -- --ignored

use std::time::Duration;

use contracts::task::v1::{
    AssignTaskRequest, CreateProjectRequest, CreateTaskRequest, ListTasksRequest,
    UpdateTaskRequest, task_service_client::TaskServiceClient,
    task_service_server::TaskServiceServer,
};
use lapin::options::ExchangeDeclareOptions;
use lapin::types::FieldTable;
use lapin::{Connection, ConnectionProperties, ExchangeKind};
use sqlx::postgres::PgPoolOptions;
use task_service::modules::events::EventPublisher;
use task_service::modules::grpc::TaskController;
use task_service::modules::projects::{ProjectsRepository, ProjectsService};
use task_service::modules::tasks::{TasksRepository, TasksService};
use tonic::transport::Server;

/// Drives the full gRPC surface against real Postgres and RabbitMQ: create a project and
/// three tasks, page through them with a cursor, update, reject a bad status, and assign.
#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn project_task_flow_with_pagination() {
    // Defaults match the local `make up` stack; override via env in CI.
    let db = std::env::var("TASK_DATABASE_URL")
        .unwrap_or_else(|_| "postgres://taskflow:taskflow@localhost:5432/taskflow_tasks".into());
    let amqp = std::env::var("RABBITMQ_URL")
        .unwrap_or_else(|_| "amqp://taskflow:taskflow@localhost:5672/%2f".into());

    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&db)
        .await
        .expect("connect postgres");
    sqlx::migrate!("./migrations").run(&pool).await.unwrap();

    let conn = Connection::connect(&amqp, ConnectionProperties::default())
        .await
        .expect("connect rabbitmq");
    let channel = conn.create_channel().await.unwrap();
    channel
        .exchange_declare(
            "taskflow.events",
            ExchangeKind::Topic,
            ExchangeDeclareOptions {
                durable: true,
                ..Default::default()
            },
            FieldTable::default(),
        )
        .await
        .unwrap();
    let events = EventPublisher::new(channel, "taskflow.events".into());

    let controller = TaskController::new(
        ProjectsService::new(ProjectsRepository::new(pool.clone())),
        TasksService::new(
            TasksRepository::new(pool.clone()),
            ProjectsRepository::new(pool),
            events,
        ),
    );
    // Fixed test port; the server runs in the background for the rest of the test.
    let addr = "127.0.0.1:50262".parse().unwrap();
    tokio::spawn(async move {
        Server::builder()
            .add_service(TaskServiceServer::new(controller))
            .serve(addr)
            .await
            .unwrap();
    });
    // Give the server a moment to bind before the client connects.
    tokio::time::sleep(Duration::from_millis(300)).await;

    let mut client = TaskServiceClient::connect("http://127.0.0.1:50262")
        .await
        .expect("connect client");

    let owner = uuid::Uuid::new_v4().to_string();

    // Create a project + 3 tasks.
    let project = client
        .create_project(CreateProjectRequest {
            name: "Sprint".into(),
            owner_id: owner.clone(),
        })
        .await
        .unwrap()
        .into_inner();
    assert!(!project.id.is_empty());

    for i in 0..3 {
        client
            .create_task(CreateTaskRequest {
                project_id: project.id.clone(),
                title: format!("Task {i}"),
                description: String::new(),
                created_by: owner.clone(),
            })
            .await
            .unwrap();
    }

    // Page 1 (first=2) returns 2 tasks, more to come.
    let p1 = client
        .list_tasks(ListTasksRequest {
            project_id: project.id.clone(),
            first: 2,
            after: String::new(),
            caller_id: owner.clone(),
        })
        .await
        .unwrap()
        .into_inner();
    assert_eq!(p1.tasks.len(), 2);
    let pi1 = p1.page_info.unwrap();
    assert!(pi1.has_next_page);
    assert!(!pi1.has_previous_page);

    // Page 2 (after end_cursor) returns the remaining 1 task.
    let p2 = client
        .list_tasks(ListTasksRequest {
            project_id: project.id.clone(),
            first: 2,
            after: pi1.end_cursor,
            caller_id: owner.clone(),
        })
        .await
        .unwrap()
        .into_inner();
    assert_eq!(p2.tasks.len(), 1);
    let pi2 = p2.page_info.unwrap();
    assert!(!pi2.has_next_page);
    assert!(pi2.has_previous_page);

    // Update a task.
    let task_id = p1.tasks[0].id.clone();
    let updated = client
        .update_task(UpdateTaskRequest {
            id: task_id.clone(),
            title: "Renamed".into(),
            description: "d".into(),
            status: "in_progress".into(),
            updated_by: owner.clone(),
        })
        .await
        .unwrap()
        .into_inner();
    assert_eq!(updated.status, "in_progress");
    assert_eq!(updated.title, "Renamed");

    // An invalid status must be rejected.
    let bad = client
        .update_task(UpdateTaskRequest {
            id: task_id.clone(),
            title: "x".into(),
            description: String::new(),
            status: "nope".into(),
            updated_by: owner.clone(),
        })
        .await;
    assert!(bad.is_err());

    // Assign a task.
    let assignee = uuid::Uuid::new_v4().to_string();
    let assigned = client
        .assign_task(AssignTaskRequest {
            id: task_id,
            assignee_id: assignee.clone(),
            assigned_by: owner,
        })
        .await
        .unwrap()
        .into_inner();
    assert_eq!(assigned.assignee_id, assignee);
}
