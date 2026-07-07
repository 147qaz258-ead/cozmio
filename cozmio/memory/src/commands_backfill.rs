use super::*;

pub fn schedule_embedding_backfill_if_due() {
    let now = Utc::now().timestamp();
    let previous = LAST_EMBED_BACKFILL_AT.load(Ordering::Relaxed);
    if now - previous < EMBED_BACKFILL_COOLDOWN_SECS {
        return;
    }
    if LAST_EMBED_BACKFILL_AT
        .compare_exchange(previous, now, Ordering::Relaxed, Ordering::Relaxed)
        .is_err()
    {
        return;
    }
    std::thread::spawn(|| match embed_pending_agent_memories_impl(32) {
        Ok(result) => {
            if result.embedded > 0 {
                log::info!(
                    "[embedding] periodic backfill: embedded={} skipped={} failed={}",
                    result.embedded,
                    result.skipped,
                    result.failed
                );
            }
        }
        Err(e) => {
            log::warn!("[embedding] periodic backfill failed: {}", e);
        }
    });
}

pub(crate) fn embed_pending_memory_events_impl(
    limit: usize,
) -> Result<EventEmbeddingBackfillResult, String> {
    let db = open_memory_db()?;
    let provider = create_provider(ProviderType::FastEmbed).map_err(|e| e.to_string())?;
    let store = MemoryEventsStore::new(&db);
    let mut result = EventEmbeddingBackfillResult {
        embedded: 0,
        skipped: 0,
        failed: 0,
        provider: AGENT_MEMORY_EMBEDDING_PROVIDER.to_string(),
        model: provider.model_name().to_string(),
        dimension: provider.dimension(),
        rows: Vec::new(),
    };

    if !provider.is_available() {
        result.failed += 1;
        result.rows.push(EventEmbeddingRowResult {
            event_id: 0,
            status: "failed".to_string(),
            reason: Some(
                provider
                    .unavailable_reason()
                    .unwrap_or("embedding_provider_unavailable")
                    .to_string(),
            ),
            dimension: None,
        });
        return Ok(result);
    }

    let rows = store
        .pending_embedding_rows(limit)
        .map_err(|e| e.to_string())?;
    for event in rows {
        let event_id = event.id.unwrap_or_default();
        if event.content.trim().is_empty() {
            result.skipped += 1;
            result.rows.push(EventEmbeddingRowResult {
                event_id,
                status: "skipped".to_string(),
                reason: Some("empty_content".to_string()),
                dimension: None,
            });
            continue;
        }
        match provider.embed(&event.content) {
            Ok(embedding) => {
                if embedding.len() != provider.dimension() {
                    result.failed += 1;
                    result.rows.push(EventEmbeddingRowResult {
                        event_id,
                        status: "failed".to_string(),
                        reason: Some(format!(
                            "embedding_dimension_mismatch:actual={}:provider={}",
                            embedding.len(),
                            provider.dimension()
                        )),
                        dimension: Some(embedding.len()),
                    });
                    continue;
                }
                store
                    .set_event_embedding(event_id, &embedding)
                    .map_err(|e| e.to_string())?;
                result.embedded += 1;
                result.rows.push(EventEmbeddingRowResult {
                    event_id,
                    status: "embedded".to_string(),
                    reason: None,
                    dimension: Some(embedding.len()),
                });
            }
            Err(error) => {
                result.failed += 1;
                result.rows.push(EventEmbeddingRowResult {
                    event_id,
                    status: "failed".to_string(),
                    reason: Some(format!("embedding_failed:{error}")),
                    dimension: None,
                });
            }
        }
    }

    Ok(result)
}

pub fn schedule_event_embedding_backfill_if_due() {
    let now = Utc::now().timestamp();
    let previous = LAST_EVENT_EMBED_BACKFILL_AT.load(Ordering::Relaxed);
    if now - previous < EMBED_BACKFILL_COOLDOWN_SECS {
        return;
    }
    if LAST_EVENT_EMBED_BACKFILL_AT
        .compare_exchange(previous, now, Ordering::Relaxed, Ordering::Relaxed)
        .is_err()
    {
        return;
    }
    std::thread::spawn(|| match embed_pending_memory_events_impl(32) {
        Ok(result) => {
            if result.embedded > 0 || result.failed > 0 {
                log::info!(
                    "[embedding] memory_events backfill: embedded={} skipped={} failed={}",
                    result.embedded,
                    result.skipped,
                    result.failed
                );
            }
        }
        Err(error) => {
            log::warn!("[embedding] memory_events backfill failed: {}", error);
        }
    });
}

// ---------------------------------------------------------------------------
// IPC Commands
// ---------------------------------------------------------------------------

/// Embed active agent_memories that are missing or stale for the configured provider.
#[tauri::command]
pub async fn embed_pending_agent_memories(
    limit: Option<usize>,
) -> Result<AgentMemoryEmbeddingBackfillResult, String> {
    embed_pending_agent_memories_impl(limit.unwrap_or(32))
}

#[tauri::command]
pub async fn embed_pending_memory_events(
    limit: Option<usize>,
) -> Result<EventEmbeddingBackfillResult, String> {
    embed_pending_memory_events_impl(limit.unwrap_or(32))
}
