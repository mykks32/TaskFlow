//! Integration tests for notification jobs: the worker runs in-process against real RabbitMQ
//! and Redis, with its own queue prefix, and the tests watch the `notification.*` status events.
//!
//! Requires `make up` (RabbitMQ, Redis) and the env loaded:
//!   set -a; . ./env/shared.env; set +a
//!   cargo test -p notification-worker --test jobs -- --ignored

use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use contracts::{NotificationJobEvent, NotificationStatus, TaskAssigned, TaskCreated, TaskUpdated};
use futures_util::StreamExt;
use lapin::options::{
    BasicAckOptions, BasicConsumeOptions, BasicPublishOptions, ExchangeDeclareOptions,
    QueueBindOptions, QueueDeclareOptions, QueueDeleteOptions,
};
use lapin::types::FieldTable;
use lapin::{BasicProperties, Channel, Connection, Consumer, ExchangeKind};
use notification_worker::modules::jobs::topology::delete_queues;
use notification_worker::modules::notifier::{FailFirst, LogNotifier, Notifier};
use notification_worker::{WorkerConfig, start};
use redis::aio::ConnectionManager;
use tokio::sync::watch;
use tokio::task::JoinHandle;
use uuid::Uuid;

const EVENT_TIMEOUT: Duration = Duration::from_secs(15);
const QUIET_WINDOW: Duration = Duration::from_millis(1500);

/// A worker running in-process plus a tap on the status events it publishes.
struct Harness {
    channel: Channel,
    tap: Consumer,
    tap_queue: String,
    cfg: WorkerConfig,
    stop: watch::Sender<bool>,
    handle: Option<JoinHandle<anyhow::Result<()>>>,
    // Keeps the connection alive for the duration of the test.
    _conn: Connection,
}

impl Harness {
    /// Starts a worker with a unique queue prefix and `notifier`.
    async fn start(notifier: Arc<dyn Notifier>, retry_max: u32) -> Self {
        let amqp_url = config::env("RABBITMQ_URL").expect("RABBITMQ_URL");
        let redis_url = config::env_or("REDIS_URL", "redis://localhost:6379");
        let conn = messaging::connect(&amqp_url).await.expect("amqp connect");
        let redis = ConnectionManager::new(redis::Client::open(redis_url).unwrap())
            .await
            .expect("connect redis");

        let exchange = format!("test.events.{}", Uuid::new_v4());
        let channel = conn.create_channel().await.unwrap();
        channel
            .exchange_declare(
                &exchange,
                ExchangeKind::Topic,
                ExchangeDeclareOptions {
                    durable: true,
                    ..Default::default()
                },
                FieldTable::default(),
            )
            .await
            .unwrap();

        // Exclusive auto-delete tap bound before the worker starts, so no status event is missed.
        let tap_queue = format!("test-tap-{}", Uuid::new_v4());
        channel
            .queue_declare(
                &tap_queue,
                QueueDeclareOptions {
                    exclusive: true,
                    auto_delete: true,
                    ..Default::default()
                },
                FieldTable::default(),
            )
            .await
            .unwrap();
        channel
            .queue_bind(
                &tap_queue,
                &exchange,
                contracts::routing_key::NOTIFICATION_PATTERN,
                QueueBindOptions::default(),
                FieldTable::default(),
            )
            .await
            .unwrap();
        let tap = channel
            .basic_consume(
                &tap_queue,
                &format!("tap-{}", Uuid::new_v4()),
                BasicConsumeOptions::default(),
                FieldTable::default(),
            )
            .await
            .unwrap();

        let cfg = WorkerConfig {
            retry_max,
            retry_base_ms: 50,
            queue_prefix: format!("test-{}.", Uuid::new_v4()),
            exchange,
        };
        let (stop, stop_rx) = watch::channel(false);
        let handle = start(&conn, redis, notifier, cfg.clone(), stop_rx)
            .await
            .expect("worker start");
        Self {
            channel,
            tap,
            tap_queue,
            cfg,
            stop,
            handle: Some(handle),
            _conn: conn,
        }
    }

