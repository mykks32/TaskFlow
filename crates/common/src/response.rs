//! Universal HTTP response contracts shared by all services.
//!
//! - Single resource / errors use the `{ data, error }` envelope.
//! - List endpoints use cursor pagination with `{ data, meta, links }`,
//!   matching the `@mykks32/pagination-cursor` standard.
//!
//! ```jsonc
//! // single
//! { "data": { … }, "error": null }
//! // error
//! { "data": null, "error": { "status": "NOT_FOUND", "message": "…" } }
//! // paginated list
//! { "data": [ … ],
//!   "meta":  { "count": 135, "hasNextPage": true, "hasPreviousPage": false,
//!              "startCursor": "…", "endCursor": "…" },
//!   "links": { "self": "…", "previous": null, "next": "…" } }
//! ```

use serde::{Deserialize, Serialize};

// ─── Single-resource / error envelope ───────────────────────────────────────

#[derive(Debug, Serialize)]
pub struct ApiResponse<T> {
    pub data: Option<T>,
    pub error: Option<ApiErrorBody>,
}

impl<T> ApiResponse<T> {
    pub fn ok(data: T) -> Self {
        Self {
            data: Some(data),
            error: None,
        }
    }

    pub fn error(status: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            data: None,
            error: Some(ApiErrorBody {
                status: status.into(),
                message: message.into(),
            }),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct ApiErrorBody {
    /// Stable machine-readable code, e.g. `NOT_FOUND`.
    pub status: String,
    /// Human-readable message.
    pub message: String,
}

// ─── Cursor pagination (pagination-cursor standard) ─────────────────────────

/// REST envelope every cursor-paginated list endpoint returns.
#[derive(Debug, Serialize)]
pub struct PaginatedResponse<T> {
    pub data: Vec<T>,
    pub meta: PageMeta,
    pub links: PageLinks,
}

impl<T> PaginatedResponse<T> {
    pub fn new(data: Vec<T>, meta: PageMeta, links: PageLinks) -> Self {
        Self { data, meta, links }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageMeta {
    /// Total items matching the query, across all pages (when counted).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<u64>,
    pub has_next_page: bool,
    pub has_previous_page: bool,
    /// Cursor of the first row in this page, or `null` if empty.
    pub start_cursor: Option<String>,
    /// Cursor of the last row in this page, or `null` if empty.
    pub end_cursor: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PageLinks {
    /// The request that produced this exact response.
    #[serde(rename = "self")]
    pub self_: String,
    /// Link to the previous page, or `null` if there isn't one.
    pub previous: Option<String>,
    /// Link to the next page, or `null` if there isn't one.
    pub next: Option<String>,
}

/// Sort direction, lowercase per REST convention.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Order {
    Asc,
    Desc,
}

/// Generic cursor-pagination query string (`?first=&after=&sort=&order=…`).
/// Resource-specific query types embed/extend this.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct CursorParams {
    /// Page size when paging forward.
    pub first: Option<u32>,
    /// Page size when paging backward.
    pub last: Option<u32>,
    /// Cursor to seek past when paging forward (a prior `meta.endCursor`).
    pub after: Option<String>,
    /// Cursor to seek past when paging backward (a prior `meta.startCursor`).
    pub before: Option<String>,
    /// Free-text search term.
    pub search: Option<String>,
    /// Field to sort by (endpoints whitelist valid names).
    pub sort: Option<String>,
    /// Sort direction.
    pub order: Option<Order>,
    /// Sparse fieldset to include (comma-separated).
    pub include: Option<String>,
    /// Sparse fieldset to exclude (comma-separated).
    pub exclude: Option<String>,
}
