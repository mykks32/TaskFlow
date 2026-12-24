//! Request-id + access-logging middleware.
//!
//! - Reuses an incoming `X-Request-Id` or generates a UUID.
//! - Echoes it on the response `X-Request-Id` header and injects `"requestId"`
//!   into every JSON envelope, so clients can correlate requests.
//! - Logs one structured line per request (method, path, status, latency,
//!   request id). Bodies are intentionally NOT logged — they can contain
//!   passwords/tokens.

use std::time::Instant;

use axum::body::{Body, to_bytes};
use axum::extract::Request;
use axum::http::{HeaderValue, header};
use axum::middleware::Next;
use axum::response::Response;

const HEADER: &str = "x-request-id";

/// Request id stashed in request extensions for downstream handlers/extractors.
#[derive(Clone)]
#[allow(dead_code)] // read by handlers that opt into request-id correlation
pub struct RequestId(pub String);

pub async fn middleware(mut req: Request, next: Next) -> Response {
    let id = req
        .headers()
        .get(HEADER)
        .and_then(|v| v.to_str().ok())
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

    let method = req.method().clone();
    let path = req.uri().path().to_owned();
    req.extensions_mut().insert(RequestId(id.clone()));

    let start = Instant::now();
    let mut res = next.run(req).await;
    let elapsed = start.elapsed();
    let status = res.status().as_u16();

    // Don't record/log the Prometheus scrape of our own /metrics endpoint.
    if path != "/metrics" {
        observability::metrics::record_http(method.as_str(), status, elapsed);
        tracing::info!(
            method = %method,
            path = %path,
            status,
            latency_ms = elapsed.as_millis(),
            request_id = %id,
            "request"
        );
    }

    if let Ok(value) = HeaderValue::from_str(&id) {
        res.headers_mut().insert(HEADER, value);
    }

    // Inject `requestId` into JSON envelope bodies.
    let is_json = res
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("application/json"));

    if !is_json {
        return res;
    }

    let (mut parts, body) = res.into_parts();
    let bytes = match to_bytes(body, usize::MAX).await {
        Ok(b) => b,
        Err(_) => return Response::from_parts(parts, Body::empty()),
    };

    match serde_json::from_slice::<serde_json::Value>(&bytes) {
        Ok(mut value) => {
            if let Some(obj) = value.as_object_mut() {
                obj.insert("requestId".into(), serde_json::Value::String(id));
            }
            let out = serde_json::to_vec(&value).unwrap_or_else(|_| bytes.to_vec());
            parts.headers.remove(header::CONTENT_LENGTH);
            Response::from_parts(parts, Body::from(out))
        }
        Err(_) => Response::from_parts(parts, Body::from(bytes)),
    }
}
