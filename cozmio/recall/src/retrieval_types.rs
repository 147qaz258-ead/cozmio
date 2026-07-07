//! Core types for retrieval fusion.
//!
//! A `RetrievalCandidate` is a single match from any retrieval source
//! (lexical, dense, temporal, exact path). Candidates carry factual
//! provenance only — no semantic labels.

/// A candidate from any retrieval source.
#[derive(Debug, Clone)]
pub struct RetrievalCandidate {
    /// Path to the source file (e.g., "world/days/2026-06-07.md")
    pub source_path: String,
    /// Line range or byte range in the source (e.g., "L100-L150")
    pub source_range: String,
    /// Short text snippet (first ~200 chars of the match)
    pub snippet: String,
    /// Which source produced this candidate
    pub origin: CandidateOrigin,
    /// Raw rank from this source (1 = best)
    pub rank: usize,
}

/// Identifies which retrieval source produced a candidate.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize)]
pub enum CandidateOrigin {
    /// Full-text search over markdown files
    Lexical,
    /// Vector similarity search (memory_vectors / raw_world_vectors)
    Dense,
    /// Recency-based discovery (mtime-sorted file listing)
    Temporal,
    /// Exact path match from glob or explicit reference
    ExactPath,
}

/// A fused candidate with its Reciprocal Rank Fusion score.
#[derive(Debug, Clone)]
pub struct FusedCandidate {
    /// The best representative candidate (highest-scoring source)
    pub candidate: RetrievalCandidate,
    /// RRF score: sum(1 / (k + rank_i)) across all source lists
    pub rrf_score: f64,
    /// All sources that contributed to this candidate
    pub sources: Vec<CandidateOrigin>,
}

/// Trace of how a single candidate was surfaced during fusion.
#[derive(Debug, Clone, serde::Serialize)]
pub struct CandidateTrace {
    pub source_path: String,
    pub surfaced_by: Vec<CandidateOrigin>,
    pub rrf_rank: usize,
    pub rrf_score: f64,
}

/// Full fusion trace for a query — records per-source counts and
/// per-candidate provenance for debugging and eval attribution.
#[derive(Debug, Clone, serde::Serialize)]
pub struct FusionTrace {
    pub query: String,
    pub lexical_count: usize,
    pub dense_count: usize,
    pub temporal_count: usize,
    pub fused_count: usize,
    pub candidates: Vec<CandidateTrace>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retrieval_candidate_fields_roundtrip() {
        let c = RetrievalCandidate {
            source_path: "world/days/2026-06-07.md".to_string(),
            source_range: "L10-L20".to_string(),
            snippet: "some text".to_string(),
            origin: CandidateOrigin::Lexical,
            rank: 1,
        };
        assert_eq!(c.source_path, "world/days/2026-06-07.md");
        assert_eq!(c.source_range, "L10-L20");
        assert_eq!(c.origin, CandidateOrigin::Lexical);
        assert_eq!(c.rank, 1);
    }

    #[test]
    fn candidate_origin_equality() {
        assert_eq!(CandidateOrigin::Lexical, CandidateOrigin::Lexical);
        assert_ne!(CandidateOrigin::Lexical, CandidateOrigin::Dense);
        assert_ne!(CandidateOrigin::Temporal, CandidateOrigin::ExactPath);
    }

    #[test]
    fn candidate_origin_is_hashable() {
        use std::collections::HashSet;
        let mut set = HashSet::new();
        set.insert(CandidateOrigin::Lexical);
        set.insert(CandidateOrigin::Dense);
        set.insert(CandidateOrigin::Temporal);
        set.insert(CandidateOrigin::ExactPath);
        assert_eq!(set.len(), 4);
    }

    #[test]
    fn fused_candidate_stores_sources() {
        let c = RetrievalCandidate {
            source_path: "memory/MEMORY.md".to_string(),
            source_range: "L1-L5".to_string(),
            snippet: "hello".to_string(),
            origin: CandidateOrigin::Dense,
            rank: 3,
        };
        let fused = FusedCandidate {
            candidate: c,
            rrf_score: 0.032,
            sources: vec![CandidateOrigin::Dense, CandidateOrigin::Lexical],
        };
        assert_eq!(fused.sources.len(), 2);
        assert!((fused.rrf_score - 0.032).abs() < 1e-9);
    }

    #[test]
    fn candidate_trace_is_serializable() {
        let trace = CandidateTrace {
            source_path: "world/days/2026-06-08.md".to_string(),
            surfaced_by: vec![CandidateOrigin::Lexical, CandidateOrigin::Temporal],
            rrf_rank: 1,
            rrf_score: 0.033,
        };
        let json = serde_json::to_string(&trace).unwrap();
        assert!(json.contains("Lexical"));
        assert!(json.contains("Temporal"));
    }

    #[test]
    fn fusion_trace_is_serializable() {
        let trace = FusionTrace {
            query: "test query".to_string(),
            lexical_count: 5,
            dense_count: 3,
            temporal_count: 2,
            fused_count: 7,
            candidates: vec![CandidateTrace {
                source_path: "world/days/2026-06-08.md".to_string(),
                surfaced_by: vec![CandidateOrigin::Lexical],
                rrf_rank: 1,
                rrf_score: 0.016,
            }],
        };
        let json = serde_json::to_string(&trace).unwrap();
        assert!(json.contains("test query"));
        assert!(json.contains("lexical_count"));
        assert!(json.contains("fused_count"));
    }
}
