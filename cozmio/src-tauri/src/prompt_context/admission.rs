use super::formatters::{clip, non_empty_opt};
use super::types::*;
use crate::logging::ActionRecord;
use cozmio_memory::{
    create_provider, AgentMemoryStore, Database, EmbeddingProvider, HybridRecallBatch,
    HybridRecallResult, ProviderType, SearchQuery,
};

pub(super) fn build_recall_admission(
    query: &str,
    recent: &[ActionRecord],
    hot_context: &str,
    store: Option<&AgentMemoryStore<'_>>,
    db: Option<&Database>,
    embedding_provider: Option<&dyn EmbeddingProvider>,
) -> RecallAdmissionResult {
    let budget = RecallAdmissionBudget {
        max_memories: MAX_RECALLED_MEMORIES,
        max_memory_events: MAX_RECALLED_EVENTS,
        max_recent_feedback_facts: MAX_RECENT_FEEDBACK_FACTS,
        max_hot_context_chars: MAX_HOT_CONTEXT_CHARS,
        max_memory_chars: MAX_MEMORY_CHARS,
    };
    let trace_id = format!("runtime-recall-{}", chrono::Utc::now().timestamp_millis());
    let hot_context = HotStableContextAdmission {
        source_type: "hot_stable_context",
        source_ref: "human_context.md",
        chars: hot_context.chars().count(),
        body: clip(hot_context.trim(), budget.max_hot_context_chars),
        mechanical_reason: "always_admitted_as_separate_channel",
    };
    let feedback_facts = recent_feedback_facts(recent, budget.max_recent_feedback_facts);
    let memory_recall =
        store.map(|store| admitted_memories(store, query, budget.max_memories, embedding_provider));
    let (memory_recall_facts, memories) = memory_recall
        .map(|recall| (Some(recall.facts), recall.memories))
        .unwrap_or((None, Vec::new()));
    let event_recall = db
        .map(|db| admitted_memory_events(db, query, budget.max_memory_events))
        .unwrap_or_else(|| EventRecallAdmission {
            route: RecallRouteTrace {
                route_name: "memory_events_unavailable".to_string(),
                source_table: "memory_events".to_string(),
                provider: "none".to_string(),
                vector_available: false,
                fallback_reason: Some("memory_db_unavailable".to_string()),
                candidate_count: 0,
                duration_ms: 0,
            },
            events: Vec::new(),
        });
    let mut routes = Vec::new();
    if let Some(facts) = &memory_recall_facts {
        routes.push(RecallRouteTrace {
            route_name: if facts.vector_available {
                "agent_memory_hybrid_vector".to_string()
            } else {
                "agent_memory_text_fallback".to_string()
            },
            source_table: "agent_memories".to_string(),
            provider: facts.provider.clone(),
            vector_available: facts.vector_available,
            fallback_reason: facts.fallback_reason.clone(),
            candidate_count: facts.result_count,
            duration_ms: 0,
        });
    }
    routes.push(event_recall.route);

    RecallAdmissionResult {
        trace_id,
        budget,
        memory_recall_facts,
        hot_context,
        feedback_facts,
        memories,
        events: event_recall.events,
        routes,
    }
}

struct MemoryRecallAdmission {
    facts: MemoryRecallFacts,
    memories: Vec<MemoryAdmission>,
}

struct EventRecallAdmission {
    route: RecallRouteTrace,
    events: Vec<EventAdmission>,
}