    /// Publishes a `task.assigned` event for `task_id` and returns the exact payload bytes.
    async fn publish_assigned(&self, task_id: Uuid, project_id: Uuid, assignee: Uuid) -> Vec<u8> {
        let payload = serde_json::to_vec(&TaskAssigned {
            task_id,
            assignee_id: assignee,
            assigned_by: Uuid::new_v4(),
            project_id: Some(project_id),
            at: Utc::now(),
        })
        .unwrap();
        self.publish("task.assigned", &payload).await;
        payload
    }

    async fn publish(&self, key: &str, payload: &[u8]) {
        self.channel
            .basic_publish(
                &self.cfg.exchange,
                key,
                BasicPublishOptions::default(),
                payload,
                BasicProperties::default(),
            )
            .await
            .unwrap()
            .await
            .unwrap();
    }

    /// Next status event for `task_id`, skipping events of other producers.
    async fn next_event(&mut self, task_id: Uuid) -> NotificationJobEvent {
        tokio::time::timeout(EVENT_TIMEOUT, async {
            loop {
                let delivery = self
                    .tap
                    .next()
                    .await
                    .expect("tap closed")
                    .expect("tap error");
                delivery.ack(BasicAckOptions::default()).await.unwrap();
                let ev: NotificationJobEvent = serde_json::from_slice(&delivery.data)
                    .expect("status event is a NotificationJobEvent");
                assert_eq!(
                    delivery.routing_key.as_str(),
                    ev.status.routing_key().unwrap()
                );
                if ev.task_id == task_id {
                    return ev;
                }
            }
        })
        .await
        .expect("timed out waiting for a status event")
    }

    /// Asserts the next event is `status` for `attempt` and returns it.
    async fn expect(
        &mut self,
        task_id: Uuid,
        status: NotificationStatus,
        attempt: u32,
    ) -> NotificationJobEvent {
        let ev = self.next_event(task_id).await;
        assert_eq!(
            (ev.status, ev.attempt),
            (status, attempt),
            "unexpected event: {ev:?}"
        );
        ev
    }

    /// Asserts no event for `task_id` arrives within the quiet window.
    async fn assert_quiet(&mut self, task_id: Uuid) {
        let res = tokio::time::timeout(QUIET_WINDOW, self.next_event(task_id)).await;
        assert!(res.is_err(), "unexpected status event: {:?}", res.unwrap());
    }

    /// Stops the worker and waits for it, aborting if it hangs.
    async fn shutdown(mut self) {
        let _ = self.stop.send(true);
        if let Some(handle) = self.handle.take() {
            let abort = handle.abort_handle();
            match tokio::time::timeout(Duration::from_secs(10), handle).await {
                Ok(joined) => joined.expect("worker panicked").expect("worker failed"),
                Err(_) => {
                    abort.abort();
                    panic!("worker did not stop in time");
                }
            }
        }
        // Best-effort cleanup of the test's queues and exchange.
        let _ = delete_queues(&self.channel, &self.cfg).await;
        let _ = self
            .channel
            .queue_delete(&self.tap_queue, QueueDeleteOptions::default())
            .await;
    }
}

