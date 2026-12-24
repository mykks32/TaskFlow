//! Integration tests for live notification job status in project rooms.
//!
//! Starts the in-process backends and realtime app from `common`, plus a notification-worker
//! with its own queue prefix, then watches the WebSocket frames after a task is assigned.
//!
//! Requires the docker realtime-service container to be rebuilt with the `notification.#`
//! binding (the old one drops notification frames from the shared queue) and the docker
//! notification-worker container to be stopped (it would compete for `task.assigned` events).
//! The tests share one queue and one exchange, so they are serialized with a mutex.
//!
//! Requires `make up` (Postgres, Redis, RabbitMQ) with migrated databases and the env loaded:
//!   set -a; . ./env/shared.env; . ./env/user-service.env; . ./env/task-service.env; set +a
//!   cargo test -p realtime-service --test notification_jobs -- --ignored

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::*;
use contracts::task::v1::AssignTaskRequest;
use notification_worker::modules::jobs::topology::delete_queues;
use notification_worker::modules::notifier::{FailFirst, LogNotifier, Notifier};
use notification_worker::{WorkerConfig, start};
use redis::aio::ConnectionManager;
use serde_json::Value;
use tokio::sync::{Mutex, watch};
use tokio::task::JoinHandle;
use uuid::Uuid;

/// Serializes the tests that depend on the shared `taskflow.events` exchange.
static SERIAL: Mutex<()> = Mutex::const_new(());

/// A notification-worker running in-process.
struct Worker {
    cfg: WorkerConfig,
    stop: watch::Sender<bool>,
    handle: Option<JoinHandle<anyhow::Result<()>>>,
    _conn: lapin::Connection,
}

impl Worker {
    async fn start(notifier: Arc<dyn Notifier>, retry_max: u32) -> Self {
        let amqp_url = config::env("RABBITMQ_URL").expect("RABBITMQ_URL");
        let redis_url = config::env_or("REDIS_URL", "redis://localhost:6379");
        let conn = messaging::connect(&amqp_url).await.expect("amqp connect");
        let redis = ConnectionManager::new(redis::Client::open(redis_url).unwrap())
            .await
            .expect("connect redis");
        let cfg = WorkerConfig {
            retry_max,
            retry_base_ms: 50,
            queue_prefix: format!("test-{}.", Uuid::new_v4()),
            exchange: WorkerConfig::default().exchange,
        };
        let (stop, stop_rx) = watch::channel(false);
        let handle = start(&conn, redis, notifier, cfg.clone(), stop_rx)
            .await
            .expect("worker start");
        Self {
            cfg,
            stop,
            handle: Some(handle),
            _conn: conn,
        }
    }

    async fn shutdown(mut self) {
        let _ = self.stop.send(true);
        if let Some(handle) = self.handle.take() {
            let abort = handle.abort_handle();
            if tokio::time::timeout(Duration::from_secs(10), handle)
                .await
                .is_err()
            {
                abort.abort();
            }
        }
        // Best-effort cleanup of the test-scoped queues.
        if let Ok(channel) = self._conn.create_channel().await {
            let _ = delete_queues(&channel, &self.cfg).await;
        }
    }
}

impl Drop for Worker {
    // Fallback when a test fails before `shutdown`.
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take() {
            handle.abort();
        }
    }
}

fn fail_first(n: u32) -> Arc<dyn Notifier> {
    Arc::new(FailFirst {
        inner: Arc::new(LogNotifier),
        n,
    })
}

/// Lifecycle rank of a status within one attempt, used to order frames like a client would.
fn status_rank(status: &str) -> u8 {
    match status {
        "queued" => 0,
        "running" => 1,
        _ => 2,
    }
}

/// Reads frames until `task.assigned` and a terminal notification for `task` have both arrived.
///
/// Frames from several realtime instances sharing one queue can arrive in any order, so nothing
/// is dropped: every notification frame for `task` is kept and returned ordered by
/// (`attempt`, lifecycle step), with `at` checked to agree with that order.
async fn collect_job_frames(ws: &mut Ws, task: &str) -> Vec<Value> {
    let mut assigned = false;
    let mut frames: Vec<Value> = Vec::new();
    loop {
        let v = next_json(ws).await;
        if v["data"]["task_id"] != task {
            continue;
        }
        if v["type"] == "task_event" && v["event"] == "task.assigned" {
            assigned = true;
        } else if v["type"] == "notification_event" {
            frames.push(v);
        }
        let done = frames
            .iter()
            .any(|f| matches!(f["data"]["status"].as_str(), Some("succeeded" | "failed")));
        if assigned && done {
            break;
        }
    }
    // Earlier frames routed through another realtime instance may still be in flight.
    let _ = tokio::time::timeout(Duration::from_millis(1500), async {
        loop {
            let v = next_json(ws).await;
            if v["type"] == "notification_event" && v["data"]["task_id"] == task {
                frames.push(v);
            }
        }
    })
    .await;
    frames.sort_by_key(|f| {
        (
            f["data"]["attempt"].as_u64().unwrap(),
            status_rank(f["data"]["status"].as_str().unwrap()),
        )
    });
    let times: Vec<chrono::DateTime<chrono::Utc>> = frames
        .iter()
        .map(|f| f["data"]["at"].as_str().unwrap().parse().unwrap())
        .collect();
    assert!(
        times.windows(2).all(|w| w[0] <= w[1]),
        "`at` must agree with lifecycle order"
    );
    frames
}

