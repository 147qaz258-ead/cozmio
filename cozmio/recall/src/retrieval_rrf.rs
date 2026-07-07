//! Reciprocal Rank Fusion (RRF).
//!
//! Fuses multiple ranked candidate lists into a single ranking.
//! Standard k=60 default from the original RRF paper.

use std::collections::HashMap;

use super::types::{CandidateOrigin, FusedCandidate, RetrievalCandidate};

/// Fuse multiple candidate lists using Reciprocal Rank Fusion.
///
/// For each candidate (identified by `source_path`):
///   `rrf_score = sum(1.0 / (k + rank_i))` across all lists where it appears.
///
/// Candidates are sorted by `rrf_score` descending. When two candidates
/// have the same score, the one with more contributing sources ranks first.
///
/// `k=60` is the standard default from the original RRF paper
/// (Cormack et al., 2009).
pub fn fuse_rrf(candidate_lists: Vec<Vec<RetrievalCandidate>>, k: f64) -> Vec<FusedCandidate> {
    // Accumulate RRF scores and track all sources per source_path.
    // Key: source_path, Value: (rrf_score, best_candidate, sources_set)
    let mut accumulator: HashMap<String, (f64, RetrievalCandidate, Vec<CandidateOrigin>)> =
        HashMap::new();

    for list in &candidate_lists {
        for candidate in list {
            let rank = candidate.rank.max(1) as f64;
            let contribution = 1.0 / (k + rank);

            let entry = accumulator
                .entry(candidate.source_path.clone())
                .or_insert_with(|| (0.0, candidate.clone(), Vec::new()));

            entry.0 += contribution;

            // Track unique sources.
            if !entry.2.contains(&candidate.origin) {
                entry.2.push(candidate.origin.clone());
            }

            // Keep the candidate with the best (lowest) rank as representative.
            if candidate.rank < entry.1.rank {
                entry.1 = candidate.clone();
            }
        }
    }

    let mut fused: Vec<FusedCandidate> = accumulator
        .into_values()
        .map(|(score, candidate, sources)| FusedCandidate {
            candidate,
            rrf_score: score,
            sources,
        })
        .collect();

    // Sort by RRF score descending, then by number of sources descending.
    fused.sort_by(|a, b| {
        b.rrf_score
            .partial_cmp(&a.rrf_score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(b.sources.len().cmp(&a.sources.len()))
    });

    fused
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_candidate(path: &str, origin: CandidateOrigin, rank: usize) -> RetrievalCandidate {
        RetrievalCandidate {
            source_path: path.to_string(),
            source_range: "L1".to_string(),
            snippet: format!("snippet for {path}"),
            origin,
            rank,
        }
    }

    #[test]
    fn fuse_single_list_preserves_order() {
        let list = vec![
            make_candidate("a.md", CandidateOrigin::Lexical, 1),
            make_candidate("b.md", CandidateOrigin::Lexical, 2),
            make_candidate("c.md", CandidateOrigin::Lexical, 3),
        ];

        let fused = fuse_rrf(vec![list], 60.0);
        assert_eq!(fused.len(), 3);
        assert_eq!(fused[0].candidate.source_path, "a.md");
        assert_eq!(fused[1].candidate.source_path, "b.md");
        assert_eq!(fused[2].candidate.source_path, "c.md");
    }

    #[test]
    fn fuse_two_lists_boosts_shared_candidates() {
        let lexical = vec![
            make_candidate("a.md", CandidateOrigin::Lexical, 1),
            make_candidate("b.md", CandidateOrigin::Lexical, 2),
        ];
        let dense = vec![
            make_candidate("b.md", CandidateOrigin::Dense, 1),
            make_candidate("c.md", CandidateOrigin::Dense, 2),
        ];

        let fused = fuse_rrf(vec![lexical, dense], 60.0);

        // b.md appears in both lists, should rank first.
        assert_eq!(fused[0].candidate.source_path, "b.md");
        assert_eq!(fused[0].sources.len(), 2);
    }

    #[test]
    fn fuse_rrf_score_formula() {
        let list = vec![make_candidate("x.md", CandidateOrigin::Lexical, 1)];
        let fused = fuse_rrf(vec![list], 60.0);

        // Expected: 1 / (60 + 1) = 1/61
        let expected = 1.0 / 61.0;
        assert!((fused[0].rrf_score - expected).abs() < 1e-10);
    }

    #[test]
    fn fuse_rrf_accumulates_scores() {
        let list1 = vec![make_candidate("x.md", CandidateOrigin::Lexical, 1)];
        let list2 = vec![make_candidate("x.md", CandidateOrigin::Dense, 2)];

        let fused = fuse_rrf(vec![list1, list2], 60.0);

        // Expected: 1/(60+1) + 1/(60+2) = 1/61 + 1/62
        let expected = 1.0 / 61.0 + 1.0 / 62.0;
        assert!((fused[0].rrf_score - expected).abs() < 1e-10);
    }

    #[test]
    fn fuse_empty_lists() {
        let fused = fuse_rrf(vec![], 60.0);
        assert!(fused.is_empty());
    }

    #[test]
    fn fuse_empty_candidates() {
        let fused = fuse_rrf(vec![vec![], vec![]], 60.0);
        assert!(fused.is_empty());
    }

    #[test]
    fn fuse_deduplicates_sources() {
        // Same candidate from the same origin in two lists should not
        // double-count the source.
        let list1 = vec![make_candidate("a.md", CandidateOrigin::Lexical, 1)];
        let list2 = vec![make_candidate("a.md", CandidateOrigin::Lexical, 2)];

        let fused = fuse_rrf(vec![list1, list2], 60.0);
        assert_eq!(fused.len(), 1);
        // Score should accumulate (two contributions), but sources should
        // have only one Lexical entry.
        assert_eq!(fused[0].sources.len(), 1);
        assert_eq!(fused[0].sources[0], CandidateOrigin::Lexical);
    }

    #[test]
    fn fuse_rank_zero_treated_as_one() {
        // Rank 0 should be treated as rank 1 (max(1, rank)).
        let list = vec![make_candidate("a.md", CandidateOrigin::Lexical, 0)];
        let fused = fuse_rrf(vec![list], 60.0);

        let expected = 1.0 / (60.0 + 1.0);
        assert!((fused[0].rrf_score - expected).abs() < 1e-10);
    }

    #[test]
    fn fuse_uses_best_rank_as_representative() {
        let list1 = vec![make_candidate("a.md", CandidateOrigin::Lexical, 5)];
        let list2 = vec![make_candidate("a.md", CandidateOrigin::Dense, 1)];

        let fused = fuse_rrf(vec![list1, list2], 60.0);
        // Representative candidate should have rank=1 (from Dense list).
        assert_eq!(fused[0].candidate.rank, 1);
        assert_eq!(fused[0].candidate.origin, CandidateOrigin::Dense);
    }
}
