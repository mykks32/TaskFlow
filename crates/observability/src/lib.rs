//! observability — tracing/logging + metrics setup shared across services.

pub mod metrics;

use tracing_subscriber::{EnvFilter, fmt};

/// Initialize tracing with an env-filter (honours `RUST_LOG`, defaults to `info`).
pub fn init() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    fmt().with_env_filter(filter).init();
}
