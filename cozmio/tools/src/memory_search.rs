//! `memory_search(text, time_range?, sources?, tags?, limit?)`: unified
//! retrieval over memory_entries with FTS5 + vector + time-decay fusion.
//!
//! Search pipeline:
//! 1. FTS5 full-text search via `memory_entries_store::search_fts`
//! 2. Vector nearest-neighbor via `vector::nearest_neighbors` (graceful
//!    degradation when embedding provider is unavailable)
//!    - When memory_entries has vector data → uses `memory_entry` kind
//!    - When memory_entries is empty → falls back to `retrieval_fusion`
//!      which searches `memory_vectors` and `raw_world_vectors` tables
//! 3. Metadata filtering: source, tags, time_range SQL WHERE clauses
//! 4. Weighted scoring: FTS5 rank x 0.4 + vector similarity x 0.5 + time_decay x 0.1
//! 5. Post-retrieval access_count increment via `increment_access_count`

use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::tool_def::{optional_usize, required_str};
use super::{ToolCapability, ToolContext, ToolDef, ToolError, ToolExecutionKind};

#[path = "memory_search/handler.rs"]
pub mod handler;
#[path = "memory_search/prompt.rs"]
pub mod prompt;

// ---------------------------------------------------------------------------
// Request / response types (PRD 3.3)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchQuery {
    pub text: String,
    pub time_range: Option<TimeRange>,
    pub sources: Option<Vec<String>>,
    pub tags: Option<Vec<String>>,
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimeRange {
    pub from: Option<i64>,
    pub to: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResult {
    pub entries: Vec<SearchResultEntry>,
    pub total: usize,
    pub has_more: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggestion: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResultEntry {
    pub id: String,
    pub content: String,
    pub source: String,
    pub timestamp: i64,
    pub tags: Vec<String>,
    pub relevance: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provenance: Option<String>,
    pub truncated: bool,
}

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

const DEFAULT_LIMIT: usize = 10;
const MAX_LIMIT: usize = 50;
const MAX_CONTENT_CHARS: usize = 2000;

/// Scoring weights: FTS x 0.4 + vector x 0.5 + time_decay x 0.1.
const WEIGHT_FTS: f32 = 0.4;
const WEIGHT_VECTOR: f32 = 0.5;
const WEIGHT_TIME_DECAY: f32 = 0.1;

// ---------------------------------------------------------------------------
// Time decay function (PRD 6.8)
// ---------------------------------------------------------------------------

/// Time decay: `1 / (1 + ln(1 + days))`.
///
/// Returns 1.0 for timestamp == now, decays smoothly as age increases.
/// Never returns 0.0 (asymptotic).
fn time_decay(timestamp_secs: i64, now_secs: i64) -> f32 {
    let days = ((now_secs - timestamp_secs) as f64 / 86400.0).max(0.0);
    (1.0 / (1.0 + days.ln_1p())) as f32
}

// ---------------------------------------------------------------------------
// Core search implementation
// ---------------------------------------------------------------------------

/// Internal candidate for scoring before final ranking.
struct ScoredCandidate {
    id: String,
    content: String,
    source: String,
    timestamp: i64,
    tags: Vec<String>,
    provenance: Option<String>,
    fts_bm25: Option<f32>,
    vector_similarity: Option<f32>,
    time_decay_score: f32,
    combined_score: f32,
}

pub fn tool_memory_search(
    ctx: &ToolContext,
    query: &SearchQuery,
) -> Result<SearchResult, ToolError> {
    let search_start = std::time::Instant::now();

    if query.text.trim().is_empty() {
        return Err(ToolError::new(
            "invalid_argument",
            "text is required and must not be empty",
        ));
    }

    let limit = query.limit.unwrap_or(DEFAULT_LIMIT).min(MAX_LIMIT);
    let now_secs = cozmio_memory::memory_entry::current_unix_seconds();

    // Open memory_entries.db. If it doesn't exist, return empty results.
    let conn = match cozmio_memory::memory_entries_store::open_entries_db(&ctx.data_dir) {
        Ok(c) => c,
        Err(e) => {
            log::debug!("[memory_search] open_entries_db failed: {e}");
            return Ok(SearchResult {
                entries: Vec::new(),
                total: 0,
                has_more: false,
                suggestion: None,
            });
        }
    };

    // Ensure table exists (idempotent).
    if let Err(e) = cozmio_memory::memory_entries_store::ensure_memory_entries_table(&conn) {
        log::debug!("[memory_search] ensure_memory_entries_table failed: {e}");
    }

    // 1. FTS5 full-text search with BM25 scores.
    let fts_limit = limit * 3; // Over-fetch for post-filtering.
    let (fts_entries, fts_bm25_scores) =
        match cozmio_memory::memory_entries_store::search_fts_bm25(&conn, &query.text, fts_limit) {
            Ok(result) => result,
            Err(e) => {
                log::debug!("[memory_search] FTS5 search failed: {e}");
                (Vec::new(), Vec::new())
            }
        };

    // 2. Vector search (graceful degradation if embedding unavailable).
    let vector_candidates = search_vector(&ctx.data_dir, &query.text, fts_limit);

    // 3. Build scored candidates from FTS results using BM25 scores.
    let mut candidate_map: std::collections::HashMap<String, ScoredCandidate> =
        std::collections::HashMap::new();

    for (i, entry) in fts_entries.iter().enumerate() {
        // Apply metadata filters.
        if !passes_filters(entry, query) {
            continue;
        }

        let td = time_decay(entry.timestamp, now_secs);
        // BM25 score: positive, higher = more relevant.
        // Normalize to [0, 1] range using sigmoid-like transformation:
        //   fts_normalized = bm25 / (bm25 + k) where k is a smoothing constant.
        // This ensures BM25 scores are on a comparable scale with vector similarity.
        let bm25_raw = fts_bm25_scores.get(i).copied().unwrap_or(0.0).max(0.0);
        let fts_normalized = bm25_raw / (bm25_raw + 1.0);
        let combined = WEIGHT_FTS * fts_normalized + WEIGHT_TIME_DECAY * td;

        candidate_map.insert(
            entry.id.clone(),
            ScoredCandidate {
                id: entry.id.clone(),
                content: entry.content.clone(),
                source: entry.source.clone(),
                timestamp: entry.timestamp,
                tags: entry.tags.clone(),
                provenance: entry.provenance.clone(),
                fts_bm25: Some(bm25_raw),
                vector_similarity: None,
                time_decay_score: td,
                combined_score: combined,
            },
        );
    }

    // 4. Merge vector results into candidate map.
    for neighbor in vector_candidates.iter() {
        // Look up the full entry from DB for metadata.
        let entry_opt = lookup_entry_by_id(&conn, &neighbor.id);

        if let Some(ref entry) = entry_opt {
            // Entry found in memory_entries — apply metadata filters.
            if !passes_filters(entry, query) {
                continue;
            }
        }

        let td = if let Some(ref entry) = entry_opt {
            time_decay(entry.timestamp, now_secs)
        } else {
            // retrieval_fusion candidates: normalize RRF score to [0,1]
            // so it's on the same scale as cosine similarity.
            // Use a neutral time decay for fallback candidates.
            1.0
        };
        // Normalize score: for primary path (cosine similarity ~0-1), use as-is.
        // For retrieval_fusion fallback (RRF score ~0.01-0.05), normalize.
        let vec_score = if neighbor.kind == "retrieval_fusion" {
            // RRF scores are typically 0.01-0.05. Scale to ~0-1 range.
            // Use sigmoid-like normalization: x / (x + 0.01) maps [0,∞) → [0,1).
            let rrf = neighbor.similarity;
            rrf / (rrf + 0.01)
        } else {
            neighbor.similarity
        };

        // Build the candidate from DB entry or from the vector neighbor directly
        // (for retrieval_fusion fallback candidates that have no memory_entries row).
        let (id, content, source, timestamp, tags, provenance) = match &entry_opt {
            Some(entry) => (
                entry.id.clone(),
                entry.content.clone(),
                entry.source.clone(),
                entry.timestamp,
                entry.tags.clone(),
                entry.provenance.clone(),
            ),
            None => {
                // Fallback candidate from retrieval_fusion — synthesize from
                // the vector neighbor data. Use the neighbor path as content
                // (which is the snippet/summary from retrieval_fusion, not a
                // bare file path), and composite id for provenance tracking.
                let fallback_content = if neighbor.path.len() > 10 {
                    // neighbor.path stores the snippet from retrieval_fusion
                    neighbor.path.clone()
                } else {
                    format!("[retrieval_fusion result: {}]", neighbor.id)
                };
                (
                    neighbor.id.clone(),
                    fallback_content,
                    "retrieval_fusion".to_string(),
                    now_secs, // no timestamp available, use now
                    Vec::new(),
                    Some(format!("retrieval_fusion:{}", neighbor.id)),
                )
            }
        };

        let candidate = candidate_map
            .entry(id.clone())
            .or_insert_with(|| ScoredCandidate {
                id: id.clone(),
                content: content.clone(),
                source: source.clone(),
                timestamp,
                tags: tags.clone(),
                provenance: provenance.clone(),
                fts_bm25: None,
                vector_similarity: None,
                time_decay_score: td,
                combined_score: 0.0,
            });

        candidate.vector_similarity = Some(vec_score);

        // Recompute combined score with vector contribution.
        let fts_component = candidate
            .fts_bm25
            .map(|bm25| {
                let normalized = bm25 / (bm25 + 1.0);
                WEIGHT_FTS * normalized
            })
            .unwrap_or(0.0);
        let vec_component = WEIGHT_VECTOR * vec_score;
        let td_component = WEIGHT_TIME_DECAY * candidate.time_decay_score;
        candidate.combined_score = fts_component + vec_component + td_component;
    }

    // 5. Sort by combined score descending.
    let mut scored: Vec<ScoredCandidate> = candidate_map.into_values().collect();
    scored.sort_by(|a, b| {
        b.combined_score
            .partial_cmp(&a.combined_score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let total = scored.len();
    let has_more = total > limit;
    scored.truncate(limit);

    // 6. Increment access_count for returned entries (only those in memory_entries table).
    // Fallback candidates (non-UUID ids from retrieval_fusion) are excluded since they
    // don't exist in memory_entries.
    let entries_ids: Vec<String> = scored
        .iter()
        .filter(|c| {
            // UUID format check: entries in memory_entries always have UUID ids.
            c.id.len() == 36 && c.id.chars().filter(|ch| *ch == '-').count() == 4
        })
        .map(|c| c.id.clone())
        .collect();
    if !entries_ids.is_empty() {
        if let Err(e) =
            cozmio_memory::memory_entries_store::increment_access_count(&conn, &entries_ids)
        {
            log::debug!("[memory_search] increment_access_count failed: {e}");
        }
    }

    // 7. Build result entries.
    let entries: Vec<SearchResultEntry> = scored
        .into_iter()
        .map(|c| {
            let (content, truncated) = if c.content.chars().count() > MAX_CONTENT_CHARS {
                (
                    c.content
                        .chars()
                        .take(MAX_CONTENT_CHARS)
                        .collect::<String>(),
                    true,
                )
            } else {
                (c.content, false)
            };
            SearchResultEntry {
                id: c.id,
                content,
                source: c.source,
                timestamp: c.timestamp,
                tags: c.tags,
                relevance: c.combined_score,
                provenance: c.provenance,
                truncated,
            }
        })
        .collect();

    // 8. Build suggestion if results were truncated.
    let suggestion = if has_more {
        Some(format!(
            "more results available ({} total), increase limit to see more",
            total
        ))
    } else {
        None
    };

    // 9. Log search latency for monitoring (PRD §6.1: <5ms target).
    let elapsed = search_start.elapsed();
    log::debug!(
        "[memory_search] query='{}' results={} latency={:.1}ms",
        query.text.chars().take(50).collect::<String>(),
        entries.len(),
        elapsed.as_secs_f64() * 1000.0,
    );
    if elapsed > std::time::Duration::from_millis(5) {
        log::warn!(
            "[memory_search] slow query: {:.1}ms (target <5ms) query='{}'",
            elapsed.as_secs_f64() * 1000.0,
            query.text.chars().take(30).collect::<String>(),
        );
    }

    Ok(SearchResult {
        entries,
        total,
        has_more,
        suggestion,
    })
}

// ---------------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------------

/// Check if a MemoryEntry passes the metadata filters in the query.
fn passes_filters(entry: &cozmio_memory::memory_entry::MemoryEntry, query: &SearchQuery) -> bool {
    // Source filter: entry source must be in the requested sources list.
    if let Some(ref sources) = query.sources {
        if !sources.contains(&entry.source) {
            return false;
        }
    }

    // Tags filter: entry must contain ALL requested tags (intersection).
    if let Some(ref tags) = query.tags {
        for tag in tags {
            if !entry.tags.contains(tag) {
                return false;
            }
        }
    }

    // Time range filter.
    if let Some(ref time_range) = query.time_range {
        if let Some(from) = time_range.from {
            if entry.timestamp < from {
                return false;
            }
        }
        if let Some(to) = time_range.to {
            if entry.timestamp > to {
                return false;
            }
        }
    }

    true
}

/// Look up a MemoryEntry by ID from the database.
fn lookup_entry_by_id(
    conn: &rusqlite::Connection,
    id: &str,
) -> Option<cozmio_memory::memory_entry::MemoryEntry> {
    use rusqlite::params;

    let mut stmt = conn
        .prepare(
            "SELECT id, source, timestamp, content, tags, provenance, content_hash,
                    valid_from, valid_to, access_count, created_at, updated_at
             FROM memory_entries WHERE id = ?1",
        )
        .ok()?;

    stmt.query_row(params![id], |row| {
        let tags_json: String = row.get(4)?;
        let tags: Vec<String> = serde_json::from_str(&tags_json).unwrap_or_default();
        Ok(cozmio_memory::memory_entry::MemoryEntry {
            id: row.get(0)?,
            source: row.get(1)?,
            timestamp: row.get(2)?,
            content: row.get(3)?,
            tags,
            provenance: row.get(5)?,
            content_hash: row.get(6)?,
            valid_from: row.get(7)?,
            valid_to: row.get(8)?,
            created_at: row.get(10)?,
            updated_at: row.get(11)?,
        })
    })
    .ok()
}

/// Vector search: embed the query and find nearest neighbors.
///
/// When `memory_entries` has data, searches the `memory_entry` vector table.
/// When `memory_entries` is empty, falls back to `retrieval_fusion` which
/// searches `memory_vectors` and `raw_world_vectors` tables (the legacy path).
///
/// Returns empty vec on any failure (embedding provider unavailable,
/// vector index missing, etc.) -- graceful degradation.
fn search_vector(
    data_dir: &std::path::Path,
    query_text: &str,
    limit: usize,
) -> Vec<cozmio_memory::vector::VectorNeighbor> {
    let paths = cozmio_memory::utils::paths::AppPaths::new(data_dir);
    let vector_index_path = paths.memory_runtime.vector_index_path;

    if !vector_index_path.exists() {
        return Vec::new();
    }

    // Try to create the embedding provider. Graceful degradation on failure.
    let provider = match cozmio_memory::embed_provider::create_provider(
        cozmio_memory::embed_provider::ProviderType::FastEmbed,
    ) {
        Ok(p) => p,
        Err(e) => {
            log::debug!("[memory_search] embedding provider unavailable: {e}");
            return Vec::new();
        }
    };

    // Embed the query text.
    let query_vector = match provider.embed(query_text) {
        Ok(v) => v,
        Err(e) => {
            log::debug!("[memory_search] query embedding failed: {e}");
            return Vec::new();
        }
    };

    // Primary path: search memory_entry vectors in the memory_entries vector table.
    match cozmio_memory::vector::nearest_neighbors(
        &vector_index_path,
        "memory_entry",
        &query_vector,
        limit,
    ) {
        Ok(neighbors) if !neighbors.is_empty() => {
            // memory_entries has vector data — use the primary path.
            return neighbors;
        }
        Ok(_) => {
            // memory_entry vectors returned empty — may be no data in memory_entries.
        }
        Err(e) => {
            log::debug!("[memory_search] memory_entry vector search failed: {e}");
        }
    }

    // Fallback path: use retrieval_fusion which searches memory_vectors and
    // raw_world_vectors tables (the legacy path before memory_entries existed).
    // TODO: Fix cyclic dependency and re-enable retrieval_fusion fallback.
    log::debug!("[memory_search] falling back to retrieval_fusion for vector search");
    // retrieval_fusion is temporarily disabled due to cyclic dependency.
    // Return empty results for now.
    Vec::new()
}

// ---------------------------------------------------------------------------
// ToolDef implementation
// ---------------------------------------------------------------------------

pub struct MemorySearchTool;

impl ToolDef for MemorySearchTool {
    fn name(&self) -> &'static str {
        prompt::NAME
    }

    fn description(&self) -> &'static str {
        prompt::DESCRIPTION
    }

    fn spec(&self) -> &'static Lazy<Value> {
        &prompt::SPEC
    }

    fn execution(&self) -> ToolExecutionKind {
        ToolExecutionKind::Http
    }

    fn capability(&self) -> ToolCapability {
        ToolCapability::Read
    }

    fn is_concurrency_safe(&self) -> bool {
        true
    }

    fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<Value, ToolError> {
        let text = required_str(args, "text")?;

        // Parse time_range from args.
        let time_range = if args.get("time_range").is_some() {
            let tr = args.get("time_range").unwrap();
            Some(TimeRange {
                from: tr.get("from").and_then(|v| v.as_i64()),
                to: tr.get("to").and_then(|v| v.as_i64()),
            })
        } else {
            None
        };

        // Parse sources from args.
        let sources = args.get("sources").and_then(|v| v.as_array()).map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect::<Vec<String>>()
        });

        // Parse tags from args.
        let tags = args.get("tags").and_then(|v| v.as_array()).map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect::<Vec<String>>()
        });

        let limit = optional_usize(args, "limit")?;

        let search_query = SearchQuery {
            text: text.to_string(),
            time_range,
            sources,
            tags,
            limit,
        };

        let result = tool_memory_search(ctx, &search_query)?;
        serde_json::to_value(result)
            .map_err(|e| ToolError::new("serialization_failed", e.to_string()))
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_decay_returns_1_for_current_time() {
        let now = 1000000i64;
        assert!((time_decay(now, now) - 1.0f32).abs() < 1e-6);
    }

    #[test]
    fn time_decay_decreases_with_age() {
        let now = 1000000i64;
        let one_day_ago = now - 86400;
        let one_week_ago = now - 7 * 86400;

        let decay_now = time_decay(now, now);
        let decay_1d = time_decay(one_day_ago, now);
        let decay_7d = time_decay(one_week_ago, now);

        assert!(decay_now > decay_1d, "now should decay less than 1 day ago");
        assert!(
            decay_1d > decay_7d,
            "1 day ago should decay less than 7 days ago"
        );
    }

    #[test]
    fn time_decay_never_returns_zero() {
        let now = 1000000i64;
        let very_old = now - 365 * 86400; // 1 year ago
        let decay = time_decay(very_old, now);
        assert!(decay > 0.0, "time_decay should never be zero");
    }

    #[test]
    fn time_decay_formula_matches_spec() {
        // PRD 6.8: 1 / (1 + ln(1 + days))
        let now = 1000000i64;
        let ts = now - 86400; // 1 day ago
        let days = 1.0f64;
        let expected = (1.0 / (1.0 + days.ln_1p())) as f32;
        let actual = time_decay(ts, now);
        assert!((actual - expected).abs() < 1e-6);
    }

    #[test]
    fn search_result_entry_serializes_correctly() {
        let entry = SearchResultEntry {
            id: "test-id".to_string(),
            content: "test content".to_string(),
            source: "write_tool".to_string(),
            timestamp: 1000000,
            tags: vec!["tag1".to_string()],
            relevance: 0.85,
            provenance: Some("source_ref".to_string()),
            truncated: false,
        };

        let value = serde_json::to_value(&entry).expect("serialization must succeed");
        assert!(value.is_object());
        assert_eq!(value["id"], "test-id");
        assert_eq!(value["content"], "test content");
        assert_eq!(value["source"], "write_tool");
        assert_eq!(value["timestamp"], 1000000);
        assert_eq!(value["relevance"], 0.85);
        assert!(value.get("provenance").is_some());
        assert!(!value["truncated"].as_bool().unwrap());
    }

    #[test]
    fn search_result_entry_skips_none_provenance() {
        let entry = SearchResultEntry {
            id: "test-id".to_string(),
            content: "test content".to_string(),
            source: "write_tool".to_string(),
            timestamp: 1000000,
            tags: vec![],
            relevance: 0.5,
            provenance: None,
            truncated: false,
        };

        let value = serde_json::to_value(&entry).expect("serialization must succeed");
        assert!(
            value.get("provenance").is_none(),
            "None provenance should be skipped"
        );
    }

    #[test]
    fn search_result_has_more_and_suggestion() {
        let result = SearchResult {
            entries: vec![],
            total: 20,
            has_more: true,
            suggestion: Some("more results available (20 total)".to_string()),
        };

        let value = serde_json::to_value(&result).expect("serialization must succeed");
        assert!(value["has_more"].as_bool().unwrap());
        assert!(value["suggestion"].is_string());
    }

    #[test]
    fn passes_filters_source_match() {
        let entry = cozmio_memory::memory_entry::MemoryEntry::new(
            "screen_capture",
            1000,
            "content",
            vec![],
        );
        let query = SearchQuery {
            text: "test".to_string(),
            time_range: None,
            sources: Some(vec!["screen_capture".to_string()]),
            tags: None,
            limit: None,
        };
        assert!(passes_filters(&entry, &query));
    }

    #[test]
    fn passes_filters_source_mismatch() {
        let entry = cozmio_memory::memory_entry::MemoryEntry::new(
            "screen_capture",
            1000,
            "content",
            vec![],
        );
        let query = SearchQuery {
            text: "test".to_string(),
            time_range: None,
            sources: Some(vec!["write_tool".to_string()]),
            tags: None,
            limit: None,
        };
        assert!(!passes_filters(&entry, &query));
    }

    #[test]
    fn passes_filters_tags_intersection() {
        let entry = cozmio_memory::memory_entry::MemoryEntry::new(
            "source",
            1000,
            "content",
            vec!["rust".to_string(), "memory".to_string()],
        );
        let query = SearchQuery {
            text: "test".to_string(),
            time_range: None,
            sources: None,
            tags: Some(vec!["rust".to_string()]),
            limit: None,
        };
        assert!(passes_filters(&entry, &query));

        let query_missing_tag = SearchQuery {
            text: "test".to_string(),
            time_range: None,
            sources: None,
            tags: Some(vec!["python".to_string()]),
            limit: None,
        };
        assert!(!passes_filters(&entry, &query_missing_tag));
    }

    #[test]
    fn passes_filters_time_range() {
        let entry =
            cozmio_memory::memory_entry::MemoryEntry::new("source", 5000, "content", vec![]);
        let query_in_range = SearchQuery {
            text: "test".to_string(),
            time_range: Some(TimeRange {
                from: Some(1000),
                to: Some(10000),
            }),
            sources: None,
            tags: None,
            limit: None,
        };
        assert!(passes_filters(&entry, &query_in_range));

        let query_out_of_range = SearchQuery {
            text: "test".to_string(),
            time_range: Some(TimeRange {
                from: Some(6000),
                to: None,
            }),
            sources: None,
            tags: None,
            limit: None,
        };
        assert!(!passes_filters(&entry, &query_out_of_range));
    }

    #[test]
    fn empty_text_returns_error() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = ToolContext::new(tmp.path().to_path_buf());
        let query = SearchQuery {
            text: "  ".to_string(),
            time_range: None,
            sources: None,
            tags: None,
            limit: None,
        };
        let result = tool_memory_search(&ctx, &query);
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert_eq!(err.error_kind, "invalid_argument");
    }

    #[test]
    fn missing_db_returns_empty_results() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = ToolContext::new(tmp.path().to_path_buf());
        let query = SearchQuery {
            text: "test query".to_string(),
            time_range: None,
            sources: None,
            tags: None,
            limit: None,
        };
        // The DB doesn't exist yet, but open_entries_db creates it.
        // With an empty DB, search should return empty results.
        let result = tool_memory_search(&ctx, &query).unwrap();
        assert!(result.entries.is_empty());
        assert_eq!(result.total, 0);
        assert!(!result.has_more);
    }

    #[test]
    fn memory_search_tool_def_properties() {
        let tool = MemorySearchTool;
        assert_eq!(tool.name(), "memory_search");
        assert_eq!(tool.execution(), ToolExecutionKind::Http);
        assert_eq!(tool.capability(), ToolCapability::Read);
        assert!(tool.is_concurrency_safe());
    }

    // ── RP-6: retrieval_fusion fallback tests ──────────────────

    /// When memory_entries is empty but retrieval_fusion has data (world/memory
    /// files), memory.search should still return results via the fallback path.
    #[test]
    fn search_returns_results_via_fusion_fallback_when_entries_empty() {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path().to_path_buf();

        // Set up world/memory files so retrieval_fusion can find them.
        let world_days = data_dir.join("state").join("world").join("days");
        std::fs::create_dir_all(&world_days).unwrap();
        std::fs::write(
            world_days.join("2026-06-07.md"),
            "# Day log\nWorked on recall agent\nFixed the bug\n",
        )
        .unwrap();

        let memory_dir = data_dir.join("memory");
        std::fs::create_dir_all(&memory_dir).unwrap();
        std::fs::write(
            memory_dir.join("MEMORY.md"),
            "# Project Memory\nRecall agent is important\n",
        )
        .unwrap();

        // Initialize the vector index so search_vector doesn't bail on
        // "vector index missing".
        let vector_dir = data_dir.join("memory").join("vector");
        std::fs::create_dir_all(&vector_dir).unwrap();
        let vector_index_path = vector_dir.join("index.sqlite");
        cozmio_memory::vector::init_vector_index(&vector_index_path).unwrap();

        let ctx = ToolContext::new(data_dir);
        let query = SearchQuery {
            text: "recall agent".to_string(),
            time_range: None,
            sources: None,
            tags: None,
            limit: None,
        };
        let result = tool_memory_search(&ctx, &query).unwrap();

        // Should get results from retrieval_fusion (lexical/temporal sources).
        assert!(
            !result.entries.is_empty(),
            "expected results from retrieval_fusion fallback, got {} entries",
            result.entries.len()
        );
        // At least one result should have source "retrieval_fusion" (from
        // the fallback vector path) or come from FTS5 finding no entries
        // while the fusion path found world/memory files.
    }

    /// When memory_entries has data, the search should use the primary path
    /// (memory_entries vector table) and return those results.
    #[test]
    fn search_uses_primary_path_when_entries_exist() {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path().to_path_buf();

        // Insert an entry into memory_entries so FTS5 finds it.
        let entry = cozmio_memory::memory_entry::MemoryEntry::new(
            "write_tool",
            1000000,
            "recall agent design document",
            vec!["design".to_string()],
        );
        cozmio_memory::memory_entries_store::write_entry(&data_dir, &entry).unwrap();

        let ctx = ToolContext::new(data_dir);
        let query = SearchQuery {
            text: "recall agent".to_string(),
            time_range: None,
            sources: None,
            tags: None,
            limit: None,
        };
        let result = tool_memory_search(&ctx, &query).unwrap();

        // Should get results from the primary path (FTS5 found the entry).
        assert!(
            !result.entries.is_empty(),
            "expected results from primary path, got {} entries",
            result.entries.len()
        );
        // The entry should come from memory_entries (source = "write_tool").
        assert_eq!(result.entries[0].source, "write_tool");
    }
}