fn admitted_memories(
    store: &AgentMemoryStore<'_>,
    query: &str,
    limit: usize,
    embedding_provider: Option<&dyn EmbeddingProvider>,
) -> MemoryRecallAdmission {
    // Source 1: agent_memories via existing hybrid recall (preserves exact behavior)
    let batch = match store.recall_active_hybrid_with_status(query, limit, embedding_provider) {
        Ok(batch) => batch,
        Err(error) => {
            log::warn!("Agent memory recall admission failed: {}", error);
            HybridRecallBatch {
                results: Vec::new(),
                provider: provider_label(embedding_provider),
                vector_available: false,
                fallback_reason: Some(format!("recall_error:{error}")),
            }
        }
    };

    // Count non-active memories excluded by lifecycle filter
    let lifecycle_skipped_count = store
        .list_non_archived()
        .map(|all| {
            all.iter()
                .filter(|m| m.lifecycle != "active")
                .count()
        })
        .unwrap_or(0);

    let facts = MemoryRecallFacts {
        provider: batch.provider.clone(),
        vector_available: batch.vector_available,
        fallback_reason: batch.fallback_reason.clone(),
        result_count: batch.results.len(),
        lifecycle_skipped_count,
    };
    let memories: Vec<MemoryAdmission> = batch
        .results
        .into_iter()
        .filter_map(|memory| memory_admission(store, memory))
        .collect();

    MemoryRecallAdmission { facts, memories }
}

fn admitted_memory_events(db: &Database, query: &str, limit: usize) -> EventRecallAdmission {
    let started = std::time::Instant::now();
    let provider = create_provider(ProviderType::FastEmbed).ok();
    let provider_label = provider
        .as_ref()
        .map(|provider| {
            format!(
                "model:{};dimension:{}",
                provider.model_name(),
                provider.dimension()
            )
        })
        .unwrap_or_else(|| "none".to_string());
    let provider_available = provider
        .as_ref()
        .map(|provider| provider.is_available())
        .unwrap_or(false);
    let provider_error = provider
        .as_ref()
        .and_then(|provider| provider.unavailable_reason().map(str::to_string));
    let search_engine = cozmio_memory::search::SearchEngine::new(db, provider);
    let search_query = SearchQuery {
        text: Some(query.to_string()),
        time_range: None,
        thread_id: None,
        limit,
    };
    let results = match search_engine.search(&search_query) {
        Ok(results) => results,
        Err(error) => {
            return EventRecallAdmission {
                route: RecallRouteTrace {
                    route_name: "memory_events_error".to_string(),
                    source_table: "memory_events".to_string(),
                    provider: provider_label,
                    vector_available: false,
                    fallback_reason: Some(format!("memory_events_search_error:{error}")),
                    candidate_count: 0,
                    duration_ms: started.elapsed().as_millis(),
                },
                events: Vec::new(),
            };
        }
    };
    let vector_available = provider_available && results.total_vec > 0;
    let fallback_reason = if provider_available {
        if results.total_vec == 0 {
            Some("no_vector_memory_event_hits".to_string())
        } else {
            None
        }
    } else {
        Some(provider_error.unwrap_or_else(|| "embedding_provider_unavailable".to_string()))
    };
    let route_name = if vector_available {
        "memory_events_hybrid_vector"
    } else {
        "memory_events_fts_only"
    };
    let events = results
        .events
        .into_iter()
        .take(limit)
        .map(|event| EventAdmission {
            source_type: event.source,
            event_id: event.event_id,
            timestamp: event.timestamp,
            window_title: event.window_title,
            evidence_source: event.evidence_source,
            score: event.score,
            retrieval_source: route_name.to_string(),
            mechanical_reason: format!(
                "route={};score={:.4};total_fts={};total_vec={}",
                route_name, event.score, results.total_fts, results.total_vec
            ),
            content: clip(&event.content, MAX_EVENT_CHARS),
        })
        .collect::<Vec<_>>();

    EventRecallAdmission {
        route: RecallRouteTrace {
            route_name: route_name.to_string(),
            source_table: "memory_events".to_string(),
            provider: provider_label,
            vector_available,
            fallback_reason,
            candidate_count: events.len(),
            duration_ms: started.elapsed().as_millis(),
        },
        events,
    }
}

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

