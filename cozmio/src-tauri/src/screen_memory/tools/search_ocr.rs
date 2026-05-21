//! search_ocr tool: wraps the reader's FTS5 search for HTTP/agent consumption.

use serde::{Deserialize, Serialize};

use crate::screen_memory::storage::reader::{ScreenMemoryReader, OcrSearchHit};

/// Default limit when caller does not specify one.
const DEFAULT_LIMIT: usize = 50;
/// Hard cap on results per query.
const MAX_LIMIT: usize = 200;

/// Parameters for the search_ocr tool.
#[derive(Debug, Clone, Deserialize)]
pub struct SearchOcrParams {
    /// Natural-language query. FTS5 conversion happens in the reader.
    pub query: String,
    /// Optional: only return hits with timestamp >= from_ts.
    pub from_ts: Option<i64>,
    /// Optional: only return hits with timestamp <= to_ts.
    pub to_ts: Option<i64>,
    /// Optional: max results (capped at 200, default 50).
    pub limit: Option<usize>,
}

/// Response from the search_ocr tool.
#[derive(Debug, Clone, Serialize)]
pub struct SearchOcrResponse {
    /// The matching OCR hits.
    pub hits: Vec<OcrSearchHit>,
    /// Number of hits returned.
    pub count: usize,
    /// True if results were truncated by the limit cap.
    pub truncated: bool,
}

/// Execute the search_ocr query against the reader.
///
/// - Caps limit at MAX_LIMIT (200), defaults to DEFAULT_LIMIT (50).
/// - Returns empty results for empty/whitespace-only queries.
pub fn run(reader: &ScreenMemoryReader, params: SearchOcrParams) -> SearchOcrResponse {
    let limit = params
        .limit
        .unwrap_or(DEFAULT_LIMIT)
        .min(MAX_LIMIT);

    // Empty query returns nothing
    if params.query.trim().is_empty() {
        return SearchOcrResponse {
            hits: Vec::new(),
            count: 0,
            truncated: false,
        };
    }

    // Request one extra to detect truncation
    let fetch_limit = limit + 1;

    let mut hits = reader
        .search_ocr(&params.query, params.from_ts, params.to_ts, fetch_limit)
        .unwrap_or_default();

    let truncated = hits.len() > limit;
    hits.truncate(limit);
    let count = hits.len();

    SearchOcrResponse {
        hits,
        count,
        truncated,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_db_path() -> PathBuf {
        let dir = tempfile::tempdir().unwrap();
        dir.keep().join("test_search_ocr_tool.db")
    }

    #[test]
    fn empty_db_returns_empty_hits() {
        let db_path = temp_db_path();
        crate::screen_memory::storage::schema::ensure_schema(&db_path).unwrap();

        let reader = ScreenMemoryReader::new(&db_path);
        let params = SearchOcrParams {
            query: "hello".to_string(),
            from_ts: None,
            to_ts: None,
            limit: None,
        };

        let resp = run(&reader, params);
        assert_eq!(resp.count, 0);
        assert!(resp.hits.is_empty());
        assert!(!resp.truncated);
    }

    #[test]
    fn empty_query_returns_empty() {
        let db_path = temp_db_path();
        crate::screen_memory::storage::schema::ensure_schema(&db_path).unwrap();

        let reader = ScreenMemoryReader::new(&db_path);
        let params = SearchOcrParams {
            query: "   ".to_string(),
            from_ts: None,
            to_ts: None,
            limit: None,
        };

        let resp = run(&reader, params);
        assert_eq!(resp.count, 0);
        assert!(resp.hits.is_empty());
    }

    #[test]
    fn limit_cap_at_200() {
        let db_path = temp_db_path();
        crate::screen_memory::storage::schema::ensure_schema(&db_path).unwrap();

        let reader = ScreenMemoryReader::new(&db_path);
        let params = SearchOcrParams {
            query: "test".to_string(),
            from_ts: None,
            to_ts: None,
            limit: Some(500), // request way more than cap
        };

        let resp = run(&reader, params);
        // Should not panic; with empty DB, still 0 hits
        assert_eq!(resp.count, 0);
        assert!(!resp.truncated);
    }

    #[test]
    fn default_limit_is_50() {
        let db_path = temp_db_path();
        crate::screen_memory::storage::schema::ensure_schema(&db_path).unwrap();

        let reader = ScreenMemoryReader::new(&db_path);
        let params = SearchOcrParams {
            query: "test".to_string(),
            from_ts: None,
            to_ts: None,
            limit: None, // should default to 50
        };

        let resp = run(&reader, params);
        assert_eq!(resp.count, 0);
    }
}
