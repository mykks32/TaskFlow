//! Integration tests for authenticated project rooms and task-event delivery.
//!
//! Each test starts real user-service and task-service gRPC servers in-process (ephemeral
//! ports, real Postgres and RabbitMQ) plus one or more realtime-service apps (real Redis,
//! shared RabbitMQ queue), then talks to the apps over real WebSockets.
//!
//! Requires `make up` (Postgres, Redis, RabbitMQ) with migrated databases and the env loaded:
//!   set -a; . ./env/shared.env; . ./env/user-service.env; . ./env/task-service.env; set +a
//!   cargo test -p realtime-service --test task_events -- --ignored

mod common;

use common::*;
use contracts::task::v1::{AssignTaskRequest, UpdateTaskRequest};
use futures_util::StreamExt;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use uuid::Uuid;

#[tokio::test]
#[ignore = "requires Postgres + Redis + RabbitMQ (make up)"]
async fn task_events_reach_project_room_when_tasks_change() {
    let mut b = Backends::start(3600).await;
    let app = App::start(&b, true).await;
    let (owner, token) = b.register().await;
    let project = b.project(&owner).await;
    let mut ws = app.join(&project, &token).await;

    let task = b.task(&project, &owner).await;
    let created = next_task_event(&mut ws).await;
    assert_eq!(created["event"], "task.created");
    assert_eq!(created["room"], format!("project:{project}"));
    assert_eq!(created["data"]["task_id"], task);
    assert_eq!(created["data"]["project_id"], project);

    b.tasks
        .update_task(UpdateTaskRequest {
            id: task.clone(),
            title: "t2".into(),
            description: String::new(),
            status: "done".into(),
            updated_by: owner.clone(),
        })
        .await
        .unwrap();
    let updated = next_task_event(&mut ws).await;
    assert_eq!(updated["event"], "task.updated");
    assert_eq!(updated["data"]["task_id"], task);
    assert_eq!(updated["data"]["project_id"], project);

    b.tasks
        .assign_task(AssignTaskRequest {
            id: task.clone(),
            assignee_id: Uuid::new_v4().to_string(),
            assigned_by: owner,
        })
        .await
        .unwrap();
    let assigned = next_task_event(&mut ws).await;
    assert_eq!(assigned["event"], "task.assigned");
    assert_eq!(assigned["data"]["task_id"], task);
    assert_eq!(assigned["data"]["project_id"], project);

    assert_no_task_event(&mut ws).await;
    app.shutdown().await;
}

#[tokio::test]
#[ignore = "requires Postgres + Redis + RabbitMQ (make up)"]
async fn events_stay_in_their_project_room_when_another_project_changes() {
    let mut b = Backends::start(3600).await;
    let app = App::start(&b, true).await;
    let (owner_a, token_a) = b.register().await;
    let (owner_b, _token_b) = b.register().await;
    let project_a = b.project(&owner_a).await;
    let project_b = b.project(&owner_b).await;
    let mut ws_a = app.join(&project_a, &token_a).await;

    b.task(&project_b, &owner_b).await;
    let task_a = b.task(&project_a, &owner_a).await;

    let ev = next_task_event(&mut ws_a).await;
    assert_eq!(ev["data"]["task_id"], task_a);
    assert_no_task_event(&mut ws_a).await;
    app.shutdown().await;
}

#[tokio::test]
#[ignore = "requires Postgres + Redis + RabbitMQ (make up)"]
async fn assignee_receives_events_when_assigned_to_a_task_in_the_project() {
    let mut b = Backends::start(3600).await;
    let app = App::start(&b, true).await;
    let (owner, _owner_token) = b.register().await;
    let (assignee, assignee_token) = b.register().await;
    let project = b.project(&owner).await;
    let task = b.task(&project, &owner).await;
    b.tasks
        .assign_task(AssignTaskRequest {
            id: task,
            assignee_id: assignee,
            assigned_by: owner.clone(),
        })
        .await
        .unwrap();

    let mut ws = app.join(&project, &assignee_token).await;
    let new_task = b.task(&project, &owner).await;
    // Events from the setup above may still be in flight; wait for the new task's own event.
    let ev = loop {
        let ev = next_task_event(&mut ws).await;
        if ev["data"]["task_id"] == new_task {
            break ev;
        }
    };
    assert_eq!(ev["event"], "task.created");
    app.shutdown().await;
}

