//! notification-worker library: plans notification jobs from task events, runs them with
//! retries and publishes a status event per lifecycle step.

/// Cross-cutting types shared by the worker modules.
pub mod common;
/// Feature modules (task events, jobs, notifier).
pub mod modules;
/// Shared state and configuration.
pub mod state;

use std::sync::Arc;

use anyhow::Context;
use lapin::Connection;
use redis::aio::ConnectionManager;
use tokio::sync::watch;
use tokio::task::JoinHandle;

use crate::modules::jobs::consumer as jobs_consumer;
use crate::modules::jobs::repository::RedisJobStore;
use crate::modules::jobs::topology::Broker;
use crate::modules::notifier::{FailFirst, LogNotifier, Notifier};
use crate::modules::task_events::consumer as planner_consumer;
use crate::state::AppState;
pub use crate::state::WorkerConfig;

/// Declares topology and registers both consumers, then returns a handle to the processing task.
///
/// Readiness: when this future resolves, the exchange, work queue, delay tiers and the planner
/// queue (bound to `task.#`) exist and both consumers are registered, so events published
/// afterwards are not lost. The returned task finishes with `Ok(())` after `stop` turns true
/// (in-flight deliveries complete first) or with an error if a consumer fails.
///
/// The planner and job consumers each use their own channel, and publishing uses a third
/// channel in confirm mode.
///
/// # Errors
///
/// Fails on any broker error during setup.
pub async fn start(
    conn: &Connection,
    redis: ConnectionManager,
    notifier: Arc<dyn Notifier>,
    cfg: WorkerConfig,
    stop: watch::Receiver<bool>,
) -> anyhow::Result<JoinHandle<anyhow::Result<()>>> {
    let publish_channel = conn
        .create_channel()
        .await
        .context("creating publish channel")?;
    let broker = Broker::declare(publish_channel, &cfg).await?;
    let state = AppState {
        store: RedisJobStore::new(redis),
        broker,
        notifier,
        cfg: cfg.clone(),
    };

    let planner_channel = conn
        .create_channel()
        .await
        .context("creating planner channel")?;
    let jobs_channel = conn
        .create_channel()
        .await
        .context("creating jobs channel")?;
    let planner = planner_consumer::setup(&planner_channel, &cfg).await?;
    let jobs = jobs_consumer::setup(&jobs_channel, &cfg.jobs_queue()).await?;

    tracing::info!(
        retry_max = cfg.retry_max,
        retry_base_ms = cfg.retry_base_ms,
        "notification-worker started"
    );
    Ok(tokio::spawn(async move {
        tokio::try_join!(
            planner_consumer::process(&planner_channel, planner, state.clone(), stop.clone()),
            jobs_consumer::process(&jobs_channel, jobs, state, stop),
        )?;
        Ok(())
    }))
}

/// Like [`start`], but waits until the worker stops.
///
/// # Errors
///
/// Fails on a setup error, a consumer error, or if the processing task panics.
pub async fn run_with(
    conn: &Connection,
    redis: ConnectionManager,
    notifier: Arc<dyn Notifier>,
    cfg: WorkerConfig,
    stop: watch::Receiver<bool>,
) -> anyhow::Result<()> {
    start(conn, redis, notifier, cfg, stop).await?.await?
}

/// Connects to RabbitMQ and Redis and runs the worker until Ctrl-C, SIGTERM or a failure.
///
/// Reads `RABBITMQ_URL`, `REDIS_URL`, `NOTIFICATION_RETRY_MAX` (default `5`),
/// `NOTIFICATION_RETRY_BASE_MS` (default `1000`) and `NOTIFICATION_FAIL_FIRST` (default `0`,
/// demo only: fail the first N attempts of every job).
///
/// # Errors
///
/// Fails if a required variable is unset, a backend is unreachable, or a consumer fails.
pub async fn run() -> anyhow::Result<()> {
    let amqp_url = config::env("RABBITMQ_URL")?;
    let redis_url = config::env("REDIS_URL")?;
    let defaults = WorkerConfig::default();
    // Invalid or unparsable values fall back to the defaults.
    let cfg = WorkerConfig {
        retry_max: config::env_or("NOTIFICATION_RETRY_MAX", "5")
            .parse()
            .unwrap_or(defaults.retry_max),
        retry_base_ms: config::env_or("NOTIFICATION_RETRY_BASE_MS", "1000")
            .parse()
            .unwrap_or(defaults.retry_base_ms),
        queue_prefix: String::new(),
        exchange: defaults.exchange,
    };
    let fail_first: u32 = config::env_or("NOTIFICATION_FAIL_FIRST", "0")
        .parse()
        .unwrap_or(0);

    let conn = messaging::connect(&amqp_url).await?;
    let client = redis::Client::open(redis_url).context("invalid REDIS_URL")?;
    let redis = ConnectionManager::new(client)
        .await
        .context("connecting to Redis")?;

    let log: Arc<dyn Notifier> = Arc::new(LogNotifier);
    let notifier: Arc<dyn Notifier> = if fail_first > 0 {
        tracing::warn!(
            fail_first,
            "forcing failures for the first attempts of every job"
        );
        Arc::new(FailFirst {
            inner: log,
            n: fail_first,
        })
    } else {
        log
    };

    let (stop_tx, stop_rx) = watch::channel(false);
    tokio::spawn(async move {
        shutdown_signal().await;
        let _ = stop_tx.send(true);
    });

    run_with(&conn, redis, notifier, cfg, stop_rx).await
}

/// Resolves on Ctrl-C or, on unix, SIGTERM (sent by Docker and ECS); in-flight work then finishes.
async fn shutdown_signal() {
    let ctrl_c = async {
        if tokio::signal::ctrl_c().await.is_err() {
            std::future::pending::<()>().await;
        }
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut sig) => {
                sig.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => {}
        () = terminate => {}
    }
}
