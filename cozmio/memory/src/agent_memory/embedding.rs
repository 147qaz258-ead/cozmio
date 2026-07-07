use crate::embed_provider::EmbeddingProvider;
use crate::error::MemoryError;
use crate::search::encode_embedding_blob;
use rusqlite::params;

use super::store::AgentMemoryStore;
use super::types::*;

impl<'a> AgentMemoryStore<'a> {
    pub fn set_memory_embedding(
        &self,
        id: i64,
        embedding: &[f32],
        model: &str,
    ) -> Result<(), MemoryError> {
        validate_non_empty("embedding model", model)?;
        let conn = self.0.conn.lock().unwrap();
        let rows = conn.execute(
            "UPDATE agent_memories
             SET embedding = ?2,
                 embedding_model = ?3,
                 embedding_dimension = ?4,
                 embedding_generated_at = datetime('now'),
                 updated_at = datetime('now')
             WHERE id = ?1",
            params![
                id,
                encode_embedding_blob(embedding),
                model,
                embedding.len() as i64
            ],
        )?;
        ensure_rows_affected(rows, "agent memory", id)
    }

    pub fn embed_pending_active_memories(
        &self,
        limit: usize,
        provider_name: &str,
        model_name: &str,
        embed_provider: &dyn EmbeddingProvider,
    ) -> Result<AgentMemoryEmbeddingBackfillResult, MemoryError> {
        validate_non_empty("embedding provider", provider_name)?;
        validate_non_empty("embedding model", model_name)?;
        let dimension = embed_provider.dimension();
        let mut result = AgentMemoryEmbeddingBackfillResult {
            embedded: 0,
            skipped: 0,
            failed: 0,
            provider: provider_name.to_string(),
            model: model_name.to_string(),
            dimension,
            failure_reasons: Vec::new(),
            rows: Vec::new(),
        };

        if limit == 0 {
            result.failure_reasons.push("limit_zero".to_string());
            return Ok(result);
        }

        if !embed_provider.is_available() {
            result.failure_reasons.push(
                embed_provider
                    .unavailable_reason()
                    .unwrap_or("embedding_provider_unavailable")
                    .to_string(),
            );
            return Ok(result);
        }

        let pending = self.pending_active_embedding_rows(model_name, dimension, limit)?;
        for row in pending {
            let reason = pending_embedding_reason(&row, model_name, dimension);
            if row.body.trim().is_empty() {
                result.skipped += 1;
                let skip_reason = "empty_body".to_string();
                result
                    .failure_reasons
                    .push(format!("memory_id:{}:{}", row.id, skip_reason));
                result.rows.push(AgentMemoryEmbeddingRowResult {
                    memory_id: row.id,
                    status: "skipped".to_string(),
                    reason: Some(skip_reason),
                    dimension: None,
                });
                continue;
            }

            match embed_provider.embed(&row.body) {
                Ok(embedding) => {
                    if embedding.len() != dimension {
                        result.failed += 1;
                        let failure_reason = format!(
                            "provider_dimension_mismatch:expected={}:actual={}",
                            dimension,
                            embedding.len()
                        );
                        result
                            .failure_reasons
                            .push(format!("memory_id:{}:{}", row.id, failure_reason));
                        result.rows.push(AgentMemoryEmbeddingRowResult {
                            memory_id: row.id,
                            status: "failed".to_string(),
                            reason: Some(failure_reason),
                            dimension: Some(embedding.len()),
                        });
                        continue;
                    }

                    self.set_memory_embedding(row.id, &embedding, model_name)?;
                    result.embedded += 1;
                    result.rows.push(AgentMemoryEmbeddingRowResult {
                        memory_id: row.id,
                        status: "embedded".to_string(),
                        reason,
                        dimension: Some(dimension),
                    });
                }
                Err(error) => {
                    result.failed += 1;
                    let failure_reason = format!("embedding_failed:{error}");
                    result
                        .failure_reasons
                        .push(format!("memory_id:{}:{}", row.id, failure_reason));
                    result.rows.push(AgentMemoryEmbeddingRowResult {
                        memory_id: row.id,
                        status: "failed".to_string(),
                        reason: Some(failure_reason),
                        dimension: None,
                    });
                }
            }
        }

        Ok(result)
    }

    fn pending_active_embedding_rows(
        &self,
        model_name: &str,
        dimension: usize,
        limit: usize,
    ) -> Result<Vec<PendingAgentMemoryEmbedding>, MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, body, embedding_model, embedding_dimension, embedding IS NULL
             FROM agent_memories
             WHERE lifecycle = 'active'
               AND (expires_at IS NULL OR expires_at > datetime('now'))
               AND (
                    embedding IS NULL
                    OR COALESCE(embedding_model, '') <> ?1
                    OR embedding_dimension IS NULL
                    OR embedding_dimension <> ?2
               )
             ORDER BY id DESC
             LIMIT ?3",
        )?;
        let rows = stmt.query_map(
            params![model_name, dimension as i64, limit as i64],
            |row: &rusqlite::Row<'_>| {
                Ok(PendingAgentMemoryEmbedding {
                    id: row.get(0)?,
                    body: row.get(1)?,
                    embedding_model: row.get(2)?,
                    embedding_dimension: row.get(3)?,
                    embedding_missing: row.get::<_, i64>(4)? != 0,
                })
            },
        )?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(MemoryError::from)
    }
}

fn pending_embedding_reason(
    row: &PendingAgentMemoryEmbedding,
    model_name: &str,
    dimension: usize,
) -> Option<String> {
    if row.embedding_missing {
        return Some("embedding_missing".to_string());
    }
    if row.embedding_model.as_deref() != Some(model_name) {
        return Some(format!(
            "embedding_model_mismatch:stored={}:provider={}",
            row.embedding_model.as_deref().unwrap_or("none"),
            model_name
        ));
    }
    if row.embedding_dimension != Some(dimension as i64) {
        return Some(format!(
            "embedding_dimension_mismatch:stored={}:provider={}",
            row.embedding_dimension
                .map(|value| value.to_string())
                .unwrap_or_else(|| "none".to_string()),
            dimension
        ));
    }
    None
}

fn validate_non_empty(field: &str, value: &str) -> Result<(), MemoryError> {
    if value.trim().is_empty() {
        return Err(MemoryError::Import(format!("{field} must not be empty")));
    }
    Ok(())
}

fn ensure_rows_affected(rows: usize, entity: &str, id: i64) -> Result<(), MemoryError> {
    if rows == 0 {
        return Err(MemoryError::NotFound(format!("{entity} {id}")));
    }
    Ok(())
}