#[tokio::test]
#[ignore = "requires Postgres + Redis + RabbitMQ (make up)"]
async fn connect_returns_401_when_token_is_missing() {
    let mut b = Backends::start(3600).await;
    let app = App::start(&b, false).await;
    let (owner, _t) = b.register().await;
    let project = b.project(&owner).await;
    let err = app.connect_raw(&project, &[]).await.unwrap_err();
    assert_eq!(status_of(err), 401);
}

#[tokio::test]
#[ignore = "requires Postgres + Redis + RabbitMQ (make up)"]
async fn connect_returns_401_when_token_is_invalid() {
    let mut b = Backends::start(3600).await;
    let app = App::start(&b, false).await;
    let (owner, _t) = b.register().await;
    let project = b.project(&owner).await;
    let err = app
        .connect_raw(
            &project,
            &[("authorization", "Bearer not.a.jwt".to_string())],
        )
        .await
        .unwrap_err();
    assert_eq!(status_of(err), 401);
}

#[tokio::test]
#[ignore = "requires Postgres + Redis + RabbitMQ (make up)"]
async fn connect_returns_401_when_token_is_only_in_query_string() {
    let mut b = Backends::start(3600).await;
    let app = App::start(&b, false).await;
    let (owner, token) = b.register().await;
    let project = b.project(&owner).await;
    let url = format!("ws://{}/ws?project_id={project}&token={token}", app.addr);
    let err = tokio_tungstenite::connect_async(url).await.unwrap_err();
    assert_eq!(status_of(err), 401);
}

#[tokio::test]
#[ignore = "requires Postgres + Redis + RabbitMQ (make up)"]
async fn connect_returns_403_when_user_has_no_access_to_project() {
    let mut b = Backends::start(3600).await;
    let app = App::start(&b, false).await;
    let (owner, _t) = b.register().await;
    let (_stranger, stranger_token) = b.register().await;
    let project = b.project(&owner).await;
    let err = app
        .connect_raw(
            &project,
            &[("authorization", format!("Bearer {stranger_token}"))],
        )
        .await
        .unwrap_err();
    assert_eq!(status_of(err), 403);
}

#[tokio::test]
#[ignore = "requires Postgres + Redis + RabbitMQ (make up)"]
async fn connect_returns_403_when_project_does_not_exist() {
    let mut b = Backends::start(3600).await;
    let app = App::start(&b, false).await;
    let (_user, token) = b.register().await;
    let err = app
        .connect_raw(
            &Uuid::new_v4().to_string(),
            &[("authorization", format!("Bearer {token}"))],
        )
        .await
        .unwrap_err();
    assert_eq!(status_of(err), 403);
}

#[tokio::test]
#[ignore = "requires Postgres + Redis + RabbitMQ (make up)"]
async fn connect_returns_400_when_project_id_is_malformed() {
    let mut b = Backends::start(3600).await;
    let app = App::start(&b, false).await;
    let (_user, token) = b.register().await;
    let err = app
        .connect_raw(
            "not-a-uuid",
            &[("authorization", format!("Bearer {token}"))],
        )
        .await
        .unwrap_err();
    assert_eq!(status_of(err), 400);
}

#[tokio::test]
#[ignore = "requires Postgres + Redis + RabbitMQ (make up)"]
async fn connect_returns_503_when_task_service_is_unreachable() {
    let mut b = Backends::start(3600).await;
    let (owner, token) = b.register().await;
    let project = b.project(&owner).await;
    // Same user-service, but the task-service address has nothing listening.
    b.task_url = "http://127.0.0.1:1".into();
    let app = App::start(&b, false).await;
    let err = app
        .connect_raw(&project, &[("authorization", format!("Bearer {token}"))])
        .await
        .unwrap_err();
    assert_eq!(status_of(err), 503);
}

#[tokio::test]
#[ignore = "requires Postgres + Redis + RabbitMQ (make up)"]
async fn connect_echoes_bearer_subprotocol_when_token_is_in_subprotocol_header() {
    let mut b = Backends::start(3600).await;
    let app = App::start(&b, true).await;
    let (owner, token) = b.register().await;
    let project = b.project(&owner).await;

    let (mut ws, resp) = app
        .connect_raw(
            &project,
            &[("sec-websocket-protocol", format!("bearer, {token}"))],
        )
        .await
        .expect("ws connect");
    assert_eq!(
        resp.headers().get("sec-websocket-protocol").unwrap(),
        "bearer"
    );
    let join = next_json(&mut ws).await;
    assert_eq!(join["event"], "join");

    let task = b.task(&project, &owner).await;
    let ev = next_task_event(&mut ws).await;
    assert_eq!(ev["data"]["task_id"], task);
    app.shutdown().await;
}

