//! Integration tests for realtime-service: shared state and the running binary.
//!
//! NOTE: the free-room tests (chat between clients, per-room isolation, presence counts and
//! TTL, lobby default, known presence-TTL bug) were removed because `/ws` now only serves
//! authenticated `project:<id>` rooms and is push-only. Authenticated project-room presence
//! (join/leave frames) is covered in `tests/task_events.rs`.
//!
//! Requires Redis (`make up`) and RabbitMQ for the binary test. Ignored by default; run with the env loaded:
//!   set -a; . ./env/shared.env; . ./env/realtime-service.env; set +a
//!   cargo test -p realtime-service -- --ignored

use std::collections::HashMap;
use std::future::Future;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use contracts::task::v1::task_service_client::TaskServiceClient;
use contracts::user::v1::user_service_client::UserServiceClient;
use redis::aio::ConnectionManager;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::Mutex;
use tonic::transport::Channel;

use realtime_service::state::AppState;

/// Redis URL from the environment, defaulting to the local dev instance.
fn redis_url() -> String {
    std::env::var("REDIS_URL").unwrap_or_else(|_| "redis://localhost:6379".into())
}

/// Builds an `AppState` connected to Redis with the given presence TTL.
async fn make_state(ttl: u64) -> AppState {
    let client = redis::Client::open(redis_url()).unwrap();
    let publisher = ConnectionManager::new(client).await.expect("connect redis");
    AppState {
        publisher,
        rooms: Arc::new(Mutex::new(HashMap::new())),
        presence_ttl_secs: ttl,
        users: UserServiceClient::new(
            Channel::from_static("http://127.0.0.1:50051").connect_lazy(),
        ),
        tasks: TaskServiceClient::new(
            Channel::from_static("http://127.0.0.1:50052").connect_lazy(),
        ),
    }
}

/// Polls an async condition until it is true or the timeout elapses.
async fn poll<F, Fut>(timeout: Duration, mut f: F) -> bool
where
    F: FnMut() -> Fut,
    Fut: Future<Output = bool>,
{
    let deadline = Instant::now() + timeout;
    loop {
        if f().await {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

/// Room senders are shared per room name and distinct across rooms.
#[tokio::test]
#[ignore = "requires Redis (make up)"]
async fn room_sender_is_shared_when_room_is_the_same() {
    let state = make_state(30).await;
    let a1 = state.room_sender("a").await;
    let a2 = state.room_sender("a").await;
    let b = state.room_sender("b").await;
    assert!(a1.same_channel(&a2));
    assert!(!a1.same_channel(&b));
}

/// Sends a raw HTTP GET and returns the response text.
async fn http_get(addr: SocketAddr, path: &str) -> std::io::Result<String> {
    let mut s = TcpStream::connect(addr).await?;
    let req = format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
    s.write_all(req.as_bytes()).await?;
    let mut buf = String::new();
    s.read_to_string(&mut buf).await?;
    Ok(buf)
}

/// Runs the real binary on a free port and checks `/health` answers 200.
#[tokio::test]
#[ignore = "requires Redis (make up)"]
async fn health_returns_200_when_service_is_running() {
    // Pick a free port, release it, and hand it to the binary.
    let port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let mut child = tokio::process::Command::new(env!("CARGO_BIN_EXE_realtime-service"))
        .env("REALTIME_SERVICE_PORT", port.to_string())
        .kill_on_drop(true)
        .spawn()
        .expect("spawn realtime-service");
    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();

    let body = Arc::new(std::sync::Mutex::new(String::new()));
    let ok = poll(Duration::from_secs(10), || {
        let body = body.clone();
        async move {
            match http_get(addr, "/health").await {
                Ok(r) if r.starts_with("HTTP/1.1 200") => {
                    *body.lock().unwrap() = r;
                    true
                }
                _ => false,
            }
        }
    })
    .await;
    let _ = child.start_kill();
    assert!(ok, "/health never returned 200");
    let body = body.lock().unwrap();
    assert!(body.ends_with("ok"), "unexpected body: {body}");
}
