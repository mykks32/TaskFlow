//! Prometheus metrics: a global recorder + a helper to record HTTP requests.

use std::time::Duration;

use metrics::{counter, histogram};
use metrics_exporter_prometheus::{PrometheusBuilder, PrometheusHandle};

/// Installs the global Prometheus recorder. The returned handle renders the
/// exposition text for a `/metrics` endpoint.
///
/// # Panics
/// Panics if a global metrics recorder is already installed, so call it once
/// at startup.
pub fn init() -> PrometheusHandle {
    PrometheusBuilder::new()
        .install_recorder()
        .expect("failed to install Prometheus recorder")
}

/// Records one HTTP request: increments `http_requests_total` (labels `method`
/// and `status`) and observes `http_request_duration_seconds` (label `method`).
/// Labels are kept low-cardinality, never the raw path, to avoid unbounded series.
pub fn record_http(method: &str, status: u16, latency: Duration) {
    let method = method.to_string();
    let status = status.to_string();
    counter!("http_requests_total", "method" => method.clone(), "status" => status).increment(1);
    histogram!("http_request_duration_seconds", "method" => method).record(latency.as_secs_f64());
}
