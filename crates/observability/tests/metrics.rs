//! Metrics integration test. Own file so it runs in its own process: the
//! global recorder can only be installed once per process.

use std::time::Duration;

use observability::metrics;

/// Rendering after one recorded request exposes the documented metric names and labels.
#[test]
fn renders_documented_metrics_when_request_recorded() {
    let handle = metrics::init();
    metrics::record_http("GET", 200, Duration::from_millis(25));

    let out = handle.render();
    assert!(out.contains("http_requests_total"), "{out}");
    assert!(out.contains("http_request_duration_seconds"), "{out}");
    assert!(out.contains(r#"method="GET""#), "{out}");
    assert!(out.contains(r#"status="200""#), "{out}");
}
