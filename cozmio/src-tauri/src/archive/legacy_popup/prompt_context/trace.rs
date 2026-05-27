use super::formatters::clip;
use super::types::*;
use cozmio_memory::Database;
use std::path::PathBuf;

fn runtime_recall_trace_dir() -> PathBuf {
    Database::memory_dir().join("recall_traces")
}

fn latest_runtime_recall_trace_path() -> PathBuf {
    runtime_recall_trace_dir().join("latest_runtime_recall_trace.json")
}

fn dated_runtime_recall_trace_path(trace_id: &str) -> PathBuf {
    runtime_recall_trace_dir().join(format!("{trace_id}.json"))
}

fn build_runtime_recall_trace(
    window_title: &str,
    process_name: &str,
    query: &str,
    admission: &RecallAdmissionResult,
) -> RecallTrace {
    let mut admitted = Vec::new();
    for memory in &admission.memories {
        admitted.push(RecallAdmissionTrace {
            candidate_ref: format!("agent_memory:{}", memory.memory_id),
            source_table: "agent_memories".to_string(),
            source_type: memory.source_type.to_string(),
            score_text: Some(memory.text_score as f32),
            score_vector: memory.vector_score,
            score_final: memory.score,
            admission_reason: memory.mechanical_reason.clone(),
            prompt_channel: "recall_memory".to_string(),
            content_excerpt: clip(&memory.body, MAX_MEMORY_CHARS),
            window_title: None,
            evidence_source: memory.retrieval_source.clone(),
        });
    }
    for event in &admission.events {
        admitted.push(RecallAdmissionTrace {
            candidate_ref: format!("memory_event:{}", event.event_id),
            source_table: "memory_events".to_string(),
            source_type: event.source_type.clone(),
            score_text: None,
            score_vector: if event.retrieval_source.contains("vector") {
                Some(event.score)
            } else {
                None
            },
            score_final: event.score,
            admission_reason: event.mechanical_reason.clone(),
            prompt_channel: "recall_memory".to_string(),
            content_excerpt: clip(&event.content, MAX_EVENT_CHARS),
            window_title: event.window_title.clone(),
            evidence_source: event.evidence_source.clone(),
        });
    }

    RecallTrace {
        trace_id: admission.trace_id.clone(),
        captured_at: chrono::Utc::now().timestamp_millis(),
        query_facts: vec![RecallQueryFact {
            source_ref: "runtime_observer_query".to_string(),
            source_type: "mechanical_query_text".to_string(),
            text_excerpt: clip(query, MAX_FIELD_CHARS),
            window_title: Some(clip(window_title, 120)),
            process_name: Some(clip(process_name, 80)),
        }],
        routes: admission.routes.clone(),
        admitted,
        not_admitted: Vec::new(),
        lifecycle_skipped_count: admission
            .memory_recall_facts
            .as_ref()
            .map(|f| f.lifecycle_skipped_count)
            .unwrap_or(0),
    }
}

pub(super) fn persist_runtime_recall_trace(
    window_title: &str,
    process_name: &str,
    query: &str,
    admission: &RecallAdmissionResult,
) {
    if cfg!(test) {
        return;
    }

    let trace = build_runtime_recall_trace(window_title, process_name, query, admission);
    let dir = runtime_recall_trace_dir();
    if let Err(error) = std::fs::create_dir_all(&dir) {
        log::debug!("Failed to create runtime recall trace dir: {}", error);
        return;
    }
    let json = match serde_json::to_string_pretty(&trace) {
        Ok(json) => json,
        Err(error) => {
            log::debug!("Failed to serialize runtime recall trace: {}", error);
            return;
        }
    };
    if let Err(error) = std::fs::write(latest_runtime_recall_trace_path(), &json) {
        log::debug!("Failed to write latest runtime recall trace: {}", error);
    }
    if let Err(error) = std::fs::write(dated_runtime_recall_trace_path(&trace.trace_id), json) {
        log::debug!("Failed to write runtime recall trace copy: {}", error);
    }
}

pub fn load_latest_runtime_recall_trace() -> Option<RecallTrace> {
    let content = std::fs::read_to_string(latest_runtime_recall_trace_path()).ok()?;
    serde_json::from_str(&content).ok()
}
