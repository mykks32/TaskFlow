//! Integration test: the task-service event publisher survives a dropped broker connection.
//!
//! Needs RabbitMQ with the management plugin (`make up`). The publisher's connection is closed
//! through the management HTTP API, which is what a broker restart or maintenance does to a client.

use std::time::{Duration, Instant};

use contracts::{TaskCreated, routing_key};
use lapin::options::{
    BasicAckOptions, BasicGetOptions, ExchangeDeclareOptions, ExchangeDeleteOptions,
    QueueBindOptions, QueueDeclareOptions,
};
use lapin::types::FieldTable;
use lapin::{Channel, Connection, ConnectionProperties, ExchangeKind};
use task_service::modules::events::{EventPublisher, ExchangeOptions};
use uuid::Uuid;

/// Builds the publisher under test on a connection named `conn_name`, publishing to `exchange`.
///
/// This is the only place that depends on how `EventPublisher` is constructed.
async fn make_publisher(amqp_url: &str, exchange: &str, conn_name: &str) -> EventPublisher {
    EventPublisher::connect(
        amqp_url,
        exchange,
        ExchangeOptions {
            durable: false,
            auto_delete: true,
        },
        conn_name,
    )
    .await
    .expect("connect publisher")
}

/// Connects a consumer, declares the test exchange and binds a fresh queue to it with `task.#`.
///
/// Call this before `make_publisher`: the exchange is bound as soon as it exists, so a panic later
/// in the test still lets RabbitMQ auto-delete it, and a panic here leaves nothing behind.
async fn bound_queue(amqp_url: &str, exchange: &str) -> (Connection, Channel, String) {
    let conn = Connection::connect(amqp_url, ConnectionProperties::default())
        .await
        .expect("connect consumer");
    let channel = conn.create_channel().await.expect("consumer channel");
    let queue = channel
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
        .expect("declare queue")
        .name()
        .as_str()
        .to_string();
    // Same options as `make_publisher`, so its own declare is a no-op.
    channel
        .exchange_declare(
            exchange,
            ExchangeKind::Topic,
            ExchangeDeclareOptions {
                durable: false,
                auto_delete: true,
                ..Default::default()
            },
            FieldTable::default(),
        )
        .await
        .expect("declare exchange");
    channel
        .queue_bind(
            &queue,
            exchange,
            "task.#",
            QueueBindOptions::default(),
            FieldTable::default(),
        )
        .await
        .expect("bind queue");
    (conn, channel, queue)
}

/// Minimal client for the RabbitMQ management HTTP API.
struct Mgmt {
    http: reqwest::Client,
    base: String,
    user: String,
    password: String,
}

impl Mgmt {
    fn from_env() -> Self {
        Self {
            http: reqwest::Client::new(),
            base: format!(
                "http://localhost:{}",
                config::env_or("RABBITMQ_MGMT_PORT", "15672")
            ),
            user: config::env("RABBITMQ_USER").expect("RABBITMQ_USER"),
            password: config::env("RABBITMQ_PASSWORD").expect("RABBITMQ_PASSWORD"),
        }
    }

    /// Returns the management API's name for the connection with this client name, if present.
    async fn find_connection(&self, client_name: &str) -> Option<String> {
        let list: Vec<serde_json::Value> = self
            .http
            .get(format!("{}/api/connections", self.base))
            .basic_auth(&self.user, Some(&self.password))
            .send()
            .await
            .expect("list connections")
            .error_for_status()
            .expect("list connections status")
            .json()
            .await
            .expect("connections json");
        list.iter()
            .find(|c| c["client_properties"]["connection_name"] == client_name)
            .and_then(|c| c["name"].as_str().map(str::to_string))
    }

    /// Force-closes a connection by its management API name.
    async fn close_connection(&self, api_name: &str) {
        let mut url = reqwest::Url::parse(&self.base).expect("mgmt url");
        url.path_segments_mut()
            .expect("mgmt url base")
            .extend(["api", "connections", api_name]);
        self.http
            .delete(url)
            .basic_auth(&self.user, Some(&self.password))
            .send()
            .await
            .expect("delete connection")
            .error_for_status()
            .expect("delete connection status");
    }
}

