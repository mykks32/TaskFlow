//! Tracing/logging setup shared by all services, plus the `metrics` submodule.

/// Prometheus recorder and HTTP request metrics.
pub mod metrics;

use tracing_subscriber::{EnvFilter, fmt};

/// Initializes the global tracing subscriber.
///
/// The level filter comes from `RUST_LOG` and defaults to `info`. Set
/// `LOG_FORMAT=json` for structured JSON logs (used in containers so Alloy
/// can ship them to Loki); otherwise output is human-readable for local dev.
///
/// # Panics
/// Panics if a global subscriber is already set, so call it once at startup.
pub fn init() {
    // Fall back to `info` if RUST_LOG is unset or unparsable.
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
