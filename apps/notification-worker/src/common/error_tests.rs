//! Unit tests for `error.rs`; compiled only by `cargo test`.

use super::*;

#[test]
fn is_permanent_is_true_for_invalid_payload() {
    assert!(AppError::InvalidPayload("x".into()).is_permanent());
}

#[test]
fn is_permanent_is_false_for_broker_errors() {
    assert!(!AppError::Broker("down".into()).is_permanent());
}

#[test]
fn closed_channel_and_connection_errors_are_fatal() {
    let c = AppError::from(lapin::Error::InvalidChannelState(
        lapin::ChannelState::Closed,
    ));
    let n = AppError::from(lapin::Error::InvalidConnectionState(
        lapin::ConnectionState::Closed,
    ));
    assert!(c.is_fatal() && n.is_fatal());
}

#[test]
fn other_errors_are_not_fatal() {
    assert!(!AppError::Broker("nack".into()).is_fatal());
    assert!(!AppError::InProgress.is_fatal());
    assert!(!AppError::InvalidPayload("x".into()).is_fatal());
}
