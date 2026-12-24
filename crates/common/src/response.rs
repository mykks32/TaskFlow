//! Universal HTTP response envelopes (`{ data, error }`) and cursor pagination types.

use serde::{Deserialize, Serialize};

/// Envelope for single-resource responses and errors. Exactly one of `data`
/// and `error` is set.
///
/// ```jsonc
/// { "data": { ... }, "error": null }
/// { "data": null, "error": { "status": "NOT_FOUND", "message": "..." } }
/// ```
#[derive(Debug, Serialize)]
pub struct ApiResponse<T> {
    /// The payload on success, `null` on error.
    pub data: Option<T>,
    /// The error on failure, `null` on success.
    pub error: Option<ApiErrorBody>,
}

impl<T> ApiResponse<T> {
    /// Builds a success envelope wrapping `data`.
    pub fn ok(data: T) -> Self {
        Self {
            data: Some(data),
            error: None,
        }
    }

    /// Builds an error envelope. `status` is a stable machine-readable code
    /// such as `NOT_FOUND`; `message` is human-readable.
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

/// The error half of [`ApiResponse`].
#[derive(Debug, Serialize)]
pub struct ApiErrorBody {
    /// Stable machine-readable code, e.g. `NOT_FOUND`.
    pub status: String,
    /// Human-readable message.
    pub message: String,
}

/// REST envelope every cursor-paginated list endpoint returns. It follows the
/// `@mykks32/pagination-cursor` standard.
///
/// ```jsonc
/// { "data": [ ... ],
///   "meta":  { "count": 135, "hasNextPage": true, "hasPreviousPage": false,
///              "startCursor": "...", "endCursor": "..." },
///   "links": { "self": "...", "previous": null, "next": "..." } }
/// ```
#[derive(Debug, Serialize)]
pub struct PaginatedResponse<T> {
    /// The items in this page.
    pub data: Vec<T>,
    /// Counts and cursors describing this page.
    pub meta: PageMeta,
    /// Navigation links for this page.
    pub links: PageLinks,
}

impl<T> PaginatedResponse<T> {
    /// Assembles a page from its items, metadata and links.
    pub fn new(data: Vec<T>, meta: PageMeta, links: PageLinks) -> Self {
        Self { data, meta, links }
    }
}

/// Paging metadata; serialized with camelCase keys.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageMeta {
    /// Total items matching the query, across all pages (when counted).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<u64>,
    /// Whether another page exists after this one.
    pub has_next_page: bool,
    /// Whether a page exists before this one.
    pub has_previous_page: bool,
    /// Cursor of the first row in this page, or `null` if empty.
    pub start_cursor: Option<String>,
    /// Cursor of the last row in this page, or `null` if empty.
    pub end_cursor: Option<String>,
}

/// Navigation links for a paginated response.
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
    /// Ascending order (`asc`).
    Asc,
    /// Descending order (`desc`).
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

/// Unit tests for the response envelopes and pagination types.
#[cfg(test)]
#[path = "response_tests.rs"]
mod tests;