/// Creates a task in `project` and assigns it to a fresh user; returns the task id.
async fn assign(b: &mut Backends, owner: &str, project: &str) -> String {
    let task = b.task(project, owner).await;
    b.tasks
        .assign_task(AssignTaskRequest {
            id: task.clone(),
            assignee_id: Uuid::new_v4().to_string(),
            assigned_by: owner.into(),
        })
        .await
        .unwrap();
    task
}

#[tokio::test]
#[ignore = "requires Postgres + Redis + RabbitMQ (make up)"]
async fn job_status_frames_reach_room_when_task_is_assigned() {
    let _serial = SERIAL.lock().await;
    let mut b = Backends::start(3600).await;
    let app = App::start(&b, true).await;
    let worker = Worker::start(Arc::new(LogNotifier), 5).await;
    let (owner, token) = b.register().await;
    let project = b.project(&owner).await;
    let mut ws = app.join(&project, &token).await;

    let task = assign(&mut b, &owner, &project).await;

    let frames = collect_job_frames(&mut ws, &task).await;
    assert_eq!(frames.len(), 3, "frames: {frames:?}");
    let mut seen = Vec::new();
    for (f, want) in frames.iter().zip(["queued", "running", "succeeded"]) {
        assert_eq!(f["room"], format!("project:{project}"));
        assert_eq!(f["event"], format!("notification.{want}"));
        assert_eq!(f["data"]["status"], want);
        assert_eq!(f["data"]["task_id"], task);
        assert_eq!(f["data"]["project_id"], project);
        seen.push(f["data"]["job_id"].clone());
    }
    assert!(seen.windows(2).all(|w| w[0] == w[1]));
    worker.shutdown().await;
    app.shutdown().await;
}

#[tokio::test]
#[ignore = "requires Postgres + Redis + RabbitMQ (make up)"]
async fn job_ends_failed_in_room_when_every_attempt_fails() {
    let _serial = SERIAL.lock().await;
    let mut b = Backends::start(3600).await;
    let app = App::start(&b, true).await;
    let worker = Worker::start(fail_first(99), 1).await;
    let (owner, token) = b.register().await;
    let project = b.project(&owner).await;
    let mut ws = app.join(&project, &token).await;

    let task = assign(&mut b, &owner, &project).await;

    let frames = collect_job_frames(&mut ws, &task).await;
    let statuses: Vec<(String, u64)> = frames
        .iter()
        .map(|f| {
            (
                f["data"]["status"].as_str().unwrap().to_string(),
                f["data"]["attempt"].as_u64().unwrap(),
            )
        })
        .collect();
    let last = frames.last().unwrap();
    assert_eq!(last["event"], "notification.failed");
    assert_eq!(last["data"]["error"], "forced_failure");
    assert_eq!(
        statuses,
        [
            ("queued".to_string(), 1),
            ("running".to_string(), 1),
            ("queued".to_string(), 2),
            ("running".to_string(), 2),
            ("failed".to_string(), 2),
        ]
    );
    worker.shutdown().await;
    app.shutdown().await;
}

#[tokio::test]
#[ignore = "requires Postgres + Redis + RabbitMQ (make up)"]
async fn connect_returns_403_when_user_has_no_access_to_project_with_notifications() {
    let mut b = Backends::start(3600).await;
    let app = App::start(&b, true).await;
    let (owner, _) = b.register().await;
    let (_stranger, stranger_token) = b.register().await;
    let project = b.project(&owner).await;

    let err = app
        .connect_raw(
            &project,
            &[("authorization", format!("Bearer {stranger_token}"))],
        )
        .await
        .expect_err("stranger must be rejected");
    match err {
        tokio_tungstenite::tungstenite::Error::Http(resp) => {
            assert_eq!(resp.status().as_u16(), 403)
        }
        other => panic!("expected an HTTP rejection, got {other:?}"),
    }
    app.shutdown().await;
}
