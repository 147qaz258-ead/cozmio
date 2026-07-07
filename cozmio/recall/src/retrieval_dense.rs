//! Dense (vector) retrieval: nearest-neighbor search on vector indexes.
//!
//! Queries both `memory_vectors` and `raw_world_vectors` tables through a
//! recall-local read-only compatibility reader. Returns empty vec on any
//! failure (DB unavailable, no data, etc.) and never propagates errors to caller.

use std::path::Path;

use super::types::{CandidateOrigin, RetrievalCandidate};

#[path = "retrieval_dense_compat.rs"]
mod memory_vector_read_compat;

/// Search vector index for nearest neighbors.
///
/// Queries both `memory_vectors` (chunks) and `raw_world_vectors`
/// (screen-memory ranges). Returns empty if the vector DB is
/// unavailable or has no data. Failures in either table are logged
/// and the other table's results are still returned.
pub fn search_dense(
    vector_db_path: &Path,
    query_embedding: &[f32],
    limit: usize,
) -> Result<Vec<RetrievalCandidate>, String> {
    if !vector_db_path.exists() {
        return Ok(Vec::new());
    }

    let mut candidates: Vec<RetrievalCandidate> = Vec::new();

    // Search memory_vectors (chunks).
    match memory_vector_read_compat::nearest_chunk_neighbors(vector_db_path, query_embedding, limit)
    {
        Ok(neighbors) => {
            for (i, n) in neighbors.iter().enumerate() {
                candidates.push(RetrievalCandidate {
                    source_path: n.path.clone(),
                    source_range: format!("chunk:{}", n.id),
                    snippet: format!("sim={:.4}", n.similarity),
                    origin: CandidateOrigin::Dense,
                    rank: i + 1,
                });
            }
        }
        Err(e) => {
            log::debug!("[retrieval_fusion] memory_vectors search failed: {e}");
        }
    }

    // Search raw_world_vectors (screen-memory ranges).
    match memory_vector_read_compat::nearest_raw_world_neighbors(
        vector_db_path,
        query_embedding,
        limit,
    ) {
        Ok(neighbors) => {
            let offset = candidates.len();
            for (i, n) in neighbors.iter().enumerate() {
                candidates.push(RetrievalCandidate {
                    source_path: n.source_ref.clone(),
                    source_range: format!("{}-{}", n.start_ms, n.end_ms),
                    snippet: format!("sim={:.4}", n.similarity),
                    origin: CandidateOrigin::Dense,
                    rank: offset + i + 1,
                });
            }
        }
        Err(e) => {
            log::debug!("[retrieval_fusion] raw_world_vectors search failed: {e}");
        }
    }

    Ok(candidates)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_dense_returns_empty_when_db_missing() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("nonexistent.sqlite");
        let embedding = vec![1.0f32, 0.0, 0.0];

        let result = search_dense(&db_path, &embedding, 5).unwrap();
        assert!(result.is_empty());
    }

    #[test]
    fn search_dense_returns_empty_on_empty_index() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("vector").join("index.sqlite");
        memory_vector_read_compat::init_memory_vector_index(&db_path).unwrap();
        memory_vector_read_compat::init_raw_world_vector_index(&db_path).unwrap();

        let embedding = vec![1.0f32, 0.0, 0.0];
        let result = search_dense(&db_path, &embedding, 5).unwrap();
        assert!(result.is_empty());
    }

    #[test]
    fn search_dense_returns_candidates_from_memory_vectors() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("vector").join("index.sqlite");
        memory_vector_read_compat::init_memory_vector_index(&db_path).unwrap();
        memory_vector_read_compat::embed_memory_chunk(&db_path).unwrap();

        let embedding = vec![1.0f32; memory_vector_read_compat::mock_embedding_dimension()];
        let result = search_dense(&db_path, &embedding, 5).unwrap();
        assert!(!result.is_empty());
        assert_eq!(result[0].origin, CandidateOrigin::Dense);
        assert!(result[0].source_path.contains("chunks/test.md"));
    }

    #[test]
    fn search_dense_returns_candidates_from_raw_world_vectors() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("vector").join("index.sqlite");
        memory_vector_read_compat::init_raw_world_vector_index(&db_path).unwrap();
        memory_vector_read_compat::embed_raw_world_range(&db_path).unwrap();

        let embedding = vec![1.0f32; memory_vector_read_compat::mock_embedding_dimension()];
        let result = search_dense(&db_path, &embedding, 5).unwrap();
        assert!(!result.is_empty());
        assert!(result
            .iter()
            .any(|c| c.source_path == "screen_memory:range:1000:2000"));
    }
}
