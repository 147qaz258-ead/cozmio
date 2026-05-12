//! Resonance: Vector/text recall of original memory texts.
//!
//! Retrieves original text bodies and retrieval metadata from agent memory.
//! Does not assign intent labels — it only selects and scores recalled texts.

use cozmio_memory::{AgentMemoryStore, EmbeddingProvider, HybridRecallBatch, HybridRecallResult};

/// A single resonance hit: original text + retrieval metadata.
///
/// Code owns the envelope (score, source_refs, layer). The body text is
/// pass-through from memory — code must not rewrite it into semantic fields.
#[derive(Debug, Clone, PartialEq)]
pub struct ResonanceHit {
    pub body: String,
    pub score: f32,
    pub source_refs: Vec<String>,
    pub layer: String,
    pub fallback_reason: Option<String>,
}

impl ResonanceHit {
    /// Build a ResonanceHit from a HybridRecallResult.
    fn from_recall_result(result: &HybridRecallResult) -> Self {
        let source_refs = serde_json::from_str::<Vec<String>>(&result.memory.source_refs_json)
            .unwrap_or_default();
        Self {
            body: result.memory.body.clone(),
            score: result.score,
            source_refs,
            layer: result.memory.layer.clone(),
            fallback_reason: result.fallback_reason.clone(),
        }
    }
}

/// Result of a resonance query, including mechanical metadata.
#[derive(Debug, Clone, PartialEq)]
pub struct ResonanceResult {
    pub hits: Vec<ResonanceHit>,
    pub provider: String,
    pub vector_available: bool,
    pub fallback_reason: Option<String>,
}

/// Query resonance against agent memory.
///
/// Accepts a query text (typically a factual scene summary or window context),
/// and retrieves original memory texts ranked by relevance.
///
/// If the embedding provider is available and embeddings exist, uses hybrid
/// vector+text retrieval. Otherwise falls back to text-only matching and
/// records the fallback reason.
pub fn query_resonance(
    store: &AgentMemoryStore<'_>,
    query_text: &str,
    limit: usize,
    embedding_provider: Option<&dyn EmbeddingProvider>,
) -> ResonanceResult {
    let batch = match store.recall_active_hybrid_with_status(query_text, limit, embedding_provider)
    {
        Ok(batch) => batch,
        Err(error) => {
            log::warn!("Resonance query failed: {}", error);
            HybridRecallBatch {
                results: Vec::new(),
                provider: provider_label(embedding_provider),
                vector_available: false,
                fallback_reason: Some(format!("resonance_query_error:{error}")),
            }
        }
    };

    resonance_result_from_batch(&batch)
}

/// Convert a HybridRecallBatch into a ResonanceResult.
fn resonance_result_from_batch(batch: &HybridRecallBatch) -> ResonanceResult {
    let hits = batch
        .results
        .iter()
        .map(ResonanceHit::from_recall_result)
        .collect();

    ResonanceResult {
        hits,
        provider: batch.provider.clone(),
        vector_available: batch.vector_available,
        fallback_reason: batch.fallback_reason.clone(),
    }
}