fn memory_admission(
    store: &AgentMemoryStore<'_>,
    recall: HybridRecallResult,
) -> Option<MemoryAdmission> {
    let memory = recall.memory;
    if memory.layer == "hot_context_proposal" {
        return None;
    }
    let memory_id = memory.id.unwrap_or_default();
    let refreshed_last_used_at = if memory_id > 0 {
        if let Err(error) = store.mark_used(memory_id) {
            log::debug!("Failed to mark admitted memory as used: {}", error);
        }
        // TODO: insert_usage_event not available on AgentMemoryStore
        // if let Err(error) =
        //     store.insert_usage_event(memory_id, None, None, "context_admission", None)
        // {
        //     log::debug!(
        //         "Failed to record usage event for admitted memory: {}",
        //         error
        //     );
        // }
        store
            .get(memory_id)
            .ok()
            .flatten()
            .and_then(|updated| updated.last_used_at)
    } else {
        memory.last_used_at.clone()
    };
    let source_refs = serde_json::from_str::<Vec<String>>(&memory.source_refs_json)
        .unwrap_or_else(|_| Vec::new());
    let mechanical_reason = if let Some(reason) = &recall.fallback_reason {
        format!("fallback_reason={reason}")
    } else if let Some(vector_score) = recall.vector_score {
        format!(
            "hybrid_score=vector_similarity:{:.4}+text_term_count:{}",
            vector_score, recall.text_score
        )
    } else {
        format!("text_term_count={}", recall.text_score)
    };
    Some(MemoryAdmission {
        source_type: "agent_memory",
        memory_id,
        layer: memory.layer,
        last_used_at: refreshed_last_used_at,
        source_refs,
        score: recall.score,
        retrieval_source: recall.source,
        provider: recall.provider,
        vector_available: recall.vector_available,
        fallback_reason: recall.fallback_reason,
        text_score: recall.text_score,
        vector_score: recall.vector_score,
        mechanical_reason,
        body: clip(&memory.body, MAX_MEMORY_CHARS),
    })
}

fn recent_feedback_facts(recent: &[ActionRecord], limit: usize) -> Vec<FeedbackFactAdmission> {
    recent
        .iter()
        .filter_map(feedback_fact)
        .take(limit)
        .collect()
}

fn feedback_fact(record: &ActionRecord) -> Option<FeedbackFactAdmission> {
    let mut factual_parts = Vec::new();
    let mut reasons = Vec::new();

    if let Some(feedback) = non_empty_opt(record.user_feedback.as_deref()) {
        factual_parts.push(format!("feedback=\"{}\"", clip(feedback, MAX_FIELD_CHARS)));
        reasons.push("record_has_user_feedback");
    }
    if let Some(result) = non_empty_opt(record.result_text.as_deref()) {
        factual_parts.push(format!("result=\"{}\"", clip(result, MAX_FIELD_CHARS)));
        reasons.push("record_has_executor_result");
    }
    if is_feedback_action(&record.system_action) {
        factual_parts.push(format!("action={}", record.system_action));
        reasons.push("record_has_feedback_lifecycle_action");
    }

    if factual_parts.is_empty() {
        return None;
    }

    let age_seconds = chrono::Utc::now()
        .timestamp()
        .saturating_sub(record.timestamp)
        .max(0);
    Some(FeedbackFactAdmission {
        source_type: "recent_feedback_fact",
        source_ref: action_record_source_ref(record),
        event_kind: record.system_action.clone(),
        age_seconds,
        factual_text: factual_parts.join(", "),
        mechanical_score: reasons.len(),
        mechanical_reason: reasons.join("+"),
    })
}

fn is_feedback_action(action: &str) -> bool {
    matches!(
        action,
        "confirmed"
            | "cancelled"
            | "canceled"
            | "dismissed"
            | "expired"
            | "awaiting-confirmation"
            | "completed"
            | "failed"
            | "interrupted"
    )
}

fn action_record_source_ref(record: &ActionRecord) -> String {
    format!(
        "action_log:{}:{}",
        record.timestamp,
        record.trace_id.as_deref().unwrap_or("no-trace")
    )
}
