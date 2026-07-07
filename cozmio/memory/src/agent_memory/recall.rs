use crate::embed_provider::EmbeddingProvider;
use crate::error::MemoryError;
use crate::search::{cosine_similarity, decode_embedding_blob};
use rusqlite::params;
use std::collections::HashSet;

use super::store::AgentMemoryStore;
use super::types::*;

impl<'a> AgentMemoryStore<'a> {
    pub fn recall_active_by_text(
        &self,
        text: &str,
        limit: usize,
    ) -> Result<Vec<AgentMemory>, MemoryError> {
        let mut memories = self.list_active()?;
        memories.retain(|memory| recall_score(&memory.body, text) > 0);
        memories.sort_by(|left, right| {
            recall_score(&right.body, text)
                .cmp(&recall_score(&left.body, text))
                .then_with(|| right.used_count.cmp(&left.used_count))
                .then_with(|| left.id.cmp(&right.id))
        });
        memories.truncate(limit);
        Ok(memories)
    }

    pub fn recall_active_hybrid(
        &self,
        text: &str,
        limit: usize,
        embed_provider: Option<&dyn EmbeddingProvider>,
    ) -> Result<Vec<HybridRecallResult>, MemoryError> {
        Ok(self
            .recall_active_hybrid_with_status(text, limit, embed_provider)?
            .results)
    }

    pub fn recall_active_hybrid_with_status(
        &self,
        text: &str,
        limit: usize,
        embed_provider: Option<&dyn EmbeddingProvider>,
    ) -> Result<HybridRecallBatch, MemoryError> {
        if limit == 0 {
            return Ok(HybridRecallBatch {
                results: Vec::new(),
                provider: "none".to_string(),
                vector_available: false,
                fallback_reason: None,
            });
        }

        let text_fallback =
            |reason: String, provider: String| -> Result<HybridRecallBatch, MemoryError> {
                let results = self
                    .recall_active_by_text(text, limit)?
                    .into_iter()
                    .map(|memory| {
                        let text_score = recall_score(&memory.body, text);
                        HybridRecallResult {
                            memory,
                            score: text_score as f32,
                            source: "text_fallback".to_string(),
                            provider: provider.clone(),
                            vector_available: false,
                            fallback_reason: Some(reason.clone()),
                            text_score,
                            vector_score: None,
                        }
                    })
                    .collect();
                Ok(HybridRecallBatch {
                    results,
                    provider,
                    vector_available: false,
                    fallback_reason: Some(reason),
                })
            };

        let Some(provider) = embed_provider else {
            return text_fallback(
                "embedding_provider_not_configured".to_string(),
                "none".to_string(),
            );
        };

        let provider_label = format!(
            "model:{};dimension:{}",
            provider.model_name(),
            provider.dimension()
        );
        if !provider.is_available() {
            return text_fallback(
                provider
                    .unavailable_reason()
                    .unwrap_or("embedding_provider_unavailable")
                    .to_string(),
                provider_label,
            );
        }

        let query_vector = match provider.embed(text) {
            Ok(vector) => vector,
            Err(error) => {
                return text_fallback(format!("query_embedding_failed:{error}"), provider_label);
            }
        };

        let vector_rows =
            self.vector_candidate_rows(provider.model_name(), provider.dimension())?;
        if vector_rows.is_empty() {
            return text_fallback(
                format!(
                    "no_active_agent_memory_embeddings_for_model:{}:dimension:{}",
                    provider.model_name(),
                    provider.dimension()
                ),
                provider_label,
            );
        }

        let mut results = Vec::new();
        for (memory, embedding) in vector_rows {
            let Some(vector_score) = cosine_similarity(&query_vector, &embedding) else {
                continue;
            };
            let text_score = recall_score(&memory.body, text);
            results.push(HybridRecallResult {
                memory,
                score: vector_score + (text_score as f32 * 0.05),
                source: "hybrid_vector".to_string(),
                provider: provider_label.clone(),
                vector_available: true,
                fallback_reason: None,
                text_score,
                vector_score: Some(vector_score),
            });
        }

        if results.is_empty() {
            return text_fallback(
                "active_agent_memory_embeddings_unusable".to_string(),
                provider_label,
            );
        }

        results.sort_by(|left, right| {
            right
                .score
                .partial_cmp(&left.score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| right.memory.used_count.cmp(&left.memory.used_count))
                .then_with(|| left.memory.id.cmp(&right.memory.id))
        });
        results.truncate(limit);
        Ok(HybridRecallBatch {
            results,
            provider: provider_label,
            vector_available: true,
            fallback_reason: None,
        })
    }

    pub(crate) fn vector_candidate_rows(
        &self,
        model_name: &str,
        dimension: usize,
    ) -> Result<Vec<(AgentMemory, Vec<f32>)>, MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, body, layer, lifecycle, source_refs_json, supersedes_id, producer,
                    used_count, last_used_at, created_at, updated_at, rejected_reason, expires_at,
                    embedding
             FROM agent_memories
             WHERE lifecycle = 'active'
               AND (expires_at IS NULL OR expires_at > datetime('now'))
               AND embedding IS NOT NULL
               AND embedding_model = ?1
               AND embedding_dimension = ?2
             ORDER BY id ASC",
        )?;
        let rows = stmt.query_map(
            params![model_name, dimension as i64],
            |row: &rusqlite::Row<'_>| {
                let memory = AgentMemory {
                    id: Some(row.get(0)?),
                    body: row.get(1)?,
                    layer: row.get(2)?,
                    lifecycle: row.get(3)?,
                    source_refs_json: row.get(4)?,
                    supersedes_id: row.get(5)?,
                    producer: row.get(6)?,
                    used_count: row.get(7)?,
                    last_used_at: row.get(8)?,
                    created_at: row.get(9)?,
                    updated_at: row.get(10)?,
                    rejected_reason: row.get(11)?,
                    expires_at: row.get(12)?,
                };
                let blob: Vec<u8> = row.get(13)?;
                Ok((memory, blob))
            },
        )?;

        let mut candidates = Vec::new();
        for row in rows {
            let (memory, blob) = row?;
            if let Some(embedding) = decode_embedding_blob(&blob) {
                if embedding.len() == dimension {
                    candidates.push((memory, embedding));
                }
            }
        }
        Ok(candidates)
    }
}

fn recall_score(body: &str, text: &str) -> usize {
    let body = body.to_lowercase();
    recall_terms(text)
        .iter()
        .filter(|term| body.contains(term.as_str()))
        .count()
}

fn recall_terms(text: &str) -> HashSet<String> {
    text.split(|ch: char| !(ch.is_alphanumeric() || ch == '_' || ch as u32 > 0x7f))
        .map(str::trim)
        .filter(|term| term.chars().count() >= 2)
        .map(str::to_lowercase)
        .collect()
}
