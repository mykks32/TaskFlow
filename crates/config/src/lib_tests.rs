//! Unit tests for `lib.rs`; compiled only by `cargo test`.

use super::*;

/// A set variable is returned.
#[test]
fn returns_value_when_env_var_set() {
    // SAFETY: the variable name is unique to this test, so no other thread touches it.
    unsafe { std::env::set_var("TASKFLOW_TEST_ENV_SET", "hello") };
    assert_eq!(env("TASKFLOW_TEST_ENV_SET").unwrap(), "hello");
}

/// A missing variable is an error that names the key.
#[test]
fn errors_naming_key_when_env_var_missing() {
    let err = env("TASKFLOW_TEST_ENV_MISSING").unwrap_err();
    assert!(err.to_string().contains("TASKFLOW_TEST_ENV_MISSING"));
}

/// An empty but set variable is returned as-is, not treated as missing.
#[test]
fn returns_empty_string_when_env_var_empty() {
    // SAFETY: the variable name is unique to this test, so no other thread touches it.
    unsafe { std::env::set_var("TASKFLOW_TEST_ENV_EMPTY", "") };
    assert_eq!(env("TASKFLOW_TEST_ENV_EMPTY").unwrap(), "");
}

/// `env_or` returns the set value over the default.
#[test]
fn env_or_returns_value_when_set() {
    // SAFETY: the variable name is unique to this test, so no other thread touches it.
    unsafe { std::env::set_var("TASKFLOW_TEST_ENV_OR_SET", "real") };
    assert_eq!(env_or("TASKFLOW_TEST_ENV_OR_SET", "fallback"), "real");
}

/// `env_or` falls back to the default when unset.
#[test]
fn env_or_returns_default_when_unset() {
    assert_eq!(env_or("TASKFLOW_TEST_ENV_OR_UNSET", "fallback"), "fallback");
}

/// `load` does not panic when no `.env` file is present or when called twice.
#[test]
fn load_does_not_panic_when_called_repeatedly() {
    load();
    load();
}
