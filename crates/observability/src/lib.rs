//! observability — tracing/logging + metrics setup shared across services.

pub mod metrics;

use tracing_subscriber::{EnvFilter, fmt};

/// Initialize tracing with an env-filter (honours `RUST_LOG`, defaults to `info`).
///
/// Set `LOG_FORMAT=json` for structured JSON logs (used in containers so Alloy
/// can ship them to Loki); otherwise human-readable output for local dev.
pub fn init() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let json = std::env::var("LOG_FORMAT")
        .map(|v| v.eq_ignore_ascii_case("json"))
        .unwrap_or(false);

    let builder = fmt().with_env_filter(filter);
    if json {
        builder.json().flatten_event(true).init();
    } else {
        builder.init();
    }
}
