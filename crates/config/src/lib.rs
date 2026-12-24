//! Environment loading and typed access to env vars, shared by all services.

use anyhow::Context;

/// Loads a `.env` file into the process environment.
///
/// Call once at startup, before any `env`/`env_or` call. It does nothing if
/// no `.env` file is found, and it never overrides variables already set.
pub fn load() {
    dotenvy::dotenv().ok();
}

/// Reads a required environment variable.
///
/// # Errors
/// Returns an error naming `key` if the variable is unset or not valid
/// Unicode. It does not panic.
pub fn env(key: &str) -> anyhow::Result<String> {
    std::env::var(key).with_context(|| format!("missing env var: {key}"))
}

/// Reads an environment variable, returning `default` if it is unset or not
/// valid Unicode.
pub fn env_or(key: &str, default: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| default.to_string())
}

/// Unit tests for env access. Each test uses its own variable name because
/// the process environment is shared between parallel tests.
#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;
