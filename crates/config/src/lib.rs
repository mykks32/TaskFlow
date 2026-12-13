//! config — environment/configuration loading shared across services.

use anyhow::Context;

/// Load `.env` into the process environment (no-op if the file is absent).
pub fn load() {
    dotenvy::dotenv().ok();
}

/// Read a required environment variable.
pub fn env(key: &str) -> anyhow::Result<String> {
    std::env::var(key).with_context(|| format!("missing env var: {key}"))
}

/// Read an environment variable with a fallback default.
pub fn env_or(key: &str, default: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| default.to_string())
}