/// Polls `check` every 100 ms until it returns `Some`, or `timeout` passes.
async fn poll<T, F, Fut>(timeout: Duration, mut check: F) -> Option<T>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Option<T>>,
{
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(v) = check().await {
            return Some(v);
        }
        if Instant::now() >= deadline {
            return None;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// After the broker closes the publisher's connection, a published event still reaches consumers.
#[tokio::test]
#[ignore = "requires RabbitMQ (make up)"]
async fn publisher_delivers_event_when_broker_dropped_previous_connection() {
    let amqp = config::env("RABBITMQ_URL").expect("RABBITMQ_URL");
    let id = Uuid::new_v4();
    let exchange = format!("test.events.{id}");
    let conn_name = format!("task-service-test-{id}");

    // Consumer on its own connection so only the publisher's connection is killed.
    let (consumer_conn, consumer, queue) = bound_queue(&amqp, &exchange).await;
    let publisher = make_publisher(&amqp, &exchange, &conn_name).await;

    let mgmt = Mgmt::from_env();

    // The management stats lag behind, so wait for the connection to be listed, then drop it.
    let api_name = poll(Duration::from_secs(20), || mgmt.find_connection(&conn_name))
        .await
        .expect("publisher connection never listed by management API");
    mgmt.close_connection(&api_name).await;
    poll(Duration::from_secs(20), || async {
        mgmt.find_connection(&conn_name)
            .await
            .is_none()
            .then_some(())
    })
    .await
    .expect("publisher connection still listed after close");

    let event = TaskCreated {
        task_id: Uuid::new_v4(),
        project_id: Uuid::new_v4(),
        created_by: Uuid::new_v4(),
        at: chrono::Utc::now(),
    };
    let publish_result = publisher.publish(routing_key::TASK_CREATED, &event).await;

    let received = poll(Duration::from_secs(5), || async {
        let msg = consumer
            .basic_get(&queue, BasicGetOptions::default())
            .await
            .ok()??;
        msg.delivery.ack(BasicAckOptions::default()).await.ok()?;
        serde_json::from_slice::<TaskCreated>(&msg.delivery.data).ok()
    })
    .await;

    // Clean up before asserting so a failure leaves nothing behind.
    let _ = consumer
        .exchange_delete(&exchange, ExchangeDeleteOptions::default())
        .await;
    let _ = consumer_conn.close(200, "test done").await;

    assert!(
        publish_result.is_ok(),
        "publish failed after broker dropped the connection: {publish_result:?}"
    );
    let received = received.expect("event not delivered within 5s after broker dropped connection");
    assert_eq!(received.task_id, event.task_id);
}

/// Published events are persistent (`delivery_mode` 2) and tagged `application/json`.
#[tokio::test]
#[ignore = "requires RabbitMQ (make up)"]
async fn publisher_marks_events_persistent_json() {
    let amqp = config::env("RABBITMQ_URL").expect("RABBITMQ_URL");
    let id = Uuid::new_v4();
    let exchange = format!("test.events.{id}");
    let conn_name = format!("task-service-test-{id}");

    let (consumer_conn, consumer, queue) = bound_queue(&amqp, &exchange).await;
    let publisher = make_publisher(&amqp, &exchange, &conn_name).await;

    let event = TaskCreated {
        task_id: Uuid::new_v4(),
        project_id: Uuid::new_v4(),
        created_by: Uuid::new_v4(),
        at: chrono::Utc::now(),
    };
    let publish_result = publisher.publish(routing_key::TASK_CREATED, &event).await;

    let props = poll(Duration::from_secs(5), || async {
        let msg = consumer
            .basic_get(&queue, BasicGetOptions::default())
            .await
            .ok()??;
        msg.delivery.ack(BasicAckOptions::default()).await.ok()?;
        Some(msg.delivery.properties.clone())
    })
    .await;

    // Clean up before asserting so a failure leaves nothing behind.
    let _ = consumer
        .exchange_delete(&exchange, ExchangeDeleteOptions::default())
        .await;
    let _ = consumer_conn.close(200, "test done").await;

    assert!(publish_result.is_ok(), "publish failed: {publish_result:?}");
    let props = props.expect("event not delivered within 5s");
    assert_eq!(
        props.delivery_mode(),
        &Some(2),
        "event must be persistent (delivery_mode 2)"
    );
    assert_eq!(
        props.content_type().as_ref().map(|c| c.as_str()),
        Some("application/json"),
        "event must carry content_type application/json"
    );
}