impl Drop for Harness {
    // Fallback when a test fails before `shutdown`: abort so the worker does not outlive it.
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

#[tokio::test]
#[ignore = "requires RabbitMQ + Redis (make up)"]
async fn job_succeeds_on_first_attempt_when_task_is_assigned() {
    let mut h = Harness::start(Arc::new(LogNotifier), 5).await;
    let (task, project, assignee) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    h.publish_assigned(task, project, assignee).await;

    let queued = h.expect(task, NotificationStatus::Queued, 1).await;
    assert_eq!(queued.project_id, project);
    assert_eq!(queued.recipient_id, assignee);
    assert_eq!(queued.kind, "task_assigned");
    assert_eq!(queued.max_attempts, 6);
    assert_eq!(queued.error, None);
    let running = h.expect(task, NotificationStatus::Running, 1).await;
    let done = h.expect(task, NotificationStatus::Succeeded, 1).await;
    assert_eq!(running.job_id, queued.job_id);
    assert_eq!(done.job_id, queued.job_id);
    assert_eq!(done.error, None);
    h.assert_quiet(task).await;
    h.shutdown().await;
}

#[tokio::test]
#[ignore = "requires RabbitMQ + Redis (make up)"]
async fn job_retries_then_succeeds_when_first_attempt_fails() {
    let mut h = Harness::start(fail_first(1), 5).await;
    let task = Uuid::new_v4();
    h.publish_assigned(task, Uuid::new_v4(), Uuid::new_v4())
        .await;

    let first = h.expect(task, NotificationStatus::Queued, 1).await;
    h.expect(task, NotificationStatus::Running, 1).await;
    let retry = h.expect(task, NotificationStatus::Queued, 2).await;
    assert_eq!(retry.error.as_deref(), Some("forced_failure"));
    h.expect(task, NotificationStatus::Running, 2).await;
    let done = h.expect(task, NotificationStatus::Succeeded, 2).await;
    assert_eq!(done.job_id, first.job_id);
    assert_eq!(retry.job_id, first.job_id);
    h.assert_quiet(task).await;
    h.shutdown().await;
}

#[tokio::test]
#[ignore = "requires RabbitMQ + Redis (make up)"]
async fn job_fails_when_every_attempt_fails_and_retries_are_exhausted() {
    let mut h = Harness::start(fail_first(99), 2).await;
    let task = Uuid::new_v4();
    h.publish_assigned(task, Uuid::new_v4(), Uuid::new_v4())
        .await;

    h.expect(task, NotificationStatus::Queued, 1).await;
    h.expect(task, NotificationStatus::Running, 1).await;
    let q2 = h.expect(task, NotificationStatus::Queued, 2).await;
    assert_eq!(q2.error.as_deref(), Some("forced_failure"));
    h.expect(task, NotificationStatus::Running, 2).await;
    let q3 = h.expect(task, NotificationStatus::Queued, 3).await;
    assert_eq!(q3.error.as_deref(), Some("forced_failure"));
    h.expect(task, NotificationStatus::Running, 3).await;
    let failed = h.expect(task, NotificationStatus::Failed, 3).await;
    assert_eq!(failed.max_attempts, 3);
    assert_eq!(failed.error.as_deref(), Some("forced_failure"));
    h.assert_quiet(task).await;
    h.shutdown().await;
}

#[tokio::test]
#[ignore = "requires RabbitMQ + Redis (make up)"]
async fn one_job_runs_when_the_same_event_is_delivered_twice() {
    let mut h = Harness::start(Arc::new(LogNotifier), 5).await;
    let (task, project, assignee) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    let payload = h.publish_assigned(task, project, assignee).await;
    h.publish("task.assigned", &payload).await;

    let queued = h.expect(task, NotificationStatus::Queued, 1).await;
    h.expect(task, NotificationStatus::Running, 1).await;
    let done = h.expect(task, NotificationStatus::Succeeded, 1).await;
    assert_eq!(done.job_id, queued.job_id);
    h.assert_quiet(task).await;
    h.shutdown().await;
}

#[tokio::test]
#[ignore = "requires RabbitMQ + Redis (make up)"]
async fn no_job_is_created_when_task_is_created_or_updated() {
    let mut h = Harness::start(Arc::new(LogNotifier), 5).await;
    let (task, project) = (Uuid::new_v4(), Uuid::new_v4());
    let created = serde_json::to_vec(&TaskCreated {
        task_id: task,
        project_id: project,
        created_by: Uuid::new_v4(),
        at: Utc::now(),
    })
    .unwrap();
    let updated = serde_json::to_vec(&TaskUpdated {
        task_id: task,
        updated_by: Uuid::new_v4(),
        project_id: Some(project),
        at: Utc::now(),
    })
    .unwrap();
    h.publish("task.created", &created).await;
    h.publish("task.updated", &updated).await;

    h.assert_quiet(task).await;
    h.shutdown().await;
}
