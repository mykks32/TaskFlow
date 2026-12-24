//! Unit tests for `response.rs`; compiled only by `cargo test`.

use super::*;
use serde_json::{Value, json};

fn meta(count: Option<u64>) -> PageMeta {
    PageMeta {
        count,
        has_next_page: true,
        has_previous_page: false,
        start_cursor: Some("s".into()),
        end_cursor: Some("e".into()),
    }
}

/// A success envelope has `data` set and `error` null.
#[test]
fn serializes_data_and_null_error_when_ok() {
    let v = serde_json::to_value(ApiResponse::ok(json!({"id": 1}))).unwrap();
    assert_eq!(v, json!({"data": {"id": 1}, "error": null}));
}

/// An error envelope has `data` null and `error` with status and message.
#[test]
fn serializes_null_data_and_error_body_when_error() {
    let v = serde_json::to_value(ApiResponse::<()>::error("NOT_FOUND", "no such task")).unwrap();
    assert_eq!(
        v,
        json!({"data": null, "error": {"status": "NOT_FOUND", "message": "no such task"}})
    );
}

/// `ok` sets only `data`.
#[test]
fn sets_only_data_when_ok() {
    let r = ApiResponse::ok(5);
    assert_eq!(r.data, Some(5));
    assert!(r.error.is_none());
}

/// `error` sets only `error`.
#[test]
fn sets_only_error_when_error() {
    let r = ApiResponse::<u8>::error("BAD_REQUEST", "x");
    assert!(r.data.is_none());
    let e = r.error.unwrap();
    assert_eq!(
        (e.status.as_str(), e.message.as_str()),
        ("BAD_REQUEST", "x")
    );
}

/// The paginated envelope matches the documented shape with camelCase meta and `self` link.
#[test]
fn serializes_documented_shape_when_paginated() {
    let links = PageLinks {
        self_: "/tasks?first=2".into(),
        previous: None,
        next: Some("/tasks?first=2&after=e".into()),
    };
    let page = PaginatedResponse::new(vec![1, 2], meta(Some(135)), links);
    let v = serde_json::to_value(page).unwrap();
    assert_eq!(
        v,
        json!({
            "data": [1, 2],
            "meta": {
                "count": 135,
                "hasNextPage": true,
                "hasPreviousPage": false,
                "startCursor": "s",
                "endCursor": "e"
            },
            "links": {
                "self": "/tasks?first=2",
                "previous": null,
                "next": "/tasks?first=2&after=e"
            }
        })
    );
}

/// `count` is omitted when the total was not counted.
#[test]
fn omits_count_when_not_counted() {
    let v = serde_json::to_value(meta(None)).unwrap();
    assert!(v.as_object().unwrap().get("count").is_none());
}

/// Cursors are `null` (present) for an empty page.
#[test]
fn serializes_null_cursors_when_page_is_empty() {
    let m = PageMeta {
        count: Some(0),
        has_next_page: false,
        has_previous_page: false,
        start_cursor: None,
        end_cursor: None,
    };
    let v = serde_json::to_value(m).unwrap();
    assert_eq!(v["startCursor"], Value::Null);
    assert_eq!(v["endCursor"], Value::Null);
}

/// `Order` deserializes from lowercase strings.
#[test]
fn deserializes_lowercase_order() {
    assert!(matches!(
        serde_json::from_value::<Order>(json!("asc")).unwrap(),
        Order::Asc
    ));
    assert!(matches!(
        serde_json::from_value::<Order>(json!("desc")).unwrap(),
        Order::Desc
    ));
}

/// Uppercase order values are rejected.
#[test]
fn rejects_order_when_uppercase() {
    assert!(serde_json::from_value::<Order>(json!("ASC")).is_err());
}

/// An empty object yields all-`None` cursor params.
#[test]
fn deserializes_all_none_when_params_empty() {
    let p: CursorParams = serde_json::from_value(json!({})).unwrap();
    assert!(p.first.is_none() && p.last.is_none() && p.after.is_none());
    assert!(p.before.is_none() && p.search.is_none() && p.sort.is_none());
    assert!(p.order.is_none() && p.include.is_none() && p.exclude.is_none());
}

/// Provided fields populate `CursorParams`.
#[test]
fn deserializes_fields_when_params_given() {
    let p: CursorParams = serde_json::from_value(
        json!({"first": 10, "after": "abc", "sort": "title", "order": "desc"}),
    )
    .unwrap();
    assert_eq!(p.first, Some(10));
    assert_eq!(p.after.as_deref(), Some("abc"));
    assert_eq!(p.sort.as_deref(), Some("title"));
    assert!(matches!(p.order, Some(Order::Desc)));
}