#[tokio::test]
#[ignore = "requires Postgres + Redis + RabbitMQ (make up)"]
async fn client_messages_are_ignored_when_room_is_push_only() {
    let mut b = Backends::start(3600).await;
    let app = App::start(&b, true).await;
    let (owner, token) = b.register().await;
    let project = b.project(&owner).await;
    let mut ws = app.join(&project, &token).await;
    let mut other = app.join(&project, &token).await;
    // Drain the second client's join announcement on the first socket.
    assert_eq!(next_json(&mut ws).await["event"], "join");

    futures_util::SinkExt::send(&mut ws, Message::Text("hello room".into()))
        .await
        .unwrap();
    let task = b.task(&project, &owner).await;
    // The first thing the other client sees is the task event, not the chat text.
    let ev = next_json(&mut other).await;
    assert_eq!(ev["type"], "task_event");
    assert_eq!(ev["data"]["task_id"], task);
    app.shutdown().await;
}

#[tokio::test]
#[ignore = "requires Postgres + Redis + RabbitMQ (make up)"]
async fn presence_is_announced_when_clients_join_and_leave_project_room() {
    let mut b = Backends::start(3600).await;
    let app = App::start(&b, false).await;
    let (owner, token) = b.register().await;
    let project = b.project(&owner).await;
    let room = format!("project:{project}");

    let mut first = app.join(&project, &token).await;
    let (mut second, _) = app
        .connect_raw(&project, &[("authorization", format!("Bearer {token}"))])
        .await
        .expect("ws connect");

    let join = next_json(&mut first).await;
    assert_eq!(join["type"], "presence");
    assert_eq!(join["event"], "join");
    assert_eq!(join["room"], room);
    assert_eq!(join["clients"], 2);

    futures_util::SinkExt::close(&mut second).await.unwrap();
    let leave = loop {
        let v = next_json(&mut first).await;
        if v["event"] == "leave" {
            break v;
        }
    };
    assert_eq!(leave["room"], room);
    assert_eq!(leave["clients"], 1);
}

#[tokio::test]
#[ignore = "requires Postgres + Redis + RabbitMQ (make up)"]
async fn socket_closes_with_4001_when_token_expires() {
    // Tokens live 2 seconds.
    let mut b = Backends::start(2).await;
    let app = App::start(&b, false).await;
    let (owner, token) = b.register().await;
    let project = b.project(&owner).await;
    let mut ws = app.join(&project, &token).await;

    let close = loop {
        let msg = tokio::time::timeout(FRAME_TIMEOUT, ws.next())
            .await
            .expect("no close within timeout")
            .expect("stream ended without close")
            .expect("socket error");
        if let Message::Close(frame) = msg {
            break frame.expect("close frame has a code");
        }
    };
    assert_eq!(close.code, CloseCode::Library(4001));
}

#[tokio::test]
#[ignore = "requires Postgres + Redis + RabbitMQ (make up)"]
async fn each_instance_delivers_event_once_when_two_instances_share_queue_and_redis() {
    let mut b = Backends::start(3600).await;
    // Both instances compete for the shared queue; Redis fans every event out to both.
    let app_a = App::start(&b, true).await;
    let app_b = App::start(&b, true).await;
    let (owner, token) = b.register().await;
    let project = b.project(&owner).await;
    let mut ws_a = app_a.join(&project, &token).await;
    let mut ws_b = app_b.join(&project, &token).await;

    let mut tasks = Vec::new();
    for _ in 0..3 {
        tasks.push(b.task(&project, &owner).await);
    }

    for ws in [&mut ws_a, &mut ws_b] {
        let mut seen = Vec::new();
        for _ in 0..3 {
            let ev = next_task_event(ws).await;
            assert_eq!(ev["event"], "task.created");
            seen.push(ev["data"]["task_id"].as_str().unwrap().to_string());
        }
        seen.sort();
        let mut want = tasks.clone();
        want.sort();
        assert_eq!(seen, want);
        assert_no_task_event(ws).await;
    }
    app_a.shutdown().await;
    app_b.shutdown().await;
}

#[tokio::test]
#[ignore = "requires Postgres + Redis + RabbitMQ (make up)"]
async fn connect_returns_401_when_token_is_expired_within_leeway() {
    // Tokens are issued already 5 seconds past `exp`; user-service still accepts them (60s leeway).
    let mut b = Backends::start(-5).await;
    let app = App::start(&b, false).await;
    let (owner, token) = b.register().await;
    let project = b.project(&owner).await;
    let err = app
        .connect_raw(&project, &[("authorization", format!("Bearer {token}"))])
        .await
        .unwrap_err();
    assert_eq!(status_of(err), 401);
}