/// Format a provider label for metadata reporting.
fn provider_label(embedding_provider: Option<&dyn EmbeddingProvider>) -> String {
    embedding_provider
        .map(|provider| {
            format!(
                "model:{};dimension:{}",
                provider.model_name(),
                provider.dimension()
            )
        })
        .unwrap_or_else(|| "none".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cozmio_memory::{run_migrations, Database, EmbeddingProvider, MemoryError, MemoryWrite};
    use std::fs;

    fn test_db(name: &str) -> Database {
        let path =
            std::env::temp_dir().join(format!("cozmio_resonance_{name}_{}.db", std::process::id()));
        let _ = fs::remove_file(&path);
        let db = Database::new(&path).unwrap();
        run_migrations(&db).unwrap();
        db
    }

    struct StaticProvider {
        vector: Vec<f32>,
    }

    impl EmbeddingProvider for StaticProvider {
        fn embed(&self, _text: &str) -> Result<Vec<f32>, MemoryError> {
            Ok(self.vector.clone())
        }

        fn dimension(&self) -> usize {
            self.vector.len()
        }

        fn is_available(&self) -> bool {
            true
        }

        fn model_name(&self) -> &str {
            "test-resonance-provider"
        }
    }

    #[test]
    fn query_resonance_returns_text_fallback_when_no_provider() {
        let db = test_db("text_fallback");
        let store = AgentMemoryStore::new(&db);
        store
            .remember_memory(MemoryWrite {
                body: String::from("User prefers not to auto-approve executor actions."),
                layer: String::from("reflection"),
                lifecycle: String::from("active"),
                source_refs: vec![String::from("experience:trace-1:feedback")],
                supersedes_id: None,
                producer: String::from("test-consolidator"),
                expires_at: None,
            })
            .unwrap();

        let result = query_resonance(&store, "executor actions approval", 4, None);

        assert_eq!(result.hits.len(), 1);
        assert_eq!(result.hits[0].layer, "reflection");
        assert!(result.hits[0].body.contains("not to auto-approve"));
        assert_eq!(
            result.hits[0].source_refs,
            vec!["experience:trace-1:feedback"]
        );
        assert!(!result.vector_available);
        assert!(result.fallback_reason.is_some());
        assert_eq!(result.provider, "none");
    }

    #[test]
    fn query_resonance_uses_vector_when_provider_and_embeddings_exist() {
        let db = test_db("vector");
        let store = AgentMemoryStore::new(&db);
        let memory_id = store
            .remember_memory(MemoryWrite {
                body: String::from("User explored Windows file explorer image paths."),
                layer: String::from("episode"),
                lifecycle: String::from("active"),
                source_refs: vec![String::from("experience:trace-vec:explorer")],
                supersedes_id: None,
                producer: String::from("test-consolidator"),
                expires_at: None,
            })
            .unwrap();
        store
            .set_memory_embedding(memory_id, &[1.0, 0.0], "test-resonance-provider")
            .unwrap();

        // Insert a non-matching memory
        store
            .remember_memory(MemoryWrite {
                body: String::from("Completely unrelated topic about cooking recipes."),
                layer: String::from("episode"),
                lifecycle: String::from("active"),
                source_refs: vec![String::from("experience:trace-vec:cooking")],
                supersedes_id: None,
                producer: String::from("test-consolidator"),
                expires_at: None,
            })
            .unwrap();

        let provider = StaticProvider {
            vector: vec![1.0, 0.0],
        };
        let result = query_resonance(&store, "file explorer paths", 4, Some(&provider));

        assert!(!result.hits.is_empty());
        assert!(result.vector_available);
        assert!(
            result.fallback_reason.is_none() || result.fallback_reason.as_deref() == Some("none")
        );
        // The vector-similar memory should rank first
        assert!(result.hits[0].body.contains("file explorer"));
    }

    #[test]
    fn query_resonance_handles_empty_store() {
        let db = test_db("empty");
        let store = AgentMemoryStore::new(&db);

        let result = query_resonance(&store, "any query", 4, None);

        assert!(result.hits.is_empty());
        assert!(!result.vector_available);
    }

    #[test]
    fn resonance_hit_preserves_source_refs() {
        let db = test_db("source_refs");
        let store = AgentMemoryStore::new(&db);
        store
            .remember_memory(MemoryWrite {
                body: String::from("Memory with multiple source refs."),
                layer: String::from("reflection"),
                lifecycle: String::from("active"),
                source_refs: vec![
                    String::from("experience:trace-sr:event1"),
                    String::from("session:session-sr-1"),
                    String::from("episode:episode-sr-1"),
                ],
                supersedes_id: None,
                producer: String::from("test-consolidator"),
                expires_at: None,
            })
            .unwrap();

        let result = query_resonance(&store, "multiple source refs", 4, None);

        assert_eq!(result.hits.len(), 1);
        assert_eq!(result.hits[0].source_refs.len(), 3);
        assert!(result.hits[0]
            .source_refs
            .contains(&"experience:trace-sr:event1".to_string()));
        assert!(result.hits[0]
            .source_refs
            .contains(&"session:session-sr-1".to_string()));
        assert!(result.hits[0]
            .source_refs
            .contains(&"episode:episode-sr-1".to_string()));
    }

    #[test]
    fn resonance_hit_preserves_layer() {
        let db = test_db("layer");
        let store = AgentMemoryStore::new(&db);
        store
            .remember_memory(MemoryWrite {
                body: String::from("A reflection layer memory."),
                layer: String::from("reflection"),
                lifecycle: String::from("active"),
                source_refs: vec![String::from("test:layer")],
                supersedes_id: None,
                producer: String::from("test"),
                expires_at: None,
            })
            .unwrap();
        store
            .remember_memory(MemoryWrite {
                body: String::from("An episode layer memory."),
                layer: String::from("episode"),
                lifecycle: String::from("active"),
                source_refs: vec![String::from("test:layer")],
                supersedes_id: None,
                producer: String::from("test"),
                expires_at: None,
            })
            .unwrap();

        let result = query_resonance(&store, "layer memory", 10, None);

        assert_eq!(result.hits.len(), 2);
        let layers: Vec<&str> = result.hits.iter().map(|h| h.layer.as_str()).collect();
        assert!(layers.contains(&"reflection"));
        assert!(layers.contains(&"episode"));
    }

    #[test]
    fn resonance_result_records_fallback_when_vector_not_available() {
        let db = test_db("fallback_record");
        let store = AgentMemoryStore::new(&db);
        store
            .remember_memory(MemoryWrite {
                body: String::from("Test fallback recording."),
                layer: String::from("episode"),
                lifecycle: String::from("active"),
                source_refs: vec![String::from("test:fallback")],
                supersedes_id: None,
                producer: String::from("test"),
                expires_at: None,
            })
            .unwrap();

        // No provider => text fallback
        let result = query_resonance(&store, "fallback", 4, None);

        assert!(!result.vector_available);
        assert!(result.fallback_reason.is_some());
        let reason = result.fallback_reason.unwrap();
        assert!(
            reason.contains("embedding_provider_not_configured"),
            "Expected fallback reason to mention provider, got: {}",
            reason
        );
    }

    #[test]
    fn query_resonance_respects_limit() {
        let db = test_db("limit");
        let store = AgentMemoryStore::new(&db);
        for i in 0..10 {
            store
                .remember_memory(MemoryWrite {
                    body: format!("Resonance limit test memory number {i}."),
                    layer: String::from("episode"),
                    lifecycle: String::from("active"),
                    source_refs: vec![format!("test:limit:{i}")],
                    supersedes_id: None,
                    producer: String::from("test"),
                    expires_at: None,
                })
                .unwrap();
        }

        let result = query_resonance(&store, "resonance limit test memory", 3, None);

        assert!(result.hits.len() <= 3);
    }
}
