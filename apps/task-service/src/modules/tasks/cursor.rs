//! Opaque keyset cursor encoding `(created_at, id)` for stable pagination.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::common::error::{AppError, Result};

/// Encodes a position as URL-safe unpadded base64 of `"<rfc3339>|<uuid>"`.
///
/// The pair matches the `ORDER BY created_at, id` sort, so a cursor stays valid
/// when rows are inserted or deleted (unlike an offset). Clients must treat it as opaque.
pub fn encode(created_at: DateTime<Utc>, id: Uuid) -> String {
    URL_SAFE_NO_PAD.encode(format!("{}|{}", created_at.to_rfc3339(), id))
}

/// Decodes a cursor produced by [`encode`] back into `(created_at, id)`.
///
/// # Errors
/// Returns `InvalidArgument("invalid cursor")` for bad base64, non-UTF-8 data,
/// a missing `|` separator, or an unparsable timestamp or UUID.
pub fn decode(cursor: &str) -> Result<(DateTime<Utc>, Uuid)> {
    // One shared error so callers cannot tell which part of the cursor was bad.
    let invalid = || AppError::InvalidArgument("invalid cursor".into());
    let bytes = URL_SAFE_NO_PAD.decode(cursor).map_err(|_| invalid())?;
    let text = String::from_utf8(bytes).map_err(|_| invalid())?;
    let (ts, id) = text.split_once('|').ok_or_else(invalid)?;
    let created_at = DateTime::parse_from_rfc3339(ts)
        .map_err(|_| invalid())?
        .with_timezone(&Utc);
    let id = Uuid::parse_str(id).map_err(|_| invalid())?;
    Ok((created_at, id))
}

#[cfg(test)]
#[path = "cursor_tests.rs"]
mod tests;
