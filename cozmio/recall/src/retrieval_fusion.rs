//! Internal fusion candidate generator for the Recall Agent.
//!
//! Generates retrieval candidates from multiple sources (lexical,
//! dense/vector, temporal) and fuses them using Reciprocal Rank Fusion.
//!
//! This is an internal module — no model-facing tool spec is added.
//! All candidates carry factual provenance (source_path, snippet,
//! source_range) and no semantic labels.

#[path = "retrieval_dense.rs"]
pub mod dense;
#[path = "retrieval_lexical.rs"]
pub mod lexical;
#[path = "retrieval_rrf.rs"]
pub mod rrf;
#[path = "retrieval_temporal.rs"]
pub mod temporal;
#[path = "retrieval_types.rs"]
pub mod types;

use std::path::Path;

pub use types::{CandidateOrigin, CandidateTrace, FusedCandidate, FusionTrace, RetrievalCandidate};

/// Run retrieval fusion across all sources (lexical, dense, temporal),
/// fuse with RRF, and return fused candidates with a full provenance trace.
///
/// - `data_root`: base directory containing `state/world/` and `memory/`
/// - `vector_db_path`: path to the vector index SQLite file
/// - `query`: the user query string
/// - `query_embedding`: optional dense embedding for the query (if None,
///   dense search is skipped)
/// - `limit`: max candidates per source before fusion
///
/// Returns `(fused_candidates, fusion_trace)`. On any source failure,
/// that source contributes zero candidates and the others proceed.
pub fn run_retrieval_fusion(
    data_root: &Path,
    vector_db_path: &Path,
    query: &str,
    query_embedding: Option<&[f32]>,
    limit: usize,
) -> (Vec<FusedCandidate>, FusionTrace) {
    // 1. Lexical search
    let lexical_candidates = lexical::search_lexical(data_root, query, limit).unwrap_or_else(|e| {
        log::debug!("[retrieval_fusion] lexical search failed: {e}");
        Vec::new()
    });

    // 2. Dense search (if embedding provided)
    let dense_candidates = match query_embedding {
        Some(emb) => dense::search_dense(vector_db_path, emb, limit).unwrap_or_else(|e| {
            log::debug!("[retrieval_fusion] dense search failed: {e}");
            Vec::new()
        }),
        None => Vec::new(),
    };

    // 3. Temporal search
    let temporal_candidates = temporal::search_temporal(data_root, limit).unwrap_or_else(|e| {
        log::debug!("[retrieval_fusion] temporal search failed: {e}");
        Vec::new()
    });

    let lexical_count = lexical_candidates.len();
    let dense_count = dense_candidates.len();
    let temporal_count = temporal_candidates.len();

    // 4. Fuse with RRF
    let mut candidate_lists = Vec::new();
    if !lexical_candidates.is_empty() {
        candidate_lists.push(lexical_candidates);
    }
    if !dense_candidates.is_empty() {
        candidate_lists.push(dense_candidates);
    }
    if !temporal_candidates.is_empty() {
        candidate_lists.push(temporal_candidates);
    }

    let fused = rrf::fuse_rrf(candidate_lists, 60.0);

    // 5. Build trace
    let candidates_trace: Vec<CandidateTrace> = fused
        .iter()
        .enumerate()
        .map(|(i, fc)| CandidateTrace {
            source_path: fc.candidate.source_path.clone(),
            surfaced_by: fc.sources.clone(),
            rrf_rank: i + 1,
            rrf_score: fc.rrf_score,
        })
        .collect();

    let trace = FusionTrace {
        query: query.to_string(),
        lexical_count,
        dense_count,
        temporal_count,
        fused_count: fused.len(),
        candidates: candidates_trace,
    };

    (fused, trace)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup_test_files(root: &Path) {
        let days = root.join("state").join("world").join("days");
        std::fs::create_dir_all(&days).unwrap();
        std::fs::write(
            days.join("2026-06-07.md"),
            "# Day log\nWorked on recall agent\nFixed the bug\n",
        )
        .unwrap();
        std::fs::write(
            days.join("2026-06-08.md"),
            "# Today\nReviewed pull request\nMerged the PR\n",
        )
        .unwrap();

        let sessions = root.join("state").join("self").join("sessions");
        std::fs::create_dir_all(&sessions).unwrap();
        std::fs::write(
            sessions.join("session-01.md"),
            "Session notes\nrecall agent design\n",
        )
        .unwrap();

        let memory = root.join("memory");
        std::fs::create_dir_all(&memory).unwrap();
        std::fs::write(
            memory.join("MEMORY.md"),
            "# Project Memory\nRecall agent is important\n",
        )
        .unwrap();
    }

    #[test]
    fn run_retrieval_fusion_returns_trace() {
        let dir = tempfile::tempdir().unwrap();
        setup_test_files(dir.path());

        let db_path = dir.path().join("vector").join("index.sqlite");

        let (fused, trace) = run_retrieval_fusion(dir.path(), &db_path, "recall agent", None, 10);

        // Should have some candidates from lexical + temporal
        assert!(
            !fused.is_empty(),
            "expected fused candidates from lexical/temporal"
        );
        assert!(trace.lexical_count > 0, "expected lexical candidates");
        assert_eq!(trace.dense_count, 0, "no embedding provided");
        assert!(trace.temporal_count > 0, "expected temporal candidates");
        assert_eq!(trace.fused_count, fused.len());
        assert_eq!(trace.query, "recall agent");
    }

    #[test]
    fn candidate_trace_has_sources() {
        let dir = tempfile::tempdir().unwrap();
        setup_test_files(dir.path());

        let db_path = dir.path().join("vector").join("index.sqlite");

        let (_fused, trace) = run_retrieval_fusion(dir.path(), &db_path, "recall", None, 10);

        // Every candidate trace should have at least one source
        for ct in &trace.candidates {
            assert!(
                !ct.surfaced_by.is_empty(),
                "candidate {} has no sources",
                ct.source_path
            );
            assert!(ct.rrf_rank > 0);
            assert!(ct.rrf_score > 0.0);
        }
    }

    #[test]
    fn run_retrieval_fusion_empty_query() {
        let dir = tempfile::tempdir().unwrap();
        setup_test_files(dir.path());

        let db_path = dir.path().join("vector").join("index.sqlite");

        let (fused, trace) = run_retrieval_fusion(dir.path(), &db_path, "", None, 10);

        // Lexical returns empty for empty query, temporal still returns candidates
        assert_eq!(trace.lexical_count, 0);
        // Temporal returns recent files regardless of query
        assert!(trace.temporal_count > 0);
        assert_eq!(trace.fused_count, fused.len());
    }

    #[test]
    fn run_retrieval_fusion_missing_root() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("nonexistent.sqlite");

        let (fused, trace) =
            run_retrieval_fusion(Path::new("/nonexistent_root"), &db_path, "test", None, 10);

        assert!(fused.is_empty());
        assert_eq!(trace.lexical_count, 0);
        assert_eq!(trace.dense_count, 0);
        assert_eq!(trace.temporal_count, 0);
        assert_eq!(trace.fused_count, 0);
    }
}
