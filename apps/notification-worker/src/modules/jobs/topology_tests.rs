//! Unit tests for `topology.rs`; compiled only by `cargo test`.

use super::*;

#[test]
fn delay_queue_args_dead_letter_to_the_work_queue_via_default_exchange() {
    let args = delay_queue_args(5000, "p.notifications.jobs");
    let map = args.inner();
    assert_eq!(map.get("x-message-ttl"), Some(&AMQPValue::LongUInt(5000)));
    assert_eq!(
        map.get("x-dead-letter-exchange"),
        Some(&AMQPValue::LongString("".into()))
    );
    assert_eq!(
        map.get("x-dead-letter-routing-key"),
        Some(&AMQPValue::LongString("p.notifications.jobs".into()))
    );
}

#[test]
fn delay_queue_args_caps_ttl_at_u32_max() {
    let args = delay_queue_args(u64::MAX, "q");
    assert_eq!(
        args.inner().get("x-message-ttl"),
        Some(&AMQPValue::LongUInt(u32::MAX))
    );
}

#[test]
fn scoped_args_leave_production_args_unchanged() {
    let cfg = WorkerConfig::default();
    let args = scoped_args(&cfg, delay_queue_args(50, "notifications.jobs"));
    assert!(args.inner().get("x-expires").is_none());
    assert_eq!(args, delay_queue_args(50, "notifications.jobs"));
}

#[test]
fn scoped_args_add_expiry_for_test_prefixes() {
    let cfg = WorkerConfig {
        queue_prefix: "t.".into(),
        ..Default::default()
    };
    let args = scoped_args(&cfg, FieldTable::default());
    assert_eq!(
        args.inner().get("x-expires"),
        Some(&AMQPValue::LongUInt(120_000))
    );
}

#[test]
fn ensure_test_scoped_refuses_unprefixed_config() {
    let err = ensure_test_scoped(&WorkerConfig::default()).unwrap_err();
    assert!(err.to_string().contains("refusing to delete"));
}

#[test]
fn ensure_test_scoped_accepts_prefixed_config() {
    let cfg = WorkerConfig {
        queue_prefix: "t.".into(),
        ..Default::default()
    };
    assert!(ensure_test_scoped(&cfg).is_ok());
}
